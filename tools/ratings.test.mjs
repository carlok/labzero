import assert from "node:assert/strict";
import test from "node:test";
import { newer, record, step } from "../site/rating.js";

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
