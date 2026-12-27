/** Read one file and measure **the file size, function length and argument count** (syntax only; no type checker is built).
 *
 *  How it counts (→ docs/decisions/languages.md#typescript-の大きさは同梱の検査器が構文木から測る):
 *   - Lines that are only blank space and comments are excluded. A line that carries even one syntax tree leaf (symbols included) is counted.
 *   - Test files (`isTestFile`) are not measured.
 *   - Functions are declarations, methods, constructors, get / set, function expressions and arrow functions. Declarations without a body (overloads, abstract) are not counted.
 *     The length is the counted lines between the outer `{` and `}` of the body (for an expression body, the expression). Signature lines and lines holding only `{` `}` are not included
 *     (the same counting as Rust clippy's too_many_lines). Lines of nested functions also count toward the outer one.
 *   - Arguments are the number of parameters. The type-only pseudo parameter `this` is not counted. One destructuring counts as one.
 *
 *  Scanning and reporting are in `src/agents_harness/code/check-size.ts`. */
import ts from 'typescript';
import { scriptKindOf } from './exportGraph/scan';

export type SizeKind = 'file_lines' | 'function_lines' | 'arguments';

/** One entry. `name` is empty for a file, and the function name for a function (`<anonymous>` if unnamed). `line` starts at 1. */
export interface SizeFinding {
  path: string;
  kind: SizeKind;
  name: string;
  line: number;
  value: number;
}

/** The narrowing of function entries. null does not narrow (print all). File sizes are always all printed. */
export interface SizeLimits {
  functionLines: number | null;
  maxArguments: number | null;
}

const ANONYMOUS = '<anonymous>';
const TEST_FILE = /\.(test|spec)\.[cm]?[jt]sx?$/;
const TEST_DIRS = new Set(['tests', 'test', '__tests__', 'e2e']);

/** Test files: `.test` / `.spec` before the extension, or under `tests/`, `test/`, `__tests__/` or `e2e/`. */
export function isTestFile(path: string): boolean {
  const parts = path.split('/');
  return TEST_FILE.test(path) || parts.slice(0, -1).some(part => TEST_DIRS.has(part));
}

function isJsDoc(node: ts.Node): boolean {
  return node.kind >= ts.SyntaxKind.FirstJSDocNode && node.kind <= ts.SyntaxKind.LastJSDocNode;
}

/** The range (character positions) covered by leaves. null if empty. JSX text excludes surrounding whitespace (whitespace-only text covers nothing). */
function leafSpan(leaf: ts.Node, sf: ts.SourceFile): [number, number] | null {
  let start = leaf.getStart(sf);
  let end = leaf.end;
  if (leaf.kind === ts.SyntaxKind.JsxText) {
    const text = sf.text.slice(start, end);
    start += text.length - text.trimStart().length;
    end -= text.length - text.trimEnd().length;
  }
  return start < end ? [start, end] : null;
}

/** The ranges covered by syntax tree leaves (symbols included). Character positions and lines (0-based). In source order. */
interface Leaf {
  start: number;
  end: number;
  firstLine: number;
  lastLine: number;
}

function collectLeaves(node: ts.Node, sf: ts.SourceFile, out: Leaf[]): void {
  if (isJsDoc(node)) return;
  const children = node.getChildren(sf);
  if (children.length > 0) {
    for (const child of children) collectLeaves(child, sf, out);
    return;
  }
  const span = leafSpan(node, sf);
  if (span === null) return;
  const [start, end] = span;
  out.push({
    start,
    end,
    firstLine: sf.getLineAndCharacterOfPosition(start).line,
    lastLine: sf.getLineAndCharacterOfPosition(end - 1).line,
  });
}

/** The number of lines carrying leaves within the range [from, to] (the same line once). Leaves are in order, so lines only advance upward. */
function countedLines(leaves: readonly Leaf[], from: number, to: number): number {
  let low = 0;
  let high = leaves.length;
  while (low < high) {
    const mid = (low + high) >> 1;
    if (leaves[mid].start < from) low = mid + 1;
    else high = mid;
  }
  let counted = 0;
  let last = -1;
  for (let i = low; i < leaves.length && leaves[i].end <= to; i++) {
    counted += leaves[i].lastLine - Math.max(leaves[i].firstLine, last + 1) + 1;
    last = Math.max(last, leaves[i].lastLine);
  }
  return counted;
}

type FunctionNode =
  | ts.FunctionDeclaration
  | ts.MethodDeclaration
  | ts.ConstructorDeclaration
  | ts.GetAccessorDeclaration
  | ts.SetAccessorDeclaration
  | ts.FunctionExpression
  | ts.ArrowFunction;

