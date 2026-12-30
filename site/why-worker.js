// LabZero itself (why.wasm, built from web/ by scripts/build-web.sh).
// Gets { id, what: "why" or "value", question, nodes }, sends { id, answer } or, if it
// cannot start, { broken }.
const engine = fetch("why.wasm")
  .then((file) => { if (!file.ok) throw new Error(file.status); return file.arrayBuffer(); })
  .then((code) => WebAssembly.instantiate(code))
  .then(({ instance }) => instance.exports);
engine.catch((e) => postMessage({ broken: String(e.message) }));

onmessage = async ({ data: { id, what, question, nodes } }) => {
  const labzero = await engine;
  const letters = new TextEncoder().encode(question);
  const room = labzero.space(letters.length);
  new Uint8Array(labzero.memory.buffer, room, letters.length).set(letters);
  const at = labzero[what](nodes), length = labzero.answer_len();
  postMessage({ id, answer: JSON.parse(new TextDecoder().decode(new Uint8Array(labzero.memory.buffer, at, length))) });
};
