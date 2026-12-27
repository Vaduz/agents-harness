// Tests of phantom dependency detection.
// A net against a recurrence of what actually happened: "imported without a declaration → stopped the moment the provider was removed".
import { describe, expect, it } from 'vitest';
import { findPhantomDeps, importedPackages, isScannedSource, packageNameOf } from '../../src/agents_harness/deps/phantomDeps';

const isBuiltin = (n: string) => ['fs', 'path', 'node:fs', 'node:path'].includes(n);

describe('packageNameOf', () => {
  it('a scoped package is taken as 2 segments', () => {
    expect(packageNameOf('@mui/system', isBuiltin)).toBe('@mui/system');
    expect(packageNameOf('@mui/material/Box', isBuiltin)).toBe('@mui/material');
  });

  it('a subpath import is shortened to the package name', () => {
    expect(packageNameOf('yargs/helpers', isBuiltin)).toBe('yargs');
  });

  it('relative paths, aliases and built-ins are not packages', () => {
    for (const s of ['./x', '../y', '/abs', '@/lib/a', '~/lib/b', 'fs', 'node:path']) {
      expect(packageNameOf(s, isBuiltin)).toBeNull();
    }
  });
});

describe('importedPackages', () => {
  it('picks up from import / from / require, each duplicate once', () => {
    const src = [
      "import Box from '@mui/material/Box';",
      "import { x } from 'yargs';",
      "const y = require('yargs/helpers');",
      "import './local.css';",
    ].join('\n');
    expect(importedPackages(src, isBuiltin).sort()).toEqual(['@mui/material', 'yargs']);
  });

  it('picks up from a multi-line import statement too', () => {
    const src = "import {\n  a,\n  b,\n} from 'yargs';";
    expect(importedPackages(src, isBuiltin)).toEqual(['yargs']);
  });

  it('picks up dynamic imports too', () => {
    expect(importedPackages("const m = await import('yargs');", isBuiltin)).toEqual(['yargs']);
  });

  // Strings in the code were read as import statements, and pre-commit was stopped by specifiers that do not exist.
  it('the contents of string literals in code are not imports', () => {
    const src = "if (line.startsWith('import ') || line.startsWith('export {')) return;";
    expect(importedPackages(src, isBuiltin)).toEqual([]);
  });

  it('examples of import statements assembled as strings are not picked up either', () => {
    const src = "const example = `import x from 'not-a-dep';`;\nconst s = \"import y from 'also-not';\";";
    expect(importedPackages(src, isBuiltin)).toEqual([]);
  });

  it('example imports in comments are not picked up', () => {
    const src = [
      "// 例: import x from 'commented-out';",
      "/* import y from 'block-commented'; */",
      "import z from 'yargs';",
    ].join('\n');
    expect(importedPackages(src, isBuiltin)).toEqual(['yargs']);
  });

  it('quotes inside a regular expression literal do not throw off the scan', () => {
    const src = "const q = /['\"]([^'\"]+)['\"]/g;\nimport x from 'yargs';";
    expect(importedPackages(src, isBuiltin)).toEqual(['yargs']);
  });

  it('from / import method calls are not picked up', () => {
    expect(importedPackages("db.from('articles');", isBuiltin)).toEqual([]);
  });
});

describe('findPhantomDeps', () => {
  const sources = new Map([
    ['web/a.tsx', "import { styled } from '@mui/system';"],
    ['web/b.tsx', "import { styled } from '@mui/system';\nimport Box from '@mui/material';"],
  ]);

  it('reports an undeclared import with the file that references it', () => {
    const out = findPhantomDeps({ sources, declared: ['@mui/material'], isBuiltin });
    expect(out).toEqual([{ name: '@mui/system', files: ['web/a.tsx', 'web/b.tsx'] }]);
  });

  it('a declared one is not reported', () => {
    const out = findPhantomDeps({ sources, declared: ['@mui/material', '@mui/system'], isBuiltin });
    expect(out).toEqual([]);
  });

  it('virtual modules resolved by the bundler are out of scope (server-only vendored by Next and the like)', () => {
    const out = findPhantomDeps({
      sources: new Map([['admin/x.ts', "import 'server-only';\nimport 'client-only';"]]),
      declared: [],
      isBuiltin,
    });
    expect(out).toEqual([]);
  });

  // What the runner bridges is treated the same. No package is installed, so it is not listed as undeclared.
  it('vitest bridged by bun test is out of scope', () => {
    const out = findPhantomDeps({
      sources: new Map([['lib/x.test.ts', "import { describe, it } from 'vitest';"]]),
      declared: [],
      isBuiltin,
    });
    expect(out).toEqual([]);
  });

  // Names added with `--provided` are out of scope. Names not added are reported as before (the pair).
  it('virtual modules added with --provided are out of scope, and names not added are reported', () => {
    const sources = new Map([['web/x.ts', "import 'virtual:routes';\nimport 'virtual:other';"]]);
    expect(
      findPhantomDeps({ sources, declared: [], isBuiltin, provided: ['virtual:routes'] }).map(p => p.name),
    ).toEqual(['virtual:other']);
    expect(findPhantomDeps({ sources, declared: [], isBuiltin }).map(p => p.name)).toEqual([
      'virtual:other',
      'virtual:routes',
    ]);
  });

  it('reproducing the real case: catches the undeclared plugin imported by a settings file', () => {
    const out = findPhantomDeps({
      sources: new Map([['.config/eslint.config.mjs', "import nextPlugin from '@next/eslint-plugin-next';"]]),
      declared: ['eslint', 'eslint-config-next'], // The plugin itself is undeclared (relying on a transitive dependency)
      isBuiltin,
    });
    expect(out.map(p => p.name)).toEqual(['@next/eslint-plugin-next']);
  });
});

describe('isScannedSource', () => {
  it('ordinary sources are scanned', () => {
    expect(isScannedSource('lib/service/writeArticle.ts')).toBe(true);
    // The lesson of the real case is to include settings files among the checked files. They stay included after moving to `.config/`.
    expect(isScannedSource('.config/eslint.config.mjs')).toBe(true);
    expect(isScannedSource('.config/drizzle.config.ts')).toBe(true);
  });

  it('Next generated files are not scanned', () => {
    expect(isScannedSource('web/.next/types/x.ts')).toBe(false);
  });

  it('scratch under tmp/ is not scanned even if tracked', () => {
    expect(isScannedSource('tmp/2026-08-10-en-difficulty/gen.ts')).toBe(false);
    expect(isScannedSource('tmp')).toBe(false);
  });

  it('another directory that merely starts with tmp is scanned (not caught by prefix match)', () => {
    expect(isScannedSource('tmpfiles/x.ts')).toBe(true);
    expect(isScannedSource('lib/tmp/x.ts')).toBe(true);
  });
});
