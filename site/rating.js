// The bot's Lichess rating, one step per game. Lichess's own chart has one point per day.
// Past games come from ratings.json, which tools/ratings.mjs renews with the code below;
// the page asks Lichess only for the games after those.

const BOT = "labzerobot0";
// First game with it, name. Add a line for every new version the bot plays with.
const VERSIONS = [["2026-12-28T00:00Z", "rebuilt engine"], ["2026-12-29T12:49Z", "0.8.0"], ["2026-12-31T21:54Z", "0.9.0"], ["2027-01-01T08:11Z", "0.9.1"]];
const LAST = 100;

// A game as stored: id, start in seconds, rating after it, points, colour, opponent, their rating.
export function record({ id, createdAt, winner, players }) {
  const own = players.white.user?.id === BOT ? "white" : "black";
  const { rating, ratingDiff } = players[own], them = players[own === "white" ? "black" : "white"];
  const points = winner ? Number(winner === own) : .5;
  return [id, Math.floor(createdAt / 1000), rating + ratingDiff, points, own[0], them.user?.name ?? "Anonymous", them.rating];
}

// Lichess did not count a few games for the rating. They have no change stored, not even 0,
// and are missing from its own number of games as well.
const counted = ({ players }) => players.white.ratingDiff !== undefined || players.black.ratingDiff !== undefined;

// `games` with `more` after them. Lichess lists a game some minutes after it has counted it.
// Until then the newest point has only the rating, and no game: its id is null.
export function joined(games, more, total, rating) {
  const all = [...games.filter(([id]) => id), ...more];
  return all.length < total ? [...all, [null, Math.floor(Date.now() / 1000), rating]] : all;
}

// `games`, ending at `rating`: the number beside the chart, which the live game changes before
// Lichess counts the game. `ended` is the game's last message. If the game is number `total`
// and no other is missing, it becomes the last point, otherwise there is only the rating.
export function upTo(games, rating, total, ended) {
  const known = games.filter(([id]) => id), more = fits(known, total, ended) ? [record(ended)] : [];
  return more.length || games.at(-1)[2] !== rating ? joined(known, more, known.length + 1, rating) : games;
}
const fits = (known, total, ended) => total === known.length + 1 && ended?.rated && ended.perf === "blitz" && counted(ended) && ended.createdAt / 1000 > known.at(-1)[1] + 1;

// The rating of the first 38 games was provisional. The chart begins after them, and
// Lichess does not count them for the highest rating either.
const SETTLED = Date.parse("2026-06-28T10:36Z") / 1000;
const settled = (game) => game[1] >= SETTLED;
export const highest = (games) => Math.max(...games.filter(settled).map((game) => game[2]));

export async function newer(seconds) {
  const query = `rated=true&perfType=blitz&moves=false&tags=false&since=${(seconds + 1) * 1000}`;
  const answer = await fetch(`https://lichess.org/api/games/user/${BOT}?${query}`, { headers: { Accept: "application/x-ndjson" } });
  if (!answer.ok) throw new Error(answer.status);
  return (await answer.text()).split("\n").filter(Boolean).map((line) => JSON.parse(line)).filter(counted).map(record).reverse();
}

// The smallest of 1, 2, 5, 10, 20, 50 … that is at least `least`.
export const step = (least) => {
  const ten = 10 ** Math.floor(Math.log10(Math.max(1, least)));
  return ten * [1, 2, 5, 10].find((n) => n * ten >= least);
};

