// Stockfish's opinion of the position on the board, worked out in the visitor's browser.
// Stockfish is a separate program with its own licence: see stockfish/README.txt.
//
// judge(tell, fail) starts it and returns { look(moves), stop() }.
// tell({ share, text, words }) gets White's share of the bar (0 to 1) and the score.
const SECOND = 1000;  // the longest it thinks about one position
const PATIENCE = 60 * SECOND;  // for loading it: it does not say when that fails

export function judge(tell, fail) {
  const engine = new Worker(new URL("stockfish/stockfish-19-lite-single.js", import.meta.url));
  let next = null, busy = true, black = false, score = null;  // busy until it has loaded

  const start = () => {
    if (!next) return;
    // The moves say more than the position: also who may still castle and what was repeated.
    engine.postMessage("position startpos moves " + next.join(" "));
    engine.postMessage("go depth 24 movetime " + SECOND);
    black = next.length % 2 === 1;
    score = next = null;
    busy = true;
  };
  const give = (why) => { clearTimeout(late); engine.terminate(); fail(why); };
  const late = setTimeout(() => give("it did not start"), PATIENCE);
  engine.onerror = (e) => { e.preventDefault(); give(e.message); };
  engine.onmessage = ({ data }) => {
    if (data === "readyok") clearTimeout(late);
    if (data === "readyok" || data.startsWith("bestmove")) {
      if (score && !next) tell(score);
      busy = false;
      return start();
    }
    const line = /^info depth (\d+) .*?score (cp|mate) (-?\d+)\b(?! \w+bound)/.exec(data);
    if (!line) return;
    score = read(line[2], +line[3], black);
    if (line[1] >= 10 && !next) tell(score);  // the first guesses would make the bar shake
  };
  engine.postMessage("isready");

  return {
    look(moves) { next = [...moves]; if (busy) engine.postMessage("stop"); else start(); },
    stop() { next = null; if (busy) engine.postMessage("stop"); },
  };
}

// Stockfish gives the score for the side to move. The bar is always seen from White.
function read(kind, n, black) {
  if (kind === "mate") {
    const white = (n > 0) !== black, side = white ? "White" : "Black";
    return n ? { share: +white, text: "M" + Math.abs(n), words: `${side} mates in ${Math.abs(n)}` }
             : { share: +white, text: white ? "1–0" : "0–1", words: `${side} has won by checkmate` };
  }
  const pawns = (black ? -n : n) / 100, size = Math.abs(pawns);
  const text = size.toFixed(size < 9.95 ? 1 : 0);
  return {
    // The share follows the usual rule for ratings: 4 pawns ahead is 10 to 1.
    share: Math.max(0.03, Math.min(0.97, 1 / (1 + 10 ** (-pawns / 4)))),
    text,
    words: text === "0.0" ? "the game is level" : `${pawns > 0 ? "White" : "Black"} is ahead by ${text}`,
  };
}
