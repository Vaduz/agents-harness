/** Read all tracked sources and turn them into **import / export edges** (git / fs / module resolution).
 *
 *  `src/agents_harness/code/check-exports.ts` (unused exports), `src/agents_harness/code/check-cycles.ts` (parent⇄child cycles) and `src/agents_harness/code/check-mocks.ts`
 *  (targets of vi.mock) look at the same graph and the same resolution rules, so reading and resolution live in this one place.
 *  It holds no decisions itself (`exportGraph/`, `src/agents_harness/code/moduleCycles.ts` and `src/agents_harness/code/mockTargets.ts` do).
 */
import fs from 'fs';
import path from 'path';
import ts from 'typescript';
import { lsFiles } from '../_lib/git';
import { scanSource, type SourceScan } from './exportGraph/scan';
import { inRoots } from '../_lib/options';

/** The targets whose exports are counted (`.ts` / `.tsx`), and those read only as importers (`.mjs` / `.js`).
 *  Without reading the latter, "a `.ts` export referenced only from `.mjs`" looks unused. */
const EXPORT_SOURCES = ['*.ts', '*.tsx'];
const IMPORTER_ONLY = ['*.mjs', '*.js'];

interface Paths {
  [alias: string]: string[];
}

/** `tmp/` is a temporary working area (sometimes tracked through `git add -f`). `*.d.ts` holds declarations only. */
export function targetFiles(patterns: string[]): string[] {
  return lsFiles(patterns).filter(f => !f.endsWith('.d.ts') && !f.startsWith('tmp/'));
}

/** tsconfig is the source of truth for how `@/` `~/` resolve. A hand copy would drift on the day an alias is added.
 *
 *  A missing tsconfig.json is not an error (the export source read it assuming it always exists).
 *  Only aliases cannot be followed; the graph of relative imports can still be built. Failing here would make the check
 *  impossible to run in a repository without a tsconfig at the root. */
function compilerOptions(root: string): ts.CompilerOptions {
  let text = '{}';
  try {
    text = fs.readFileSync(path.join(root, 'tsconfig.json'), 'utf8');
  } catch {
    /* if absent, continue without aliases */
  }
  const parsed = ts.parseConfigFileTextToJson('tsconfig.json', text);
  const config = parsed.config as { compilerOptions?: { paths?: Paths } } | undefined;
  return {
    moduleResolution: ts.ModuleResolutionKind.Bundler,
    baseUrl: root,
    paths: config?.compilerOptions?.paths ?? {},
    allowJs: true,
    jsx: ts.JsxEmit.ReactJSX,
  };
}

export function makeResolver(root: string): (specifier: string, from: string) => string | null {
  const options = compilerOptions(root);
  const cache = ts.createModuleResolutionCache(root, s => s, options);
  return (specifier, from) => {
    const resolved = ts.resolveModuleName(specifier, path.resolve(root, from), options, ts.sys, cache);
    const file = resolved.resolvedModule?.resolvedFileName;
    if (file === undefined || file.includes('node_modules')) return null;
    return path.relative(root, file);
  };
}

/** Read all tracked sources into edges. **git ls-files is the source of truth**, so a
 *  new file is not on the graph until it is `git add`ed. */
export function scanAll(root: string, roots: readonly string[] = []): SourceScan[] {
  const resolve = makeResolver(root);
  const keep = inRoots(roots);
  const files = [...targetFiles(EXPORT_SOURCES), ...targetFiles(IMPORTER_ONLY)].filter(keep);
  const scans: SourceScan[] = [];
  for (const file of files) {
    const text = fs.readFileSync(path.join(root, file), 'utf8');
    scans.push(scanSource(file, text, spec => resolve(spec, file)));
  }
  return scans;
}
