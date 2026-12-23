// Checks a file against a published JSON Schema. It knows the keywords our three schemas use, and says so if one uses another.
const KNOWN = new Set(["$schema", "$id", "title", "description", "default", "type", "properties", "required", "const", "enum", "items", "minItems", "maxItems", "additionalProperties", "oneOf", "anyOf", "pattern", "minimum", "exclusiveMinimum", "maximum", "exclusiveMaximum", "minLength"]);
const kind = (v) => (v === null ? "nothing" : Array.isArray(v) ? "array" : typeof v);
const is = (v, t) => (t === "integer" ? Number.isInteger(v) : t === "number" ? typeof v === "number" && Number.isFinite(v) : t === "null" ? v === null : t === "object" ? v !== null && typeof v === "object" && !Array.isArray(v) : kind(v) === t);
const WORDS = { object: "a group of keys", array: "a list", string: "text", number: "a number", integer: "a whole number", boolean: "true or false", null: "nothing" }, types = (s) => [].concat(s.type);
const list = (a) => (a.length < 2 ? a.join("") : `${a.slice(0, -1).join(", ")} or ${a.at(-1)}`);
const show = (v) => (typeof v === "object" ? kind(v) === "array" ? "a list" : v === null ? "nothing" : "a group of keys" : String(v));

export function near(word, words) {
  const d = (a, b) => { let p = [...Array(b.length + 1).keys()]; for (let i = 1; i <= a.length; i++) { const q = [i]; for (let j = 1; j <= b.length; j++) q[j] = Math.min(p[j] + 1, q[j - 1] + 1, p[j - 1] + (a[i - 1] !== b[j - 1])); if (i > 1) for (let j = 2; j <= b.length; j++) if (a[i - 1] === b[j - 2] && a[i - 2] === b[j - 1]) q[j] = Math.min(q[j], (p.two?.[j - 2] ?? 99) + 1); q.two = p; p = q; } return p[b.length]; };
  const best = words.map((w) => [d(word.toLowerCase(), w.toLowerCase()), w]).sort((a, b) => a[0] - b[0])[0];
  return best && best[0] <= Math.max(1, word.length / 3) ? best[1] : "";
}

