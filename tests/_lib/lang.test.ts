import { readdirSync, readFileSync } from 'node:fs';
import { join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';
import ts from 'typescript';
import { describe, expect, it } from 'vitest';
import { isEnglish } from '../../src/agents_harness/_lib/lang';

/** The pairs of checker messages (→ docs/decisions/i18n.md#bun-で起動する検査器の---help-は実行ファイルが表示の言語で出す).
 *
 *  Checker messages are held as say(Japanese, English) pairs (_lib/lang.ts). The executable's messages have a self-check for missing
 *  and stale translations (crates/agents-harness/src/i18n/audit.rs), but it does not reach TypeScript messages, so only the shape of the
 *  pairs is checked here. A stale translation (the Japanese fixed and the English not) cannot be seen. The `--help` descriptions are
 *  msg! originals of the executable (crates/agents-harness/src/node_checks/help.rs), translated in locales/en/help.toml, and its self-check looks at them. */

const PACKAGE = fileURLToPath(new URL('../../src/agents_harness/', import.meta.url));
/** The places of the .ts files that are bundled and launched with bun (PLACES in crates/agents-harness/src/node_checks.rs). */
const PLACES = ['code', 'deps', '_lib'];
/** Japanese characters (hiragana, katakana, kanji, and full-width punctuation and parentheses). */
const JAPANESE = /[　-ヿ㐀-鿿＀-￯]/;

function tsFiles(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap(entry => {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) return tsFiles(path);
    return entry.name.endsWith('.ts') ? [path] : [];
  });
}

function isSay(node: ts.Node): node is ts.CallExpression {
  return ts.isCallExpression(node) && ts.isIdentifier(node.expression) && node.expression.text === 'say';
}

/** The position of the say() argument that contains `node` (-1 if outside say()). */
function sayArgumentOf(node: ts.Node): number {
  for (let child = node, parent = node.parent; parent !== undefined; child = parent, parent = parent.parent) {
    if (isSay(parent)) return parent.arguments.indexOf(child as ts.Expression);
  }
  return -1;
}

/** The expressions inserted into a message (the `${…}` of templates, and the non-string terms joined with +). Order does not matter. */
function insertions(node: ts.Expression): string[] {
  if (ts.isParenthesizedExpression(node)) return insertions(node.expression);
  if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) return [];
  if (ts.isTemplateExpression(node)) return node.templateSpans.map(span => span.expression.getText());
  if (ts.isBinaryExpression(node) && node.operatorToken.kind === ts.SyntaxKind.PlusToken) {
    return [...insertions(node.left), ...insertions(node.right)];
  }
  return [node.getText()];
}

/** String fragments (including those between the `${…}` of templates). */
function isStringPiece(node: ts.Node): node is ts.LiteralLikeNode {
  return (
    ts.isStringLiteral(node) ||
    ts.isNoSubstitutionTemplateLiteral(node) ||
    ts.isTemplateHead(node) ||
    ts.isTemplateMiddle(node) ||
    ts.isTemplateTail(node)
  );
}

/** Gaps in message pairs. Japanese strings are allowed only inside the first argument of say(), say() takes two arguments, the second
 *  argument (English) contains no Japanese, and both insert the same expressions. */
function pairProblems(file: string, text: string): string[] {
  const source = ts.createSourceFile(file, text, ts.ScriptTarget.Latest, true);
  const problems: string[] = [];
  const at = (node: ts.Node) => `${file}:${String(source.getLineAndCharacterOfPosition(node.getStart()).line + 1)}`;
  const visit = (node: ts.Node): void => {
    if (isSay(node)) {
      const [ja, en] = node.arguments;
      if (node.arguments.length !== 2) problems.push(`${at(node)}: say() does not take 2 arguments`);
      else if (insertions(ja).sort().join('\n') !== insertions(en).sort().join('\n')) {
        problems.push(`${at(node)}: the Japanese and English of say() insert different expressions`);
      }
    }
    if (isStringPiece(node) && JAPANESE.test(node.text)) {
      const position = sayArgumentOf(node);
      if (position === 1) problems.push(`${at(node)}: the English message of say() contains Japanese`);
      else if (position !== 0) problems.push(`${at(node)}: Japanese text outside the first argument of say()`);
    }
    ts.forEachChild(node, visit);
  };
  visit(source);
  return problems;
}

