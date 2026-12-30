"use strict";
const $ = (id) => document.getElementById(id);

// Idea, Elo, low, high, games, kept. From docs/results in the repository.
const tries = [
  ["Learning from its own games, first 2.7 million positions", 127, 87, 170, 246, true],
  ["A network twice as wide, with 110 million positions", 116, 101, 132, 1000, true],
  ["More weight on its own games, second round", 67, 39, 95, 406, true],
  ["20 search settings tuned together", 48, 27, 69, 550, true],
  ["Looking deeper when only one move is good", 43, 21, 65, 574, true],
  ["Learning from its own games, third round", 34, 12, 57, 600, true],
  ["Remembering good moves by which squares are attacked", 26, 11, 41, 1522, true],
  ["Correcting the evaluation by the pieces on the board", 26, 11, 41, 1390, true],
  ["Large memory pages", 12, 0, 25, 1200, true],
  ["Second thread remembers what it learned", 11, 1, 22, 1500, true],
  ["Not skipping a move with a lone minor piece", 5, -2, 12, 1200, true],
  ["The wider network with too few positions", 14, -11, 39, 600, false],
  ["Less attention to game results in training", 8, -13, 29, 700, false],
  ["Adjusting the depth of a second look", 3, -11, 17, 1600, false],
  ["Credit for the move before a bad position", 2, -17, 20, 1000, false],
  ["Separate weights for four king zones", 2, -18, 22, 700, false],
  ["Spending the clock a little earlier", -2, -17, 13, 600, false],
  ["Spending the clock earlier, thinking on the opponent’s time", -6, -22, 11, 600, false],
  ["Spending the clock much earlier", -6, -23, 10, 600, false],
  ["Extra credit for remembered moves", -8, -23, 6, 1600, false],
  ["Learning only from its own games", -13, -42, 16, 400, false],
  ["Four king zones again, with more positions", -27, -50, -5, 600, false],
  ["The wider network without its own games", -55, -89, -22, 300, false],
  ["Twice the attention to game results in training", -69, -102, -38, 316, false],
];
const LOW = -110, HIGH = 180;
const at = (elo) => (100 * (elo - LOW)) / (HIGH - LOW) + "%";
const signed = (n) => (n > 0 ? "+" + n : n < 0 ? "−" + -n : "0");
const el = (tag, cls, text) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
};

const scale = el("div", "scale");
for (const v of [-100, -50, 0, 50, 100, 150]) {
  const s = el("span", "", signed(v));
  s.style.left = at(v);
  scale.append(s);
}
document.querySelector("th.axis").append(scale);

for (const [idea, elo, low, high, games, kept] of tries) {
  const row = el("tr", kept ? "kept" : "");
  const name = el("td", "", idea);
  name.append(el("span", "detail", `${kept ? "kept" : "not kept"}, ${games.toLocaleString("en")} games`));
  const plot = el("div"), zero = el("i", "zero"), range = el("i", "range"), point = el("i", "point");
  zero.style.left = at(0);
  range.style.left = at(low);
  range.style.width = (100 * (high - low)) / (HIGH - LOW) + "%";
  point.style.left = at(elo);
  plot.append(zero, range, point);
  const cell = el("td", "plot");
  cell.append(plot);
  row.title = `${idea}: ${signed(elo)} Elo, 95% range ${signed(low)} to ${signed(high)}, ${games.toLocaleString("en")} games`;
  row.append(name, cell, el("td", "", signed(elo)));
  document.querySelector("#tries tbody").append(row);
}

