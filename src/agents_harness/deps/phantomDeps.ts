/** Detection of packages imported without a declaration in package.json (phantom dependencies) (→ docs/decisions/languages.md#宣言漏れの-importphantom-dependencyを検査する).
 *  I/O belongs to the caller (scripts/deps/check-deps.ts); this is pure logic = the target of the unit tests.
 *
 *  **Why it is needed**: an undeclared import is caught by none of lint, tests or type checking. It passes as long as the package
 *  exists transitively in the local node_modules, and breaks the moment the dependency tree changes.
 *  In fact `@next/eslint-plugin-next` was imported undeclared from `.config/eslint.config.mjs`,
 *  and the moment the providing `eslint-config-next` was removed, lint could no longer start. */

/** Virtual modules resolved by the runner or bundler = those that need not exist as npm packages.
 *  `server-only` / `client-only` are an official convention that **Next.js vendors and aliases**
 *  (`next/dist/compiled/server-only` + the alias in webpack-config). Even if declared, the alias wins.
 *  `vitest` is bridged by `bun test` to its own test API (no package is installed;
 *  the bridge exists so that test imports need no rewriting, and `vi` has only what bun provides). */
const BUNDLER_PROVIDED: readonly string[] = ['server-only', 'client-only', 'vitest'];

/** Extract the package name from an import specifier. Scoped packages are 2 segments.
 *  null for what is "not a package": relative paths, aliases, built-ins and so on. */
export function packageNameOf(specifier: string, isBuiltin: (name: string) => boolean): string | null {
  if (specifier === '') return null;
  if (specifier.startsWith('.') || specifier.startsWith('/')) return null; // relative or absolute
  if (specifier.startsWith('@/') || specifier.startsWith('~/')) return null; // tsconfig alias
  const name = specifier.startsWith('@') ? specifier.split('/').slice(0, 2).join('/') : specifier.split('/')[0];
  if (isBuiltin(name)) return null;
  return name;
}

/** The contexts which, coming right before a string literal, make it an import specifier.
 *  `.` is excluded from the prefix so as not to pick up method calls such as `obj.from('x')`. */
