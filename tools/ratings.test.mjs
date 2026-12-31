import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { highest, joined, newer, record, step, upTo } from "../site/rating.js";

const bot = { user: { name: "LabZeroBot0", id: "labzerobot0" }, rating: 2700, ratingDiff: 6 };
const other = { user: { name: "Other", id: "other" }, rating: 2800, ratingDiff: -5 };
const game = (more) => ({ id: "abcdefgh", createdAt: 1798645881937, players: { white: bot, black: other }, ...more });

test("a win with White", () => assert.deepEqual(record(game({ winner: "white" })), ["abcdefgh", 1798645881, 2706, 1, "w", "Other", 2800]));
test("a loss with Black", () => {
  const players = { white: other, black: { ...bot, ratingDiff: -4 } };
  assert.deepEqual(record(game({ winner: "white", players })), ["abcdefgh", 1798645881, 2696, 0, "b", "Other", 2800]);
});
test("a draw that did not change the rating", () => {
  const players = { white: { ...bot, ratingDiff: 0 }, black: { rating: 1500 } };
  assert.deepEqual(record(game({ players })).slice(2), [2700, .5, "w", "Anonymous", 1500]);
});
test("round steps", () => assert.deepEqual([0, 1, 1.2, 3, 7, 10, 11, 210].map(step), [1, 1, 2, 5, 10, 10, 20, 500]));
test("new games arrive oldest first, without those that did not count", async (t) => {
  const players = { white: { ...bot, ratingDiff: undefined }, black: { ...other, ratingDiff: undefined } };
  const lines = [{ id: "new" }, { id: "not", players }, { id: "old" }].map((g) => JSON.stringify(game(g)) + "\n").join("");
  const asked = t.mock.method(globalThis, "fetch", async () => new Response(lines));
  assert.deepEqual((await newer(100)).map(([id]) => id), ["old", "new"]);
  assert.match(asked.mock.calls[0].arguments[0], /since=101000$/);
  asked.mock.mockImplementation(async () => new Response("", { status: 429 }));
  await assert.rejects(newer(100), /429/);
});

test("a game's last message in the live stream gives the same entry as the list", () => {
  const players = { white: { user: { name: "Mithandros", id: "mithandros" }, rating: 2731, ratingDiff: 0 }, black: { user: { name: "LabZeroBot0", id: "labzerobot0" }, rating: 2735, ratingDiff: 0 } };
  const message = { id: "fBfVEaJt", rated: true, perf: "blitz", createdAt: 1798650237507, fen: "8/8/4k3/5p2/3P4/1K6/8/8 b - - 0 59", status: { id: 34, name: "draw" }, players };
  assert.deepEqual(record(message), ["fBfVEaJt", 1798650237, 2735, .5, "b", "Mithandros", 2731]);
});

const stored = (id, rating, day = "2026-12-30") => [id, Date.parse(day) / 1000, rating, .5, "w", "Other", 2800];
test("a game that Lichess has counted but not listed is a point with the rating only", () => {
  const known = [stored("a", 2743), stored("b", 2750)];
  const waiting = joined(known, [], 3, 2753);
  assert.deepEqual(waiting.map(([id, , rating]) => [id, rating]), [["a", 2743], ["b", 2750], [null, 2753]]);
  assert.deepEqual(joined(waiting, [], 3, 2753).length, 3, "it is not added twice");
  assert.deepEqual(joined(waiting, [stored("c", 2753)], 3, 2753).map(([id]) => id), ["a", "b", "c"], "the game takes its place");
  assert.deepEqual(joined(waiting, [stored("c", 2753)], 4, 2751).map(([id, , rating]) => [id, rating]).slice(2), [["c", 2753], [null, 2751]]);
  assert.deepEqual(joined(known, [], 2, 2750), known);
});
test("the highest rating leaves out the provisional ones of the first days", () => {
  assert.equal(highest([stored("a", 3018, "2026-06-27"), stored("b", 2767), stored("c", 2753)]), 2767);
  assert.equal(highest([stored("a", 2767), [null, Date.parse("2026-12-31") / 1000, 2770]]), 2770);
});
test("the chart ends at the number beside it from the moment that changes", () => {
  const known = [stored("a", 2743), stored("b", 2750)];
  const short = (games) => games.map(([id, , rating]) => [id, rating]);
  const players = { white: { ...bot, rating: 2750, ratingDiff: 3 }, black: other };
  const ended = game({ id: "c", rated: true, perf: "blitz", players });
  assert.deepEqual(short(upTo(known, 2753, 3, ended)), [["a", 2743], ["b", 2750], ["c", 2753]], "the game that has just ended");
  assert.equal(upTo(known, 2750, 3), known, "nothing has changed");
  assert.deepEqual(short(upTo(known, 2753, 3)), [["a", 2743], ["b", 2750], [null, 2753]], "only the number is known");
  assert.deepEqual(short(upTo(upTo(known, 2753, 3), 2751, 4)).slice(2), [[null, 2751]], "there is one such point at most");
  assert.deepEqual(short(upTo(known, 2753, 9, ended)).slice(2), [[null, 2753]], "with games missing before it, the list has to come first");
  const running = game({ id: "d", rated: true, perf: "blitz", players: { white: { ...bot, rating: 2750, ratingDiff: undefined }, black: { ...other, ratingDiff: undefined } } });
  assert.equal(upTo(known, 2750, 3, running), known, "a game that goes on adds nothing");
  assert.deepEqual(short(upTo(upTo(known, 2753, 3), 2753, 3, ended)).slice(2), [["c", 2753]], "the game takes the place of the point without one");
  const same = game({ id: "e", rated: true, perf: "blitz", players: { white: { ...bot, rating: 2750, ratingDiff: 0 }, black: other } });
  assert.deepEqual(short(upTo(known, 2750, 3, same)).slice(2), [["e", 2750]], "a game that leaves the rating as it was");
  const done = upTo(known, 2753, 3, ended);
  assert.equal(upTo(done, 2753, 4, ended), done, "a game is not added twice");
});
test("the page says the same about the opponents before and after Lichess has answered", () => {
  const said = (file) => readFileSync(new URL(`../site/${file}`, import.meta.url), "utf8").match(/rated 3\+2 games, ([^.]+)\./i)?.[1];
  assert.equal(said("index.html"), "all against other bots");
  assert.equal(said("site.js"), said("index.html"));
});
