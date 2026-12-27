// The table of cases for how size is measured (→ docs/decisions/languages.md#typescript-の大きさは同梱の検査器が構文木から測る).
import { describe, expect, it } from 'vitest';
import { isTestFile, measureSource, type SizeFinding, type SizeLimits } from '../../src/agents_harness/code/sizeMeasure';

const ALL: SizeLimits = { functionLines: null, maxArguments: null };

const fileLines = (path: string, text: string): number | undefined =>
  measureSource(path, text, ALL).find(f => f.kind === 'file_lines')?.value;

const functions = (text: string, limits: SizeLimits = ALL, path = 'lib/a.ts'): SizeFinding[] =>
  measureSource(path, text, limits).filter(f => f.kind !== 'file_lines');

const lengthOf = (text: string): number | undefined => functions(text).find(f => f.kind === 'function_lines')?.value;
const argsOf = (text: string): number | undefined => functions(text).find(f => f.kind === 'arguments')?.value;

/** A function whose body has n lines (one statement per line). */
const bodyOf = (n: number): string => Array.from({ length: n }, (_, i) => `  const v${String(i)} = ${String(i)};`).join('\n');

describe('isTestFile', () => {
  it('files with a .test. or .spec. extension, and under tests/, test/ or __tests__/, are test files', () => {
    for (const path of [
      'lib/a.test.ts',
      'web/B.spec.tsx',
      'lib/a.test.mts',
      'tests/a.ts',
      'web/tests/fixtures/data.ts',
      'src/test/helper.ts',
      'lib/__tests__/a.ts',
      'web/e2e/specs/helpers.ts',
      'e2e/playwright.config.ts',
    ]) {
      expect(isTestFile(path), path).toBe(true);
    }
  });

  it('a file that merely contains test in its name or along its path is not a test file', () => {
    for (const path of ['lib/testing.ts', 'lib/contest.ts', 'lib/a.tests.ts', 'lib/latest/a.ts', 'lib/test.ts', 'testsuite/a.ts', 'lib/e2eHelper.ts', 'lib/e2e.ts', 'web/e2e-utils/a.ts']) {
      expect(isTestFile(path), path).toBe(false);
    }
  });
});

describe('file_lines', () => {
  it('lines of only blank space and lines of only comments (line, block, JSDoc) are not counted', () => {
    const text = [
      '/** 先頭の説明',
      ' *  2 行目',
      ' */',
      '',
      '// 行コメント',
      'const a = 1;',
      '',
      '/* ブロック */',
      'const b = 2;',
      '',
    ].join('\n');
    expect(fileLines('lib/a.ts', text)).toBe(2);
  });

  it('lines with a comment after code, or a block comment before or after code, are counted (the pair)', () => {
    expect(fileLines('lib/a.ts', 'const a = 1; // 後ろのコメント\n')).toBe(1);
    expect(fileLines('lib/a.ts', '/* 前 */ const a = 1;\n')).toBe(1);
    expect(fileLines('lib/a.ts', '// だけ\n')).toBe(0);
  });

  it('lines with only a closing brace are counted too', () => {
    expect(fileLines('lib/a.ts', 'function f() {\n  return 1;\n}\n')).toBe(3);
  });

  it('in a multi-line string (template), the empty lines inside are counted too', () => {
    expect(fileLines('lib/a.ts', 'const a = `x\n\n// y\n`;\n')).toBe(4);
  });

  it('lines of JSX text that are only a line break are not counted; lines with content are', () => {
    const text = ['const a = (', '  <div>', '    text', '', '  </div>', ');', ''].join('\n');
    expect(fileLines('web/A.tsx', text)).toBe(5);
  });

  it('// inside JSX text is not dropped as a comment', () => {
    expect(fileLines('web/A.tsx', 'const a = <a>http://x</a>;\n')).toBe(1);
  });

  it('one entry for every counted file regardless of the limit (line is 1, name is empty)', () => {
    const found = measureSource('lib/a.ts', 'export const a = 1;\n', { functionLines: 0, maxArguments: 0 });
    expect(found).toEqual([{ path: 'lib/a.ts', kind: 'file_lines', name: '', line: 1, value: 1 }]);
  });

  it('a test file yields nothing (paired with the body)', () => {
    expect(measureSource('lib/a.test.ts', 'function f(a: number) {\n  return a;\n}\n', ALL)).toEqual([]);
    expect(measureSource('tests/a.ts', 'const a = 1;\n', ALL)).toEqual([]);
    expect(fileLines('lib/a.ts', 'const a = 1;\n')).toBe(1);
  });
});

