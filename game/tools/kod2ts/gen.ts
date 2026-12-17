// kod2ts step 2: generates TypeScript for a Blakod message handler from its source (parse.ts). The output runs on the engine's VM values (src/rt.ts), so it behaves exactly like the compiled handler
// (the compiled one is the oracle). Names are resolved with the game's own tables (kodbase.txt, blakcomp function table, bkod.h function ids).
//   node gen.ts --kod KODDIR --kodbase kodbase.txt --compiler BLAKCOMPDIR --bkod bkod.h Monster.ChaseTimer [more Class.Message ...]  > prime_next/scripts/generated/NAME.ts
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join, dirname } from "node:path";
import { parseKod, parseKhd } from "./parse.ts";
import type { Expr, Stmt, Handler, KodClass, Arg } from "./parse.ts";

const T = { NIL: 0, INT: 1, OBJECT: 2, LIST: 3, RESOURCE: 4, CLASS: 10, MESSAGE: 11 } as const;
const mk = (tag: number, data: number): number => ((tag << 28) | (data & 0x0fffffff)) | 0;

export class Tables {
  classes = new Map<string, KodClass>(); classId = new Map<string, number>(); classSuper = new Map<string, string>();
  props = new Map<string, Map<string, number>>(); vars = new Map<string, Map<string, number>>();
  names = new Map<string, number>(); resources = new Map<string, number>(); fnId = new Map<string, number>(); fnOf = new Map<string, string>();
  khd = new Map<string, Map<string, Expr>>(); kodDir: string; memo = new Map<string, number>();
  constructor(kodDir: string, kodbase: string, compilerDir: string, bkod: string) {
    this.kodDir = kodDir;
    let cur = "";
    for (const line of readFileSync(kodbase, "latin1").split("\n")) {
      const f = line.trim().split(/\s+/);
      if (f[0] === "C" && f.length >= 3) { cur = f[1]!.toLowerCase(); this.classId.set(cur, Number(f[2])); this.names.set(cur, Number(f[2])); if (f[4]) this.classSuper.set(cur, f[4].toLowerCase()); this.props.set(cur, new Map()); this.vars.set(cur, new Map()); }
      else if (f[0] === "Y" && f.length >= 3) this.props.get(cur)!.set(f[1]!.toLowerCase(), Number(f[2]));
      else if (f[0] === "V" && f.length >= 3) this.vars.get(cur)!.set(f[1]!.toLowerCase(), Number(f[2]));
      else if (f[0] === "R" && f.length >= 3) this.resources.set(f[1]!.toLowerCase(), Number(f[2]));
      else if ((f[0] === "M" || f[0] === "P") && f.length >= 3) this.names.set(f[1]!.toLowerCase(), Number(f[2]));
    }
    const hdr = readFileSync(bkod, "utf8"), i = hdr.indexOf("/* function ID's */"), body = hdr.slice(i, hdr.indexOf("};", i));
    for (const m of body.matchAll(/^\s*([A-Z0-9_]+)\s*=\s*(\d+)/gm)) this.fnId.set(m[1]!, Number(m[2]));
    for (const m of readFileSync(join(compilerDir, "function.c"), "utf8").matchAll(/^\{"([A-Za-z0-9_]+)",\s*([A-Z0-9_]+),/gm)) this.fnOf.set(m[1]!.toLowerCase(), m[2]!);
    // stale duplicate .kod files exist in the tree: the one whose super class matches kodbase is the compiled one
    const walk = (d: string) => { for (const f of readdirSync(d)) { const p = join(d, f); if (statSync(p).isDirectory()) walk(p); else if (f.endsWith(".kod")) { try { for (const c of parseKod(p)) { const n = c.name.toLowerCase(), old = this.classes.get(n); const want = this.classSuper.get(n); if (old && want && (old.super ?? "").toLowerCase() === want && (c.super ?? "").toLowerCase() !== want) continue; this.classes.set(n, c); } } catch { /* reported by parse.ts */ } } } };
    walk(kodDir);
  }
  private khdFile(name: string): Map<string, Expr> {
    let m = this.khd.get(name); if (m) return m;
    m = new Map(); this.khd.set(name, m);
    for (const d of [join(this.kodDir, "include"), this.kodDir]) { try { const r = parseKhd(join(d, name)); for (const [k, v] of r.constants) m.set(k.toLowerCase(), v); for (const inc of r.includes) for (const [k, v] of this.khdFile(inc)) m.set(k, v); break; } catch { /* next */ } }
    return m;
  }
  /** the constants visible in a class: its own, those of its includes, then those of its ancestors */
  findConst(cls: string, name: string): Expr | undefined {
    for (let c: string | undefined = cls.toLowerCase(); c; c = this.classSuper.get(c)) {
      const k = this.classes.get(c); if (!k) continue;
      const v = k.constants.get(name) ?? [...k.constants].find(([n]) => n.toLowerCase() === name)?.[1]; if (v) return v;
      for (const inc of k.includes) { const e = this.khdFile(inc).get(name); if (e) return e; }
    }
    return undefined;
  }
  propIndex(cls: string, name: string): number | undefined { for (let c: string | undefined = cls.toLowerCase(); c; c = this.classSuper.get(c)) { const i = this.props.get(c)?.get(name); if (i !== undefined) return i; } return undefined; }
  varIndex(cls: string, name: string): number | undefined { for (let c: string | undefined = cls.toLowerCase(); c; c = this.classSuper.get(c)) { const i = this.vars.get(c)?.get(name); if (i !== undefined) return i; } return undefined; }
  /** a compile-time value (constants, numbers, classes, messages, arithmetic on constants) */
  value(cls: string, e: Expr): number | undefined {
    switch (e.k) {
      case "num": return mk(T.INT, e.v); case "nil": return 0;
      case "class": { const id = this.classId.get(e.name.toLowerCase()); return id === undefined ? undefined : mk(T.CLASS, id); }
      case "msg": { const id = this.names.get(e.name.toLowerCase()); return id === undefined ? undefined : mk(T.MESSAGE, id); }
      case "id": {
        const key = `${cls}.${e.name.toLowerCase()}`; if (this.memo.has(key)) return this.memo.get(key);
        const ce = this.findConst(cls, e.name.toLowerCase()); if (ce) { const v = this.value(cls, ce); if (v !== undefined) this.memo.set(key, v); return v; }
        const r = this.resources.get(e.name.toLowerCase()); return r === undefined ? undefined : mk(T.RESOURCE, r);
      }
      case "un": { const a = this.value(cls, e.a); if (a === undefined || a >>> 28 !== T.INT) return undefined; const x = (a << 4) >> 4; return mk(T.INT, e.op === "-" ? -x : e.op === "~" ? ~x : x ? 0 : 1); }
      case "bin": {
        const a = this.value(cls, e.a), b = this.value(cls, e.b); if (a === undefined || b === undefined || a >>> 28 !== T.INT || b >>> 28 !== T.INT) return undefined;
        const x = (a << 4) >> 4, y = (b << 4) >> 4;
        const f: Record<string, number | undefined> = { "+": x + y, "-": x - y, "*": Math.imul(x, y), "/": y ? Math.trunc(x / y) : undefined, "%": y ? Math.abs(x % y) : undefined, "&": x & y, "|": x | y, "<": +(x < y), ">": +(x > y), "<=": +(x <= y), ">=": +(x >= y), "=": +(x === y), "<>": +(x !== y), and: +(!!x && !!y), or: +(!!x || !!y) };
        const r = f[e.op]; return r === undefined ? undefined : mk(T.INT, r);
      }
      default: return undefined;
    }
  }
}

class Gen {
  slots = new Map<string, number>(); nSlots = 0; out: string[] = []; cls: string; unresolved = new Set<string>(); t: Tables; h: Handler;
  constructor(t: Tables, h: Handler, cls: string) { this.t = t; this.h = h; this.cls = cls; h.params.forEach((p) => this.slots.set(p.name.toLowerCase(), this.nSlots++)); h.locals.forEach((l) => this.slots.set(l.toLowerCase(), this.nSlots++)); }
  private lit(v: number): string { return String(v); }
  private temp(): number { return this.nSlots++; }
  expr(e: Expr): string {
    const t = this.t;
    switch (e.k) {
      case "num": return this.lit(mk(T.INT, e.v));
      case "nil": return "0";
      case "str": return `dstr(c, ${JSON.stringify(e.v)})`;
      case "class": case "msg": { const v = t.value(this.cls, e); if (v === undefined) { this.unresolved.add(e.name); return "0 /* UNRESOLVED */"; } return `${this.lit(v)} /* ${e.k === "class" ? "&" : "@"}${e.name} */`; }
      case "ref": { const s = this.slots.get(e.name.toLowerCase()); if (s === undefined) { this.unresolved.add(e.name); return "0"; } return `${this.lit(mk(T.INT, s))} /* *${e.name} */`; }
      case "id": {
        const n = e.name.toLowerCase(), s = this.slots.get(n); if (s !== undefined) return `L[${s}] /* ${e.name} */`;
        if (n === "self") return "o.p[0] /* self */";
        const p = t.propIndex(this.cls, n); if (p !== undefined) return `o.p[${p}] /* ${e.name} */`;
        const v = t.varIndex(this.cls, n); if (v !== undefined) return `classVar(o, ${v}) /* ${e.name} */`;
        const c = t.value(this.cls, e); if (c !== undefined) return `${this.lit(c)} /* ${e.name} */`;
        this.unresolved.add(e.name); return `0 /* UNRESOLVED ${e.name} */`;
      }
      case "bin": if (e.op === "and" || e.op === "or") return `${e.op === "and" ? "and" : "or"}(vm, ${this.expr(e.a)}, () => ${this.expr(e.b)})`;   // codeutil.c: the right side runs only when the left does not decide
        return `bin(vm, ${JSON.stringify(e.op)}, ${this.expr(e.a)}, ${this.expr(e.b)})`;
      case "un": return `un(vm, ${JSON.stringify(e.op)}, ${this.expr(e.a)})`;
      case "isclass": return `isclass(vm, ${this.expr(e.a)}, ${this.expr(e.b)})`;
      case "list": return `list(vm, [${e.items.map((x) => this.expr(x)).join(", ")}])`;
      case "incdec": return this.incdec(e);
      case "call": return this.callExpr(e.name, e.args);
    }
  }
  private lvalue(name: string): string {
    const n = name.toLowerCase(), s = this.slots.get(n); if (s !== undefined) return `L[${s}]`;
    const p = this.t.propIndex(this.cls, n); if (p !== undefined) return `o.p[${p}]`;
    this.unresolved.add(name); return `L[0] /* UNRESOLVED ${name} */`;
  }
  private incdec(e: { op: "++" | "--"; post: boolean; name: string }): string {
    const lv = this.lvalue(e.name), d = e.op === "++" ? 1 : -1;
    return `((v) => (tagOf(v) !== T.INT ? (vm.err("${e.op} on non-int"), v) : (${lv} = withData(v, dataOf(v) + ${d}), ${e.post ? "v" : lv})))(${lv})`;
  }
  private callExpr(name: string, args: Arg[]): string {
    const fn = this.t.fnOf.get(name.toLowerCase()); const id = fn ? this.t.fnId.get(fn) : undefined;
    if (id === undefined) { this.unresolved.add(`${name}()`); return `0 /* UNRESOLVED call ${name} */`; }
    const normal = args.filter((a) => !a.name).map((a) => this.expr(a.e));
    // the compiler orders named parameters by id
    const named = args.filter((a) => a.name).sort((x, y) => (this.t.names.get(x.name!.toLowerCase()) ?? 0) - (this.t.names.get(y.name!.toLowerCase()) ?? 0)).map((a) => { const nid = this.t.names.get(a.name!.toLowerCase()); if (nid === undefined) this.unresolved.add(`#${a.name}`); return `[${nid ?? 0} /* #${a.name} */, ${this.expr(a.e)}]`; });
    return `call(vm, self, L, ${id} /* ${fn} */, [${normal.join(", ")}], [${named.join(", ")}])`;
  }
  private assign(name: string, e: Expr): string { return `${this.lvalue(name)} = ${this.expr(e)}`; }
  private emit(ind: string, s: string): void { this.out.push(ind + s); }
  sw: boolean[] = [];   // innermost construct is a switch (true) or a loop (false)
  loopBody(list: Stmt[], ind: string): void { this.sw.push(false); this.block(list, ind); this.sw.pop(); }
  block(list: Stmt[], ind: string): void { for (const s of list) this.stmt(s, ind); }
  stmt(s: Stmt, ind: string): void {
    const i2 = ind + "  ";
    switch (s.k) {
      case "expr": this.emit(ind, this.expr(s.e) + ";"); return;
      case "assign": this.emit(ind, this.assign(s.name, s.e) + ";"); return;
      case "if": this.emit(ind, `if (truthy(${this.expr(s.cond)})) {`); this.block(s.then, i2); if (s.else) { this.emit(ind, "} else {"); this.block(s.else, i2); } this.emit(ind, "}"); return;
      case "while": this.emit(ind, `while (truthy(${this.expr(s.cond)})) {`); this.loopBody(s.body, i2); this.emit(ind, "}"); return;
      case "dowhile": this.emit(ind, "do {"); this.loopBody(s.body, i2); this.emit(ind, `} while (truthy(${this.expr(s.cond)}));`); return;
      case "for": {
        const init = s.init.map((x) => x.k === "assign" ? this.assign(x.name, x.e) : "").filter(Boolean).join(", "), step = s.step.map((x) => x.k === "assign" ? this.assign(x.name, x.e) : "").filter(Boolean).join(", ");
        this.emit(ind, `for (${init}; ${s.cond ? `truthy(${this.expr(s.cond)})` : ""}; ${step}) {`); this.loopBody(s.body, i2); this.emit(ind, "}"); return;
      }
      case "foreach": {   // codegen.c codegen_foreach: temp = list; while temp <> $ { v = First(temp); body; temp = Rest(temp) }
        const tmp = this.temp(), v = this.lvalue(s.v), first = this.t.fnId.get("FIRST")!, rest = this.t.fnId.get("REST")!;
        this.emit(ind, `L[${tmp}] = ${this.expr(s.list)};`);
        this.emit(ind, `for (; L[${tmp}] !== 0; L[${tmp}] = call(vm, self, L, ${rest} /* REST */, [L[${tmp}]], [])) {`);
        this.emit(i2, `${v} = call(vm, self, L, ${first} /* FIRST */, [L[${tmp}]], []);`); this.loopBody(s.body, i2); this.emit(ind, "}"); return;
      }
      case "switch": {   // codegen_switch: C-like, cases are compared with = (constants), fallthrough, default may come anywhere; `continue` inside a switch jumps to its end like break
        const tmp = this.temp(); this.emit(ind, `L[${tmp}] = ${this.expr(s.e)};`); this.emit(ind, `switch (L[${tmp}]) {`); this.sw.push(true);
        for (const cs of s.cases) { this.emit(i2, cs.e ? `case ${this.expr(cs.e)}: {` : "default: {"); this.block(cs.body, i2 + "  "); this.emit(i2, "}"); }
        this.sw.pop(); this.emit(ind, "}"); return;
      }
      case "propagate": this.emit(ind, "return c.propagate();"); return;
      case "return": this.emit(ind, `return ${s.e ? this.expr(s.e) : "0"};`); return;
      case "break": this.emit(ind, "break;"); return;
      case "continue": this.emit(ind, this.sw[this.sw.length - 1] ? "break;" : "continue;"); return;
    }
  }
  generate(key: string, file: string): string {
    const params = this.h.params.map((p) => { const id = this.t.names.get(p.name.toLowerCase()) ?? 0, d = this.t.value(this.cls, p.def); if (d === undefined) this.unresolved.add(`default of ${p.name}`); return `[${id} /* ${p.name} */, ${d ?? 0}]`; });
    this.block(this.h.body, "    ");
    const head = [`  // ${key}: generated by kod2ts from ${file}:${this.h.line}${this.unresolved.size ? `  UNRESOLVED: ${[...this.unresolved].join(", ")}` : ""}`,
      `  ${JSON.stringify(key)}: (c) => {`, `    const { vm, o, self } = c;`, `    const L = frame(c, [${params.join(", ")}], ${this.nSlots});`];
    return [...head, ...this.out, "    return 0;", "  },"].join("\n");
  }
}

export function generate(t: Tables, key: string): { code: string; unresolved: string[] } {
  const [cn, mn] = key.split("."); const cls = t.classes.get(cn!.toLowerCase()); if (!cls) throw new Error(`no class ${cn}`);
  const h = cls.handlers.find((x) => x.name.toLowerCase() === mn!.toLowerCase()); if (!h) throw new Error(`no message ${key}`);
  const g = new Gen(t, h, cls.name); const code = g.generate(key, `${cn}`); return { code, unresolved: [...g.unresolved] };
}

if (process.argv[1]?.endsWith("gen.ts")) {
  const a = process.argv, arg = (n: string) => a[a.indexOf(n) + 1]!;
  const t = new Tables(arg("--kod"), arg("--kodbase"), arg("--compiler"), arg("--bkod"));
  const expand = (k: string): string[] => { if (!k.endsWith(".*")) return [k]; const c = t.classes.get(k.slice(0, -2).toLowerCase()); if (!c) throw new Error(`no class ${k}`); return c.handlers.map((h) => `${c.name}.${h.name}`); };
  const keys = a.filter((x) => /^[A-Za-z0-9_]+\.(\*|[A-Za-z0-9_]+)$/.test(x) && !x.endsWith(".ts") && !x.endsWith(".h") && !x.endsWith(".txt")).flatMap(expand);
  const parts = keys.map((k) => generate(t, k));
  console.log(`// Generated by prime_next/tools/kod2ts/gen.ts. The compiled Blakod is the oracle: compare with c.original() before trusting a handler.\nimport type { ScriptFn } from "../../src/scripts.ts";\nimport { frame, bin, and, or, un, truthy, isclass, call, list, dstr, classVar, mk, tagOf, dataOf, T } from "../../src/rt.ts";\nimport { withData } from "../../src/vm.ts";\n\nexport const scripts: Record<string, ScriptFn> = {\n${parts.map((p) => p.code).join("\n")}\n};`);
  for (const [i, p] of parts.entries()) if (p.unresolved.length) console.error(`${keys[i]}: UNRESOLVED ${p.unresolved.join(", ")}`);
}
