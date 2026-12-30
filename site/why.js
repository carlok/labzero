// LabZero in the visitor's browser. start(fail) returns ask(what, question), which promises
// the answer, or null if there is none. One question is answered after the other. `nodes` is
// how many positions a look may take.
//
// A question is "startpos" or a FEN, then possibly " moves " and the moves so far.
//   "value": { fen, best, points }, the best move and its points of 100 for the side to move
//   "why": with "|" and a move, or without for the best move. After another "|", the kinds of
//          reasons to look for ("threat meets"); without them, all:
//          { fen, san, points, reasons: [{ kind, text, sure, fen, line }] }
const NODES = 50_000;  // per look, as in the published measurement (docs/why.md)
export const LONGER = 4 * NODES;

export function start(fail) {
  let engine = new Worker(new URL("why-worker.js", import.meta.url)), count = 0;
  const waiting = new Map();
  const give = (reason) => {
    engine.terminate();
    engine = null;
    for (const done of waiting.values()) done(null);
    fail(reason);
  };
  engine.onerror = (e) => { e.preventDefault(); give(e.message); };
  engine.onmessage = ({ data }) => {
    if (data.broken) return give(data.broken);
    waiting.get(data.id)(data.answer);
    waiting.delete(data.id);
  };
  return (what, question, nodes = NODES) => new Promise((done) => {
    if (!engine) return done(null);
    waiting.set(++count, done);
    engine.postMessage({ id: count, what, question, nodes });
  });
}

// "It threatens Nf6. 97% sure"
export function sentences(reasons) {
  return reasons.map(({ text, sure }) => {
    const line = Object.assign(document.createElement("li"), { textContent: text + " " });
    if (sure < 1) line.append(Object.assign(document.createElement("small"), { textContent: Math.floor(100 * sure) + "% sure" }));
    return line;
  });
}
