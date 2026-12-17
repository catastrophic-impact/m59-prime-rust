// kod2ts step 1: a parser for Blakod source (.kod/.khd), written from the game's own compiler grammar (blakcomp.y / blakcomp.l). Produces an AST per class: constants, resources, classvars, properties and
// message handlers (statements and expressions). No code is generated here. Used by `node parse.ts --kod DIR` (parses every file and prints how many failed).
import { readFileSync } from "node:fs";
import { join, dirname } from "node:path";

export interface Tok { t: "id" | "num" | "str" | "file" | "op" | "eof"; v: string; line: number; nl: boolean }
const KEYWORDS = new Set(["and", "break", "classvars", "continue", "constants", "else", "end", "for", "foreach", "if", "in", "is", "isclass", "local", "messages", "not", "or", "propagate", "properties", "resources", "return", "while", "include", "do", "case", "switch", "default"]);

export function lex(src: string): Tok[] {
  const out: Tok[] = []; let i = 0, line = 1, nl = true; const n = src.length;
  const push = (t: Tok["t"], v: string) => { out.push({ t, v, line, nl }); nl = false; };
  while (i < n) {
    const c = src[i]!, c2 = src[i + 1];
    if (c === "\n") { line++; nl = true; i++; continue; }
    if (c === "\\" && /^[ \t\r]*\n/.test(src.slice(i + 1, i + 40))) { const m = /^[ \t\r]*\n/.exec(src.slice(i + 1))!; i += 1 + m[0].length; line++; continue; }   // line continuation: the next line is not a new entry
    if (c === " " || c === "\t" || c === "\r") { i++; continue; }
    if (c === "/" && c2 === "/") { while (i < n && src[i] !== "\n") i++; continue; }
    if (c === "/" && c2 === "*") { let d = 1; i += 2; while (i < n && d > 0) { if (src[i] === "/" && src[i + 1] === "*") { d++; i += 2; } else if (src[i] === "*" && src[i + 1] === "/") { d--; i += 2; } else { if (src[i] === "\n") line++; i++; } } continue; }
    if (c === "#" && nl && /^#(end)?region/.test(src.slice(i, i + 10))) { while (i < n && src[i] !== "\n") i++; continue; }
    if (c === '"') {
      let s = ""; i++;
      for (;;) { const ch = src[i]; if (i >= n || ch === "\n") break; if (ch === "\\") { s += src[i + 1] ?? ""; i += 2; continue; } if (ch === '"') { i++; break; } s += ch; i++; }
      const saveNl = nl, prev = out[out.length - 1];
      if (prev && prev.t === "str" && saveNl) prev.v += s; else push("str", s);   // adjacent strings on following lines are one string (blakcomp.l)
      continue;
    }
    const num = /^(0x[0-9a-fA-F]+|[0-9]+)/.exec(src.slice(i, i + 20));
    const fn = /^[A-Za-z0-9_\-]*\.[A-Za-z0-9_\-]+/.exec(src.slice(i, i + 80));
    if (fn && !/^[0-9]+$/.test(fn[0])) { push("file", fn[0]); i += fn[0].length; continue; }
    if (num) { push("num", num[0]); i += num[0].length; continue; }
    const id = /^[A-Za-z][A-Za-z0-9_]*/.exec(src.slice(i, i + 100));
    if (id) { push("id", id[0]); i += id[0].length; continue; }
    const two = src.slice(i, i + 2);
    if (["<>", "<=", ">=", "--", "++", "+=", "-=", "*=", "/=", "%=", "&=", "|="].includes(two)) { push("op", two); i += 2; continue; }
    push("op", c); i++;
  }
  out.push({ t: "eof", v: "", line, nl: true }); return out;
}

export type Expr =
  | { k: "num"; v: number } | { k: "nil" } | { k: "str"; v: string } | { k: "id"; name: string }
  | { k: "class"; name: string } | { k: "msg"; name: string } | { k: "ref"; name: string }
  | { k: "bin"; op: string; a: Expr; b: Expr } | { k: "un"; op: string; a: Expr }
  | { k: "incdec"; op: "++" | "--"; post: boolean; name: string }
  | { k: "call"; name: string; args: Arg[] } | { k: "list"; items: Expr[] } | { k: "isclass"; a: Expr; b: Expr };
export interface Arg { name?: string; e: Expr }
export type Stmt =
  | { k: "expr"; e: Expr } | { k: "assign"; name: string; e: Expr }
  | { k: "if"; cond: Expr; then: Stmt[]; else?: Stmt[] }
  | { k: "foreach"; v: string; list: Expr; body: Stmt[] } | { k: "while"; cond: Expr; body: Stmt[] } | { k: "dowhile"; cond: Expr; body: Stmt[] }
  | { k: "for"; init: Stmt[]; cond?: Expr; step: Stmt[]; body: Stmt[] }
  | { k: "switch"; e: Expr; cases: { e?: Expr; body: Stmt[] }[] }
  | { k: "propagate" } | { k: "return"; e?: Expr } | { k: "break" } | { k: "continue" };
export interface Handler { name: string; params: { name: string; def: Expr }[]; doc?: string; locals: string[]; body: Stmt[]; line: number }
export interface KodClass { name: string; super?: string; constants: Map<string, Expr>; classvars: { name: string; e?: Expr }[]; props: { name: string; e?: Expr }[]; resources: { name: string; v: string }[]; includes: string[]; handlers: Handler[] }

class P {
  i = 0; toks: Tok[]; file: string;
  constructor(toks: Tok[], file: string) { this.toks = toks; this.file = file; }
  get t(): Tok { return this.toks[this.i]!; }
  fail(msg: string): never { throw new Error(`${this.file}:${this.t.line}: ${msg} (at '${this.t.v}')`); }
  isOp(v: string): boolean { return this.t.t === "op" && this.t.v === v; }
  isKw(v: string): boolean { return this.t.t === "id" && this.t.v.toLowerCase() === v; }
  eatOp(v: string): void { if (!this.isOp(v)) this.fail(`expected '${v}'`); this.i++; }
  eatKw(v: string): void { if (!this.isKw(v)) this.fail(`expected '${v}'`); this.i++; }
  ident(): string { if (this.t.t !== "id" || KEYWORDS.has(this.t.v.toLowerCase())) this.fail("expected a name"); return this.toks[this.i++]!.v; }

  // ---- expressions (precedence as blakcomp.y: or < and < relational/= < + - < * / % < & | < unary)
  expr(): Expr { return this.bin(0); }
  private levels: string[][] = [["or"], ["and"], ["=", "<>", "<", ">", "<=", ">="], ["+", "-"], ["*", "/", "%"], ["&", "|"]];
  private opAt(lv: string[]): string | null {
    const t = this.t; if (t.t === "id" && (t.v.toLowerCase() === "and" || t.v.toLowerCase() === "or")) return lv.includes(t.v.toLowerCase()) ? t.v.toLowerCase() : null;
    return t.t === "op" && lv.includes(t.v) ? t.v : null;
  }
  private bin(level: number): Expr {
    if (level >= this.levels.length) return this.unary();
    let a = this.bin(level + 1);
    for (;;) { const op = this.opAt(this.levels[level]!); if (!op) return a; this.i++; a = { k: "bin", op, a, b: this.bin(level + 1) }; }
  }
  private unary(): Expr {
    if (this.isOp("-")) { this.i++; return { k: "un", op: "-", a: this.unary() }; }
    if (this.isKw("not")) { this.i++; return { k: "un", op: "not", a: this.unary() }; }
    if (this.isOp("~")) { this.i++; return { k: "un", op: "~", a: this.unary() }; }
    if (this.isOp("++") || this.isOp("--")) { const op = this.t.v as "++" | "--"; this.i++; return { k: "incdec", op, post: false, name: this.ident() }; }
    return this.primary();
  }
  private primary(): Expr {
    const t = this.t;
    if (t.t === "num") { this.i++; return { k: "num", v: Number(t.v) }; }
    if (t.t === "str") { this.i++; return { k: "str", v: t.v }; }
    if (this.isOp("$")) { this.i++; return { k: "nil" }; }
    if (this.isOp("(")) { this.i++; const e = this.expr(); this.eatOp(")"); return e; }
    if (this.isOp("&")) { this.i++; return { k: "class", name: this.ident() }; }
    if (this.isOp("@")) { this.i++; return { k: "msg", name: this.ident() }; }
    if (this.isOp("*")) { this.i++; return { k: "ref", name: this.ident() }; }
    if (this.isOp("[")) { this.i++; const items: Expr[] = []; if (!this.isOp("]")) for (;;) { items.push(this.expr()); if (this.isOp(",")) { this.i++; continue; } break; } this.eatOp("]"); return { k: "list", items }; }
    if (this.isKw("isclass")) { this.i++; this.eatOp("("); const a = this.expr(); this.eatOp(","); const b = this.expr(); this.eatOp(")"); return { k: "isclass", a, b }; }
    if (t.t === "id") {
      const name = this.ident();
      if (this.isOp("(")) return { k: "call", name, args: this.args() };
      if (this.isOp("++") || this.isOp("--")) { const op = this.t.v as "++" | "--"; this.i++; return { k: "incdec", op, post: true, name }; }
      return { k: "id", name };
    }
    return this.fail("expected an expression");
  }
  private args(): Arg[] {
    this.eatOp("("); const a: Arg[] = [];
    if (!this.isOp(")")) for (;;) {
      if (this.isOp("#")) { this.i++; const name = this.ident(); this.eatOp("="); a.push({ name, e: this.expr() }); } else a.push({ e: this.expr() });
      if (this.isOp(",")) { this.i++; continue; } break;
    }
    this.eatOp(")"); return a;
  }

  // ---- statements
  block(): Stmt[] { this.eatOp("{"); const s: Stmt[] = []; while (!this.isOp("}")) { const x = this.stmt(); if (x) s.push(x); } this.eatOp("}"); return s; }
  private assign(): Stmt {
    if (this.isOp("++") || this.isOp("--")) { const op = this.t.v; this.i++; const name = this.ident(); return { k: "assign", name, e: { k: "bin", op: op === "++" ? "+" : "-", a: { k: "id", name }, b: { k: "num", v: 1 } } }; }
    const name = this.ident();
    if (this.isOp("++") || this.isOp("--")) { const op = this.t.v; this.i++; return { k: "assign", name, e: { k: "bin", op: op === "++" ? "+" : "-", a: { k: "id", name }, b: { k: "num", v: 1 } } }; }
    if (this.t.t === "op" && /^[-+*\/%&|]=$/.test(this.t.v)) { const op = this.t.v[0]!; this.i++; return { k: "assign", name, e: { k: "bin", op, a: { k: "id", name }, b: this.expr() } }; }
    this.eatOp("="); return { k: "assign", name, e: this.expr() };
  }
  private assignList(end: string): Stmt[] { const l: Stmt[] = []; if (this.isOp(end)) return l; for (;;) { l.push(this.assign()); if (this.isOp(",")) { this.i++; continue; } return l; } }
  stmt(): Stmt | null {
    const t = this.t;
    if (t.t === "id") {
      const kw = t.v.toLowerCase();
      if (kw === "if") return this.ifStmt();
      if (kw === "foreach") { this.i++; const v = this.ident(); this.eatKw("in"); const list = this.expr(); return { k: "foreach", v, list, body: this.block() }; }
      if (kw === "while") { this.i++; const cond = this.expr(); return { k: "while", cond, body: this.block() }; }
      if (kw === "do") { this.i++; const body = this.block(); this.eatKw("while"); const cond = this.expr(); this.eatOp(";"); return { k: "dowhile", cond, body }; }
      if (kw === "for") { this.i++; this.eatOp("("); const init = this.assignList(";"); this.eatOp(";"); const cond = this.isOp(";") ? undefined : this.expr(); this.eatOp(";"); const step = this.assignList(")"); this.eatOp(")"); return { k: "for", init, cond, step, body: this.block() }; }
      if (kw === "switch") { this.i++; this.eatOp("("); const e = this.expr(); this.eatOp(")"); this.eatOp("{"); const cases: { e?: Expr; body: Stmt[] }[] = [];
        while (!this.isOp("}")) { let ce: Expr | undefined; if (this.isKw("case")) { this.i++; ce = this.expr(); } else this.eatKw("default"); this.eatOp(":"); const body: Stmt[] = [];
          while (!this.isOp("}") && !this.isKw("case") && !this.isKw("default")) { const x = this.stmt(); if (x) body.push(x); } cases.push({ e: ce, body }); }
        this.eatOp("}"); return { k: "switch", e, cases }; }
      if (kw === "propagate") { this.i++; this.eatOp(";"); return { k: "propagate" }; }
      if (kw === "return") { this.i++; if (this.isOp(";")) { this.i++; return { k: "return" }; } const e = this.expr(); this.eatOp(";"); return { k: "return", e }; }
      if (kw === "break") { this.i++; this.eatOp(";"); return { k: "break" }; }
      if (kw === "continue") { this.i++; this.eatOp(";"); return { k: "continue" }; }
      if (kw === "include") {   // blakcomp: a textual include of statements (.ktm, generated object lists): splice its tokens in place
        this.i++; const name = this.t.v; this.i++; this.eatOp(";");
        const text = readFileSync(join(dirname(this.file), name), "latin1"); const toks = lex(text).filter((x) => x.t !== "eof");
        this.toks.splice(this.i, 0, ...toks); return null; }
      // assignment or call
      const nx = this.toks[this.i + 1]!;
      if (nx.t === "op" && (nx.v === "=" || nx.v === "++" || nx.v === "--" || /^[-+*\/%&|]=$/.test(nx.v))) { const a = this.assign(); this.eatOp(";"); return a; }
      const e = this.primary(); this.eatOp(";"); return { k: "expr", e };
    }
    if (this.isOp("++") || this.isOp("--")) { const a = this.assign(); this.eatOp(";"); return a; }
    if (this.isOp("[")) { const e = this.primary(); this.eatOp(";"); return { k: "expr", e }; }
    return this.fail("expected a statement");
  }
  private ifStmt(): Stmt {
    this.eatKw("if"); const cond = this.expr(); const then = this.block(); let els: Stmt[] | undefined;
    if (this.isKw("else")) { this.i++; els = this.isKw("if") ? [this.ifStmt()] : this.block(); }
    return { k: "if", cond, then, else: els };
  }

  // ---- class
  classes(): KodClass[] {
    const out: KodClass[] = [];
    while (this.t.t !== "eof") {
      const name = this.ident(); let sup: string | undefined; if (this.isKw("is")) { this.i++; sup = this.ident(); }
      const c: KodClass = { name, super: sup, constants: new Map(), classvars: [], props: [], resources: [], includes: [], handlers: [] };
      while (!this.isKw("end")) {
        if (this.t.t === "eof") this.fail("class not closed with 'end'");
        const sec = this.toks[this.i++]!.v.toLowerCase(); this.eatOp(":");
        if (sec === "constants") this.entries(c, "constants"); else if (sec === "resources") this.resources(c);
        else if (sec === "classvars") this.entries(c, "classvars"); else if (sec === "properties") this.entries(c, "props");
        else if (sec === "messages") this.messages(c); else this.fail(`unknown section ${sec}`);
      }
      this.i++; out.push(c);
    }
    return out;
  }
  private sectionEnd(): boolean { return this.t.t === "eof" || (this.t.t === "id" && ["end", "constants", "resources", "classvars", "properties", "messages"].includes(this.t.v.toLowerCase()) && !(this.toks[this.i + 1]?.v === "=")); }
  private entries(c: KodClass, which: "constants" | "classvars" | "props"): void {
    while (!this.sectionEnd()) {
      if (this.isKw("include")) { this.i++; if (which === "constants") c.includes.push(this.t.v); this.i++; continue; }
      const name = this.ident(); let e: Expr | undefined;
      if (this.isOp("=")) { this.i++; e = this.expr(); }
      if (which === "constants") c.constants.set(name, e ?? { k: "nil" }); else c[which].push({ name, e });
    }
  }
  private resources(c: KodClass): void {
    while (!this.sectionEnd()) {
      if (this.isKw("include")) { this.i += 2; continue; }
      const name = this.ident(); this.eatOp("=");
      if (this.t.t === "id" && this.toks[this.i + 1]!.t === "str") this.i++;   // a language name before the text
      const v = this.t.v; if (this.t.t !== "str" && this.t.t !== "file" && this.t.t !== "id") this.fail("expected a resource value"); this.i++; c.resources.push({ name, v });
    }
  }
  private messages(c: KodClass): void {
    while (!this.isKw("end")) {
      const line = this.t.line, name = this.ident(); this.eatOp("("); const params: Handler["params"] = [];
      if (!this.isOp(")")) for (;;) { const pn = this.ident(); this.eatOp("="); params.push({ name: pn, def: this.expr() }); if (this.isOp(",")) { this.i++; continue; } break; }
      this.eatOp(")"); let doc: string | undefined; while (this.t.t === "str") { doc = (doc ?? "") + this.t.v; this.i++; }
      this.eatOp("{"); const locals: string[] = [];
      if (this.isKw("local")) { this.i++; for (;;) { locals.push(this.ident()); if (this.isOp(",")) { this.i++; continue; } break; } this.eatOp(";"); }
      const body: Stmt[] = []; while (!this.isOp("}")) { const x = this.stmt(); if (x) body.push(x); } this.i++;
      c.handlers.push({ name, params, doc, locals, body, line });
    }
  }
}

/** a .khd file: bare `NAME = expr` lines and `include` lines */
export function parseKhd(file: string): { constants: Map<string, Expr>; includes: string[] } {
  const c: KodClass = { name: "", constants: new Map(), classvars: [], props: [], resources: [], includes: [], handlers: [] };
  const p = new P(lex(readFileSync(file, "latin1")), file); (p as any).entries(c, "constants"); return { constants: c.constants, includes: c.includes };
}

export function parseKod(file: string, includeDirs: string[] = []): KodClass[] {
  void includeDirs;
  return new P(lex(readFileSync(file, "latin1")), file).classes();
}

// ---- command line: parse a whole kod tree and report
if (process.argv[1]?.endsWith("parse.ts")) {
  const { readdirSync, statSync } = await import("node:fs");
  const dir = process.argv[process.argv.indexOf("--kod") + 1]!; const files: string[] = [];
  const walk = (d: string) => { for (const f of readdirSync(d)) { const p = join(d, f); if (statSync(p).isDirectory()) walk(p); else if (f.endsWith(".kod")) files.push(p); } };
  walk(dir); let ok = 0, handlers = 0; const bad: string[] = [];
  for (const f of files) { try { const cs = parseKod(f); ok++; for (const c of cs) handlers += c.handlers.length; } catch (e) { bad.push((e as Error).message); } }
  console.log(`${files.length} files, ${ok} parsed, ${handlers} handlers, ${bad.length} failed`); for (const b of bad.slice(0, 15)) console.log("  " + b);
}
