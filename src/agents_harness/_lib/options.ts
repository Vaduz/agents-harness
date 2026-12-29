/** The arguments common to the checkers.
 *
 *  The export source wrote the scanned range and the places where framework conventions are allowed
 *  directly in the code. The places differ per repository, so they are moved out to arguments here
 *  (no settings file is read, so as not to add a TOML reader per language =
 *  → src/agents_harness/docs/languages.md#言語ガードとツール).
 *
 *  Available arguments:
 *
 *    --roots a,b              directories to scan (default: all tracked files)
 *    --next-dirs web,admin    places of Next.js apps (check-exports only)
 *    --pages-functions-dir f  place of Cloudflare Pages Functions (check-exports only)
 *    --allow path:name=reason allow an export that is referenced through a string. A reason is required. Repeatable (check-exports only)
 *    --provided name          do not count a virtual module name resolved by the bundler as undeclared. Repeatable (check-deps only)
 *    --list                   list one per line (check-exports only)
 *    --no-fail                only report and exit 0 (check-exports only)
 *    --function-lines N       print only functions longer than N (check-size only; if absent or not an integer, print all)
 *    --arguments N            print only those with more than N arguments (check-size only; likewise)
 *
 *  A derived repository writes these arguments in `[node.commands]` of `.config/agent-harness.toml`
 *  (e.g. `exports = ".agents/harness/bin/bootstrap exports --next-dirs web"`; `harness exports` and doctor run
 *  the registered command).
 */

export interface Flags {
  roots: string[];
  nextDirs: string[];
  pagesFunctionsDir: string;
  /** The values of `--allow` (`<path>:<name>=<reason>`). The form is checked by `parseAllow`. */
  allow: string[];
  /** The values of `--provided` (package names). */
  provided: string[];
  list: boolean;
  noFail: boolean;
  /** The value of `--function-lines`. null (no narrowing) if absent or not an integer of 0 or more. */
  functionLines: number | null;
  /** The value of `--arguments`. Same as `functionLines`. */
  maxArguments: number | null;
}

function valueOf(argv: readonly string[], name: string): string {
  const prefix = `${name}=`;
  const inline = argv.find(a => a.startsWith(prefix));
  if (inline !== undefined) return inline.slice(prefix.length);
  const at = argv.indexOf(name);
  return at >= 0 && at + 1 < argv.length ? argv[at + 1] : '';
}

/** Return all values of a repeatable argument (both `--name v` and `--name=v`), in the order written. */
function valuesOf(argv: readonly string[], name: string): string[] {
  const prefix = `${name}=`;
  const out: string[] = [];
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (arg.startsWith(prefix)) out.push(arg.slice(prefix.length));
    else if (arg === name && i + 1 < argv.length) out.push(argv[++i]);
  }
  return out;
}

function listOf(argv: readonly string[], name: string): string[] {
  return valueOf(argv, name)
    .split(',')
    .map(s => s.trim().replace(/\/+$/, ''))
    .filter(s => s !== '');
}

function limitOf(argv: readonly string[], name: string): number | null {
  const value = valueOf(argv, name).trim();
  return /^\d+$/.test(value) ? Number(value) : null;
}

export function parseFlags(argv: readonly string[] = process.argv.slice(2)): Flags {
  return {
    roots: listOf(argv, '--roots'),
    nextDirs: listOf(argv, '--next-dirs'),
    pagesFunctionsDir: valueOf(argv, '--pages-functions-dir').replace(/\/+$/, ''),
    allow: valuesOf(argv, '--allow'),
    provided: valuesOf(argv, '--provided')
      .map(s => s.trim())
      .filter(s => s !== ''),
    list: argv.includes('--list'),
    noFail: argv.includes('--no-fail'),
    functionLines: limitOf(argv, '--function-lines'),
    maxArguments: limitOf(argv, '--arguments'),
  };
}

/** The predicate that narrows by `--roots`. Empty passes everything (the default is all tracked files). */
export function inRoots(roots: readonly string[]): (file: string) => boolean {
  if (roots.length === 0) return () => true;
  return file => roots.some(r => file === r || file.startsWith(`${r}/`));
}

/** Turn the `--allow` values into a set of `<path>:<name>`. Values with an empty reason or not of the `<path>:<name>` form are returned
 *  in errors (a form in which nothing can be added without a reason, so as not to make a baseline table). */
export function parseAllow(entries: readonly string[]): { allowed: Set<string>; errors: string[] } {
  const allowed = new Set<string>();
  const errors: string[] = [];
  for (const entry of entries) {
    const eq = entry.indexOf('=');
    const key = (eq < 0 ? entry : entry.slice(0, eq)).trim();
    const reason = eq < 0 ? '' : entry.slice(eq + 1).trim();
    const colon = key.lastIndexOf(':');
    if (reason === '' || colon <= 0 || colon === key.length - 1) errors.push(entry);
    else allowed.add(key);
  }
  return { allowed, errors };
}
