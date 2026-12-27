/** The entry point through which the checks get the file list from git.
 *
 *  The `runGit` / `tryGit` that the export source took from `@/lib/infrastructure/git/gitCommand`
 *  were copied here so as not to bring in a dependency (dropping env vars is the point of this tool, so do not remove it).
 *
 *  Why it is gathered in one place: each check wrote `spawnSync('git', ['ls-files', …])` by hand, and
 *  none of them dropped `GIT_*`. A process launched from a git hook has `GIT_DIR` /
 *  `GIT_INDEX_FILE` set, and **if they are inherited, git lists the repository named by env, not by cwd**
 *  (measured: with cwd at b, inheriting `GIT_DIR=a/.git` returns the files of a).
 *  Going through this module, cwd alone decides the target.
 *
 *  Checks must import this module (do not go back to a bare spawn). */
import { spawnSync } from 'child_process';
import fs from 'fs';
import { say } from './lang';

/** Drop the env vars that change "which repository git looks at".
 *  When launched from pre-commit, they are passed on to child processes as they are. */
function scrubGitEnv(env: NodeJS.ProcessEnv): NodeJS.ProcessEnv {
  return Object.fromEntries(Object.entries(env).filter(([key]) => !key.startsWith('GIT_')));
}

/** Launch git and return stdout. Throws on failure (so that callers do not swallow it). */
function runGit(cwd: string, args: readonly string[]): string {
  const result = spawnSync('git', [...args], { cwd, encoding: 'utf8', env: scrubGitEnv(process.env) });
  if (result.status !== 0) {
    const command = `git ${args.join(' ')}`;
    const detail = (result.stderr || '').trim();
    throw new Error(say(`${command} が失敗した: ${detail}`, `${command} failed: ${detail}`));
  }
  return result.stdout;
}

/** The checks always run with the repository root as cwd. */
function cwd(): string {
  return process.cwd();
}

/** Drop the entries that are in the index but not in the working tree.
 *
 *  `git ls-files` reads **the index, not the working tree**. A file deleted without going through
 *  `git rm` / `git mv` (by a script or `mv`) stays in the index, so as it is, a check
 *  would see it as "existing". Moreover, the `git commit -- <path>` form runs pre-commit
 *  without updating the index, so the deletion stays invisible to the check to the end.
 *
 *  The predicate is replaceable so that unit tests can verify it without deleting real files. */
function existingOnly(files: readonly string[], exists: (p: string) => boolean = fs.existsSync): string[] {
  return files.filter(f => exists(f));
}

/** Tracked files that match pattern (repository-relative paths).
 *  Without pattern, all tracked files. Files missing from the working tree are excluded (→ `existingOnly`). */
export function lsFiles(patterns: readonly string[] = []): string[] {
  return existingOnly(
    runGit(cwd(), ['ls-files', ...patterns])
      .split('\n')
      .filter(f => f !== ''),
  );
}
