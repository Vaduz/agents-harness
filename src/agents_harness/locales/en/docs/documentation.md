# Writing documents

The readers are agents. The documents for humans are only `README.md` at the root and the documents it points to, and agents read all other documents.

- The procedure for writing is in `src/agents_harness/skills/doc-maintenance/SKILL.md` (in a derived repository, the one of that repository).
- This document defines the forms and their reasons, and that skill defines the procedure together with the conditions under which it is used.
- The rules of this document apply to both the harness repository and derived repositories. A rule that applies to only one of them, or only to the harness documents, says so.

# AGENTS.md holds only a table of contents

`AGENTS.md` is the entry point of the common instructions and is loaded in every session. Body text placed there takes up context even in a session
that does not use it, and the same rule also gets written in `docs/`, where one copy keeps the old content.

- Do not write instructions in `AGENTS.md`. It holds three things: the title with a statement of what the file is for, `# Contents`, and `# How to write explanations`.
- Only `# How to write explanations` has body text. Rules for writing have to be read before writing.
- Place body text under `docs/`, and divide it into headings that the table of contents can point to.
- Give one heading to one rule.
- Keep the rows of the table of contents to shallow headings. The table is read in every session, so each added row takes up more context.
- A row that points to a harness document points to a `#` heading only. This applies to the table of contents of the harness repository and of a derived repository.
- To find the steps and details under `##` and below, which the table does not list, open the document and read its headings, or run `harness doc-search <words>...`.
- For the documents directly under `[docs] roots`, `[docs] index_heading_depth` decides how deep `harness docs` asks for rows of the table of contents. Set it to 1 to have `#` headings only.
- The default of `roots` does not include the harness documents. Unless a derived repository adds them to `roots`, this depth does not apply to the rows for the harness documents.
- People arrange the rows of the table of contents, and `harness docs` looks only for missing headings.
- Do not generate the table of contents with a program. That creates two places: the one that generates and the one that is generated.

# Write links with the file and the heading

A link to a whole file does not say where the thing is written, so the reader has to search the whole text.

- Add `#` to links to `.md` files.
- External URLs, `mailto:`, and anything other than `.md` are excluded. Sources and settings have no headings.
- When code points to a document, write the path relative to the repository root. A path relative to the referring file breaks every time the comment moves.
- Do not write "that section of that document" in prose. When the heading is renamed, no check finds it.

When a comment in code mentions a document, write the heading after `#`. A heading is not needed when you mention one of the
following entry files, because the mention points to the document as a whole and refers to nothing inside it.

- The table of contents (`[docs] index`).
- The entry point for humans (`README.md` at the root).
- The entry point for Claude (`CLAUDE.md` at the root). It has only the line `@AGENTS.md` and no headings.

Comments and links treat the entry files differently. A link (the form `[text](../../../docs/README.md)`) needs a heading even when it points to
one of these files, because a link promises a destination. The checker holds the list, and settings cannot add to it.

When you write the label of a link in the form `<destination name> / <heading>`, do the following.

- Make the name and the heading match the destination. If the path and the anchor are correct but the label keeps the name of another document, the other checks do not notice it.
- The name is something that identifies the destination uniquely, and is one of the following.
  - The H1 of the destination.
  - A path relative to the repository root (`src/agents_harness/docs/layout.md`).
  - A file name (`README.md`).
  - A skill name (the directory name when pointing to a `SKILL.md`, such as `tmp-workspace`).
  - `ADR NNNN` (when pointing under `docs/adr/`. The number is taken from the file name).
- The heading part is the same text as the heading that the anchor points to.
- Do not shorten the heading. If shortening were allowed, a label naming another heading that shares words would pass.
- This check does not apply to labels that are not in the form `A / B`.
- When the heading itself contains ` / ` (`Turning on / off`), the whole label matches the heading, so it is not checked.

A heading slug is made in the following order. The definition is in `slugify_heading` in crates/agents-harness/src/doc/slug.rs of agents-harness.

1. Change to lower case.
2. Change spaces to `-`.
3. Keep only the characters whose Unicode general category is `L`, `N` or `M`, and `-` and `_`.

# Do not write Issue numbers; point to the decision record

An Issue lives outside the repository. When the repository is published or moved, or Issues are tidied away, only the number remains and the
grounds of a decision can no longer be read.

