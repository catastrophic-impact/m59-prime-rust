// kod2lua: generates Lua (LuaJIT, Lua 5.1 + goto) for Blakod message handlers from their source (parse.ts), the Lua twin of gen.ts. The output runs on the Kod tagged values
// (prime_rust/src/rt.lua), so it behaves exactly like the compiled handler; the compiled Blakod is the oracle (prime_rust serve/boot --diff).
//   node gen_lua.ts --kod KODDIR --kodbase kodbase.txt --compiler BLAKCOMPDIR --bkod bkod.h Monster.ChaseTimer 'Monster.*' ... > prime_rust/scripts/generated/Monster.lua
import { Tables } from "./gen.ts";
import type { Expr, Stmt, Handler, Arg } from "./parse.ts";

const mk = (tag: number, data: number): number => ((tag << 28) | (data & 0x0fffffff)) | 0;
const T_INT = 1;
/** the built-ins that read or write the handler's local variables (output parameters, `*name`): they need the locals; every other call does not */
const FAST: Record<string, string> = { "+": "add", "-": "sub", "<": "lt", ">": "gt", "<=": "le", ">=": "ge", "=": "eq", "<>": "ne", "&": "band_" };
const CMPB: Record<string, string> = { "<": "ltb", ">": "gtb", "<=": "leb", ">=": "geb", "=": "eqb", "<>": "neb" };
const LOCALS_FNS = new Set([74, 79, 80, 81, 82, 122]);
/** a Lua string literal holding the latin-1 bytes of text (decimal escapes: the file stays ASCII) */
const luaStr = (s: string): string => '"' + [...s].map((ch) => { const c = ch.codePointAt(0)!; return c === 34 ? '\\"' : c === 92 ? "\\\\" : c >= 32 && c < 127 ? ch : `\\${String(c & 255).padStart(3, "0")}`; }).join("") + '"';

