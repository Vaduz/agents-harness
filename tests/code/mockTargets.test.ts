import { describe, expect, it } from 'vitest';
import { collectMockFactories, findStaleMocks, type MockFactory } from '../../src/agents_harness/code/mockTargets';

const resolve = (spec: string): string | null => (spec.startsWith('@/') ? spec.slice(2) + '.ts' : null);
const collect = (text: string): MockFactory[] => collectMockFactories('a.test.ts', text, resolve);

describe('collectMockFactories', () => {
  it('picks up the keys of a factory that returns a static object', () => {
    const mocks = collect(`vi.mock('@/lib/x', () => ({ a: 1, b: () => 2 }));`);
    expect(mocks).toHaveLength(1);
    expect(mocks[0].names).toEqual(['a', 'b']);
    expect(mocks[0].target).toBe('lib/x.ts');
    expect(mocks[0].line).toBe(1);
  });

  it('picks them up from a return in a block body too', () => {
    expect(collect(`vi.mock('@/lib/x', () => { return { a: 1 }; });`)[0].names).toEqual(['a']);
  });

  it('the form taking importOriginal is out of scope (the returned keys are not decided statically)', () => {
    // manageReferenceImage.test.ts in one consuming repository has this form.
    expect(collect(`vi.mock('@/lib/x', async orig => ({ ...(await orig()), a: 1 }));`)).toEqual([]);
  });

  it('a factory containing a spread is out of scope too', () => {
    expect(collect(`vi.mock('@/lib/x', () => ({ ...actual, a: 1 }));`)).toEqual([]);
  });

  it('computed keys are out of scope (the name is not decided statically)', () => {
    expect(collect(`vi.mock('@/lib/x', () => ({ [k]: 1 }));`)).toEqual([]);
  });

  it('a vi.mock without a factory is out of scope', () => {
    expect(collect(`vi.mock('@/lib/x');`)).toEqual([]);
  });

  it('an unresolvable target has target null (external package)', () => {
    expect(collect(`vi.mock('node:fs', () => ({ readFileSync: () => '' }));`)[0].target).toBeNull();
  });

  it('mocks other than vi are not picked up', () => {
    expect(collect(`jest.mock('@/lib/x', () => ({ a: 1 }));`)).toEqual([]);
  });
});

describe('findStaleMocks', () => {
  const mock = (names: string[], target: string | null = 'lib/x.ts'): MockFactory => ({
    file: 'a.test.ts',
    line: 1,
    specifier: '@/lib/x',
    target,
    names,
  });

  it('reports only the names the target does not have', () => {
    const exports = new Map([['lib/x.ts', new Set(['a'])]]);
    expect(findStaleMocks([mock(['a', 'gone'])], exports)[0].missing).toEqual(['gone']);
  });

  it('0 results when all exist', () => {
    const exports = new Map([['lib/x.ts', new Set(['a', 'b'])]]);
    expect(findStaleMocks([mock(['a', 'b'])], exports)).toEqual([]);
  });

  it('unresolvable targets are not looked at', () => {
    expect(findStaleMocks([mock(['whatever'], null)], new Map())).toEqual([]);
  });

  it('files outside the scan are not looked at (there is no export list)', () => {
    expect(findStaleMocks([mock(['whatever'])], new Map())).toEqual([]);
  });

  it('catches the form where a split moved a function to a child', () => {
    // Moved from parent to child while the mock stayed on the parent = it no longer replaces anything.
    const exports = new Map([
      ['lib/vv.ts', new Set(['vvEngine'])],
      ['lib/vv/engine.ts', new Set(['ensureVvEngine'])],
    ]);
    const stale = findStaleMocks([mock(['vvEngine', 'ensureVvEngine'], 'lib/vv.ts')], exports);
    expect(stale[0].missing).toEqual(['ensureVvEngine']);
  });
});