function isFunctionWithBody(node: ts.Node): node is FunctionNode {
  return (
    (ts.isFunctionDeclaration(node) ||
      ts.isMethodDeclaration(node) ||
      ts.isConstructorDeclaration(node) ||
      ts.isGetAccessorDeclaration(node) ||
      ts.isSetAccessorDeclaration(node) ||
      ts.isFunctionExpression(node) ||
      ts.isArrowFunction(node)) &&
    node.body !== undefined
  );
}

function classNameOf(node: ts.Node): string {
  const owner = node.parent;
  return (ts.isClassDeclaration(owner) || ts.isClassExpression(owner)) && owner.name ? `${owner.name.text}.` : '';
}

function memberName(node: ts.Node, name: ts.PropertyName | undefined): string {
  return name === undefined ? ANONYMOUS : `${classNameOf(node)}${name.getText()}`;
}

/** The parent outside, with the parentheses and type annotations that wrap the expression removed. */
function outerParent(node: ts.Node): ts.Node {
  let parent = node.parent;
  while (
    ts.isParenthesizedExpression(parent) ||
    ts.isAsExpression(parent) ||
    ts.isSatisfiesExpression(parent) ||
    ts.isNonNullExpression(parent) ||
    ts.isTypeAssertionExpression(parent)
  ) {
    parent = parent.parent;
  }
  return parent;
}

/** Take the name of a function expression or arrow function from what it is assigned to. Unnamed if nothing is assigned. */
function assignedName(fn: ts.FunctionExpression | ts.ArrowFunction): string {
  const parent = outerParent(fn);
  if (ts.isVariableDeclaration(parent) && ts.isIdentifier(parent.name)) return parent.name.text;
  if (ts.isPropertyAssignment(parent) || ts.isPropertyDeclaration(parent)) return memberName(parent, parent.name);
  if (ts.isExportAssignment(parent)) return 'default';
  if (ts.isBinaryExpression(parent) && parent.operatorToken.kind === ts.SyntaxKind.EqualsToken) {
    return parent.left.getText();
  }
  return ANONYMOUS;
}

function nameOf(fn: FunctionNode): string {
  if (ts.isFunctionDeclaration(fn)) return fn.name?.text ?? 'default';
  if (ts.isConstructorDeclaration(fn)) return `${classNameOf(fn)}constructor`;
  if (ts.isMethodDeclaration(fn) || ts.isGetAccessorDeclaration(fn) || ts.isSetAccessorDeclaration(fn)) {
    return memberName(fn, fn.name);
  }
  return ts.isFunctionExpression(fn) && fn.name ? fn.name.text : assignedName(fn);
}

/** `this` is a pseudo parameter for types only; the caller does not pass it. */
function argumentCount(fn: FunctionNode): number {
  return fn.parameters.filter(param => !(ts.isIdentifier(param.name) && param.name.text === 'this')).length;
}

/** The range of the function body. For a block, between `{` and `}` (lines of the symbols excluded); for an expression, the expression. */
function bodyRange(body: ts.ConciseBody): [number, number] {
  return ts.isBlock(body) ? [body.getStart() + 1, body.end - 1] : [body.getStart(), body.end];
}

function measureFunction(path: string, fn: FunctionNode, sf: ts.SourceFile, leaves: readonly Leaf[], limits: SizeLimits): SizeFinding[] {
  const base = { path, name: nameOf(fn), line: sf.getLineAndCharacterOfPosition(fn.getStart(sf)).line + 1 };
  const out: SizeFinding[] = [];
  const [from, to] = bodyRange(fn.body as ts.ConciseBody);
  const lines = countedLines(leaves, from, to);
  if (limits.functionLines === null || lines > limits.functionLines) {
    out.push({ ...base, kind: 'function_lines', value: lines });
  }
  const args = argumentCount(fn);
  if (limits.maxArguments === null || args > limits.maxArguments) out.push({ ...base, kind: 'arguments', value: args });
  return out;
}

/** The result for one file. A test file yields nothing. */
export function measureSource(path: string, text: string, limits: SizeLimits): SizeFinding[] {
  if (isTestFile(path)) return [];
  const sf = ts.createSourceFile(path, text, ts.ScriptTarget.Latest, true, scriptKindOf(path));
  const leaves: Leaf[] = [];
  collectLeaves(sf, sf, leaves);
  const out: SizeFinding[] = [{ path, kind: 'file_lines', name: '', line: 1, value: countedLines(leaves, 0, text.length) }];
  const visit = (node: ts.Node): void => {
    if (isFunctionWithBody(node)) out.push(...measureFunction(path, node, sf, leaves, limits));
    ts.forEachChild(node, visit);
  };
  visit(sf);
  return out;
}