export async function start(root) {
  const $ = (name) => root.querySelector(name);
  const svg = $("svg"), graph = $(".graph"), slider = $("input"), [all, last] = root.querySelectorAll(".switch button");
  const answer = await fetch("ratings.json");
  if (!answer.ok) throw new Error(answer.status);
  let games = await answer.json();
  const first = Math.max(0, games.findIndex(settled));
  let from = first, recent = false, picked = games.length - 1, held = false, asking = false, place;

  const add = (tag, attributes, text) => {
    const e = document.createElementNS("http://www.w3.org/2000/svg", tag);
    for (const [name, value] of Object.entries(attributes)) e.setAttribute(name, value);
    if (text !== undefined) e.textContent = text;
    return svg.appendChild(e);
  };
  const day = (game, options = { day: "numeric", month: "long", year: "numeric" }) => new Date(1000 * game[1]).toLocaleDateString("en-GB", options);

  function draw() {
    const rem = parseFloat(getComputedStyle(document.documentElement).fontSize);
    const width = graph.clientWidth, height = graph.clientHeight, end = games.length - 1;
    if (!width) return;
    const left = 2.8 * rem, right = width - 3.3 * rem, top = 1.7 * rem, bottom = height - 3.2 * rem;
    const ratings = games.slice(from).map((game) => game[2]);
    const low = Math.min(...ratings), high = Math.max(...ratings), tick = step((high - low) / 5);
    const spare = Math.max(2, .05 * (high - low)), floor = low - spare, roof = high + spare;
    const x = (i) => left + ((right - left) * (i - from)) / Math.max(1, end - from);
    const y = (rating) => bottom - ((bottom - top) * (rating - floor)) / (roof - floor);
    svg.setAttribute("viewBox", `0 0 ${width} ${height}`);
    svg.replaceChildren();

    for (let r = Math.ceil(floor / tick) * tick; r <= roof; r += tick) {
      add("path", { class: "grid", d: `M${left} ${y(r)}H${right}` });
      add("text", { x: left - .5 * rem, y: y(r), class: "side" }, r);
    }
    const start = add("text", { x: left, y: bottom + 1.2 * rem }, `Game ${from + 1}`).getComputedTextLength();
    const every = step((4 * rem * (end - from)) / (right - left));
    for (let n = Math.ceil((from + 1) / every) * every; n <= end + 1; n += every) {
      if (x(n - 1) - left > start + 1.5 * rem) add("text", { x: x(n - 1), y: bottom + 1.2 * rem, class: "below" }, n);
    }

    // Under the axis: the days, each as wide as its games. Months, if the days are too narrow.
    const label = (unit) => (game) => day(game, unit === "day" ? { day: "numeric", month: "short" } : { month: "short", year: "numeric" });
    const spans = (name) => {
      const found = [];
      for (let i = from; i <= end; i++) {
        const text = name(games[i]);
        if (found.at(-1)?.text !== text) found.push({ text, first: i });
        found.at(-1).last = i;
      }
      return found;
    };
    const wide = ({ first, last }) => x(last) - x(first) > 3.2 * rem;
    const days = spans(label("day"));
    const labelled = days.filter(wide).reduce((n, { first, last }) => n + last - first + 1, 0);
    for (const span of labelled > (end - from) / 3 ? days : spans(label("month"))) {
      const a = x(Math.max(from, span.first - .5)), b = x(Math.min(end, span.last + .5));
      add("path", { class: "day", d: `M${a + .5} ${bottom + 1.75 * rem}H${Math.max(a + 1, b - .5)}` });
      if (wide(span)) add("text", { x: (a + b) / 2, y: bottom + 2.75 * rem, class: "below" }, span.text);
    }

    // The versions, newest first: the name right of its line, or left of it if there is no room.
    let limit = width;
    for (const [since, name] of [...VERSIONS].reverse()) {
      const i = games.findIndex((game) => game[1] >= Date.parse(since) / 1000);
      if (i < from || i < 1) continue;
      const line = x(i - .5);
      add("path", { class: "version", d: `M${line} ${.3 * rem}V${bottom}` });
      const text = add("text", { x: line + .35 * rem, y: .95 * rem }, name), room = text.getComputedTextLength() + .7 * rem;
      if (line + room > limit) {
        text.setAttribute("x", line - .35 * rem);
        text.setAttribute("class", "side top");
        if (line - room < 0) text.remove();
      }
      limit = line;
    }

    add("path", { class: "line", d: "M" + ratings.map((r, i) => `${x(from + i).toFixed(1)} ${y(r).toFixed(1)}`).join("L") });
    add("text", { x: x(end) + .6 * rem, y: y(games[end][2]), class: "now" }, games[end][2]);
    const cross = add("path", { class: "cross" }), dot = add("circle", { class: "dot-now", r: .32 * rem });
    place = {
      index: (px) => Math.min(end, Math.max(from, Math.round(from + ((px - left) / (right - left)) * (end - from)))),
      mark: (i) => {
        cross.setAttribute("d", `M${x(i)} ${top}V${bottom}`);
        dot.setAttribute("cx", x(i));
        dot.setAttribute("cy", y(games[i][2]));
      },
    };
    slider.min = from + 1;
    slider.max = end + 1;
    pick(Math.max(from, picked));
  }

  function pick(i) {
    picked = i;
    const [id, , rating, points, colour, opponent, theirs] = games[i];
    const change = i ? rating - games[i - 1][2] : 0;
    const result = ["loss", "draw", "win"][2 * points];
    const text = !id ? "now. Lichess has not listed the newest game yet." : `after game ${i + 1}, ${day(games[i])}: a ${result} with ${colour === "w" ? "White" : "Black"} against ${opponent} (${theirs}), ${change > 0 ? "+" : change < 0 ? "−" : "±"}${Math.abs(change)}.`;
    $(".picked b").textContent = rating;
    $(".picked span").textContent = text;
    $(".picked a").hidden = !id;
    $(".picked a").href = "https://lichess.org/" + id + (colour === "b" ? "/black" : "");
    slider.value = i + 1;
    slider.setAttribute("aria-valuetext", `${rating} ${text}`);
    place.mark(i);
  }

  function table() {
    const rows = new Map();
    for (const game of games.slice(first)) {
      const key = day(game);
      if (!game[0]) {
        if (rows.has(key)) rows.get(key).rating = game[2];
        continue;
      }
      const row = rows.get(key) ?? rows.set(key, { games: 0, won: 0, drawn: 0, lost: 0 }).get(key);
      row.games++;
      row[["lost", "drawn", "won"][2 * game[3]]]++;
      row.rating = game[2];
    }
    $("tbody").replaceChildren(...[...rows].reverse().map(([key, row]) => {
      const tr = document.createElement("tr");
      tr.append(...[key, row.games, `${row.won}, ${row.drawn}, ${row.lost}`, row.rating].map((value) => Object.assign(document.createElement("td"), { textContent: value })));
      return tr;
    }));
  }

  const show = (few) => {
    recent = few;
    from = recent ? Math.max(first, games.length - LAST) : first;
    all.setAttribute("aria-pressed", String(!recent));
    last.setAttribute("aria-pressed", String(recent));
    draw();
  };
  all.addEventListener("click", () => show(false));
  last.addEventListener("click", () => show(true));
  if (games.length - first <= LAST) all.parentElement.hidden = true;

  // A click keeps the game, so that the mouse can go to the link without changing it.
  const point = (event) => pick(place.index(event.clientX - graph.getBoundingClientRect().left));
  graph.addEventListener("pointerenter", () => { held = false; });
  graph.addEventListener("pointermove", (event) => { if (!held) point(event); });
  graph.addEventListener("pointerdown", point);
  graph.addEventListener("click", () => { held = true; });
  slider.addEventListener("input", () => pick(slider.value - 1));

  root.hidden = false;
  table();
  new ResizeObserver(draw).observe(graph);
  draw();

  const change = (next) => {
    const newest = picked >= games.length - 1;
    games = next;
    picked = newest ? games.length - 1 : Math.min(picked, games.length - 1);
    table();
    show(recent);
  };
  const end = (rating, total, ended) => {
    const next = upTo(games, rating, total, ended);
    if (next !== games) change(next);
  };

  return {
    highest: () => highest(games),
    latest: () => games.at(-1)[2],
    games: () => games.filter(([id]) => id).length,
    // Called whenever the number beside the chart changes, see upTo.
    end,
    // Called with the number of games that Lichess counts and the rating after them. Tells
    // whether the chart has them all.
    async update(total, rating, ended) {
      end(rating, total, ended);
      const known = games.filter(([id]) => id);
      if (asking || known.length >= total) return known.length >= total;
      asking = true;
      try {
        change(joined(games, await newer(known.at(-1)[1]), total, rating));
        return games.length >= total && Boolean(games.at(-1)[0]);
      } finally {
        asking = false;
      }
    },
  };
}
