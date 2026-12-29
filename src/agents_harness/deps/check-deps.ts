/**
 * Detect imports that are not declared in package.json (phantom dependencies; `harness deps`).
 *
 * The decision logic is in phantomDeps.ts (the target of the unit tests). This file does only the I/O.
 * The `--help` text of this checker is msg!("deps.help") in `crates/agents-harness/src/node_checks/help.rs`.
 */
import fs from 'fs';
import { builtinModules } from 'module';
import { lsFiles } from '../_lib/git';
import { say } from '../_lib/lang';
import { findPhantomDeps, isScannedSource } from './phantomDeps';
import { inRoots, parseFlags } from '../_lib/options';

function sourceFiles(roots: readonly string[]): Map<string, string> {
  const out = new Map<string, string>();
  const keep = inRoots(roots);
  for (const f of lsFiles(['*.ts', '*.tsx', '*.mjs', '*.js'])) {
    if (!isScannedSource(f) || !keep(f)) continue;
    try {
      out.set(f, fs.readFileSync(f, 'utf8'));
    } catch {
      /* skip what cannot be read */
    }
  }
  return out;
}

function main(): number {
  // No package.json = not a target of this check. Say "not applicable" and leave without failing
  // (it may be run directly from outside the language guard).
  if (!fs.existsSync('package.json')) {
    console.log(say('package.json が無いので、check:deps はチェックしません', 'there is no package.json, so check:deps checks nothing'));
    return 0;
  }
  const pkg = JSON.parse(fs.readFileSync('package.json', 'utf8')) as {
    dependencies?: Record<string, string>;
    devDependencies?: Record<string, string>;
  };
  const declared = [...Object.keys(pkg.dependencies ?? {}), ...Object.keys(pkg.devDependencies ?? {})];
  const builtins = new Set([...builtinModules, ...builtinModules.map(m => `node:${m}`)]);

  const flags = parseFlags();
  const phantoms = findPhantomDeps({
    sources: sourceFiles(flags.roots),
    provided: flags.provided,
    declared,
    isBuiltin: name => builtins.has(name) || builtins.has(`node:${name}`),
  });

  if (phantoms.length === 0) {
    console.log(
      say(
        '✓ import しているパッケージはすべて package.json に宣言されています',
        '✓ every imported package is declared in package.json',
      ),
    );
    return 0;
  }
  const count = String(phantoms.length);
  console.error(say(`✗ 宣言されていない import ${count} 件`, `✗ undeclared imports: ${count}`));
  for (const p of phantoms) {
    const shown = p.files.slice(0, 3).join(', ');
    const more = String(p.files.length - 3);
    const rest = p.files.length > 3 ? say(` ほか${more}件`, ` and ${more} more`) : '';
    console.error(`    ${p.name}  ← ${shown}${rest}`);
  }
  console.error(
    say(
      '\npackage.json に直接依存として宣言してください' +
        '（bundler が解決する仮想モジュールなら、--provided <名前> を .config/agent-harness.toml の [node.commands] の deps のコマンドに足す）。',
      '\nDeclare them as direct dependencies in package.json' +
        ' (if it is a virtual module that the bundler resolves, add --provided <name> to the deps command of [node.commands] in .config/agent-harness.toml).',
    ),
  );
  return 1;
}

process.exit(main());
