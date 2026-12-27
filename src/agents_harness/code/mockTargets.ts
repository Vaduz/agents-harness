/** The decision whether the names returned by the factory of `vi.mock('<path>', () => ({ ... }))` **exist** in the target (→ docs/decisions/languages.md#mock-の-factory-が返す名前は相手に実在するか検査する).
 *  I/O is in `src/agents_harness/code/check-mocks.ts`.
 *
 *  Why it is needed: `vi.mock` works by module path. When a split `<name>.ts` → `<name>/<semantic space>.ts`
 *  moves a function to another module, the mock **just stops matching**, and tests usually do not fail.
 *  In one consuming repository, a rollback test that believed it was injecting a failure passed while running the real thing,
 *  and in another test the real thing called docker and failed (it was noticed because it failed). The former is the dangerous side:
 *  only the verification drops out while `npm test` stays green.
 *
 *  All it looks at is "whether the keys returned by the factory are among the target's exports". A key the target does not have is a function
 *  that once existed and has since moved or vanished, and that mock no longer replaces anything.
 *
 *  The form taking `importOriginal` (`async importOriginal => ({ ...actual, x })`) is out of scope, because the returned keys
 *  cannot be known statically (with `...actual`, any name may "exist").
 */
import ts from 'typescript';

/** One `vi.mock`. */
export interface MockFactory {
  file: string;
  line: number;
  /** The import specifier (as written). */
  specifier: string;
  /** The resolved repository-relative path. null if unresolvable (external packages and so on). */
  target: string | null;
  /** The keys returned by the factory. */
  names: string[];
}

/** A mock that returns a name the target does not have. */
export interface StaleMock extends MockFactory {
  target: string;
  missing: string[];
}

/** Import specifier → repository-relative path. */
export type ResolveModule = (specifier: string) => string | null;

/** The factory body (both `() => ({...})` and `() => { return {...} }`). */
function factoryBody(arg: ts.ArrowFunction | ts.FunctionExpression): ts.Expression | undefined {
  let body: ts.Expression | undefined;
  if (ts.isBlock(arg.body)) body = arg.body.statements.find(ts.isReturnStatement)?.expression;
  else body = arg.body;
  while (body !== undefined && ts.isParenthesizedExpression(body)) body = body.expression;
  return body;
}

/** The keys of an object literal. null if even one cannot be decided statically. */
function literalKeys(obj: ts.ObjectLiteralExpression): string[] | null {
  const names: string[] = [];
  for (const prop of obj.properties) {
    // With `...actual`, the keys cannot be known statically.
    if (ts.isSpreadAssignment(prop)) return null;
    // The elements left after removing spreads always have a name (computed keys are dropped here).
    const name = prop.name;
    if (ts.isIdentifier(name) || ts.isStringLiteral(name)) names.push(name.text);
    else return null;
  }
  return names;
}

/** Whether the factory returns a statically readable object. null if unreadable (out of scope). */
function factoryNames(arg: ts.Expression): string[] | null {
  if (!ts.isArrowFunction(arg) && !ts.isFunctionExpression(arg)) return null;
  // The form taking `importOriginal` does not decide the returned keys statically.
  if (arg.parameters.length > 0) return null;
  const body = factoryBody(arg);
  return body !== undefined && ts.isObjectLiteralExpression(body) ? literalKeys(body) : null;
}

/** Pick up `vi.mock` from one file. */
export function collectMockFactories(file: string, text: string, resolve: ResolveModule): MockFactory[] {
  const kind = file.endsWith('.tsx') ? ts.ScriptKind.TSX : ts.ScriptKind.TS;
  const source = ts.createSourceFile(file, text, ts.ScriptTarget.Latest, true, kind);
  const out: MockFactory[] = [];
  const visit = (node: ts.Node): void => {
    if (ts.isCallExpression(node) && isViMock(node.expression) && node.arguments.length >= 2) {
      const spec = node.arguments[0];
      const names = factoryNames(node.arguments[1]);
      if (ts.isStringLiteral(spec) && names !== null) {
        out.push({
          file,
          line: source.getLineAndCharacterOfPosition(node.getStart(source)).line + 1,
          specifier: spec.text,
          target: resolve(spec.text),
          names,
        });
      }
    }
    ts.forEachChild(node, visit);
  };
  visit(source);
  return out;
}

function isViMock(expr: ts.Expression): boolean {
  return (
    ts.isPropertyAccessExpression(expr) &&
    ts.isIdentifier(expr.expression) &&
    expr.expression.text === 'vi' &&
    expr.name.text === 'mock'
  );
}

/** Return all mocks that return names the target does not export.
 *  Targets that cannot be resolved (external packages) are not looked at. */
export function findStaleMocks(
  mocks: readonly MockFactory[],
  exportsByFile: ReadonlyMap<string, ReadonlySet<string>>,
): StaleMock[] {
  const out: StaleMock[] = [];
  for (const m of mocks) {
    if (m.target === null) continue;
    const exported = exportsByFile.get(m.target);
    if (exported === undefined) continue; // Not a scan target (.d.ts and the like)
    const missing = m.names.filter(n => !exported.has(n));
    if (missing.length) out.push({ ...m, target: m.target, missing });
  }
  return out.sort((a, b) => a.file.localeCompare(b.file) || a.line - b.line);
}
