// The rating chart with a stand-in for the browser: enough of a page to draw on and to click.
import assert from "node:assert/strict";
import test from "node:test";
import { start } from "../site/rating.js";

process.env.TZ = "UTC"; // days are shown in the reader's time

class Element {
  children = [];
  attributes = {};
  events = {};
  textContent = "";
  constructor(tag) { this.tag = tag; }
  get lastChild() { return this.children.at(-1); }
  setAttribute(name, value) { this.attributes[name] = String(value); }
  appendChild(child) { this.children.push(child); return child; }
  append(...all) { this.children.push(...all); }
  replaceChildren(...all) { this.children = all; }
  remove() { this.removed = true; }
  addEventListener(name, call) { this.events[name] = call; }
  getComputedTextLength() { return 8 * String(this.textContent).length; }
  getBoundingClientRect() { return { left: 0 }; }
}

const time = (day) => Date.parse(day) / 1000;
// 38 provisional games, then `rest`.
const early = Array.from({ length: 38 }, (_, i) => [`early${i}`, time("2026-06-27") + i, 3000, 1, "w", "Early", 1500]);
const game = (id, day, rating, points = .5, colour = "w") => [id, time(day), rating, points, colour, "Other", 2800];
const listed = ([id, seconds, rating], before) => JSON.stringify({
  id, createdAt: seconds * 1000,
  players: { white: { user: { id: "labzerobot0", name: "LabZeroBot0" }, rating: before, ratingDiff: rating - before }, black: { user: { name: "Other" }, rating: 2800, ratingDiff: 0 } },
});

async function page(t, rest, answers = []) {
  const parts = Object.fromEntries(["svg", ".graph", "input", ".picked b", ".picked span", ".picked a", "tbody"].map((name) => [name, new Element(name)]));
  Object.assign(parts[".graph"], { clientWidth: 900, clientHeight: 300 });
  const buttons = [new Element("button"), new Element("button")];
  buttons.forEach((button) => { button.parentElement = parts.switch = parts.switch ?? new Element("div"); });
  const root = { hidden: true, querySelector: (name) => parts[name], querySelectorAll: () => buttons };
  const browser = {
    document: { documentElement: {}, createElement: (tag) => new Element(tag), createElementNS: (_, tag) => new Element(tag) },
    getComputedStyle: () => ({ fontSize: "16px" }),
    ResizeObserver: class { observe() {} },
  };
  Object.assign(globalThis, browser);
  const asked = [];
  t.mock.method(globalThis, "fetch", async (url) => {
    asked.push(url);
    return url === "ratings.json" ? Response.json([...early, ...rest]) : answers.shift() ?? new Response("");
  });
  t.after(() => Object.keys(browser).forEach((name) => delete globalThis[name]));
  const chart = await start(root);
  const drawn = (kind) => parts.svg.children.filter((e) => e.attributes.class === kind);
  return { chart, parts, buttons, root, asked, drawn, shown: () => `${parts[".picked b"].textContent} ${parts[".picked span"].textContent}` };
}
const steps = ([line]) => line.attributes.d.split("L").length;

test("it is drawn from the first settled rating to the newest one", async (t) => {
  const { chart, drawn, shown, root, parts } = await page(t, [game("a", "2026-12-27", 2700), game("b", "2026-12-28T10:00Z", 2706, 1), game("c", "2026-12-30", 2701, 0, "b")]);
  assert.equal(root.hidden, false);
  assert.equal(steps(drawn("line")), 3, "one point per settled game");
  assert.equal(drawn("now")[0].textContent, 2701);
  assert.deepEqual([chart.latest(), chart.highest(), chart.games()], [2701, 2706, 41]);
  assert.equal(shown(), "2701 after game 41, 30 December 2026: a loss with Black against Other (2800), −5.");
  assert.equal(parts[".picked a"].href, "https://lichess.org/c/black");
  assert.equal(drawn("version").length, 2, "both new versions have their line");
  assert.equal(parts.switch.hidden, true, "no choice between all games and the last ones, with so few");
});

test("the table counts the results of each day, newest first", async (t) => {
  const { parts } = await page(t, [game("a", "2026-12-29", 2700), game("b", "2026-12-30T01:00Z", 2706, 1), game("c", "2026-12-30T02:00Z", 2701, 0), game("d", "2026-12-30T03:00Z", 2701)]);
  const rows = parts.tbody.children.map((row) => row.children.map((cell) => cell.textContent));
  assert.deepEqual(rows, [["30 December 2026", 3, "1, 1, 1", 2701], ["29 December 2026", 1, "0, 1, 0", 2700]]);
});

test("the mouse and the slider choose a game, and a click keeps it", async (t) => {
  const { parts, shown } = await page(t, [game("a", "2026-12-28", 2700), game("b", "2026-12-29", 2706, 1), game("c", "2026-12-30", 2701, 0)]);
  const graph = parts[".graph"].events;
  graph.pointerenter();
  graph.pointermove({ clientX: 0 });
  assert.match(shown(), /^2700 after game 39/);
  graph.click();
  graph.pointermove({ clientX: 899 });
  assert.match(shown(), /^2700 after game 39/, "kept");
  parts.input.value = 40;
  parts.input.events.input();
  assert.match(shown(), /^2706 after game 40.*\+6\.$/);
});

test("all games or only the last hundred", async (t) => {
  const many = Array.from({ length: 150 }, (_, i) => game(`g${i}`, "2026-12-30", 2700 + (i % 7)));
  const { buttons, drawn } = await page(t, many);
  assert.equal(steps(drawn("line")), 150);
  buttons[1].events.click();
  assert.equal(steps(drawn("line")), 100);
  assert.equal(buttons[1].attributes["aria-pressed"], "true");
  buttons[0].events.click();
  assert.equal(steps(drawn("line")), 150);
});

test("a new rating is drawn at once, and its game as soon as Lichess lists it", async (t) => {
  const c = game("c", "2026-12-30T03:00Z", 2709);
  const { chart, drawn, shown, asked, parts } = await page(t, [game("a", "2026-12-29", 2700), game("b", "2026-12-30", 2706, 1)], [new Response(""), new Response(listed(c, 2706) + "\n")]);
  chart.end(2709, 41);
  assert.equal(drawn("now")[0].textContent, 2709);
  assert.match(shown(), /^2709 now\. Lichess has not listed/);
  assert.equal(parts[".picked a"].hidden, true, "there is no game to go to yet");
  assert.equal(await chart.update(41, 2709), false, "not listed yet");
  assert.equal(await chart.update(41, 2709), true);
  assert.match(shown(), /^2709 after game 41, 30 December 2026: a draw with White.*\+3\.$/);
  assert.equal(await chart.update(41, 2709), true);
  assert.equal(asked.length, 3, "with every game known, Lichess is not asked again");
});

test("a chosen game stays chosen when a new one arrives", async (t) => {
  const { chart, parts, shown, drawn } = await page(t, [game("a", "2026-12-29", 2700), game("b", "2026-12-30", 2706, 1)]);
  parts.input.value = 39;
  parts.input.events.input();
  chart.end(2709, 41);
  assert.match(shown(), /^2700 after game 39/);
  assert.equal(drawn("now")[0].textContent, 2709);
});

test("without the stored games there is no chart", async (t) => {
  t.mock.method(globalThis, "fetch", async () => new Response("", { status: 404 }));
  await assert.rejects(start({ querySelector: () => new Element(), querySelectorAll: () => [] }), /404/);
});
