// Class data for the Rust server, made from the .kod sources (replaces reading the compiled .bof): super class, property and class-variable counts and defaults, messages with their parameter defaults.
// Same canonical text as `prime_rust dumpgame` (which reads the .bof), so the two can be diffed.
// usage: node gen_data.ts --kod DIR --kodbase FILE --compiler DIR --bkod FILE [--out FILE]
import { Tables } from "./gen.ts";
import { writeFileSync } from "node:fs";

const a = process.argv, arg = (n: string) => a[a.indexOf(n) + 1]!;
const t = new Tables(arg("--kod"), arg("--kodbase"), arg("--compiler"), arg("--bkod"));
const out: string[] = []; const unresolved: string[] = [];
const byId = [...t.classId.entries()].map(([n, id]) => ({ n, id })).sort((x, y) => x.id - y.id);
const counts = new Map<string, { p: number; v: number }>();
const total = (n: string): { p: number; v: number } => {
  let c = counts.get(n); if (c) return c;
  const k = t.classes.get(n); const sup = t.classSuper.get(n); const s = sup ? total(sup) : { p: 0, v: 0 };
  const mx = (m?: Map<string, number>) => m && m.size ? Math.max(...m.values()) + 1 : 0;   // indices in kodbase are absolute
  c = { p: Math.max(s.p, mx(t.props.get(n)) - (t.props.get(n)?.size ? 1 : 0)), v: Math.max(s.v, mx(t.vars.get(n))) }; counts.set(n, c); return c;
};
for (const { n, id } of byId) {
  const k = t.classes.get(n); const sup = t.classSuper.get(n); const c = total(n);
  out.push(`C ${id} ${sup ? t.classId.get(sup) ?? 0 : 0} ${c.p} ${c.v}`);
  if (!k) continue;
  const str = (e: any, depth = 0): string | undefined => { if (!e || depth > 5) return undefined; if (e.k === "str") return e.v; if (e.k === "id") { const ce = (t as any).findConst(k.name, e.name.toLowerCase()); return str(ce, depth + 1); } return undefined; };
  const val = (e: any, what: string): number | string => { if (!e) return 0; const sv = str(e); if (sv !== undefined) return JSON.stringify(sv); const v = t.value(k.name, e); if (v === undefined) { unresolved.push(`${k.name} ${what}`); return 0; } return v | 0; };   // a string default is a debug string: written as its text
  const pd = k.props.map((p) => [t.props.get(n)!.get(p.name.toLowerCase())!, val(p.e, "property " + p.name)] as const).sort((x, y) => x[0] - y[0]);
  for (const [i, v] of pd) out.push(`p ${i} ${v}`);
  const vd = k.classvars.map((p) => [t.vars.get(n)!.get(p.name.toLowerCase())!, val(p.e, "classvar " + p.name)] as const).sort((x, y) => x[0] - y[0]);
  // a property with the name of an inherited class variable overrides it: that class-variable slot holds TAG_OVERRIDE (14) + the property index (blakcomp actions.c)
  const inherited = (name: string): number | undefined => { for (let s = sup; s; s = t.classSuper.get(s)) { const i = t.vars.get(s)?.get(name); if (i !== undefined) return i; } return undefined; };
  const ancestorProp = (name: string) => { for (let s = sup; s; s = t.classSuper.get(s)) if (t.props.get(s)?.has(name)) return true; return false; };   // already a property higher up: a plain redeclaration, no override
  const seen = new Set<string>();
  for (const p of k.props) { const ci = inherited(p.name.toLowerCase()); if (ci !== undefined && !ancestorProp(p.name.toLowerCase()) && !seen.has(p.name.toLowerCase()) && seen.add(p.name.toLowerCase())) vd.push([ci, ((14 << 28) | t.props.get(n)!.get(p.name.toLowerCase())!) | 0] as const); }
  vd.sort((x, y) => x[0] - y[0] || (x[1] as number) - (y[1] as number));
  for (const [i, v] of vd) out.push(`v ${i} ${v}`);
  const ms = k.handlers.map((h) => ({ id: t.names.get(h.name.toLowerCase()) ?? 0, h })).sort((x, y) => x.id - y.id);
  for (const { id: mid, h } of ms) out.push(`m ${mid}` + h.params.map((p) => ` ${t.names.get(p.name.toLowerCase()) ?? 0}:${val(p.def, "default of " + p.name)}`).join(""));
}
const text = out.join("\n") + "\n";
if (a.includes("--out")) writeFileSync(arg("--out"), text); else process.stdout.write(text);
for (const u of unresolved) console.error("UNRESOLVED " + u);
console.error(`classes ${byId.length}, unresolved ${unresolved.length}`);
