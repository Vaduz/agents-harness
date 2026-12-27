/** The decision on **bidirectional imports** (cycles) between a parent `<name>.ts` and a child `<name>/<semantic space>.ts` (→ docs/decisions/languages.md#親が子を組み立てながら子が親の部品を引く両向きの-import-を検査で止める). I/O is in
 *  `src/agents_harness/code/check-cycles.ts`.
 *
 *  Note that the rule is conditional. A child referencing its parent is itself a correct form, and groups where the parent holds only the vocabulary
 *  and does not reference the child (`devWatchView` / `devServers` / `codexSessions` and others) do not fall under it.
 *  It blocks only when **the parent assembles the child while the child also references the parent** = when edges run both ways.
 *  The shared parts then go to the child, not the parent (hierarchical abstraction).
 *
 *  Why a machine looks at it: an ESM cycle fails with a TDZ only when the child reads a parent value **at module evaluation time**.
 *  It works as long as the value is read from inside a function or component, so neither `tsc` nor lint shows it. The moment someone
 *  next writes `const W = VIEW_W * 2` at the top level of the child, it fails, and only at run time.
 *
 *  Type-only imports are counted too. `import type` creates no run-time cycle, but the direction of the layers (a lower layer referencing
 *  an upper one) is the same, and an exclusion that tells types from values would let the decision change between writing
 *  `import { type X }` and `import type { X }` = the rule would be harder to follow.
 */
import path from 'path';
import type { SourceScan } from './exportGraph/scan';

/** One parent⇄child cycle. */
export interface ModuleCycle {
  /** `<dir>/<name>.ts` (the side assembling the child). */
  parent: string;
  /** `<dir>/<name>/<semantic space>.ts` (the side referencing back to the parent). */
  child: string;
  /** The names the child takes from the parent (for reports; it shows directly which ones to move to the child). */
  names: string[];
}

const SOURCE_EXTENSIONS = ['.ts', '.tsx'];

/** If the file is "a child under `<name>/`", return the paths that could be the parent. */
function parentCandidates(file: string): string[] {
  const dir = path.posix.dirname(file);
  if (dir === '.' || dir === '') return [];
  return SOURCE_EXTENSIONS.map(ext => `${dir}${ext}`);
}

/** The targets the scan references (both named imports and wildcards). */
function targetsOf(scan: SourceScan): Set<string> {
  return new Set([...scan.imports.map(i => i.target), ...scan.wildcards]);
}

/** Return all pairs where the parent references the child and the child also references the parent (in file name order). */
export function findParentChildCycles(scans: readonly SourceScan[]): ModuleCycle[] {
  const byFile = new Map(scans.map(s => [s.file, s]));
  const targets = new Map(scans.map(s => [s.file, targetsOf(s)]));
  const out: ModuleCycle[] = [];
  for (const child of scans) {
    for (const parent of parentCandidates(child.file)) {
      if (!byFile.has(parent)) continue;
      // Only when edges run both ways. A child referencing a vocabulary-only parent is a correct form, so it is not counted.
      if (!targets.get(child.file)?.has(parent)) continue;
      if (!targets.get(parent)?.has(child.file)) continue;
      const names = [...new Set(child.imports.filter(i => i.target === parent).map(i => i.name))].sort();
      out.push({ parent, child: child.file, names });
    }
  }
  return out.sort((a, b) => a.parent.localeCompare(b.parent) || a.child.localeCompare(b.child));
}
