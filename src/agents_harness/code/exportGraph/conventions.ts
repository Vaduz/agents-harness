/** The table of **exports that frameworks call by name** (no edge appears in the import graph, so the deciding side knows them).
 *
 *  This changes when Next.js / Cloudflare Pages Functions conventions grow, and moves for a different reason from the scan
 *  (`src/agents_harness/code/exportGraph/scan.ts`) or the unused decision (`src/agents_harness/code/exportGraph/unused.ts`). */

/** Exports that Next.js calls by name (the call does not appear as an import). */
const NEXT_CONVENTION = new Set([
  'metadata',
  'generateMetadata',
  'generateStaticParams',
  'generateViewport',
  'viewport',
  'dynamic',
  'dynamicParams',
  'revalidate',
  'runtime',
  'fetchCache',
  'preferredRegion',
  'maxDuration',
  'GET',
  'POST',
  'PUT',
  'PATCH',
  'DELETE',
  'HEAD',
  'OPTIONS',
]);

/** Files whose default export the framework picks up by name. `proxy` is the name middleware was renamed to in Next 16. */
const CONVENTION_DEFAULT_FILE =
  /(^|\/)(page|layout|route|template|loading|error|not-found|global-error|sitemap|robots|manifest|opengraph-image|twitter-image|icon|apple-icon|middleware|proxy|instrumentation)\.[jt]sx?$/;
const CONFIG_FILE = /\.config\.[cm]?[jt]sx?$/;
/** Cloudflare Pages Functions calls `onRequest` / `onRequestGet` … by name. */
const PAGES_FUNCTION = /^onRequest([A-Z][a-z]+)?$/;

/** In which directories framework conventions are recognized.
 *
 *  The export source hard-coded `web/` and `admin/` (Next.js apps) and `functions/` (Pages Functions),
 *  but the places differ per repository. **The default is empty = names alone never match a convention**, and
 *  the user passes them with `--next-dirs` / `--pages-functions-dir`. Had it been exported still hard-coded,
 *  the check would silently do nothing in a repository without directories of those names (and nobody would notice). */
export interface FrameworkDirs {
  /** Directories that hold Next.js apps (e.g. `["web", "admin"]`). */
  nextDirs?: readonly string[];
  /** The Cloudflare Pages Functions directory (e.g. `"functions"`). */
  pagesFunctionsDir?: string;
}

/** Whether the export is called by convention (no caller appears in the code, so the import graph always shows it as "unused").
 *  A convention fixes the place as well as the name, so it is allowed only in the matching directory.
 *
 *  Default exports decided by file name (`<place>/page.tsx` / `<place>/route.ts` / `*.config.ts` and so on)
 *  do not depend on the place, so they match even without `dirs`.
 *
 *  Do not write the example path as a glob (`<two asterisks>/`). Inside a block comment
 *  that sequence ends the comment and breaks the TS. */
export function isFrameworkExport(file: string, name: string, dirs: FrameworkDirs = {}): boolean {
  const inNextApp = (dirs.nextDirs ?? []).some(d => file === d || file.startsWith(`${d}/`));
  if (inNextApp && NEXT_CONVENTION.has(name)) return true;
  const functionsDir = dirs.pagesFunctionsDir ?? '';
  if (functionsDir && file.startsWith(`${functionsDir}/`) && PAGES_FUNCTION.test(name)) return true;
  if (name === 'register' && /(^|\/)instrumentation\.[jt]sx?$/.test(file)) return true;
  return name === 'default' && (CONVENTION_DEFAULT_FILE.test(file) || CONFIG_FILE.test(file));
}