// The 3D robot comes after everything else. Until then, and without WebGL, there is a
// picture of it. It waves when a new game begins, thinks when it is LabZero's turn, and
// shows for a while how the game ended.
let feeling = "", feelingEnds = 0;
function react(mood, seconds) {
  feeling = mood;
  $("robot").mascot?.mood(mood);
  clearTimeout(feelingEnds);
  if (seconds) feelingEnds = setTimeout(react, seconds * 1000, "");
}
addEventListener("load", () => {
  $("robot").addEventListener("mascot", () => { $("rest").hidden = calm.matches; react(feeling); });
  if (!navigator.connection?.saveData) import("./mascot/labzero-mascot.js").catch((e) => console.info("No 3D robot:", e.message));
});

$("rest").addEventListener("click", () => {
  const off = $("rest").classList.toggle("off");
  $("robot").mascot.rest(off);
  $("rest").title = $("rest").ariaLabel = off ? "Let the robot move" : "Pause the robot";
});

// Mark the visitor's system in the download list.
const agent = navigator.userAgent;
const os = /Android|iPhone|iPad/.test(agent) ? "" : /Windows/.test(agent) ? "win" : /Mac/.test(agent) ? "mac" : /Linux/.test(agent) ? "linux" : "";
if (os) document.querySelector(`[data-os="${os}"]`).classList.add("yours");

// The game on the board. Pieces that move slide, so each keeps its own element.
const calm = matchMedia("(prefers-reduced-motion: reduce)");
let men = new Map(), ownBlack = false, lastMove = "", scene = null;
const put = (e, square) => {
  const file = "abcdefgh".indexOf(square[0]), rank = square[1] - 1;
  e.style.translate = `${(ownBlack ? 7 - file : file) * 100}% ${(ownBlack ? rank : 7 - rank) * 100}%`;
};
const SVG = "http://www.w3.org/2000/svg";
function drawing(name) {
  const svg = document.createElementNS(SVG, "svg"), use = document.createElementNS(SVG, "use");
  use.setAttribute("href", "#" + name.toLowerCase());
  svg.append(use);
  return svg;
}
function man(name) {
  const img = new Image();
  img.src = `pieces/${name === name.toLowerCase() ? "b" : "w"}${name.toUpperCase()}.svg`;
  img.alt = "";  // the board has one description for all of it
  img.draggable = false;
  return $("board").appendChild(img);
}
// Beside each player: the pieces they have more of, and the points of the one ahead.
const WORTH = { q: 9, r: 5, b: 3, n: 3, p: 1 };
function material() {
  const more = { q: 0, r: 0, b: 0, n: 0, p: 0 };  // White's minus Black's
  for (const { name } of men.values()) if (name.toLowerCase() in more) more[name.toLowerCase()] += name === name.toLowerCase() ? -1 : 1;
  const points = Object.keys(more).reduce((sum, p) => sum + more[p] * WORTH[p], 0);
  for (const [id, side] of [["own", ownBlack ? -1 : 1], ["other", ownBlack ? 1 : -1]]) {
    const row = $(id).querySelector("em");
    row.replaceChildren(...Object.keys(more).flatMap((p) => Array.from({ length: Math.max(0, side * more[p]) }, (_, i) => {
      const svg = drawing(p);
      svg.setAttribute("aria-hidden", "true");
      if (!i) svg.classList.add("new");
      return svg;
    })));
    if (side * points > 0) {
      const lead = el("b", "", "+" + side * points);
      lead.title = "Ahead in pieces: pawn 1, knight and bishop 3, rook 5, queen 9";
      row.append(lead);
    }
  }
}
function show(fen, move) {
  const next = new Map(), free = [], old = men;
  fen.split(" ")[0].split("/").forEach((row, r) => {
    let file = 0;
    for (const c of row) if (/\d/.test(c)) file += +c; else next.set("abcdefgh"[file++] + (8 - r), c);
  });
  men = new Map();
  for (const [square, m] of old) if (next.get(square) === m.name) men.set(square, m); else free.push(m);
  for (const [square, name] of next) {
    if (men.has(square)) continue;
    const same = free.findIndex((m) => m.name === name);
    men.set(square, same < 0 ? { name, e: man(name) } : free.splice(same, 1)[0]);
  }
  for (const m of free) m.e.remove();
  for (const [square, m] of men) put(m.e, square);
  $("board").querySelectorAll("i").forEach((mark, i) => {
    mark.hidden = !move;
    if (!move) return;
    put(mark, move.slice(2 * i, 2 * i + 2));
    // The end of the move lights up as the piece gets there, as long as `translate` in the CSS.
    if (i && move !== lastMove && !calm.matches) mark.animate({ opacity: [0, 0, 1] }, 250);
  });
  material();
  lastMove = move;
  scene?.update(men, ownBlack, move);
}