- Write the symptom, the content, and the reason of a decision in a decision record inside the repository.
- Have comments and documents point to that record instead of a number.
- Each repository decides where its decision records are kept and the form of one entry. What the harness repository has decided is in the documents for developing the harness.
- An ADR records a large decision, and a decision record holds what one Issue held, so the two have separate directories.
- A code comment points with `→ <record directory>/<file>.md#<heading>`, relative to the repository root. A check looks at whether the target exists.
- A document in the same directory as the records uses a link.
- For an Issue of another repository, do not write the number; write the content in one sentence. A number that overlaps with one of your own repository gets mixed up.
- Make the heading of a record a phrase that states the decision.
- Do not rename the heading of a record. A heading named after a function stops matching at each refactoring.

# Terms are defined in terms.md

The words to use when more than one word can name the same thing are defined in terms.md, one of the harness documents (→ [Terms and writing style / Terms](./terms.md#terms)).

- The role prompts and the "How to write explanations" section of `AGENTS.md` point to terms.md instead of copying the words. With the words in two places, one copy keeps the old content.
- The form of an entry in terms.md is at the head of "Terms" in terms.md.
- A derived repository holds its own terms in its own documents. Do not add them to terms.md.

When you decide on a term in the harness repository, do the following.

1. Write the decision in the decision records.
2. Add an entry to "Terms" in terms.md.
3. Create an Issue that replaces the existing wording.

Follow these rules when you add an entry.

- Add one sentence to the end of the decision record that points to the entry in terms.md. The decision records hold the history, and terms.md holds the current list.
- If tracked documents still use the old word, add it to the list under "Writing style" in terms.md instead of making an entry under "Terms". An entry would make `harness terms` stop commits.
- Make an entry of the "Not used" list a phrase long enough not to be contained in a word of another meaning.
- Put an entry of the "Not used" list in inline code. The check does not look inside inline code, so terms.md does not get an error.
- Put only words limited to the harness's meaning in the "also checked in derived repositories" field. Do not put in a word that can have another meaning in a derived repository.

# Do not copy setting values and lists into documents

Copying setting values, thresholds, or lists of keys creates two places to fix, and one copy keeps the old content.

- Do not copy setting values and lists; point to the file that defines them.
- To change a value, edit the code.
- For items that a machine checks, do not write in prose the procedure for what can be fixed with the message of the failed check alone.
- Do not write lists of where to register things or the spelling of anchors. The message of the check shows the target and how to fix it.
- Write the range of choices and the reasons. The message of a check shows only the violation, such as "a table was used", so the range and the reasons cannot be learned from it.

# State the measurement conditions of external tools

When writing about the behavior of a tool outside this repository, such as `git` / `gh` / `bun` / Claude Code / Codex, attach the conditions under
which it was measured. The behavior changes independently of the commits of this repository, and the checks cannot follow it.

- The conditions say "based on what, as of when". Write them both for what you measured yourself and for what you read in official documentation.
- If you measured it yourself, write the version of the tool or the date of the measurement.
- Put the version and the observed result side by side, as in `measured with bun 1.4.2: exit 1 when there are 0 items`.
- For a service that does not state a version (such as calling GitHub through `gh`), write the date.
- If you only read official documentation, write its URL and the date you read it. The page can be rewritten.
- Distinguish what was measured from what was read. Without the distinction, nobody knows what to measure again.
- Do not call something "measured" if it was not.
- Treat behavior that you only read about as not confirmed with the version at hand.
- Do not leave an assertion without conditions. The reader cannot confirm what it is based on, or as of when.
- For what cannot be measured again, do not assert it; write "not confirmed".
- When the version changes and so does the result, keep the old observation next to the new one. The version at which it changed is a clue
  (→ [Language guard and tools / Targeting directories that start with a dot](./languages.md#targeting-directories-that-start-with-a-dot)).

# Fix existing documents that contradict newly written text in the same change

When newly written text and an existing passage cannot both be true, or a reader of only the existing passage would act
against the new text, fix that passage in the same change. The fix is inside the scope of your task even if the Issue does
not name the document. Fix only the contradicting passages, and list the fixed documents and the reasons in the body of the
pull request and in the report (in the report only, in the push flow).

The reason is that someone who writes later may get the new document right and leave the earlier one as it is, and then
what a reader does depends on which one they opened.

Do not fix missing detail, wording, style, or other subjects nearby under this rule.

- Before fixing, find out which side is wrong.
- You can say the new text "describes the implementation correctly" only after comparing it with the code or a measurement. Text written from memory does not count.
- When you cannot decide which is wrong, ask the Organizer (the user when there is none).
- When the implementation is what is wrong, or you notice a stale passage on a subject you did not write about, make it a separate Issue.
- This rule only edits documents, never code.
- Revise a decision record by the rules of that record. When the new text contradicts the decision itself, send it to the Organizer before editing.
- Do not edit files that the harness distributed (the ones `sync` overwrites); report them to the Organizer.
- Tell the Organizer before editing a file that another task holds.

# Allowed markup

The allowed markup is headings (`#` / `##` / `###`), lists, numbered lists, inline code, code blocks, and links.

Do not use tables, ASCII-art directory trees, bold text, or warning icons. They do not help an agent that reads the document, and they consume tokens.

- Make sections with top-level headings (`#`).
- Use `##` / `###` only inside a `#` section, and do not skip levels.
- Start list items with `-`.
- Express hierarchy with nested lists, and make each row of a table one list item.
- Arrows (`→`) are allowed. They are used often as punctuation.
- When a symbol itself is the content, such as a glyph shown in a UI or log output, put it in inline code. The check does not look inside code.
- Add symbols that prose uses as content, such as unit symbols, to `markup_allow_symbols` in `[docs]`.
- Adding to `markup_allow_symbols` lifts only the symbol rule, and the other rules for that file remain. Excluding a whole file removes all markup checks from it.

Only the documents for humans are excluded from the markup check. Their readers are humans, so the reason of saving tokens does not apply.

- `README.md` at the root is the entry point for humans.
- Write an excluded document, with a reason, in `[docs.markup_exempt]` of the settings.
- The README.md of each directory remains a target. The table of contents and documents point to it, and its readers are agents.

Symbols are judged by the Unicode general category and by ranges, not by listing characters one by one.

- `U+2192` (rightwards arrow) passes. It is used as punctuation.
- `U+2713` (check mark), `U+2588` (full block), and emoji are errors.

# The document checks

The four commands have different roles.

- `harness docs` (crates/agents-harness/src/doc/check_docs/ of agents-harness): looks at whether the targets of references exist. It stops a commit.
- `harness markup` (crates/agents-harness/src/doc/check_markup.rs, also of agents-harness): looks at markup. It stops a commit.
- `harness terms` (crates/agents-harness/src/doc/check_terms.rs, also of agents-harness): looks for old terms. It stops a commit. The list of words is defined in the document of the terms
  (→ [Terms are defined in terms.md](./documentation.md#terms-are-defined-in-termsmd)).
- `harness claims` (crates/agents-harness/src/doc/doc_claims.rs, also of agents-harness): periodic review. Only the findings about identifiers stop a commit.

The `--help` of each command defines what it checks. In a derived repository, the commands written in `[git.pre_commit] steps` are the ones that
stop a commit (→ [doctor and checks / Git hooks and steps](./checks.md#git-hooks-and-steps)).

The check of the targets of references (`harness docs`) also looks at the ADR conventions, so that the form defined by `docs/adr/README.md` is not
kept by prose alone.

- The status and the index agree. This includes a status that points to a withdrawn ADR.
- The documents named as referrers have back links to the ADR.
- No two ADRs have the same number.

Besides the ADRs, in a Node.js repository it also looks at whether the command names listed in procedure documents exist in `scripts` of
`package.json`.

Files excluded by `[docs.exempt]` and `[docs.exempt_dirs]` also drop out of these checks of `harness docs`.

- The check of references to documents and of mentioned names in the comments of code and config files.
- The ADR checks (the status, the comparison with the list, and back links from referrers).

For ADRs with another form, such as MADR, what you exclude changes the result as follows.

- Excluding the whole directory of the ADRs also stops the ADR checks.
- Excluding only the file of the list drops only the comparison with the list, and the checks of the ADR bodies remain.

`harness docs` also looks at the places where a document or a comment mentions a name in code. To mention a file and a name, write them in the form
`<file>` の `<name>` (in English, `<name>` in/of `<file>`).

- When the mentioned `.rs` file has no definition of the name, the commit is stopped. A name that has only moved to another file passes the other checks.
- The targets are files of the languages whose form of definition is in a table (now Rust).
- A file that is not in the table and a file that is not tracked are counted as out of scope.
- There is one fix: change the mentioned file name to where the definition is now.
- This check is not part of the periodic review. Only identifiers make the periodic review stop a commit.

C21 of `harness doctor` inspects whether this checker works. The checker defines the judgement.

The targets of the checks are chosen by these rules.

- The targets are all tracked `.md` files minus those in the exclusion tables. With a list that files are added to, a file that someone forgot to add is not checked.
- In a derived repository, the files that the harness distributed are not targets. As targets of references, their existence is looked at.
- The targets are collected with `git ls-files`, so documents in a directory that starts with a dot are also targets.
- Write a reason for an exclusion. An entry with an empty reason does not apply.
- The default of `[docs] roots`, the targets of the table of contents coverage, points to the derived repository's own documents and does not include the harness documents.

# Path references must match exactly

A file path inside backquotes is compared by exact match, relative to the repository root. With suffix matching, which file is meant is not determined.

- Suffix matching can be turned on with `[docs] allow_suffix_match`, which is false by default.
- When the check fails, fix the written side before relaxing the settings.
- Write a path that need not exist in `[docs.path_placeholders]` with a reason. Use this when citing an outside document as a source.
- The existence check applies to the whole source text. A string such as `remediation`, which shows where to go next, loses its destination when the heading is renamed.
- Of the paths and document names in backquotes, a heading after `#` is required only for references in comments in code. A heading cannot be added to a default setting value (such as the file name of the table of contents). The heading of a link to a `.md` file is required separately, by `[docs] require_anchor`.
- When a harness document mentions a file in the package, write it in the form "`<path>`, which is bundled with the harness". A derived repository
  receives the path rewritten into its path at the destination or into the form `agents_harness/…`, so "of agents-harness" after it would name a
  path that the agents-harness repository does not have.

# Write external ADRs with the repository name

A mention with only a number has no file name, so comparing paths does not find it. When a number of another repository remains, the reader
looks for it in their own repository and does not find it.

- Write an external ADR as `<repository name>'s ADR NNNN`. In Japanese, write `<リポジトリ名> の ADR NNNN`.
- The check accepts both forms whatever the language of the settings.
- When listing numbers, do not add `ADR` to the second and later ones.
- This check can be turned off with `[docs] require_adr_qualifier`.
- The check applies only to comments.
- The convention does not apply to displayed strings such as deny messages
  (→ [hooks.md / Repository values of the guard are in the settings](./hooks.md#repository-values-of-the-guard-are-in-the-settings)).

# Only identifiers block a commit in the periodic review

The periodic review (`harness claims`) reports two things that differ in nature. Only the identifier side stops a commit.

- An identifier that is not in the declarations with reasons (`[docs.identifier_placeholders]`) is an error.
- Declare an identifier that may stay (names of other products, OS constants, function names used as examples) with a reason.
- An identifier for which no reason can be written is a leftover of a rename or a removal, so fix the document.
- A declaration with an empty reason is not a declaration. The same holds for the exclusion tables and the other declaration
  tables of `[docs]` (→ [Settings / The [docs] section](./configuration.md#the-docs-section)).
- Claims with numbers do not stop a commit. The source of a number differs for each claim, and comparing them by machine would produce many false positives.

There are two ways to exclude a file from the check, and they exclude different ranges.

- The `[docs.exempt]` family also excludes it from the check of the targets of references.
- The `[docs.claims_exempt]` family excludes it only from this command, for both identifiers and countable claims.
- Write in `[docs.claims_exempt]` documents such as decision records, where old identifiers remain and the link destinations should still exist.

The exit code of `harness claims` depends on the flags as follows.

- It stops a commit unless told otherwise; add `--no-gate` when it should not (→ [doctor and checks / When a check blocks a commit](./checks.md#when-a-check-blocks-a-commit)).
- `--json` is read by machines, so findings leave the exit code at 0, and it reports on stderr that it does not stop anything.
- A named file that cannot be read ends it with 1, also with `--no-gate` and `--json`. A symlink to a directory and a submodule are skipped without being read.

The two outputs are read differently.

- An identifier that is not in the sources is a candidate for fixing. If it is an API name of your own repository, it is a leftover of a rename or a removal, so fix the document.
- Countable claims are things to count again. Count the written numbers yourself.
- The unit words to count are specific to each repository, so the default is empty. When it is empty, the section of countable claims is not printed.

There is one more thing to read periodically. `harness drift` (crates/agents-harness/src/doc/doc_drift.rs of agents-harness) counts, for each section,
the commits that changed the code the section refers to without fixing the document of the section, and lists the sections from the highest count.

- The list does not show that the content is out of date. It ranks how often the content had a chance to go out of date, and is used to decide the order of rereading.
- It does not stop commits.

# When writing examples in documents

A document that explains paths and references can fail the checks because of its own examples.

- Do not use names that look real in examples.
- The angle-bracket form (`<name>.ts`, `<document>#<heading>`) is not checked, so it passes.
- When pointing to a real thing, write it in full, relative to the repository root.
- When a document points to a newly created file, run `git add` first.
  - Paths in backticks are compared with tracked files, so an untracked file is treated as not existing.
  - A Markdown link to an untracked file passes, so a forgotten `git add` goes unnoticed.
