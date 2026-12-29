/**
 * Detect exports that are imported from nowhere (`harness exports`).
 *
 * The decision logic is in the children of `src/agents_harness/code/exportGraph.ts` (the target of the unit tests), and the scan is in
 * `src/agents_harness/code/repoScan.ts`. The `--help` text of this checker is msg!("exports.help") in
 * `crates/agents-harness/src/node_checks/help.rs`.
 */
import { scanAll } from './repoScan';
import { findUnusedExports, tally, type UnusedExport } from './exportGraph/unused';
import { say } from '../_lib/lang';
import { parseAllow, parseFlags } from '../_lib/options';

function areaOf(e: UnusedExport): string {
  return e.file.split('/').slice(0, 2).join('/');
}

function report(unused: UnusedExport[], values: UnusedExport[]): void {
  const types = unused.filter(e => e.kind === 'type');
  const unknown = unused.length - values.length - types.length;
  const [all, value, type, other] = [unused.length, values.length, types.length, unknown].map(String);
  console.log(
    say(
      `外から import されていない export ${all} 件（値 ${value} / 型 ${type} / 種別不明 ${other}）`,
      `exports not imported from outside: ${all} (values ${value} / types ${type} / unknown kind ${other})`,
    ),
  );
  console.log(
    say('  種別: ', '  kinds: ') +
      tally(unused, e => e.decl)
        .map(([k, n]) => `${k}=${String(n)}`)
        .join(' '),
  );
  console.log(
    say('  領域: ', '  areas: ') +
      tally(unused, areaOf)
        .map(([k, n]) => `${k}=${String(n)}`)
        .join(' '),
  );
  console.log(
    say(
      '型は構造が一致すれば渡せるので、import されないことがある（Deps や props の型）。エラーにするのは値の export だけ。',
      'A type can be passed by its structure, so it may never be imported (Deps or props types). Only value exports fail the check.',
    ),
  );
  if (parseFlags().list) for (const e of unused) console.log(`  ${e.file}:${String(e.line)}  ${e.name} [${e.decl}]`);
  else console.log(say('1 件ずつ見るには --list。', 'Use --list to see them one by one.'));
}

function main(): number {
  const flags = parseFlags();
  // The only allow list is `--allow`. No baseline table is made (it becomes a permanent lump) = only what "a machine cannot see as an edge" goes here, and always with a reason.
  const { allowed, errors } = parseAllow(flags.allow);
  if (errors.length > 0) {
    console.error(
      say(
        `✗ --allow は <パス>:<名前>=<理由> の形で書いてください（理由が要ります）: ${errors.join(', ')}`,
        `✗ write --allow as <path>:<name>=<reason> (a reason is required): ${errors.join(', ')}`,
      ),
    );
    return 2;
  }
  const unused = findUnusedExports(scanAll(process.cwd(), flags.roots), {
    allow: allowed,
    frameworkDirs: { nextDirs: flags.nextDirs, pagesFunctionsDir: flags.pagesFunctionsDir },
  });
  const values = unused.filter(e => e.kind === 'value');
  if (unused.length === 0) {
    console.log(say('✓ すべての export が他のファイルから import されています', '✓ every export is imported from another file'));
    return 0;
  }
  report(unused, values);
  if (values.length === 0) return 0;
  if (flags.noFail) return 0;
  const count = String(values.length);
  console.error(
    say(
      `✗ 値の export ${count} 件が他のどのファイルからも import されていません`,
      `✗ value exports not imported from any other file: ${count}`,
    ),
  );
  console.error(
    say(
      'そのファイルの中だけで使うなら `export` を外してください' +
        '（どこからも呼ばれていなければ no-unused-vars が報告します）。' +
        '\nフレームワークが名前で呼ぶ export なら --next-dirs・--pages-functions-dir を、文字列で参照される名前なら' +
        ' --allow <パス>:<名前>=<理由> を、.config/agent-harness.toml の [node.commands] の exports のコマンドに足してください。',
      'If it is used only inside that file, remove `export`' +
        ' (if nothing calls it, no-unused-vars reports it).' +
        '\nIf the framework calls it by name, add --next-dirs or --pages-functions-dir; if the name is looked up through a string,' +
        ' add --allow <path>:<name>=<reason>. Put them in the exports command of [node.commands] in .config/agent-harness.toml.',
    ),
  );
  return 1;
}

process.exit(main());
