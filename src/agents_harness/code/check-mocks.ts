/**
 * Check that the names returned by a `vi.mock` factory exist in the mocked module (`harness mocks`).
 *
 * The decision logic is in `src/agents_harness/code/mockTargets.ts` (the target of the unit tests). The scan and resolution are shared
 * with `check:exports` / `check:cycles` through `src/agents_harness/code/repoScan.ts`. The `--help` text of this checker is
 * msg!("mocks.help") in `crates/agents-harness/src/node_checks/help.rs`.
 */
import fs from 'fs';
import path from 'path';
import { makeResolver, scanAll } from './repoScan';
import { collectMockFactories, findStaleMocks, type MockFactory } from './mockTargets';
import { say } from '../_lib/lang';
import { parseFlags } from '../_lib/options';

function main(): number {
  const root = process.cwd();
  const scans = scanAll(root, parseFlags().roots);
  const exportsByFile = new Map(scans.map(s => [s.file, new Set(s.exports.map(e => e.name))]));
  const resolve = makeResolver(root);
  const mocks: MockFactory[] = [];
  for (const scan of scans) {
    if (!scan.file.endsWith('.test.ts') && !scan.file.endsWith('.test.tsx')) continue;
    const text = fs.readFileSync(path.join(root, scan.file), 'utf8');
    mocks.push(...collectMockFactories(scan.file, text, spec => resolve(spec, scan.file)));
  }
  const stale = findStaleMocks(mocks, exportsByFile);
  if (stale.length === 0) {
    const count = String(mocks.length);
    console.log(
      say(
        `✓ vi.mock の差し替え先はすべて実在します（静的に読める factory ${count} 件）`,
        `✓ every vi.mock replacement target exists (statically readable factories: ${count})`,
      ),
    );
    return 0;
  }
  const count = String(stale.length);
  console.error(
    say(
      `✗ 相手が export していない名前を差し替えている vi.mock ${count} 件`,
      `✗ vi.mock calls that replace names the target does not export: ${count}`,
    ),
  );
  for (const s of stale) console.error(`  ${s.file}:${String(s.line)}  ${s.specifier} → ${s.missing.join(', ')}`);
  console.error(
    say(
      'その名前は移ったか消えたかで、この mock はもう何も差し替えていません' +
        '（mock が無効になってもエラーにならないので、テストは実物を実行して pass します）。' +
        '\n移し先のモジュールを vi.mock し直してください。',
      'The name has moved or been removed, so this mock no longer replaces anything' +
        ' (a mock that takes no effect is not an error, so the test passes while running the real code).' +
        '\nCall vi.mock again for the module the name moved to.',
    ),
  );
  return 1;
}

process.exit(main());