describe('function_lines', () => {
  it('counts the code lines between the outer { and } of the body, without the signature and closing brace lines', () => {
    expect(lengthOf(`function f(\n  a: number,\n  b: number,\n) {\n${bodyOf(3)}\n}\n`)).toBe(3);
  });

  it('empty lines and comment lines in the body are not counted (the pair)', () => {
    expect(lengthOf('function f() {\n  // 説明\n\n  const a = 1;\n  /* 注 */\n}\n')).toBe(1);
    expect(lengthOf('function f() {\n  const a = 1; // 注\n}\n')).toBe(1);
  });

  it('code on the same line as { or } is counted', () => {
    expect(lengthOf('function f(x: number) { const y = x;\n  return y; }\n')).toBe(2);
  });

  it('lines of nested functions count toward both the outer and the inner one', () => {
    const found = functions(`function outer() {\n  const inner = () => {\n${bodyOf(2)}\n  };\n  return inner;\n}\n`);
    const lengths = found.filter(f => f.kind === 'function_lines').map(f => [f.name, f.value]);
    expect(lengths).toEqual([
      ['outer', 5],
      ['inner', 2],
    ]);
  });

  it('only what exceeds the limit is listed; exactly the limit is not', () => {
    const text = `function f() {\n${bodyOf(3)}\n}\n`;
    expect(functions(text, { functionLines: 2, maxArguments: null }).map(f => f.value)).toEqual([3, 0]);
    expect(functions(text, { functionLines: 3, maxArguments: null }).map(f => f.kind)).toEqual(['arguments']);
  });

  it('declarations, methods, constructors, get / set, function expressions and arrow functions are counted', () => {
    const text = [
      'function decl() {',
      '  return 1;',
      '}',
      'class K {',
      '  constructor() {',
      '    this.a = 1;',
      '  }',
      '  method() {',
      '    return 1;',
      '  }',
      '  get g() {',
      '    return 1;',
      '  }',
      '  set g(v: number) {',
      '    this.a = v;',
      '  }',
      '  a = 0;',
      '}',
      'const fe = function () {',
      '  return 1;',
      '};',
      'const arrow = () => {',
      '  return 1;',
      '};',
      '',
    ].join('\n');
    const found = functions(text).filter(f => f.kind === 'function_lines');
    expect(found.map(f => f.name)).toEqual(['decl', 'K.constructor', 'K.method', 'K.g', 'K.g', 'fe', 'arrow']);
    expect(found.map(f => f.line)).toEqual([1, 5, 8, 11, 14, 19, 22]);
    expect(found.every(f => f.value === 1)).toBe(true);
  });

  it('declarations without a body (overloads, abstract, interface methods) are not counted', () => {
    const text = [
      'function f(a: string): void;',
      'function f(a: number): void;',
      'function f(a: string | number): void {',
      '  return;',
      '}',
      'abstract class A {',
      '  abstract m(a: number): void;',
      '}',
      'interface I {',
      '  m(a: number): void;',
      '}',
      '',
    ].join('\n');
    expect(functions(text).filter(f => f.kind === 'arguments').map(f => f.value)).toEqual([1]);
  });

  it('an arrow function with an expression body counts the lines of the expression', () => {
    expect(lengthOf('const f = (a: number) => a + 1;\n')).toBe(1);
    expect(lengthOf('const f = (a: number) =>\n  Object.entries({\n    a,\n  });\n')).toBe(3);
  });

  it('in a body that is a multi-line string, the empty lines inside are counted too', () => {
    expect(lengthOf('const f = () => {\n  return `a\n\nb`;\n};\n')).toBe(3);
  });
});

describe('arguments', () => {
  it('counts the parameters. One destructuring is one, and the this pseudo parameter is not counted (the pair)', () => {
    expect(argsOf('function f(a: number, b: number, c: number) {}\n')).toBe(3);
    expect(argsOf('function f({ a, b, c }: P, [d, e]: Q) {}\n')).toBe(2);
    expect(argsOf('function f(this: Window, a: number) {}\n')).toBe(1);
    expect(argsOf('function f(...rest: number[]) {}\n')).toBe(1);
    expect(argsOf('function f() {}\n')).toBe(0);
  });

  it('methods, constructors and arrow functions are counted too', () => {
    const text = 'class K {\n  constructor(a: A, b: B) {}\n  m(a: A) {}\n}\nconst f = (a: A, b: B, c: C) => a;\n';
    const found = functions(text).filter(f => f.kind === 'arguments');
    expect(found.map(f => [f.name, f.value])).toEqual([
      ['K.constructor', 2],
      ['K.m', 1],
      ['f', 3],
    ]);
  });

  it('only what exceeds the limit is listed; exactly the limit is not', () => {
    const text = 'function f(a: A, b: B, c: C) {}\n';
    expect(functions(text, { functionLines: null, maxArguments: 2 }).filter(f => f.kind === 'arguments')).toHaveLength(1);
    expect(functions(text, { functionLines: null, maxArguments: 3 }).filter(f => f.kind === 'arguments')).toHaveLength(0);
  });
});

describe('function names', () => {
  const names = (text: string): string[] => functions(text).filter(f => f.kind === 'arguments').map(f => f.name);

  it('taken from the assignment target (variable, object property, class field, assignment expression, default export)', () => {
    expect(names('const a = () => 1;\n')).toEqual(['a']);
    expect(names('const a = (() => 1) as Fn;\n')).toEqual(['a']);
    expect(names('const o = { p: () => 1, m() { return 1; } };\n')).toEqual(['p', 'm']);
    expect(names('class K {\n  f = () => 1;\n}\n')).toEqual(['K.f']);
    expect(names('exports.x = function () { return 1; };\n')).toEqual(['exports.x']);
    expect(names('export default () => 1;\n')).toEqual(['default']);
    expect(names('export default function () { return 1; }\n')).toEqual(['default']);
  });

  it('a function expression with its own name uses it', () => {
    expect(names('const a = function inner() { return 1; };\n')).toEqual(['inner']);
  });

  it('an unnamed function passed as an argument is <anonymous>', () => {
    expect(names('items.map(x => x);\n')).toEqual(['<anonymous>']);
    expect(names('const [a] = [() => 1];\n')).toEqual(['<anonymous>']);
  });

  it('the line of a declaration (starting at 1) is the head of the declaration, not including the preceding comment', () => {
    const found = functions('// 説明\n\n/** 説明 */\nfunction f(a: A) {}\n');
    expect(found.map(f => f.line)).toEqual([4, 4]);
  });
});

describe('syntax per extension', () => {
  it('the type assertion <T>x in .ts is read as a syntax different from .tsx (the statements after it are not dropped)', () => {
    const text = 'const a = <number>1;\nfunction f(a: number) {\n  return a;\n}\n';
    expect(fileLines('lib/a.ts', text)).toBe(4);
    expect(functions(text).map(f => f.name)).toEqual(['f', 'f']);
  });
});