// The same board in 3D, unless the browser cannot show it or the visitor prefers the flat
// one. The address keeps that choice: ?board=2d
let deep = false;
async function view(wanted) {
  if (wanted === deep) return;
  deep = wanted;
  const press = () => { $("flat").ariaPressed = String(!deep); $("deep").ariaPressed = String(deep); };
  const swap = () => {
    $("board3d").hidden = !deep;
    $("board").style.visibility = deep ? "hidden" : "";
    $("bar").style.opacity = deep ? 0 : "";
  };
  press();
  if (!deep) return scene ? scene.leave(() => deep || swap()) : undefined;
  try {
    const { create } = await import("./board3d.js");
    scene ??= create($("board3d"), { still: calm.matches, lost: () => { scene = null; no3d(); } });
    if (!scene) throw new Error("no WebGL 2");
    if (!deep) return;
    scene.update(men, ownBlack, lastMove);
    scene.judge($("bar").hidden ? null : score);
    swap();
    scene.enter();
  } catch (e) {
    console.info("No 3D board:", e.message);
    no3d();
  }
  function no3d() {
    deep = false;
    press();
    swap();
    $("deep").disabled = true;
    $("deep").title = "This browser cannot show it";
  }
}
for (const [id, wanted, address] of [["flat", false, "?board=2d"], ["deep", true, location.pathname]]) {
  $(id).addEventListener("click", () => { history.replaceState(null, "", address + location.hash); view(wanted); });
}

// LabZero's rating is on the page twice: beside its name and as a figure further down.
// Both always show the same number, the newest one.
let colour = "White";
// The number, the board and the end of the chart change together. `ended` is the last message
// of the game that has changed the rating.
let elo = 0;
function setElo(n, ended) {
  $("rating").textContent = elo = n;
  $("own").querySelector("span").textContent = `${colour}, ${n}`;
  chart.then((drawn) => {
    if (!drawn) return;
    drawn.end(n, counted + 1, ended);
    peak(drawn);
    if (counted) atLeast(drawn.games());
  });
}
const setGames = (n, when = "Today, after") => { $("rating-note").textContent = `${when} ${n.toLocaleString("en")} rated 3+2 games, nearly all against other bots.`; };
// The page knows of `n` games, so an answer from Lichess with fewer is an old one.
const atLeast = (n) => { if (n > expected) setGames(expected = n); };

