// "Review your game": finds the turning points of a game and gives LabZero's tested reasons.
import { LONGER, sentences } from "./why.js";

// The same method and numbers as engine/src/review.rs.
const SUSPECT = 5;  // a move that seems to cost this many points of 100 gets a longer look
const LOSS = 10;    // and is explained if it still costs this many
const MOST = 6;     // turning points shown
const FOR_BETTER = "mate threat taken meets", FOR_REPLY = "mate taken threat";  // reasons shown

// What was pasted: { start, moves, white, black, link }, or { start, move } for a position.
export async function read(text) {
  text = text.trim();
  const fen = text.match(/^((?:[pnbrqk1-8]+\/){7}[pnbrqk1-8]+ [wb](?: (?:-|[KQkq]+) (?:-|[a-h][36])(?: \d+ \d+)?)?)(?:\s+(\S+))?$/i);
  if (fen) return { start: fen[1], move: fen[2] ?? "" };
  const link = text.match(/^(?:https?:\/\/)?lichess\.org\/([a-zA-Z0-9]{8})(?:[a-zA-Z0-9]{4})?(?:[/#?].*)?$/) ?? text.match(/^([a-zA-Z0-9]{8})$/);
  if (link) {
    const answer = await fetch(`https://lichess.org/game/export/${link[1]}?clocks=false&evals=false&opening=false`, { headers: { Accept: "application/json" } });
    if (!answer.ok) throw new Error(answer.status === 404 ? "Lichess has no game with that link." : "Lichess did not answer. Try again in a minute.");
    const game = await answer.json();
    if (!["standard", "fromPosition"].includes(game.variant)) throw new Error("LabZero only knows standard chess.");
    const name = (p) => p.user?.name ?? (p.aiLevel ? "Stockfish level " + p.aiLevel : "");
    return { start: game.initialFen ?? "startpos", moves: game.moves.split(" ").filter(Boolean), white: name(game.players.white), black: name(game.players.black), link: "https://lichess.org/" + game.id };
  }
  const tag = (name) => text.match(new RegExp(`\\[${name} "([^"]*)"\\]`))?.[1];
  let rest = text.replace(/^\s*\[[^\]]*\]\s*$/gm, " ").replace(/\{[^}]*\}/g, " ").replace(/;.*$/gm, " ");
  for (let before; before !== rest;) { before = rest; rest = rest.replace(/\([^()]*\)/g, " "); }
  const moves = rest.replace(/\$\d+/g, " ").replace(/\d+\.+/g, " ").split(/\s+/).filter((m) => m && !/^(1-0|0-1|1\/2-1\/2|\*|[!?]+|e\.p\.)$/.test(m));
  const known = (name) => (/^\??$/.test(name ?? "") ? "" : name);
  return { start: tag("FEN") ?? "startpos", moves, white: known(tag("White")), black: known(tag("Black")) };
}

const make = (tag, props = {}, ...children) => {
  const e = Object.assign(document.createElement(tag), props);
  e.append(...children);
  return e;
};

// The position before the move, seen by the player who made it, with one arrow for the
// move that was played and one for the better one.
function picture(fen, arrows, label) {
  const [men, side] = fen.split(" "), black = side === "b";
  const board = make("div", { className: "board", role: "img", ariaLabel: label });
  men.split("/").forEach((row, r) => {
    let file = 0;
    for (const c of row) {
      if (/\d/.test(c)) { file += +c; continue; }
      const piece = make("img", { src: `pieces/${c === c.toLowerCase() ? "b" : "w"}${c.toUpperCase()}.svg`, alt: "", draggable: false });
      piece.style.translate = `${(black ? 7 - file : file) * 100}% ${(black ? 7 - r : r) * 100}%`;
      board.append(piece);
      file++;
    }
  });
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", "0 0 8 8");
  for (const [kind, move] of arrows) {
    const [x1, y1, x2, y2] = [0, 2].flatMap((i) => {
      const file = "abcdefgh".indexOf(move[i]), rank = move[i + 1] - 1;
      return black ? [7.5 - file, rank + .5] : [file + .5, 7.5 - rank];
    });
    const long = Math.hypot(x2 - x1, y2 - y1), dx = (x2 - x1) / long, dy = (y2 - y1) / long;
    const [bx, by] = [x2 - .42 * dx, y2 - .42 * dy];
    const arrow = document.createElementNS(svg.namespaceURI, "path");
    arrow.setAttribute("class", kind);
    arrow.setAttribute("d", `M${x1 + .3 * dx - .09 * dy} ${y1 + .3 * dy + .09 * dx}L${bx - .09 * dy} ${by + .09 * dx}l${-.17 * dy} ${.17 * dx}L${x2} ${y2}L${bx + .26 * dy} ${by - .26 * dx}l${-.17 * dy} ${.17 * dx}L${x1 + .3 * dx + .09 * dy} ${y1 + .3 * dy - .09 * dx}z`);
    svg.append(arrow);
  }
  board.append(svg);
  return board;
}

// Reasons for a move other than the one in the title, so it is named.
const reasonsFor = ({ san, reasons }) => reasons
  .filter((r) => r.kind !== "better" && r.kind !== "allows")
  .map((r) => ({ ...r, text: r.text.replace(/^Its next idea is/, `The idea of ${san} is`).replace(/^It /, san + " ") }));

// Looks at every move, then asks why about the most expensive ones. Tells `seen` how many
// positions are done and `found` about each turning point; returns how many moves it suspected.
export async function turningPoints({ start, moves }, ask, { seen, found }) {
  const until = (i) => (i ? `${start} moves ${moves.slice(0, i).join(" ")}` : start), values = [];
  for (let i = 0; i <= moves.length; i++) {
    const value = await ask("value", until(i));
    if (!value) throw new Error(i ? `“${moves[i - 1]}” is not a legal move there (half-move ${i}).` : "That is not a legal starting position.");
    values.push(value.points);
    seen(i + 1);
  }
  // A move costs what its player had before it, minus what is left after it.
  const suspects = [];
  for (let i = 0; i < moves.length; i++) {
    if (values[i] - (100 - values[i + 1]) < SUSPECT) continue;
    const [before, after] = [await ask("value", until(i), LONGER), await ask("value", until(i + 1), LONGER)];
    const cost = before?.points - (100 - after?.points);
    if (cost >= LOSS) suspects.push([i, cost]);
  }
  suspects.sort(([, a], [, b]) => b - a);
  let count = 0;
  for (const [i] of suspects) {
    if (count === MOST) break;
    const answer = await ask("why", `${until(i)}|${moves[i]}|better allows`), better = answer?.reasons.find((r) => r.kind === "better");
    if (!better) continue;  // not sure enough to call it a mistake
    count++;
    // Why the better move is good, and why the reply that punishes the mistake works.
    const good = await ask("why", `${until(i)}|${better.line}|${FOR_BETTER}`), reply = answer.reasons.find((r) => r.kind === "allows")?.line.split(" ")[1];
    found(i, answer, better, good, reply && await ask("why", `${until(i + 1)}|${reply}|${FOR_REPLY}`));
  }
  return suspects.length;
}

export async function review(text, ask, status, list) {
  const game = await read(text);
  list.replaceChildren();
  if (!game.moves) {
    status.textContent = "Thinking…";
    const answer = await ask("why", `${game.start}|${game.move}`);
    if (!answer) throw new Error("That is not a legal position, or not a legal move in it.");
    const side = answer.fen.split(" ")[1] === "w" ? "White" : "Black", better = answer.reasons.find((r) => r.kind === "better");
    const arrows = better ? [["played", answer.move], ["better", better.line]] : [["better", answer.move]];
    list.append(make("li", {}, picture(answer.fen, arrows, `The position with ${answer.san}`), make("div", {},
      make("h3", {}, answer.san, " ", make("small", { textContent: `${Math.round(answer.points)} points of 100 for ${side}` })),
      make("ul", {}, ...sentences(answer.reasons.length ? answer.reasons : [{ text: "No reason passed the tests, so LabZero gives none.", sure: 1 }])))));
    status.textContent = "";
    return;
  }
  const { moves } = game;
  if (!moves.length) throw new Error("No moves found. Paste a Lichess link, a game (PGN) or a position (FEN).");
  const bar = make("progress", { max: moves.length + 1, value: 0 }), doing = make("span", { textContent: "Looking at every move…" });
  status.replaceChildren(doing, bar);
  const found = new Map();
  const suspects = await turningPoints(game, ask, {
    seen: (n) => {
      bar.value = n;
      if (n > moves.length) { doing.textContent = "Testing the reasons…"; bar.removeAttribute("value"); }
    },
    found: (i, answer, better, good, reply) => {
      const [, side, , , , number] = answer.fen.split(" "), white = side === "w";
      const who = (white ? game.white : game.black) || (white ? "White" : "Black");
      const card = make("li", {}, picture(answer.fen, [["played", answer.move], ["better", better.line]], `The position before ${answer.san}. ${good.san} was better.`), make("div", {},
        make("h3", {}, `${number}${white ? "." : "…"} ${answer.san} `, make("small", { textContent: who })),
        make("ul", {}, ...sentences([...answer.reasons, ...(reply ? reasonsFor(reply) : []), ...reasonsFor(good)]))));
      if (game.link) card.lastChild.append(make("a", { href: `${game.link}${white ? "" : "/black"}#${i + 1}`, textContent: "This position on Lichess" }));
      found.set(i, card);
      list.replaceChildren(...[...found].sort(([a], [b]) => a - b).map(([, c]) => c));
    },
  });
  const full = Math.ceil(moves.length / 2);
  status.textContent = found.size
    ? `${found.size === 1 ? "One turning point" : found.size + " turning points"} in ${full} moves${suspects > found.size && found.size === MOST ? ", the largest first found" : ""}.`
    : `No clear mistake in ${full} moves. LabZero says nothing when it is not sure enough.`;
}
