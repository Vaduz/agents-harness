/** Fold the scan results **into an import graph and produce the exports not referenced from outside**.
 *
 *  This changes when "what is called unused" changes, and moves for a different reason from the scan
 *  (`src/agents_harness/code/exportGraph/scan.ts`) or the framework convention table (`src/agents_harness/code/exportGraph/conventions.ts`).
 *
 *  Types mean something different from values. Deps / props types like `CheckTriggerDeps` are not imported, because callers pass an object
 *  literal structurally = "not imported = not part of the contract" holds only for values.
 *  Split by `exportKind`, and apply the failing decision to values only. */
import { isFrameworkExport, type FrameworkDirs } from './conventions';
import type { ExportDecl, ExportRecord, SourceScan } from './scan';

/** Value or type. `export { a }` and `export { a } from './b'` cannot be decided by syntax alone (unknown). */
export function exportKind(decl: ExportDecl): 'value' | 'type' | 'unknown' {
  if (decl === 'interface' || decl === 'type') return 'type';
  if (decl === 'export{}' || decl === 'export-from') return 'unknown';
  return 'value';
}

/** The exports of tests themselves are not counted (imports from tests do count as users).
 *
 *  The export source named `web/e2e/`, but the places differ per repository, so
 *  this checks whether a directory named `e2e/` is anywhere in the path (picking up both `web/e2e/` and `test/e2e/`). */
function isTestFile(file: string): boolean {
  return file.includes('.test.') || file.includes('.spec.') || /(^|\/)e2e\//.test(file);
}

export interface UnusedExport extends ExportRecord {
  kind: 'value' | 'type' | 'unknown';
}

export interface UnusedOptions {
  /** The targets whose exports are counted. The default is `.ts` / `.tsx` (`.mjs` is read only as an importer). */
  isExportSource?: (file: string) => boolean;
  /** Exports allowed by name (those referenced through a string). A set of `<path>:<name>`. */
  allow?: ReadonlySet<string>;
  /** Directories where framework conventions are recognized (→ `src/agents_harness/code/exportGraph/conventions.ts`). Empty by default. */
  frameworkDirs?: FrameworkDirs;
}

interface Graph {
  importedNames: Map<string, Set<string>>;
  wildcards: Set<string>;
}

function buildGraph(scans: readonly SourceScan[]): Graph {
  const importedNames = new Map<string, Set<string>>();
  const wildcards = new Set<string>();
  for (const scan of scans) {
    for (const imp of scan.imports) {
      const names = importedNames.get(imp.target) ?? new Set<string>();
      names.add(imp.name);
      importedNames.set(imp.target, names);
    }
    for (const w of scan.wildcards) wildcards.add(w);
  }
  return { importedNames, wildcards };
}

/** Exports not imported from outside. Tests count as "users", but the exports of tests themselves are not looked at. */
export function findUnusedExports(scans: readonly SourceScan[], options: UnusedOptions = {}): UnusedExport[] {
  const isExportSource = options.isExportSource ?? ((f: string) => f.endsWith('.ts') || f.endsWith('.tsx'));
  const allow = options.allow ?? new Set<string>();
  const frameworkDirs = options.frameworkDirs ?? {};
  const { importedNames, wildcards } = buildGraph(scans);
  const out: UnusedExport[] = [];
  for (const scan of scans) {
    if (!isExportSource(scan.file) || isTestFile(scan.file) || wildcards.has(scan.file)) continue;
    for (const e of scan.exports) {
      if (isFrameworkExport(e.file, e.name, frameworkDirs) || allow.has(`${e.file}:${e.name}`)) continue;
      if (importedNames.get(e.file)?.has(e.name)) continue;
      out.push({ ...e, kind: exportKind(e.decl) });
    }
  }
  return out.sort((a, b) => a.file.localeCompare(b.file) || a.line - b.line);
}

/** The breakdown of the counts (for reports). `label` returns the axis counted, such as "kind" or "area". */
export function tally(items: readonly UnusedExport[], label: (e: UnusedExport) => string): [string, number][] {
  const out = new Map<string, number>();
  for (const e of items) out.set(label(e), (out.get(label(e)) ?? 0) + 1);
  return [...out.entries()].sort((a, b) => b[1] - a[1]);
}