const clock = (s) => Math.floor(s / 60) + ":" + String(s % 60).padStart(2, "0");
function players(game) {
  const { white, black } = game.players;
  ownBlack = black.user?.id === "labzerobot0";
  colour = ownBlack ? "Black" : "White";
  for (const [id, p] of [["own", ownBlack ? black : white], ["other", ownBlack ? white : black]]) {
    const name = $(id).querySelector(".name");
    name.title = p.user?.name ?? "Anonymous";
    name.textContent = id === "own" ? "LabZero" : name.title;  // the account is called LabZeroBot0
    if (p.user) name.href = "https://lichess.org/@/" + encodeURIComponent(p.user.name);
    else name.removeAttribute("href");
    $(id).querySelector("span").textContent = [p === black ? "Black" : "White", p.rating].filter(Boolean).join(", ");
    $(id).querySelector(".side").src = `pieces/${p === black ? "b" : "w"}K.svg`;
  }
  // Lichess gives the rating before the game and, at the end, the points won or lost.
  const own = ownBlack ? black : white;
  if (game.perf === "blitz") setElo(own.rating + (own.ratingDiff ?? 0), game);
  else $("own").querySelector("span").textContent = `${colour}, ${own.rating} in ${game.perf}`;
  bar(able && (game.variant?.key ?? "standard") === "standard");  // it starts from the usual position
  $("game-link").href = "https://lichess.org/" + game.id;
  $("board").ariaLabel = `Chess board, LabZero plays ${ownBlack ? "Black" : "White"}`;
  $("board3d").ariaLabel = $("board").ariaLabel + ". Drag it or use the arrow keys to turn it.";
}
function result(game) {
  if (/abort|noStart/.test(game.status.name)) return "The game was called off.";
  if (!game.winner) return "It ended in a draw.";
  return (game.winner === "black") === ownBlack ? "LabZero won." : "LabZero lost.";
}

// Stockfish's bar beside the board. It is loaded when the board comes on the screen, not
// for visitors who save data, and it thinks only while the game can be seen and is not paused.
let stockfish = null, moves = [], seen = false;
let able = Boolean(window.WebAssembly && window.Worker) && !navigator.connection?.saveData;
let score = { share: .5, text: "" };
function bar(on) {
  if ($("bar").hidden !== on) return;
  $("bar").hidden = $("bar-note").hidden = !on;
  scene?.judge(on ? score : null);
}
const without = (why) => { console.info("No Stockfish:", why); able = false; bar(false); };
function opinion({ share, text, words }) {
  const dark = share < .5;
  $("bar").style.setProperty("--white", share);
  $("bar").classList.toggle("dark", dark);
  $("bar").classList.toggle("down", dark !== ownBlack);
  $("bar").querySelector("b").textContent = text;
  $("bar").title = $("bar").ariaLabel = "Stockfish 19: " + words;
  scene?.judge(score = { share, text });
}
// Lichess does not say what a pawn becomes on the last row, but the new position shows it.
const manOn = (fen, square) => fen.split(" ")[0].split("/")[8 - square[1]].replace(/\d/g, (n) => " ".repeat(n))["abcdefgh".indexOf(square[0])];
function fullMove(fen, { lm, fen: after }) {
  const promoted = /[18]/.test(lm[3]) && /p/i.test(manOn(fen, lm.slice(0, 2)));
  return lm.slice(0, 4) + (promoted ? manOn(after, lm.slice(2, 4)).toLowerCase() : "");
}
async function look() {
  $("bar").classList.toggle("turned", ownBlack);
  if ($("bar").hidden || !seen || !moves.length) return;
  try {
    stockfish ??= import("./judge.js").then(({ judge }) => judge(opinion, without));
    const judge = await stockfish;
    if (seen && !paused && !document.hidden) judge.look(moves);
  } catch (e) {
    without(e.message);
  }
}
const quiet = () => stockfish?.then((judge) => judge.stop()).catch(() => {});