/** Faults are { path, rule, message }. With `strays` it also lists keys the schema doesn't name, which it allows and the engine skips. */
export function check(schema, value, { strays = null } = {}) {
  const out = [];
  const walk = (s, v, path) => {
    const name = path.length ? path.map((p, i) => (typeof p === "number" ? `[${p}]` : i ? `.${p}` : p)).join("") : "The file", bad = (rule, message, at = path) => out.push({ path: at, rule, message });
    for (const k of Object.keys(s)) if (!KNOWN.has(k)) throw new Error(`The checker doesn't know the schema keyword ${k}.`);
    if (s.type && !types(s).some((t) => is(v, t))) return bad("type", `${name} should be ${list(types(s).map((t) => WORDS[t]))}, not ${show(v)}.`);
    if ("const" in s && v !== s.const) bad("const", `${name} should be ${s.const}, not ${show(v)}.`);
    if (s.enum && !s.enum.includes(v)) bad("enum", `${name} can't be ${show(v)}.${typeof v === "string" && near(v, s.enum.map(String)) ? ` Did you mean ${near(v, s.enum.map(String))}?` : ""} It takes ${list(s.enum)}.`);
    if (typeof v === "number") {
      if (v < s.minimum) bad("minimum", `${name} is ${v}. The smallest it can be is ${s.minimum}.`);
      if (v > s.maximum) bad("maximum", `${name} is ${v}. The largest it can be is ${s.maximum}.`);
      if (v <= s.exclusiveMinimum) bad("exclusiveMinimum", `${name} is ${v}. It has to be more than ${s.exclusiveMinimum}.`);
      if (v >= s.exclusiveMaximum) bad("exclusiveMaximum", `${name} is ${v}. It has to be less than ${s.exclusiveMaximum}.`);
    }
    if (typeof v === "string") {
      if (s.minLength && [...v].length < s.minLength) bad("minLength", `${name} is empty.`);
      if (s.pattern && !new RegExp(s.pattern, "u").test(v)) bad("pattern", s.pattern.includes("\\.") ? `${show(v)} should be a part and a pin, like R1.1.` : `${name} doesn't take ${show(v)}. It has to match ${s.pattern}.`);
    }
    if (Array.isArray(v)) {
      if (v.length < s.minItems) bad("minItems", `${name} has ${v.length} of the ${s.minItems} entries it needs.`);
      if (v.length > s.maxItems) bad("maxItems", `${name} has ${v.length} entries. It takes ${s.maxItems}.`);
      if (s.items) v.forEach((x, i) => walk(s.items, x, [...path, i]));
    } else if (v && typeof v === "object") {
      for (const k of s.required || []) if (!(k in v)) bad("required", path.length ? `${name} needs ${k}.` : `The file needs ${k}.`);
      for (const [k, x] of Object.entries(v)) {
        const inner = s.properties?.[k];
        if (inner) walk(inner, x, [...path, k]);
        else if (s.additionalProperties && typeof s.additionalProperties === "object") walk(s.additionalProperties, x, [...path, k]);
        else if (s.additionalProperties === false) bad("additionalProperties", `${name} has no key called ${k}.`, [...path, k]);
        else if (strays && s.properties) { const m = near(k, Object.keys(s.properties)); strays.push({ path: [...path, k], key: k, meant: m }); }
      }
    }
    for (const word of ["oneOf", "anyOf"]) if (s[word]) {
      const fits = s[word].filter((o) => !check(o, v).length).length;
      if (fits === 0 || (word === "oneOf" && fits > 1)) {
        const need = s[word].map((o) => o.required?.[0]).filter(Boolean), types = s[word].map((o) => o.type).filter(Boolean);
        bad(word, need.length ? `${name} needs ${list(need)}.` : types.length ? `${name} should be ${list(types.map((t) => WORDS[t]))}.` : `${name} doesn't fit.`);
      }
    }
  };
  walk(schema, value, []);
  return out;
}

/** Rows for a table of fields: what each one is called, what it takes and what it is when left out. */
export function fields(s, depth = 2) {
  const rows = [], text = (o) => (o.enum ? list(o.enum) : o.const ? String(o.const) : o.oneOf ? list([...new Set(o.oneOf.map((t) => WORDS[t.type]))]) : o.type === "array" && o.items?.type === "array" ? "a list of points" : o.type ? list(types(o).map((t) => WORDS[t])) : "");
  const limits = (o) => [o.minimum !== undefined && `${o.minimum} or more`, o.maximum !== undefined && `up to ${o.maximum}`, o.exclusiveMinimum !== undefined && `more than ${o.exclusiveMinimum}`, o.minItems && o.maxItems === o.minItems ? `exactly ${o.minItems}` : o.minItems && `at least ${o.minItems}`].filter(Boolean).join(", ");
  const walk = (o, pre, d) => {
    if (o.type === "array" && o.items?.properties) return walk(o.items, pre, d);
    if (o.properties) for (const [k, v] of Object.entries(o.properties)) { rows.push({ name: pre + k, takes: text(v), limits: limits(v), left: v.default, needed: (o.required || []).includes(k), depth: depth - d }); if (d > 1) walk(v, `${pre}${k}.`, d - 1); }
    if (o.additionalProperties?.properties || o.additionalProperties?.items || o.additionalProperties?.type) { const a = o.additionalProperties; if (a.properties) walk(a, pre, d); else rows.push({ name: `${pre}NAME`, takes: a.type === "array" ? "a list of PART.PIN" : text(a), limits: "", needed: false, depth: depth - d }); }
  };
  walk(s, "", depth); if (!rows.length) rows.push({ name: "", takes: text(s), limits: limits(s), left: s.default, needed: false, depth: 0 });
  return rows;
}
