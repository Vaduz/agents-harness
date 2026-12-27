/**
 * The decision "an export that is imported from nowhere" (→ docs/decisions/languages.md#未使用-export-の検査は-import-の辺で見てテストからの利用も数える). I/O is in `src/agents_harness/code/check-exports.ts`.
 *
 * Matching by **plain occurrence** of an identifier falls to "used" when another file has a different symbol of the same name
 * (that was the limit of the removed scan script unused-exports, whose count was a lower bound). This one looks
 * only at import edges: there is one rule, "an export must be imported from another file", and
 * tests count as users too (compatible with the decision to keep test-only exports).
 *
 * The contents are split by semantic space under `exportGraph/`:
 *   - `src/agents_harness/code/exportGraph/scan.ts` — reads one file and produces the export and import edges (syntax only)
 *   - `src/agents_harness/code/exportGraph/conventions.ts` — the table of exports that frameworks call by name
 *   - `src/agents_harness/code/exportGraph/unused.ts` — folds the edges into a graph and produces the exports not referenced from outside
 *
 * This file holds only the explanation. Users import the child files directly.
 */