// LabZero's own reasons, from the same engine built for the browser: for its last move in
// the live game, loaded under the same conditions as Stockfish's bar, and for the visitor's
// games in "Review your game".
let labzero = null, explained = "", explaining = false, reading = false;
const noReasons = (why) => { console.info("No reasons:", why); labzero = false; $("review").hidden = true; };
const lazy = () => labzero ??= import("./why.js").then(({ start, sentences }) => ({ ask: start(noReasons), sentences })).catch((e) => { noReasons(e.message); });
async function whyThat() {
  // LabZero's last move: White's moves are the even ones, counted from 0.
  let i = moves.length - 1;
  if ((i % 2 === 1) !== ownBlack) i--;
  const question = i < 0 ? "" : `startpos${i ? " moves " + moves.slice(0, i).join(" ") : ""}|${moves[i]}`;
  if (!question || question === explained || explaining || !able || labzero === false || !reading || paused || document.hidden) return;
  explaining = true;
  const { ask, sentences } = (await lazy()) ?? {};
  const answer = await ask?.("why", question);
  explaining = false;
  if (!answer) return;
  explained = question;
  const move = el("p", "move"), list = el("ul");
  move.append(el("b", "", `${(i >> 1) + 1}${i % 2 ? "…" : "."} ${answer.san}`), " ", el("span", "", `${Math.round(answer.points)} points of 100 for ${i % 2 ? "Black" : "White"}`));
  list.append(...sentences(answer.reasons));
  if (!answer.reasons.length) list.append(el("li", "", "No reason passed the tests, so LabZero gives none."));
  $("why-answer").replaceChildren(move, list);
  whyThat();  // the game may have gone on
}
if (window.WebAssembly) {
  $("review").hidden = false;
  if (able) new IntersectionObserver(([entry]) => { reading = entry.isIntersecting; if (reading) whyThat(); }).observe($("why"));
}
$("ask").addEventListener("submit", async (e) => {
  e.preventDefault();
  const button = e.submitter ?? $("ask").querySelector(".button"), text = $("game-input").value;
  button.disabled = $("famous").disabled = true;
  try {
    const [{ review }, engine] = await Promise.all([import("./review.js"), lazy()]);
    if (!engine) throw new Error("LabZero did not start in this browser.");
    await review(text, engine.ask, $("review-status"), $("turns"));
  } catch (error) {
    $("review-status").textContent = error instanceof TypeError ? "Could not reach Lichess. Paste the moves instead." : error.message;
  }
  button.disabled = $("famous").disabled = false;
});
$("famous").addEventListener("click", () => {
  $("game-input").value = '[White "Byrne"]\n[Black "Fischer"]\n\n1. Nf3 Nf6 2. c4 g6 3. Nc3 Bg7 4. d4 O-O 5. Bf4 d5 6. Qb3 dxc4 7. Qxc4 c6 8. e4 Nbd7 9. Rd1 Nb6 10. Qc5 Bg4 11. Bg5 Na4 12. Qa3 Nxc3 13. bxc3 Nxe4 14. Bxe7 Qb6 15. Bc4 Nxc3 16. Bc5 Rfe8+ 17. Kf1 Be6 18. Bxb6 Bxc4+ 19. Kg1 Ne2+ 20. Kf1 Nxd4+ 21. Kg1 Ne2+ 22. Kf1 Nc3+ 23. Kg1 axb6 24. Qb4 Ra4 25. Qxb6 Nxd1 26. h3 Rxa2 27. Kh2 Nxf2 28. Re1 Rxe1 29. Qd8+ Bf8 30. Nxe1 Bd5 31. Nf3 Ne4 32. Qb8 b5 33. h4 h5 34. Ne5 Kg7 35. Kg1 Bc5+ 36. Kf1 Ng3+ 37. Ke1 Bb4+ 38. Kd1 Bb3+ 39. Kc1 Ne2+ 40. Kb1 Nc3+ 41. Kc1 Rc2# 0-1';
  $("ask").requestSubmit();
});
bar(able);
new IntersectionObserver(([entry]) => { seen = entry.isIntersecting; if (seen) look(); else quiet(); }).observe($("bar"));