class Gen {
  slots = new Map<string, number>(); nSlots = 0; out: string[] = []; cls: string; unresolved = new Set<string>(); t: Tables; h: Handler; uid = 0;
  /** innermost constructs: loops know their break and continue labels, a switch only its end label */
  ctl: { sw: boolean; brk: string; cont: string }[] = [];
  constructor(t: Tables, h: Handler, cls: string) { this.t = t; this.h = h; this.cls = cls; h.params.forEach((p) => this.slots.set(p.name.toLowerCase(), this.nSlots++)); h.locals.forEach((l) => this.slots.set(l.toLowerCase(), this.nSlots++)); }
  private lit(v: number): string { return v < 0 ? `(${v})` : String(v); }
  private temp(): number { return this.nSlots++; }
  private label(p: string): string { return `${p}${this.uid++}`; }
  private L(s: number): string { return `L[${s + 1}]`; }
  expr(e: Expr): string {
    const t = this.t;
    switch (e.k) {
      case "num": return this.lit(mk(T_INT, e.v));
      case "nil": return "0";
      case "str": return `dstr(${luaStr(e.v)})`;
      case "class": case "msg": { const v = t.value(this.cls, e); if (v === undefined) { this.unresolved.add(e.name); return "0 --[[ UNRESOLVED ]]"; } return `${this.lit(v)}--[[${e.k === "class" ? "&" : "@"}${e.name}]]`; }
      case "ref": { const s = this.slots.get(e.name.toLowerCase()); if (s === undefined) { this.unresolved.add(e.name); return "0"; } return `${this.lit(mk(T_INT, s))}--[[*${e.name}]]`; }
      case "id": {
        const n = e.name.toLowerCase(), s = this.slots.get(n); if (s !== undefined) return `${this.L(s)}--[[${e.name}]]`;
        if (n === "self") return "P[0]";
        const p = t.propIndex(this.cls, n); if (p !== undefined) return `P[${p}]--[[${e.name}]]`;
        const v = t.varIndex(this.cls, n); if (v !== undefined) return `classvar(o, ${v})--[[${e.name}]]`;
        const c = t.value(this.cls, e); if (c !== undefined) return `${this.lit(c)}--[[${e.name}]]`;
        this.unresolved.add(e.name); return `0 --[[ UNRESOLVED ${e.name} ]]`;
      }
      case "bin": if (e.op === "and" || e.op === "or") return `${e.op}_(${this.expr(e.a)}, function() return ${this.expr(e.b)} end)`;
        { const f = FAST[e.op]; if (f) return `${f}(${this.expr(e.a)}, ${this.expr(e.b)})`; }
        return `bin(${luaStr(e.op)}, ${this.expr(e.a)}, ${this.expr(e.b)})`;
      case "un": return `un(${luaStr(e.op)}, ${this.expr(e.a)})`;
      case "isclass": return `isclass(${this.expr(e.a)}, ${this.expr(e.b)})`;
      case "list": return `list({${e.items.map((x) => this.expr(x)).join(", ")}})`;
      case "incdec": { const n = e.name.toLowerCase(), s = this.slots.get(n), d = e.op === "++" ? 1 : -1;
        if (s !== undefined) return `incL(L, ${s + 1}, ${d}, ${e.post})`;
        const p = this.t.propIndex(this.cls, n); if (p !== undefined) return `incP(P, ${p}, ${d}, ${e.post})`;
        this.unresolved.add(e.name); return "0"; }
      case "call": return this.callExpr(e.name, e.args);
    }
  }
  /** true when the expression always yields a Kod integer 0/1 (comparisons, and/or/not of those): then a condition can use plain Lua booleans */
  private isBool(e: Expr): boolean { return e.k === "bin" ? (CMPB[e.op] !== undefined || ((e.op === "and" || e.op === "or") && this.isBool(e.a) && this.isBool(e.b))) : e.k === "un" ? e.op === "not" && this.isBool(e.a) : false; }
  /** an expression in a condition (if/while/for/do-while): a Lua boolean, same truth as GOTO_IF_TRUE (the data part is not 0) */
  cond(e: Expr): string {
    if (e.k === "bin" && CMPB[e.op] !== undefined) return `${CMPB[e.op]}(${this.expr(e.a)}, ${this.expr(e.b)})`;
    if (e.k === "bin" && (e.op === "and" || e.op === "or") && this.isBool(e.a) && this.isBool(e.b)) return `(${this.cond(e.a)} ${e.op} ${this.cond(e.b)})`;
    if (e.k === "un" && e.op === "not" && this.isBool(e.a)) return `(not ${this.cond(e.a)})`;
    return `truthy(${this.expr(e)})`;
  }
  private assign(name: string, e: Expr): string {
    const n = name.toLowerCase(), s = this.slots.get(n); if (s !== undefined) return `${this.L(s)} = ${this.expr(e)}`;
    const p = this.t.propIndex(this.cls, n); if (p !== undefined) return `P[${p}] = ${this.expr(e)}`;
    this.unresolved.add(name); return `local _ = ${this.expr(e)} --[[ UNRESOLVED ${name} ]]`;
  }
  private callExpr(name: string, args: Arg[]): string {
    const fn = this.t.fnOf.get(name.toLowerCase()); const id = fn ? this.t.fnId.get(fn) : undefined;
    if (id === undefined) { this.unresolved.add(`${name}()`); return `0 --[[ UNRESOLVED call ${name} ]]`; }
    const normal = args.filter((a) => !a.name).map((a) => this.expr(a.e));
    // the compiler orders named parameters by id; flat list id, value, id, value
    const named = args.filter((a) => a.name).sort((x, y) => (this.t.names.get(x.name!.toLowerCase()) ?? 0) - (this.t.names.get(y.name!.toLowerCase()) ?? 0)).flatMap((a) => { const nid = this.t.names.get(a.name!.toLowerCase()); if (nid === undefined) this.unresolved.add(`#${a.name}`); return [`${nid ?? 0}--[[#${a.name}]]`, this.expr(a.e)]; });
    if (!named.length && id === 102 && normal.length === 1) return `lfirst(${normal[0]})`;
    if (!named.length && id === 103 && normal.length === 1) return `lrest(${normal[0]})`;
    if (!named.length && id === 104 && normal.length === 1) return `llen(${normal[0]})`;
    if (!named.length && id === 105 && normal.length === 2) return `lnth(${normal.join(", ")})`;
    if (id === 11 && normal.length === 2) return `sendm(${normal.join(", ")}${named.length ? ", " + named.join(", ") : ""})`;
    if (!named.length && !LOCALS_FNS.has(id) && !args.some((a) => a.e.k === "ref")) return normal.length <= 3 ? `call${normal.length}(${id}--[[${fn}]], o${normal.length ? ", " + normal.join(", ") : ""})` : `callp(${id}--[[${fn}]], o, ${normal.join(", ")})`;
    return LOCALS_FNS.has(id) || args.some((a) => a.e.k === "ref") ? `callfn(${id}--[[${fn}]], o, L, __NSLOTS__, {${normal.join(", ")}}, {${named.join(", ")}})` : `callf(${id}--[[${fn}]], o, {${normal.join(", ")}}, {${named.join(", ")}})`;
  }
  private emit(ind: string, s: string): void { this.out.push(ind + s); }
  block(list: Stmt[], ind: string): void { for (const s of list) this.stmt(s, ind); }
  private loop(ind: string, body: Stmt[], cont: string, brk: string): void { this.ctl.push({ sw: false, brk, cont }); this.block(body, ind + "  "); this.ctl.pop(); }
  stmt(s: Stmt, ind: string): void {
    const i2 = ind + "  ";
    switch (s.k) {
      case "expr": this.emit(ind, `do local _ = ${this.expr(s.e)} end`); return;
      case "assign": { const a = this.assign(s.name, s.e); this.emit(ind, a.startsWith("local ") ? `do ${a} end` : a); return; }
      case "if": this.emit(ind, `if ${this.cond(s.cond)} then`); this.block(s.then, i2); if (s.else) { this.emit(ind, "else"); this.block(s.else, i2); } this.emit(ind, "end"); return;
      case "while": { const [c, b] = [this.label("cont"), this.label("brk")]; this.emit(ind, `while ${this.cond(s.cond)} do`); this.loop(ind, s.body, c, b); this.emit(i2, `::${c}::`); this.emit(ind, "end"); this.emit(ind, `::${b}::`); return; }
      case "dowhile": { const [c, b] = [this.label("cont"), this.label("brk")]; this.emit(ind, "repeat"); this.loop(ind, s.body, c, b); this.emit(i2, `::${c}::`); this.emit(ind, `until not ${this.cond(s.cond)}`); this.emit(ind, `::${b}::`); return; }
      case "for": {
        const [c, b] = [this.label("cont"), this.label("brk")];
        for (const x of s.init) if (x.k === "assign") this.emit(ind, this.assign(x.name, x.e));
        this.emit(ind, `while ${s.cond ? this.cond(s.cond) : "true"} do`); this.loop(ind, s.body, c, b); this.emit(i2, `::${c}::`);
        for (const x of s.step) if (x.k === "assign") this.emit(i2, this.assign(x.name, x.e));
        this.emit(ind, "end"); this.emit(ind, `::${b}::`); return;
      }
      case "foreach": {   // codegen.c codegen_foreach: temp = list; while temp <> $ { v = First(temp); body; temp = Rest(temp) }
        const tmp = this.L(this.temp()), first = this.t.fnId.get("FIRST")!, rest = this.t.fnId.get("REST")!, [c, b] = [this.label("cont"), this.label("brk")];
        this.emit(ind, `${tmp} = ${this.expr(s.list)}`);
        this.emit(ind, `while ${tmp} ~= 0 do`);
        const fcall = `lfirst(${tmp})`;
        const n = s.v.toLowerCase(), sl = this.slots.get(n), p = this.t.propIndex(this.cls, n);
        this.emit(i2, sl !== undefined ? `${this.L(sl)} = ${fcall}` : p !== undefined ? `P[${p}] = ${fcall}` : `--[[ UNRESOLVED ${s.v} ]]`);
        this.loop(ind, s.body, c, b); this.emit(i2, `::${c}::`); this.emit(i2, `${tmp} = lrest(${tmp})`); this.emit(ind, "end"); this.emit(ind, `::${b}::`); return;
      }
      case "switch": {   // codegen_switch: C-like, cases compared with = in order, fallthrough, default may come anywhere; `continue` inside a switch jumps to its end like break
        const tmp = this.L(this.temp()), end = this.label("swend"), labels = s.cases.map(() => this.label("case"));
        this.emit(ind, `${tmp} = ${this.expr(s.e)}`); this.emit(ind, "do");
        s.cases.forEach((cs, i) => { if (cs.e) this.emit(i2, `if ${tmp} == ${this.expr(cs.e)} then goto ${labels[i]} end`); });
        const di = s.cases.findIndex((cs) => !cs.e); this.emit(i2, `goto ${di >= 0 ? labels[di] : end}`);
        this.ctl.push({ sw: true, brk: end, cont: end });
        s.cases.forEach((cs, i) => { this.emit(i2, `::${labels[i]}::`); this.emit(i2, "do"); this.block(cs.body, i2 + "  "); this.emit(i2, "end"); });
        this.ctl.pop(); this.emit(i2, `::${end}::`); this.emit(ind, "end"); return;
      }
      case "propagate": this.emit(ind, "do return propagate() end"); return;
      case "return": this.emit(ind, `do return ${s.e ? this.expr(s.e) : "0"} end`); return;
      case "break": this.emit(ind, `goto ${this.ctl[this.ctl.length - 1]!.brk}`); return;
      case "continue": this.emit(ind, `goto ${this.ctl[this.ctl.length - 1]!.cont}`); return;
    }
  }
  generate(key: string, file: string): string {
    const params = this.h.params.flatMap((p) => { const id = this.t.names.get(p.name.toLowerCase()) ?? 0, d = this.t.value(this.cls, p.def); if (d === undefined && !isStr(this.t, this.cls, p.def)) this.unresolved.add(`default of ${p.name}`); return [`${id}--[[${p.name}]]`, String(d ?? 0)]; });
    this.block(this.h.body, "  ");
    const size = this.nSlots, body = this.out.join("\n").replace(/__NSLOTS__/g, String(size));
    const usesP = /\bP\[|\bP,/.test(body), usesL = size > 0 && /\bL\b/.test(body);
    // a handler that touches no property and has no locals needs neither the property pointer nor the locals table (each costs an FFI call or an allocation per call)
    const head = [`-- ${key}: generated by kod2lua from ${file}:${this.h.line}${this.unresolved.size ? `  UNRESOLVED: ${[...this.unresolved].join(", ")}` : ""}`,
      `scripts[${luaStr(key)}] = function(o)`, ...(usesP ? [`  local P = ffi.cast("int32_t*", objp(o))`] : []),
      ...(usesL ? [`  local L = {${Array(size).fill("0").join(", ")}}`, ...this.h.params.map((p, i) => body.includes(`L[${i + 1}]`) ? `  L[${i + 1}] = argi(${this.t.names.get(p.name.toLowerCase()) ?? 0}--[[${p.name}]])` : "").filter(Boolean)] : [])];
    this.out = [body];
    return [...head, ...this.out, "  return 0", "end", ""].join("\n");
  }
}

function isStr(t: Tables, cls: string, e: any, depth = 0): boolean { if (!e || depth > 5) return false; if (e.k === "str") return true; if (e.k === "id") return isStr(t, cls, (t as any).findConst(cls, e.name.toLowerCase()), depth + 1); return false; }

export function generateLua(t: Tables, key: string): { code: string; unresolved: string[] } {
  const [cn, mn] = key.split("."); const cls = t.classes.get(cn!.toLowerCase()); if (!cls) throw new Error(`no class ${cn}`);
  const h = cls.handlers.find((x) => x.name.toLowerCase() === mn!.toLowerCase()); if (!h) throw new Error(`no message ${key}`);
  const g = new Gen(t, h, cls.name); const code = g.generate(key, `${cn}`); return { code, unresolved: [...g.unresolved] };
}

if (process.argv[1]?.endsWith("gen_lua.ts") && process.argv.includes("--all")) {   // --all OUTDIR: one OUTDIR/Class.lua per class with handlers
  const a = process.argv, arg = (n: string) => a[a.indexOf(n) + 1]!;
  const t = new Tables(arg("--kod"), arg("--kodbase"), arg("--compiler"), arg("--bkod")); const { mkdirSync, writeFileSync } = await import("node:fs"); mkdirSync(arg("--all"), { recursive: true });
  let nh = 0, nu = 0, nf = 0;
  for (const c of t.classes.values()) {
    if (!c.handlers.length) continue; const parts: string[] = [];
    for (const h of c.handlers) { try { const r = generateLua(t, `${c.name}.${h.name}`); parts.push(r.code); nh++; if (r.unresolved.length) { nu++; console.error(`${c.name}.${h.name}: UNRESOLVED ${r.unresolved.join(", ")}`); } } catch (e) { nf++; console.error(`${c.name}.${h.name}: FAILED ${e}`); } }
    writeFileSync(`${arg("--all")}/${c.name}.lua`, `-- Generated by prime_next/tools/kod2ts/gen_lua.ts from ${c.name}.\n${parts.join("\n")}`);
  }
  console.error(`handlers ${nh}, with unresolved names ${nu}, failed ${nf}`);
} else if (process.argv[1]?.endsWith("gen_lua.ts")) {
  const a = process.argv, arg = (n: string) => a[a.indexOf(n) + 1]!;
  const t = new Tables(arg("--kod"), arg("--kodbase"), arg("--compiler"), arg("--bkod"));
  const expand = (k: string): string[] => { if (!k.endsWith(".*")) return [k]; const c = t.classes.get(k.slice(0, -2).toLowerCase()); if (!c) throw new Error(`no class ${k}`); return c.handlers.map((h) => `${c.name}.${h.name}`); };
  const keys = a.filter((x) => /^[A-Za-z0-9_]+\.(\*|[A-Za-z0-9_]+)$/.test(x) && !x.endsWith(".ts") && !x.endsWith(".h") && !x.endsWith(".txt")).flatMap(expand);
  const parts = keys.map((k) => generateLua(t, k));
  console.log(`-- Generated by prime_next/tools/kod2ts/gen_lua.ts. The compiled Blakod is the oracle: prime_rust --diff compares every call before you trust a handler.\n${parts.map((p) => p.code).join("\n")}`);
  for (const [i, p] of parts.entries()) if (p.unresolved.length) console.error(`${keys[i]}: UNRESOLVED ${p.unresolved.join(", ")}`);
}