const IMPORT_CONTEXT = /(?:^|[^\w$.])(?:from|import)\s*$|(?:^|[^\w$.])(?:require|import)\s*\(\s*$/;

/** Preceding characters after which `/` can be regarded as the start of a regular expression literal (the usual heuristic to tell it from division). */
const REGEX_ALLOWED_BEFORE = /(?:^|[([{,;:=!&|?+\-*%~^<>]|\b(?:return|typeof|case|in|of|do|else))\s*$/;

/** The end of a literal (index of the closing quote). source.length if not closed. */
function literalEnd(source: string, start: number): number {
  const quote = source[start];
  for (let i = start + 1; i < source.length; i++) {
    if (source[i] === '\\') {
      i++;
      continue;
    }
    if (source[i] === quote) return i;
  }
  return source.length;
}

/** The end of a regular expression literal (index of the closing `/`). A `/` inside a character class `[...]` is not the end. */
function regexEnd(source: string, start: number): number {
  let inClass = false;
  for (let i = start + 1; i < source.length; i++) {
    const ch = source[i];
    if (ch === '\\') {
      i++;
      continue;
    }
    if (ch === '\n') return i; // If it does not close on one line, it was not a regular expression
    if (ch === '[') inClass = true;
    else if (ch === ']') inClass = false;
    else if (ch === '/' && !inClass) return i;
  }
  return source.length;
}

/** Scan the source and return import specifiers (the string contents) in order of appearance.
 *
 *  **Look at code positions only** (→ docs/decisions/languages.md#宣言漏れの検査はコードの位置だけを読み取りこぼし側に倒す): the **contents** of strings, templates, comments and regular expressions are skipped.
 *  Naively applying `/(?:from|import)\s+['"]…/` to the whole text would pick up **strings in the code** like
 *  `line.startsWith('import ')` or example imports in comments as specifiers,
 *  and stop pre-commit with package names that do not exist (such as `) || line.startsWith(`).
 *
 *  As a side effect, **the JSDoc type annotation `@type {import('pkg')}` is out of scope** (it is a comment, so it is skipped).
 *  A package referenced only as a type is not detected, but lint / type checking catches that separately. */
/** If i is the start of a comment or regular expression literal, return the position after its end. Otherwise null. */
function skipNonCode(source: string, i: number): number | null {
  if (source[i] !== '/') return null;
  if (source[i + 1] === '/') {
    const nl = source.indexOf('\n', i);
    return nl < 0 ? source.length : nl + 1;
  }
  if (source[i + 1] === '*') {
    const end = source.indexOf('*/', i + 2);
    return end < 0 ? source.length : end + 2;
  }
  if (REGEX_ALLOWED_BEFORE.test(source.slice(Math.max(0, i - 40), i))) return regexEnd(source, i) + 1;
  return null;
}

function importSpecifiers(source: string): string[] {
  const out: string[] = [];
  let i = 0;
  while (i < source.length) {
    const skipped = skipNonCode(source, i);
    if (skipped !== null) {
      i = skipped;
      continue;
    }
    const ch = source[i];
    if (ch !== '"' && ch !== "'" && ch !== '`') {
      i++;
      continue;
    }
    const end = literalEnd(source, i);
    const body = source.slice(i + 1, end);
    if (!body.includes('\n') && !body.includes('${') && IMPORT_CONTEXT.test(source.slice(Math.max(0, i - 40), i))) {
      out.push(body);
    }
    i = end + 1;
  }
  return out;
}

/** Collect package names from the import / require of one source file. */
export function importedPackages(source: string, isBuiltin: (name: string) => boolean): string[] {
  const out = new Set<string>();
  for (const specifier of importSpecifiers(source)) {
    const name = packageNameOf(specifier, isBuiltin);
    if (name !== null) out.add(name);
  }
  return [...out];
}

/** Paths not scanned.
 *  - `**\/.next/**` … Next's generated files (not tracked, but just in case).
 *  - `tmp/**` … the agents' scratch area. Trying undeclared packages is what it is for,
 *    so checking it would work toward **polluting package.json for code that is going to be thrown away**
 *    (→ src/agents_harness/skills/tmp-workspace/SKILL.md#tmp-をチェックの対象から外す). */
export function isScannedSource(path: string): boolean {
  if (path.includes('/.next')) return false;
  if (path === 'tmp' || path.startsWith('tmp/')) return false;
  return true;
}

export interface PhantomDepsInput {
  /** File path → contents. */
  sources: ReadonlyMap<string, string>;
  /** The keys of dependencies + devDependencies in package.json. */
  declared: Iterable<string>;
  isBuiltin: (name: string) => boolean;
  /** Package names that need not be declared, added to the default `BUNDLER_PROVIDED` (`--provided`). */
  provided?: readonly string[];
}

export interface PhantomDep {
  name: string;
  /** The files that import it (in order of discovery). */
  files: string[];
}

/** Return the packages imported without being declared (in name order). */
export function findPhantomDeps(input: PhantomDepsInput): PhantomDep[] {
  const declared = new Set(input.declared);
  const provided = new Set([...BUNDLER_PROVIDED, ...(input.provided ?? [])]);
  const byName = new Map<string, string[]>();
  for (const [file, source] of input.sources) {
    for (const name of importedPackages(source, input.isBuiltin)) {
      if (declared.has(name)) continue;
      if (provided.has(name)) continue;
      const files = byName.get(name);
      if (files) files.push(file);
      else byName.set(name, [file]);
    }
  }
  return [...byName.entries()].map(([name, files]) => ({ name, files })).sort((a, b) => a.name.localeCompare(b.name));
}