// Follow one game to its end. Lichess sends the whole game so far, then each new
// move, three moves late: https://lichess.org/api#tag/Games/operation/streamGame
const SILENCE = 240;  // seconds; longer than anybody may think in these games
let shown = false;
async function follow(id, signal, playing) {
  const answer = await fetch("https://lichess.org/api/stream/game/" + id, { signal });
  if (!answer.ok) throw new Error(answer.status);
  const reader = answer.body.pipeThrough(new TextDecoderStream()).getReader();
  let half = "", over = false, live = false, position = "", silent = 0;
  moves = [];
  for (;;) {
    // After a lost connection, for example when the computer has slept, nothing would ever come.
    clearTimeout(silent);
    silent = setTimeout(() => stream.abort(), 1000 * SILENCE);
    const { done, value } = await reader.read().finally(() => clearTimeout(silent));
    signal?.throwIfAborted();  // a move may still have been on its way when somebody paused
    if (done) return over;
    const lines = (half + value).split("\n");
    half = lines.pop();
    let last;
    for (const line of lines) {
      if (!line.trim()) continue;
      const news = JSON.parse(line);
      if (news.players) players(news);
      else {
        if (news.lm) moves.push(fullMove(position, news));
        position = news.fen;
        last = news;
      }
      over = Boolean(news.status) && !/created|started/.test(news.status.name);
      if (over) ended = news;
      if (over && playing && counted && news.rated && news.perf === "blitz" && news.players?.white.ratingDiff !== undefined) atLeast(counted + 1);
      if (over && live) react({ "LabZero won.": "happy", "LabZero lost.": "sad", "It ended in a draw.": "even" }[result(news)] ?? "", 180);
      $("h-game").textContent = over ? "The last game" : "Playing now";
      $("game-text").textContent = over ? result(news) : "Live, 3 moves behind";
      $("pause").hidden = over;
    }
    if (last) {
      show(last.fen, last.lm);
      $(ownBlack ? "other" : "own").querySelector("time").textContent = clock(last.wc);
      $(ownBlack ? "own" : "other").querySelector("time").textContent = clock(last.bc);
      look();
      whyThat();
      if (!live && shown) $("robot").mascot?.wave();
      if (!over) react((last.fen.split(" ")[1] === "b") === ownBlack ? "think" : "");
      shown = live = true;
    }
  }
}

// Rating, state and game of the bot. Without an answer the page keeps its fixed text.
let stream = new AbortController(), paused = false;
// Lichess wants one request at a time.
let turn = Promise.resolve();
const inTurn = (work) => turn = turn.catch(() => {}).then(work);
const ask = (path) => inTurn(async () => {
  const answer = await fetch("https://lichess.org/api/" + path, { headers: { Accept: "application/json" } });
  if (!answer.ok) throw new Error(answer.status);
  return answer.json();
});
const chart = import("./rating.js").then(({ start }) => start($("ratings"))).catch((e) => console.info("No rating chart:", e.message));

const peak = (drawn) => { if (drawn) $("highest").textContent = `, highest so far ${drawn.highest()}`; };
chart.then((drawn) => {
  peak(drawn);
  if (!drawn || elo) return;
  // Until Lichess answers, the number is the end of the chart.
  setElo(drawn.latest());
  setGames(drawn.games(), "After");
});

// The rating, the number of games and the chart. They are asked for when the page opens or
// is looked at again, when a game begins or ends, and every two minutes. After a game Lichess
// needs a moment to count it and some minutes to list it, so until then we ask more often.
const PAUSES = [3, 5, 10, 20, 30, 60];
let counted = 0, expected = 0, refreshed = 0, again = 0, busy = false, ended = null;
async function refresh(tries = 0) {
  clearTimeout(again);
  if (busy || paused || document.hidden) return;
  busy = true;
  let complete = false;
  try {
    const blitz = (await ask("user/LabZeroBot0")).perfs.blitz;
    // An older answer would take back what the end of the game has already shown.
    if (blitz.games >= expected || tries >= PAUSES.length) {
      counted = expected = blitz.games;
      setElo(blitz.rating);
      setGames(blitz.games);
      const drawn = await chart;
      complete = !drawn || await inTurn(() => drawn.update(blitz.games, blitz.rating, ended));
      peak(drawn);
      refreshed = Date.now();
    }
  } catch (e) {
    console.info("No new figures from Lichess:", e.message);
    tries = PAUSES.length - 1;  // it asks to wait a minute when it is busy
  }
  busy = false;
  if (!complete && tries < PAUSES.length) again = setTimeout(refresh, 1000 * PAUSES[tries], tries + 1);
}
refresh();
setInterval(() => { if (Date.now() - refreshed > 110_000) refresh(); }, 120_000);
const back = () => { if (Date.now() - refreshed > 15_000) refresh(); };

