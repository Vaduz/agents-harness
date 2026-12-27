// Tests of the arguments common to the checkers (--allow, --provided. → docs/decisions/languages.md#派生リポジトリの-node-の検査はコマンドを登録して回し同梱の検査器はフラグで調整する).
import { describe, expect, it } from 'vitest';
import { parseAllow, parseFlags } from '../../src/agents_harness/_lib/options';

describe('parseFlags', () => {
  it('--allow and --provided are repeatable, and both `--name v` and `--name=v` are read', () => {
    const flags = parseFlags([
      '--allow',
      'web/a.ts:handler=設定の文字列から引く',
      '--allow=web/b.ts:run=cron が引く',
      '--provided',
      'virtual-a',
      '--provided=virtual-b',
    ]);
    expect(flags.allow).toEqual(['web/a.ts:handler=設定の文字列から引く', 'web/b.ts:run=cron が引く']);
    expect(flags.provided).toEqual(['virtual-a', 'virtual-b']);
  });

  it('nothing passed means empty (behavior as before)', () => {
    const flags = parseFlags([]);
    expect(flags.allow).toEqual([]);
    expect(flags.provided).toEqual([]);
  });

  it('a trailing --allow without a value is not read', () => {
    expect(parseFlags(['--allow']).allow).toEqual([]);
  });
});

describe('the size limits of parseFlags', () => {
  it('--function-lines and --arguments are read as integers in both `--name v` and `--name=v` (0 is a limit too)', () => {
    expect(parseFlags(['--function-lines', '100', '--arguments=7'])).toMatchObject({ functionLines: 100, maxArguments: 7 });
    expect(parseFlags(['--function-lines=0'])).toMatchObject({ functionLines: 0, maxArguments: null });
  });

  it('absent, non-integer and negative values are null (no narrowing)', () => {
    expect(parseFlags([])).toMatchObject({ functionLines: null, maxArguments: null });
    expect(parseFlags(['--function-lines', 'many', '--arguments=-1'])).toMatchObject({
      functionLines: null,
      maxArguments: null,
    });
  });
});

describe('parseAllow', () => {
  it('<path>:<name>=<reason> with a reason goes into the allow list (the reason may contain = or :)', () => {
    const { allowed, errors } = parseAllow(['web/a.ts:handler=キー a=b を引く: 設定の文字列']);
    expect([...allowed]).toEqual(['web/a.ts:handler']);
    expect(errors).toEqual([]);
  });

  it('entries with no reason, an empty one or the wrong form are returned in errors and not put into the allow list', () => {
    const { allowed, errors } = parseAllow(['web/a.ts:handler', 'web/b.ts:run=', 'web/c.ts=理由', ':x=理由', 'web/d.ts:=理由']);
    expect([...allowed]).toEqual([]);
    expect(errors).toEqual(['web/a.ts:handler', 'web/b.ts:run=', 'web/c.ts=理由', ':x=理由', 'web/d.ts:=理由']);
  });
});