describe('message pairs', () => {
  it('passing case: Japanese and English pairs (including concatenation and insertion)', () => {
    expect(pairProblems('a.ts', "say(`件数 ${n}`, `count: ${n}`);")).toEqual([]);
    expect(pairProblems('a.ts', "say('一行目' + '\\n二行目（' + x + '）', 'line 1' + `\\nline 2 (${x})`);")).toEqual([]);
    expect(pairProblems('a.ts', "// 注釈の日本語は数えない\nconsole.log('ok');")).toEqual([]);
  });

  it('failing case: Japanese outside say(), Japanese on the English side, missing argument, different insertions', () => {
    expect(pairProblems('a.ts', "console.log('日本語だけ');")).toEqual([
      'a.ts:1: Japanese text outside the first argument of say()',
    ]);
    expect(pairProblems('a.ts', "say('日本語', '日本語のまま');")).toEqual(['a.ts:1: the English message of say() contains Japanese']);
    expect(pairProblems('a.ts', "say('日本語');")).toEqual(['a.ts:1: say() does not take 2 arguments']);
    expect(pairProblems('a.ts', 'say(`件数 ${n}`, `count: ${m}`);')).toEqual([
      'a.ts:1: the Japanese and English of say() insert different expressions',
    ]);
  });

  it('every message of the bundled checkers is paired', () => {
    const files = PLACES.flatMap(place => tsFiles(join(PACKAGE, place)));
    expect(files.length).toBeGreaterThan(0);
    const problems = files.flatMap(path => pairProblems(relative(PACKAGE, path), readFileSync(path, 'utf8')));
    expect(problems).toEqual([]);
  });
});

describe('isEnglish (how the display language is decided)', () => {
  // The same order as the executable's language decision (decide in crates/agents-harness/src/i18n/language.rs); no settings are read.
  const cases: [string, Record<string, string>, boolean][] = [
    ['ハーネス固有の変数が en', { AGENTS_HARNESS_LANG: 'en', LANG: 'ja_JP.UTF-8' }, true],
    ['ハーネス固有の変数がロケールより先', { AGENTS_HARNESS_LANG: 'ja', LC_ALL: 'en_US.UTF-8' }, false],
    ['対応していない値は無いものとする', { AGENTS_HARNESS_LANG: 'xx', LANG: 'ja_JP.UTF-8' }, false],
    ['空でない最初の 1 つだけを見る', { LC_ALL: '', LC_MESSAGES: '', LANG: 'ja_JP.UTF-8' }, false],
    ['LC_MESSAGES が LANG より先', { LC_MESSAGES: 'ja_JP.UTF-8', LANG: 'en_US.UTF-8' }, false],
    ['LC_ALL が en', { LC_ALL: 'en_US.UTF-8', LANG: 'ja_JP.UTF-8' }, true],
    // The default is English. A value that names no language and an unsupported language fall to the default without going down to later variables.
    ['言語を示さなければ下へ降りない', { LC_ALL: 'C', LANG: 'ja_JP.UTF-8' }, true],
    ['対応していない言語のロケールは既定', { LC_ALL: 'fr_FR.UTF-8', LANG: 'ja_JP.UTF-8' }, true],
    ['C だけなら既定', { LANG: 'C.UTF-8' }, true],
    ['何も無ければ既定', {}, true],
  ];
  for (const [name, env, want] of cases) {
    it(name, () => {
      expect(isEnglish(env)).toBe(want);
    });
  }
});
