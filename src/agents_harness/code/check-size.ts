/**
 * Measure the file size, function length and argument count of TypeScript files and print them as JSON.
 *
 *  harness size        # the language-independent subcommand runs this checker in a TypeScript clone
 *
 * Arguments (in a derived repository, type them through the entry point `.agents/harness/bin/bootstrap`):
 *   --roots a,b            directories to scan (default: all tracked files)
 *   --function-lines N     print only functions longer than N (all if absent)
 *   --arguments N          print only those with more than N arguments (all if absent)
 *
 * Standard output is one JSON array and nothing else (diagnostics go to standard error). Each element has path, kind, name, line and value.
 * kind is file_lines (one entry for every counted file, regardless of the limit), function_lines or arguments.
 * Exits 0 whatever the count. The caller decides whether a limit is exceeded.
 *
 * The decision logic is in `src/agents_harness/code/sizeMeasure.ts` (the target of the unit tests; the counting rules are there too).
 * This file only calls the scan and prints.
 */
import fs from 'fs';
import path from 'path';
import { targetFiles } from './repoScan';
import { measureSource, type SizeFinding } from './sizeMeasure';
import { inRoots, parseFlags } from '../_lib/options';

const SOURCES = ['*.ts', '*.tsx', '*.mts', '*.cts'];

function main(): number {
  const flags = parseFlags();
  const limits = { functionLines: flags.functionLines, maxArguments: flags.maxArguments };
  const root = process.cwd();
  const findings: SizeFinding[] = [];
  for (const file of targetFiles(SOURCES).filter(inRoots(flags.roots)).sort()) {
    findings.push(...measureSource(file, fs.readFileSync(path.join(root, file), 'utf8'), limits));
  }
  console.log(JSON.stringify(findings));
  return 0;
}

process.exit(main());
