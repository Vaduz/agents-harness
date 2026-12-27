import { describe, expect, it } from 'vitest';
import { isFrameworkExport } from '../../src/agents_harness/code/exportGraph/conventions';
import { scanSource, type ResolveModule, type SourceScan } from '../../src/agents_harness/code/exportGraph/scan';
import { exportKind, findUnusedExports, tally } from '../../src/agents_harness/code/exportGraph/unused';

/** The resolution rules belong to check-exports.ts (tsconfig paths). Here a stub that only reads
 *  `./x` as `<dir>/x.ts` is passed. */
const resolverFor =
  (file: string): ResolveModule =>
  spec => {
    if (!spec.startsWith('.')) return null; // external package
    const dir = file.includes('/') ? file.slice(0, file.lastIndexOf('/')) : '';
    const rel = spec.replace(/^\.\//, '');
    return `${dir === '' ? '' : `${dir}/`}${rel}.ts`;
  };

const scan = (file: string, text: string): SourceScan => scanSource(file, text, resolverFor(file));

describe('scanSource', () => {
  it('picks up the exports attached to declarations by kind', () => {
    const s = scan(
      'lib/a.ts',
      'export const x = 1;\nexport function f() {}\nexport interface I {}\nexport type T = 1;\n',
    );
    expect(s.exports.map(e => [e.name, e.decl, e.line])).toEqual([
      ['x', 'const', 1],
      ['f', 'function', 2],
      ['I', 'interface', 3],
      ['T', 'type', 4],
    ]);
  });

  it('a named import counts by the original name (the `as` is stripped)', () => {
    const s = scan('lib/b.ts', "import { x as y } from './a';\nimport def from './a';\n");
    expect(s.imports).toEqual([
      { target: 'lib/a.ts', name: 'x' },
      { target: 'lib/a.ts', name: 'default' },
    ]);
  });

  it('`import * as` is treated as using all exports of the target', () => {
    expect(scan('lib/b.ts', "import * as all from './a';\n").wildcards).toEqual(['lib/a.ts']);
  });

  it('a re-export produces two things: "uses the source" and "this line itself is an export"', () => {
    const s = scan('lib/barrel.ts', "export { x } from './a';\n");
    expect(s.imports).toEqual([{ target: 'lib/a.ts', name: 'x' }]);
    expect(s.exports).toEqual([{ name: 'x', file: 'lib/barrel.ts', line: 1, decl: 'export-from' }]);
  });

  it('a destructured dynamic import picks up the names; anything else is a wildcard', () => {
    const s = scan('lib/c.ts', "const { x, y: z } = await import('./a');\nvoid import('./d');\n");
    expect(s.imports).toEqual([
      { target: 'lib/a.ts', name: 'x' },
      { target: 'lib/a.ts', name: 'y' },
    ]);
    expect(s.wildcards).toEqual(['lib/d.ts']);
  });

  // Reading a `.ts` as TSX silently drops what follows `<T>(x) => x` (measured: cli/_devWatchActions.ts).
  it('does not drop the statements after an arrow function with type arguments in .ts', () => {
    const s = scan('lib/d.ts', 'const id = <T,>(x: T) => x;\nvoid id;\nexport const after = 1;\n');
    expect(s.exports.map(e => e.name)).toEqual(['after']);
  });

  it('.tsx is read as JSX', () => {
    const s = scan('web/app/_components/E.tsx', 'const el = <div />;\nvoid el;\nexport const after = 1;\n');
    expect(s.exports.map(e => e.name)).toEqual(['after']);
  });
});

describe('findUnusedExports', () => {
  it('only exports not imported from another file are listed', () => {
    const scans = [
      scan('lib/a.ts', 'export const used = 1;\nexport const dead = 2;\n'),
      scan('lib/b.ts', "import { used } from './a';\nvoid used;\n"),
    ];
    expect(findUnusedExports(scans).map(e => e.name)).toEqual(['dead']);
  });

  it('tests count as users (test-only exports are kept)', () => {
    const scans = [
      scan('lib/a.ts', 'export const onlyTested = 1;\n'),
      scan('lib/a.test.ts', "import { onlyTested } from './a';\nvoid onlyTested;\n"),
    ];
    expect(findUnusedExports(scans)).toEqual([]);
  });

  it('the exports of tests themselves are not looked at', () => {
    expect(findUnusedExports([scan('lib/a.test.ts', 'export const helper = 1;\n')])).toEqual([]);
  });

  it('lists a re-export that nobody takes from the barrel', () => {
    const scans = [
      scan('lib/a.ts', 'export const x = 1;\n'),
      scan('lib/barrel.ts', "export { x } from './a';\n"),
      scan('lib/c.ts', "import { x } from './a';\nvoid x;\n"),
    ];
    expect(findUnusedExports(scans).map(e => `${e.file}:${e.name}`)).toEqual(['lib/barrel.ts:x']);
  });

  it('all exports of a file referenced by wildcard are "used"', () => {
    const scans = [
      scan('lib/a.ts', 'export const x = 1;\nexport const y = 2;\n'),
      scan('lib/b.ts', "import * as all from './a';\nvoid all;\n"),
    ];
    expect(findUnusedExports(scans)).toEqual([]);
  });

  it('an export referenced from `.mjs` is not unused', () => {
    const scans = [
      scan('lib/a.ts', 'export const x = 1;\n'),
      scanSource('scripts/z.mjs', "import { x } from '../lib/a.ts';\n", () => 'lib/a.ts'),
    ];
    expect(findUnusedExports(scans)).toEqual([]);
  });

  it('the exports of `.mjs` itself are not counted (by default only .ts / .tsx)', () => {
    expect(findUnusedExports([scanSource('scripts/z.mjs', 'export const x = 1;\n', () => null)])).toEqual([]);
  });

  it('an export allowed by name is not listed', () => {
    const scans = [scan('lib/a.ts', 'export const byString = 1;\n')];
    expect(findUnusedExports(scans, { allow: new Set(['lib/a.ts:byString']) })).toEqual([]);
  });

  it('values and types are separated', () => {
    const scans = [scan('lib/a.ts', 'export const v = 1;\nexport interface T {}\n')];
    expect(findUnusedExports(scans).map(e => e.kind)).toEqual(['value', 'type']);
  });
});

const NEXT = { nextDirs: ['web', 'admin'] };
const PAGES = { pagesFunctionsDir: 'functions' };

describe('isFrameworkExport', () => {
  it('Next.js convention exports are allowed only under web / admin', () => {
    expect(isFrameworkExport('web/app/[date]/page.tsx', 'generateStaticParams', NEXT)).toBe(true);
    expect(isFrameworkExport('admin/app/api/x/route.ts', 'GET', NEXT)).toBe(true);
    // Without the places, nothing matches (the default hard-codes none).
    expect(isFrameworkExport('web/app/[date]/page.tsx', 'generateStaticParams')).toBe(false);
    expect(isFrameworkExport('lib/shared/x.ts', 'generateStaticParams', NEXT)).toBe(false);
  });

  it('the onRequest* of Cloudflare Pages Functions are allowed only under functions/', () => {
    expect(isFrameworkExport('functions/api/geo.ts', 'onRequestGet', PAGES)).toBe(true);
    expect(isFrameworkExport('functions/api/geo.ts', 'onRequest', PAGES)).toBe(true);
    expect(isFrameworkExport('lib/shared/x.ts', 'onRequestGet', PAGES)).toBe(false);
  });

  it('the register of instrumentation is allowed', () => {
    expect(isFrameworkExport('admin/instrumentation.ts', 'register')).toBe(true);
    expect(isFrameworkExport('lib/shared/x.ts', 'register')).toBe(false);
  });

  it('the default of convention files and settings files is allowed', () => {
    expect(isFrameworkExport('web/app/layout.tsx', 'default')).toBe(true);
    expect(isFrameworkExport('web/proxy.ts', 'default')).toBe(true);
    expect(isFrameworkExport('vitest.config.ts', 'default')).toBe(true);
    expect(isFrameworkExport('admin/app/components/row/ValueRenderer.tsx', 'default')).toBe(false);
  });
});

describe('exportKind', () => {
  it('values, types and unknown kinds are separated', () => {
    expect(exportKind('const')).toBe('value');
    expect(exportKind('function')).toBe('value');
    expect(exportKind('class')).toBe('value');
    expect(exportKind('default')).toBe('value');
    expect(exportKind('interface')).toBe('type');
    expect(exportKind('type')).toBe('type');
    // Syntax alone does not decide whether `export { a }` and `export { a } from './b'` are values or types.
    expect(exportKind('export{}')).toBe('unknown');
    expect(exportKind('export-from')).toBe('unknown');
  });
});

describe('tally', () => {
  it('counted from the largest', () => {
    const scans = [scan('lib/a.ts', 'export const x = 1;\nexport const y = 2;\nexport interface T {}\n')];
    expect(tally(findUnusedExports(scans), e => e.decl)).toEqual([
      ['const', 2],
      ['interface', 1],
    ]);
  });
});