document.addEventListener("visibilitychange", () => {
  if (!document.hidden) return back();
  stream.abort();
  quiet();
});
$("pause").addEventListener("click", () => {
  paused = !paused;
  $("pause").textContent = paused ? "Resume" : "Pause";
  if (!paused) return back();
  stream.abort();
  quiet();
  $("game-text").textContent = "Paused";
});
// Nothing is loaded while the page is hidden or the visitor has paused it.
const wanted = () => new Promise((go) => {
  const check = () => {
    if (document.hidden || paused) return;
    document.removeEventListener("visibilitychange", check);
    $("pause").removeEventListener("click", check);
    go();
  };
  document.addEventListener("visibilitychange", check);
  $("pause").addEventListener("click", check);
  check();
});
async function lichess() {
  for (let finished = "", current = ""; ;) {
    let wait = 10;
    try {
      await wanted();
      const [now] = await ask("users/status?ids=LabZeroBot0&withGameIds=true");
      $("dot").classList.toggle("on", Boolean(now.online));
      $("live-text").textContent = now.playing ? "The bot is playing right now." : now.online ? "The bot is online and waiting for a game." : "The bot is offline at the moment.";
      $("watch").hidden = !now.playing;
      const id = now.playingId ?? (finished || (await ask("user/LabZeroBot0/current-game?moves=false")).id);
      if (id !== finished) {
        $("game").hidden = false;
        stream = new AbortController();
        if (current && id !== current) refresh();
        current = id;
        if (await follow(id, stream.signal, now.playing)) {
          finished = id;
          $("live-text").textContent = "The bot is online and waiting for a game.";
          $("watch").hidden = true;
          refresh();
        }
      }
    } catch (e) {
      if (feeling === "think") react("");
      if (e.name === "AbortError") wait = 0;
      else {
        console.info("Lichess did not answer:", e.message);
        $("game").hidden = !shown;
        wait = 60;
      }
    }
    await new Promise((go) => setTimeout(go, 1000 * wait));
  }
}
// The board is there from the start, so that nothing jumps when the game arrives.
show("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR");
$("game").hidden = false;
if (new URLSearchParams(location.search).get("board") !== "2d") view(true);
lichess();

// The newest posts with the tag "labzero", from the blog's feed on the same site.
// Without the feed the fixed list stays.
async function blog() {
  try {
    const answer = await fetch("/feed/by_tag/labzero.xml");
    if (!answer.ok) throw new Error(answer.status);
    const parse = (text, type) => new DOMParser().parseFromString(text, type);
    const posts = [...parse(await answer.text(), "application/xml").querySelectorAll("entry")].slice(0, 6);
    if (!posts.length) return;
    $("posts").replaceChildren(...posts.map((post) => {
      const day = post.querySelector("published").textContent.slice(0, 10);
      // Titles in the feed are HTML: "&amp;" stands for "&".
      const title = parse(post.querySelector("title").textContent, "text/html").body.textContent.replace(/^labzero:\s*/i, "");
      const item = el("li"), link = el("a", "", title[0].toUpperCase() + title.slice(1));
      const time = el("time", "", new Date(day + "T12:00").toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric" }));
      time.dateTime = day;
      link.href = new URL(post.querySelector("link").getAttribute("href")).pathname;
      item.append(time, " ", link);
      return item;
    }));
  } catch (e) {
    console.info("The blog did not answer:", e.message);
  }
}
blog();
setInterval(() => { if (!document.hidden) blog(); }, 3_600_000);
