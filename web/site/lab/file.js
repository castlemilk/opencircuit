// A board file as text you can point into: which line a key is on, and edits that leave the rest of the file alone.
import { parseDocument, LineCounter, isMap, isSeq, isScalar, isCollection } from "../vendor/yaml.js";

// The library pads lists the same way as groups. Ours are written [12, 0], so take the padding off lines with no quotes or comments in them.
const write = (doc) => doc.toString({ lineWidth: 0, flowCollectionPadding: true }).split("\n").map((l) => (/["'#]/.test(l) ? l : l.replace(/\[ (?=\S)/g, "[").replace(/(\S) \]/g, "$1]"))).join("\n");
export function read(text) {
  const lines = new LineCounter(), doc = parseDocument(text, { lineCounter: lines, prettyErrors: false });
  const fault = doc.errors[0] ? { line: lines.linePos(doc.errors[0].pos[0]).line, message: doc.errors[0].message } : null;
  const pair = (path) => { let n = doc.contents, p = null; for (const k of path) { if (isMap(n)) { p = n.items.find((i) => String(i.key?.value ?? i.key) === String(k)); n = p?.value; } else if (isSeq(n)) { n = n.items[k]; p = n && { value: n }; } else return null; if (!p) return null; } return p; };
  const line = (path) => { for (let i = path.length; i > 0; i--) { const p = pair(path.slice(0, i)), r = p?.key?.range || p?.value?.range; if (r) return lines.linePos(r[0]).line; } return 1; };
  const span = (path) => { const p = pair(path); if (!p) return null; const a = (p.key || p.value).range[0], e = (p.value?.range || p.key.range)[1]; const first = lines.linePos(a).line; let last = lines.linePos(Math.max(a, e - 1)).line; return [first, last]; };
  let value = null; try { value = doc.toJS({ maxAliasCount: 100 }); } catch { /* a file with a broken alias has no value */ }
  return { text, doc, fault, value: value ?? {}, line, span, pair, has: (path) => !!pair(path) };
}
const plain = (v) => (Array.isArray(v) ? `[${v.map(plain).join(", ")}]` : typeof v === "string" && !/^[A-Za-z_][\w .+/-]*$/.test(v) && !/^\d[\d.]*[A-Za-z]+$/.test(v) ? JSON.stringify(v) : String(v));

/** Set one value. A figure or word that is already there is swapped in place; anything new goes in as one line. */
export function set(text, path, value) {
  const f = read(text), p = f.pair(path);
  if (f.fault) return text;
  if (p && p.value?.range && (isScalar(p.value) || (isSeq(p.value) && p.value.flow)) && (typeof value !== "object" || Array.isArray(value))) { const [a, b] = p.value.range; return text.slice(0, a) + plain(value) + text.slice(b); }
  const d = f.doc, top = path.length === 1, node = d.createNode(value, { flow: !top && typeof value === "object" });
  if (top && isCollection(node)) for (const i of node.items) { const n = isMap(node) ? i.value : i; if (isCollection(n)) n.flow = path[0] !== "assertions"; }
  if (top && isMap(node) && ["board", "constraints", "routing"].includes(path[0])) node.flow = true;
  for (let i = 1; i < path.length; i++) if (!f.has(path.slice(0, i))) { const n = d.createNode(typeof path[i] === "number" ? [] : {}); if (i > 1 || ["board", "constraints", "routing"].includes(path[0])) n.flow = true; d.setIn(path.slice(0, i), n); }
  // An empty group is written {}. Once something goes in, give each entry a line of its own.
  const up = path.length === 2 && f.pair([path[0]])?.value; if (up && isCollection(up) && up.flow && !up.items.length && !["board", "constraints", "routing"].includes(path[0])) up.flow = false;
  d.setIn(path, node);
  return write(d);
}
export function drop(text, path) {
  const f = read(text); if (f.fault || !f.has(path)) return text;
  f.doc.deleteIn(path); const up = path.slice(0, -1), n = up.length && f.pair(up)?.value;
  if (n && isCollection(n) && !n.items.length) f.doc.deleteIn(up);
  return write(f.doc);
}
