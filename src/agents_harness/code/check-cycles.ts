/**
 * Detect bidirectional imports between a parent `<name>.ts` and a child `<name>/<semantic space>.ts` (`harness cycles`).
 *
 * The decision logic is in `src/agents_harness/code/moduleCycles.ts` (the target of the unit tests; why it blocks is there too).
 * This file only calls the scan and reports. The `--help` text of this checker is msg!("cycles.help") in
 * `crates/agents-harness/src/node_checks/help.rs`.
 */
import { scanAll } from './repoScan';
import { findParentChildCycles } from './moduleCycles';
import { say } from '../_lib/lang';
import { parseFlags } from '../_lib/options';

function main(): number {
  const flags = parseFlags();
  const cycles = findParentChildCycles(scanAll(process.cwd(), flags.roots));
  if (cycles.length === 0) {
    console.log(say('✓ 親と子の双方向 import はありません', '✓ no two-way imports between a parent and its child'));
    return 0;
  }
  const count = String(cycles.length);
  console.error(say(`✗ 親⇄子の循環 import ${count} ペア`, `✗ circular imports between a parent and its child: ${count}`));
  for (const c of cycles) console.error(`  ${c.parent} ⇄ ${c.child}  (${c.names.join(', ')})`);
  console.error(
    say(
      '親が子を組み立てているとき、子は親を import できません' +
        '\n両方が使うものは親ではなく子（`<名前>/<意味空間>.ts`）に置き、親はそこから import してください。' +
        '\n再エクスポートで中継しないでください（barrel は禁止）。使う側は子を直接 import します。',
      'When a parent assembles its child, the child cannot import the parent back.' +
        '\nPut parts that both use in the child (`<name>/<semantic area>.ts`), not in the parent, and import them from there.' +
        '\nDo not hide them behind re-exports (no barrels). Code that uses them imports the child directly.',
    ),
  );
  return 1;
}

process.exit(main());
