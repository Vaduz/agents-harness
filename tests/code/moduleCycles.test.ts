import { describe, expect, it } from 'vitest';
import { findParentChildCycles } from '../../src/agents_harness/code/moduleCycles';
import type { SourceScan } from '../../src/agents_harness/code/exportGraph/scan';

const scan = (file: string, targets: [string, string][] = [], wildcards: string[] = []): SourceScan => ({
  file,
  exports: [],
  imports: targets.map(([target, name]) => ({ target, name })),
  wildcards,
});

describe('findParentChildCycles', () => {
  it('one pair when the parent assembles the child and the child references the parent back', () => {
    const cycles = findParentChildCycles([
      scan('web/app/A.tsx', [['web/app/A/body.tsx', 'Body']]),
      scan('web/app/A/body.tsx', [['web/app/A.tsx', 'SHARED']]),
    ]);
    expect(cycles).toEqual([{ parent: 'web/app/A.tsx', child: 'web/app/A/body.tsx', names: ['SHARED'] }]);
  });

  it('no cycle if the parent holds only vocabulary and does not reference the child (a form that really occurred passes)', () => {
    // devWatchView / devServers have this form. A child referencing a type of its parent follows the rule.
    const cycles = findParentChildCycles([
      scan('lib/devtools/devServers.ts'),
      scan('lib/devtools/devServers/tree.ts', [['lib/devtools/devServers.ts', 'ProcInfo']]),
    ]);
    expect(cycles).toEqual([]);
  });

  it('no cycle if the parent only references the child (the child does not reference the parent)', () => {
    const cycles = findParentChildCycles([
      scan('web/app/A.tsx', [['web/app/A/body.tsx', 'Body']]),
      scan('web/app/A/body.tsx'),
    ]);
    expect(cycles).toEqual([]);
  });

  it('imports between siblings are not looked at (only parent and child)', () => {
    const cycles = findParentChildCycles([
      scan('lib/x/a.ts', [['lib/x/b.ts', 'b']]),
      scan('lib/x/b.ts', [['lib/x/a.ts', 'a']]),
    ]);
    expect(cycles).toEqual([]);
  });

  it('grandchildren (further below the child directory) follow the same rule', () => {
    const cycles = findParentChildCycles([
      scan('lib/x/a.ts', [['lib/x/a/deep.ts', 'd']]),
      scan('lib/x/a/deep.ts', [['lib/x/a.ts', 'S']]),
    ]);
    expect(cycles.map(c => c.child)).toEqual(['lib/x/a/deep.ts']);
  });

  it('matches both a .ts parent and a .tsx parent', () => {
    const cycles = findParentChildCycles([
      scan('a/P.ts', [['a/P/c.ts', 'c']]),
      scan('a/P/c.ts', [['a/P.ts', 'S']]),
      scan('b/Q.tsx', [['b/Q/c.tsx', 'c']]),
      scan('b/Q/c.tsx', [['b/Q.tsx', 'S']]),
    ]);
    expect(cycles.map(c => c.parent)).toEqual(['a/P.ts', 'b/Q.tsx']);
  });

  it('the edge of `import * as` (wildcard) counts toward a cycle too', () => {
    const cycles = findParentChildCycles([scan('a/P.ts', [], ['a/P/c.ts']), scan('a/P/c.ts', [], ['a/P.ts'])]);
    expect(cycles).toHaveLength(1);
    // Empty when the names cannot be taken (there is only less to report; the cycle decision does not change).
    expect(cycles[0].names).toEqual([]);
  });

  it('type-only imports count too (the layer direction is the same as for values, and the way of writing does not change the decision)', () => {
    // scan records `import type` as the same edge as an ordinary named import.
    const cycles = findParentChildCycles([
      scan('lib/shared/V.ts', [['lib/shared/V/assemble.ts', 'daysOf']]),
      scan('lib/shared/V/assemble.ts', [['lib/shared/V.ts', 'DayForecast']]),
    ]);
    expect(cycles.map(c => c.names)).toEqual([['DayForecast']]);
  });

  it('a directory with no parent (no `<name>.ts`) is out of scope', () => {
    const cycles = findParentChildCycles([scan('lib/x/a/deep.ts', [['lib/x/a.ts', 'S']])]);
    expect(cycles).toEqual([]);
  });

  it('lists the referenced names without duplicates (which ones to move to the child shows directly)', () => {
    const cycles = findParentChildCycles([
      scan('a/P.tsx', [['a/P/c.tsx', 'C']]),
      scan('a/P/c.tsx', [
        ['a/P.tsx', 'VIEW_W'],
        ['a/P.tsx', 'PAD'],
        ['a/P.tsx', 'VIEW_W'],
      ]),
    ]);
    expect(cycles[0].names).toEqual(['PAD', 'VIEW_W']);
  });
});
