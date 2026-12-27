/** Read one file and produce **the export and import edges** (syntax only; no type checker is built).
 *
 *  This changes when the syntax that can be picked up grows, and moves for a different reason from the exclusion of framework
 *  conventions (`src/agents_harness/code/exportGraph/conventions.ts`) or the graph and unused decision (`src/agents_harness/code/exportGraph/unused.ts`). */
import ts from 'typescript';

export type ExportDecl =
  'const' | 'function' | 'class' | 'enum' | 'interface' | 'type' | 'export{}' | 'export-from' | 'default';

/** One export. `name` is `default` or an identifier (for `export { a as b }`, the `b` seen from outside). */
export interface ExportRecord {
  name: string;
  file: string;
  line: number;
  decl: ExportDecl;
}

/** The edges read from one file. `imports` are the names referenced by name; `wildcards` are
 *  the targets regarded as "using all exports of that module" (`import * as` / re-export `export *` /
 *  dynamic import without destructuring). */
export interface SourceScan {
  file: string;
  exports: ExportRecord[];
  imports: { target: string; name: string }[];
  wildcards: string[];
}

/** Import specifier → repository-relative path. null for external packages and anything unresolvable. */
export type ResolveModule = (specifier: string) => string | null;

/** Reading a `.ts` as TSX changes the syntax at `<T>(x) => x` and the like, and **the statements after it are silently dropped**
 *  (measured: `<export source>/cli/_devWatchActions.ts` vanished entirely from line 378 on). Split by extension. */
export function scriptKindOf(file: string): ts.ScriptKind {
  if (file.endsWith('.tsx')) return ts.ScriptKind.TSX;
  if (file.endsWith('.jsx')) return ts.ScriptKind.JSX;
  if (file.endsWith('.mjs') || file.endsWith('.js') || file.endsWith('.cjs')) return ts.ScriptKind.JS;
  return ts.ScriptKind.TS;
}

function scanImport(st: ts.ImportDeclaration, resolve: ResolveModule, out: SourceScan): void {
  if (!ts.isStringLiteral(st.moduleSpecifier)) return;
  const target = resolve(st.moduleSpecifier.text);
  if (target === null || !st.importClause) return;
  if (st.importClause.name) out.imports.push({ target, name: 'default' });
  const bindings = st.importClause.namedBindings;
  if (!bindings) return;
  if (ts.isNamespaceImport(bindings)) out.wildcards.push(target);
  else for (const e of bindings.elements) out.imports.push({ target, name: (e.propertyName ?? e.name).text });
}

/** `export { x } from './y'` counts twice: that `x` of `y` is used, **and** that this line itself is
 *  an export of this file (dead if nobody takes it from the barrel). */
function scanReExport(st: ts.ExportDeclaration, target: string, lineOf: (n: ts.Node) => number, out: SourceScan): void {
  if (!st.exportClause) {
    out.wildcards.push(target);
    return;
  }
  if (!ts.isNamedExports(st.exportClause)) return;
  for (const e of st.exportClause.elements) {
    out.imports.push({ target, name: (e.propertyName ?? e.name).text });
    out.exports.push({ name: e.name.text, file: out.file, line: lineOf(e), decl: 'export-from' });
  }
}

function scanExportDeclaration(
  st: ts.ExportDeclaration,
  resolve: ResolveModule,
  lineOf: (n: ts.Node) => number,
  out: SourceScan,
): void {
  if (st.moduleSpecifier && ts.isStringLiteral(st.moduleSpecifier)) {
    const target = resolve(st.moduleSpecifier.text);
    if (target !== null) scanReExport(st, target, lineOf, out);
    return;
  }
  if (!st.exportClause || !ts.isNamedExports(st.exportClause)) return;
  for (const e of st.exportClause.elements)
    out.exports.push({ name: e.name.text, file: out.file, line: lineOf(e), decl: 'export{}' });
}

/** The kind and name of a named declaration. There may be no name, as in `export default function () {}`. */
function namedDeclOf(st: ts.Statement): { decl: ExportDecl; name: string | undefined } | null {
  if (ts.isFunctionDeclaration(st)) return { decl: 'function', name: st.name?.text };
  if (ts.isClassDeclaration(st)) return { decl: 'class', name: st.name?.text };
  if (ts.isInterfaceDeclaration(st)) return { decl: 'interface', name: st.name.text };
  if (ts.isTypeAliasDeclaration(st)) return { decl: 'type', name: st.name.text };
  if (ts.isEnumDeclaration(st)) return { decl: 'enum', name: st.name.text };
  return null;
}

/** An `export` attached to a declaration (`export const` / `export function` and others). */
function scanDeclaration(st: ts.Statement, lineOf: (n: ts.Node) => number, out: SourceScan): void {
  const mods = ts.canHaveModifiers(st) ? (ts.getModifiers(st) ?? []) : [];
  if (!mods.some(m => m.kind === ts.SyntaxKind.ExportKeyword)) return;
  const isDefault = mods.some(m => m.kind === ts.SyntaxKind.DefaultKeyword);
  if (ts.isVariableStatement(st)) {
    for (const d of st.declarationList.declarations)
      if (ts.isIdentifier(d.name))
        out.exports.push({ name: d.name.text, file: out.file, line: lineOf(d), decl: 'const' });
    return;
  }
  const declared = namedDeclOf(st);
  if (declared === null) return;
  const name = isDefault ? 'default' : (declared.name ?? 'default');
  out.exports.push({ name, file: out.file, line: lineOf(st), decl: declared.decl });
}

const DESTRUCTURED_IMPORT = /(?:const|let|var)\s*\{([^}]*)\}\s*=\s*(?:await\s+)?import\(\s*['"]([^'"]+)['"]\s*\)/g;
const DYNAMIC_IMPORT = /import\(\s*['"]([^'"]+)['"]\s*\)/g;

/** Dynamic import. `const { a } = await import('x')` shows the names, so pick them up (making everything a wildcard would
 *  hide all exports of that module behind "used"). Anything else is a wildcard. */
function scanDynamicImports(text: string, resolve: ResolveModule, out: SourceScan): void {
  const destructured = new Set<number>();
  for (const m of text.matchAll(DESTRUCTURED_IMPORT)) {
    destructured.add(m.index + m[0].length);
    const target = resolve(m[2]);
    if (target === null) continue;
    for (const part of m[1].split(',')) {
      const name = part.split(':')[0].trim();
      if (name !== '') out.imports.push({ target, name });
    }
  }
  for (const m of text.matchAll(DYNAMIC_IMPORT)) {
    if (destructured.has(m.index + m[0].length)) continue;
    const target = resolve(m[1]);
    if (target !== null) out.wildcards.push(target);
  }
}

/** Read one file and produce the export and import edges. No type checker is built (syntax is enough). */
export function scanSource(file: string, text: string, resolve: ResolveModule): SourceScan {
  const out: SourceScan = { file, exports: [], imports: [], wildcards: [] };
  const sf = ts.createSourceFile(file, text, ts.ScriptTarget.Latest, true, scriptKindOf(file));
  const lineOf = (n: ts.Node): number => sf.getLineAndCharacterOfPosition(n.getStart(sf)).line + 1;
  for (const st of sf.statements) {
    if (ts.isImportDeclaration(st)) scanImport(st, resolve, out);
    else if (ts.isExportDeclaration(st)) scanExportDeclaration(st, resolve, lineOf, out);
    else if (ts.isExportAssignment(st)) out.exports.push({ name: 'default', file, line: lineOf(st), decl: 'default' });
    else scanDeclaration(st, lineOf, out);
  }
  scanDynamicImports(text, resolve, out);
  return out;
}
