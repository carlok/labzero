// Adds the newest rated games of the bot to site/ratings.json (one game per line).
// The page's workflow runs this once a day and whenever the page is published.
import { readFile, writeFile } from "node:fs/promises";
import { newer } from "../site/rating.js";

const file = new URL("../site/ratings.json", import.meta.url);
const stored = JSON.parse(await readFile(file, "utf8").catch(() => "[]"));

// The published file is usually further along than the one in the repository.
const published = await fetch("https://carlok.github.io/labzero/ratings.json").then((r) => (r.ok ? r.json() : [])).catch(() => []);
const known = published.length > stored.length && stored.every(([id], i) => published[i][0] === id) ? published : stored;

const games = [...known, ...await newer(known.at(-1)?.[1] ?? 0)];
if (new Set(games.map(([id]) => id)).size !== games.length) throw new Error("a game appears twice");
if (games.some((game, i) => i && game[1] < games[i - 1][1])) throw new Error("the games are not in order");
if (!games.every((game) => game.length === 7 && game[2] > 0)) throw new Error("a game is incomplete");
await writeFile(file, "[\n" + games.map((game) => JSON.stringify(game)).join(",\n") + "\n]\n");
console.log(`${games.length} games, ${games.length - stored.length} of them new`);
