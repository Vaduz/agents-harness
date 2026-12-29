# Writing documents

The readers are agents. The documents for humans are `README.md` at the root and the documents it points to, and
agents read all other documents.

In the harness repository, the documents it points to are `docs/install.md`, `docs/upgrade.md`, `docs/dashboard.md`,
`docs/commands.md`, `docs/doctor.md`, `CONTRIBUTING.md`, and `SECURITY.md`, plus the Japanese `README.ja.md` and the
English translations under `docs/en/`.

The procedure for writing is in `src/agents_harness/skills/doc-maintenance/SKILL.md` (in a derived repository, the one
of that repository). This document holds the forms and their reasons, and that skill holds the procedure together
with the conditions under which it is used.

# AGENTS.md holds only a table of contents

`AGENTS.md` is the entry point of the common instructions and is loaded in every session. Body text placed there takes
up context even for instructions that the session does not use.

Also, when a rule can be written both in `AGENTS.md` and in `docs/`, it gets written in both, and one copy keeps the
old content.

- Do not write instructions in `AGENTS.md`. It holds three things: the title and its position, `# 目次` (the table of
  contents), and `# 説明の書き方` (how to write explanations).
- Only `# 説明の書き方` has body text. Rules for writing have to be read before writing.
- Place body text under `docs/`, and divide it into headings that the table of contents can point to. Give one heading
  to one rule.
- Keep the rows of the table of contents to shallow headings. The table is read in every session, so each added row
  takes up more context. Rows for the harness documents point to `#` headings only. To find the steps and details under
  `##` and below, open the document and read its headings, or run `harness doc-search <words>...`.
- How deep the machine asks for rows for your own documents is decided by `[docs] index_heading_depth`. Set it to 1
  to have `#` headings only.
- People arrange the table of contents, and a machine checks only its coverage. Do not generate it by machine, because
  that creates two places: the one that generates and the one that is generated.

# Write links with the file and the heading

A link to a whole file does not say where the thing is written, so the reader has to search the whole text.
When a heading is required, the writer also decides which section is meant before writing.

- Add `#` to links to `.md` files. External URLs, `mailto:`, and anything other than `.md` are excluded. Sources and
  settings have no headings.
- When code points to a document, write the path relative to the repository root. A path relative to the referring
  file breaks every time the comment moves.
- Do not write "that section of that document" in prose. It cannot follow renames.

A mention of one of the following entry files does not require `#`, because it points to the document as a whole and
cites nothing inside it.

- The table of contents (`[docs] index`).
- The entry for humans (`README.md` at the root).
- The entry for Claude (`CLAUDE.md` at the root). It has only the line `@AGENTS.md` and no headings.

A link (the form `[text](../../../docs/README.md)`) requires a heading even to an entry file, because a link promises a
destination. The checker holds the list of entry files, and settings cannot add to it. Anyone can claim "this is a
mention, not a citation" for any reference, so the exception is fixed to a small number.

The sources and documents bundled with the harness do not name headings of documents that a derived repository writes
itself. These are documents whose content is rewritten after they are copied, such as `AGENTS.md`, `README.md`, and
`docs/directories.md`.

- The reference breaks in a derived repository without that heading. Only the harness can fix it, and the exclusion
  tables do not apply to the checks that scan sources.
- Entry files can be named without a heading.
- To point to a file that is not an entry file, do not name it; describe the content in words.

Links from the documents delivered by the harness (under `docs/`) point only to documents in the same location.
Paths to things outside that location do not match in a derived repository, so name them instead of linking.

- Things outside that location are skills, the hook README, the tool README, and the documents of the derived
  repository.
- Call a skill by its skill name. Call a README by what it is the README of, such as "the hook README" or "the tool
  README". To point to a section, put the heading text in quotation marks.
- In body text, write a command that starts a tool in the form `harness <subcommand>`. Write the bootstrap path only in
  examples inside code blocks.
- The checks do not follow a rename of a heading, so name a heading outside that location only when it is what the
  reader opens next.

When you write a label in the form `<destination name> / <heading>`, make the name and the heading match the
destination. If the path and the anchor are correct but the label keeps the name of another document, the other checks
do not notice it. This happens when documents are split or renamed.

The name is something that identifies the destination uniquely, and is one of the following.

- The H1 of the destination.
- A path relative to the repository root (`src/agents_harness/docs/layout.md`).
- A file name (`README.md`).
- A skill name (the directory name when pointing to a `SKILL.md`, such as `tmp-workspace`).
- `ADR NNNN` (when pointing under `docs/adr/`. The number is taken from the file name).

The heading part is the same text as the heading that the anchor points to. Do not shorten it. If shortening were
allowed, a label naming another heading that shares words would pass.

This check does not apply to labels that are not in the form `A / B`. When the heading itself contains ` / `
(`Behavior on / off also goes in the settings`), the whole label matches the heading, so it is not checked.

# Do not write Issue numbers; point to the decision record

An Issue lives outside the repository. When the repository is published or moved, or Issues are tidied away, only the
number remains and the grounds of a decision can no longer be read.

Write the symptom, the content, and the reason of a decision in a decision record inside the repository, and have
comments and documents point to that record instead of a number.

Each repository decides where its decision records live. An ADR records a large decision, and a decision record holds
what one Issue held, so the two have separate places.

- A code comment points with `→ <record location>/<file>.md#<heading>`, relative to the repository root. A check looks
  at whether the target exists.
- A document in the same location as the records uses a link.
- The documents, translations, seeds, role prompts, and bootstrap that the harness delivers do not use a link. The
  decision records are not delivered, so a link would break in a derived repository.
- In a delivered file, explain the content of the decision in words.
- To name a record in a delivered file, write the repository name and the heading text of the record as they are. Name
  one only when it is what the reader opens next.
- For an Issue of another repository, do not write the number; write the content in one sentence. A number that
  overlaps with one of your own repository gets mixed up.
- Make the heading of a record a phrase that states the decision, and do not rename it. A heading named after a
  function stops matching at each refactoring.

Each repository decides the location and the form of one entry. How the harness repository decides them is in the
documents for developing the harness.

# Keep the source of the terms in terms.md

The words to use when more than one word can name the same thing are held by one file, terms.md, in the harness
documents (→ [Terms and writing style / Terms](./terms.md#terms)). The role prompts and the "How to write
explanations" section of `AGENTS.md` point to terms.md instead of copying the words.

With the words in two places, one copy keeps the old content.

- When you decide on a term, write the decision in the decision records, add an entry to "Terms" in terms.md, and
  create an Issue that replaces the existing wording.
- Add one sentence to the end of the decision record that points to the entry in terms.md. The decision records hold
  the history, and terms.md holds the current list.
- The form of an entry is at the head of "Terms" in terms.md.
- If tracked documents still use the old word, an entry would make `harness terms` stop commits, so add the word to the list under "Writing style" in terms.md instead of making an entry.
- Make a word that is not used a phrase long enough not to be contained in a word of another meaning.
- Put a word that is not used in inline code. The check does not look inside inline code, so terms.md does not fail
  the check.
- Put only words limited to the harness's meaning in the "also checked in derived repositories" field. Do not put in a
  word that can have another meaning in a derived repository.
- A derived repository holds its own terms in its own documents. Do not add them to terms.md.

# Do not copy setting values and lists into documents

Copying setting values, thresholds, or lists of keys creates two places to fix, and one copy keeps the old content.
Point to the authoritative file. To change a value, edit the code.

Do not write in prose the procedures for items that a machine checks, either. Leave out what can be fixed with the
message of the failed check alone.

- Do not write lists of where to register things or the spelling of anchors. The message of the failure shows the
  target and how to fix it.
- Write the range of choices and the reasons. The message of a check shows only the violation, such as "a table was
  used", so the range and the reasons cannot be learned from it.

# Attach the measurement conditions to the behavior of external tools

When writing about the behavior of a tool outside this repository, such as `git` / `gh` / `bun` / Claude Code / Codex,
attach the conditions under which it was measured.

The conditions say "based on what, as of when", both for what you measured yourself and for what you read in official
documentation.

A value inside the repository has an authoritative file to point to. An outside tool has nothing to point to, and it
changes independently of the commits of this repository, so the checks cannot follow it.

- If you measured it yourself, write the version of the tool or the date of the measurement.
- Put the version and the observed result side by side, as in `measured with bun 1.4.2: exit 1 when there are 0 items`.
- For a service that does not state a version (such as calling GitHub through `gh`), write the date.
- If you only read official documentation, write its URL and the date you read it. The page can be rewritten.
- Distinguish what was measured from what was read. Do not call something "measured" if it was not. Without the
  distinction, nobody knows what to measure again.
- Treat behavior that you only read about as not confirmed with the version at hand.
- Do not leave an assertion without conditions. The reader cannot confirm what it is based on, or as of when.
- For what cannot be measured again, do not assert it; write "not confirmed".
- When the version changes and so does the result, keep the old observation next to the new one. The version at which
  it changed is a clue
  (→ [Locations of bundled items / Some tools skip directories that start with a dot](./layout.md#some-tools-skip-directories-that-start-with-a-dot)).

# Fix existing documents that contradict newly written text in the same change

When newly written text and an existing passage cannot both be true, or a reader of only the existing passage would act
against the new text, fix that passage in the same change. The fix is inside the scope of your task even if the Issue does
not name the document. Fix only the contradicting passages, and list the fixed documents and the reasons in the body of the
pull request and in the report (in the report only, in the push flow).

The reason is that someone who writes later may get the new document right and leave the earlier one as it is, and then
what a reader does depends on which one they opened.

Do not fix missing detail, wording, style, or other subjects nearby under this rule.

- Before fixing, find out which side is wrong. You can say the new text "describes the implementation correctly" only
  after checking it against the code or a measurement. Text written from memory does not count. When you cannot decide,
  ask the Organizer (the user when there is none).
- When the implementation is what is wrong, or you notice a stale passage on a subject you did not write about, make it
  a separate Issue. This rule only edits documents, never code.
- Revise a decision record by the rules of that record. When the new text contradicts the decision itself, send it to
  the Organizer before editing.
- Do not edit files that the harness delivered (the ones `sync` overwrites); report them to the Organizer.
- Tell the Organizer before editing a file that another task holds.

# Only 6 kinds of markup are allowed

The allowed markup is headings (`#` / `##` / `###`), lists, numbered lists, inline code, code blocks, and links.

Tables, ASCII-art directory trees, bold text, and warning icons do not help an agent that reads the document, and they
consume tokens. There is no guarantee that the meaning of ASCII art can be recovered from its lines and arrows. Bold
text on many places does not work as emphasis.

- The authoritative source for the names of the blocking rules is `RULES` in
  crates/agents-harness/src/doc/check_markup.rs of agents-harness. For the body of their decisions it is the directory
  of the same name, crates/agents-harness/src/doc/check_markup/.
- Make sections with top-level headings (`#`). Use `##` / `###` only inside a `#` section, and do not skip levels.
- Start list items with `-`. Express hierarchy with nested lists, and make each row of a table one list item.
- Arrows (`→`) are allowed. They are used often as punctuation.
- When a symbol itself is the content, such as a glyph shown in a UI or log output, put it in inline code. The check
  does not look inside code.
- Add symbols that prose uses as content, such as unit symbols, to `markup_allow_symbols` in `[docs]`. Only the symbol
  rule is lifted, and the other rules for that file remain. Excluding a whole file removes all markup checks from it.

Only the documents for humans are excluded from the markup check. Their readers are humans, so the reason of saving
tokens does not apply.

- `README.md` at the root is the entry point for humans.
- In the harness repository, the documents it points to are also excluded: `docs/install.md`, `docs/upgrade.md`,
  `docs/dashboard.md`, `docs/commands.md`, `docs/doctor.md`, `CONTRIBUTING.md`, and `SECURITY.md`, as well as
  `README.ja.md` and the translations under `docs/en/`.
- Write an excluded document, with a reason, in `[docs.markup_exempt]` of the settings.
- The README.md of each directory remains a target. The table of contents and documents point to it, and its readers
  are agents.

# Define symbols by Unicode category

The set of symbols is defined by the Unicode general category, not by listing characters one by one. A list misses
each new symbol.

Characters whose category is `So` (other symbol) are rejected, and what `So` does not cover is added as ranges
(`SYMBOL_RE` and `SYMBOL_RANGES` in crates/agents-harness/src/doc/check_markup/line.rs of agents-harness).

- `U+2192` (rightwards arrow) is `Sm`, so it passes. It is used as punctuation.
- `U+2713` (check mark), `U+2588` (full block), and emoji are `So`, so they are rejected.
- Some geometric shapes are `Sm` (such as `U+25FB`) and are not covered by `So`. They are added as ranges.
- Emoji newer than the Unicode tables of the checker (set by the version of the regex crate) are `Cn` (unassigned).
  They are also added as ranges.
- `U+FE0F` (variation selector-16) is `Mn`, so it is named and rejected (`VARIATION_SELECTOR_16` in the same file).

Heading slugs also look at the category of each character and keep `L` / `N` / `M`
(`slugify_heading` in crates/agents-harness/src/doc/slug.rs of agents-harness).

# There are 4 document checks

The four have different roles.

- `harness docs` (crates/agents-harness/src/doc/check_docs/ of agents-harness): existence of references. It blocks a
  commit.
- `harness markup` (crates/agents-harness/src/doc/check_markup.rs, also of agents-harness): markup. It blocks a commit.
- `harness terms` (crates/agents-harness/src/doc/check_terms.rs, also of agents-harness): old terms. It blocks a commit.
  The list of words is the source of the terms
  (→ [Keep the source of the terms in terms.md](./documentation.md#keep-the-source-of-the-terms-in-termsmd)).
- `harness claims` (crates/agents-harness/src/doc/doc_claims.rs, also of agents-harness): periodic review. Only the
  identifier side blocks a commit.

The description of each tool (`--help`) is authoritative for what it checks. The four share
crates/agents-harness/src/doc/common.rs for reading the settings and for the set of target documents. They do not share
decisions, because a fix for one tool would then change the results of all four.

The check of the existence of references (`harness docs`) also checks the ADR conventions, so that the form defined by
`docs/adr/README.md` is not kept by prose alone.

- The status and the index agree. This includes a status that points to a withdrawn ADR.
- The documents named as referrers have back links to the ADR.

Besides the ADRs, it also checks that the command names listed in procedure documents exist in `scripts` of
`package.json` (inside the language guard).

Files excluded by `[docs.exempt]` and `[docs.exempt_dirs]` also drop out of these checks of `harness docs`.

- The check of references to documents and of named names in the comments of code and config files.
- The ADR checks (the status, the match with the list, and back links from referrers).

For a location of ADRs with another form, such as MADR, excluding the whole location also stops the ADR checks.
Excluding only the file of the list drops only the match with the list, and the checks of the ADR bodies remain.

`harness docs` also checks the naming of names in code. Documents and comments name a name in the form `<file>` の
`<name>` (in English, `<name>` in/of `<file>`).

- When the named `.rs` file has no definition of the name, the commit is stopped. A name that has only moved to another
  file passes the other checks.
- The targets are files of the languages whose shape of definition is in a table (now Rust). A file that is not in the
  table and a file that is not tracked are counted as out of scope.
- There is one fix: change the naming to where the definition is now. This check is not in the periodic review, where
  only identifiers block a commit.

C21 of doctor checks whether this checker works. The decisions belong to the checker.

The targets of the checks are all tracked `.md` files minus the exclusion tables. With a list that files are added to,
a file that someone forgot to add is not checked. An exclusion needs a reason and cannot be added without one.

The targets are collected with `git ls-files`, so documents in a location that starts with a dot
(`.agents/harness/docs/`) are also targets.

For the harness documents, `roots` in `[docs]` of the harness repository's settings (`.config/agent-harness.toml`)
checks the coverage of the table of contents. The default `roots` points to the derived repository's own documents and
does not include the harness documents.

# Matching is exact by default

A file path inside backquotes is matched exactly, relative to the repository root. With suffix matching, which file is
meant is not determined. Suffix matching can be turned on with `[docs] allow_suffix_match`, which is false by default.

When the check fails, fix the written side before relaxing the settings.

Write a path that need not exist in `[docs.path_placeholders]` with a reason. Use this when citing an outside document
as a source.

The existence check applies to the whole source text, and anchors are required only in comments. A heading cannot be
added to a default setting value (such as the file name of the table of contents).

A string such as `remediation`, which shows where to go next, loses its destination when the heading is renamed.

# Write external ADRs with the repository name

A mention with only a number has no file name, so matching of paths does not find it. When a number of another
repository remains, the reader looks for it in their own repository and does not find it.

- Write an external ADR as `<repository name>'s ADR NNNN`. In Japanese, write `<リポジトリ名> の ADR NNNN`.
- The check accepts both forms whatever the language of the settings.
- When listing numbers, do not add `ADR` to the second and later ones.
- This check can be turned off with `[docs] require_adr_qualifier`.

The check applies only to comments. The convention does not apply to displayed strings such as deny messages
(→ [hooks.md / Do not write repository-specific values back into deny messages](./hooks.md#do-not-write-repository-specific-values-back-into-deny-messages)).

# Of the periodic review, only identifiers block a commit

The periodic review (`harness claims`) reports two things that differ in nature. Only the identifier side blocks a
commit.

- Leftover identifiers block a commit. Their number is limited, and a reason can be written for those that may stay
  (names of other products, OS constants, function names used as examples).
- An identifier that is not in the declarations with reasons (`[docs.identifier_placeholders]`) fails. One for which no
  reason can be written is a leftover, so fix the document.
- A declaration with an empty reason is not a declaration. The same holds for `[docs.exempt]` and
  `[docs.path_placeholders]`.
- Claims with numbers do not block. The source of a number differs for each claim, and matching them by machine would
  produce many false positives.

There are two ways to exclude a file, and they exclude different ranges.

- The `[docs.exempt]` family also excludes it from the check of the existence of references.
- The `[docs.claims_exempt]` family excludes it only from this tool, for both identifiers and countable claims.
- Write in `[docs.claims_exempt]` documents such as decision records, where old identifiers remain and the link
  destinations should still exist.

Blocking is the default, and `--no-gate` is added when it should not block. With a form that blocks only when a flag
is added, a forgotten flag means the check does not work
(→ [The approach to checks / Whether to block](./checks.md#whether-to-block)).

`--json` is read by machines, so findings leave the exit code at 0, and it reports on stderr that it does not block. A named file that cannot be read ends it with 1.

The two outputs are read differently.

- An identifier that is not in the sources is a candidate for fixing. If it is an API name of your own repository, it
  is a leftover, so fix the document.
- Countable claims are things to count again. Count the written numbers yourself.

The unit words to count are specific to each repository, so the default is empty. When it is empty, the section of
countable claims is not shown.

`harness drift` (crates/agents-harness/src/doc/doc_drift.rs of agents-harness) is also read periodically. It counts, for each section, the commits
that changed the code the section refers to without fixing the document of the section, and lists the sections from
the highest count.

The list does not show that the content is out of date. It ranks how often the content had a chance to go out of date,
and is used to decide the order of rereading. It does not block commits.

- Look at counts, not rates. If documents are fixed in separate commits, the rate is 100%.
- ADRs are not included. They record decisions, so the number of code changes leads to no fix.
- Sections that refer to more paths rank higher. They also have a wider range that can stop matching, so this is
  acceptable.
- The history before a file was renamed is also counted (`git log --follow`). Otherwise the ranking of a moved
  document is wrong.

# When writing examples in documents

A document that explains paths and references can fail the checks because of its own examples.

Do not use names that look real in examples. The angle-bracket form (`<name>.ts`, `<document>#<heading>`) is not
checked, so it passes. When pointing to a real thing, write it in full, relative to the repository root.

When a document points to a newly created file, run `git add` first. The existence of references is matched against
tracked files, so an untracked file is treated as not existing.

# Translations are kept in pairs with the sections of the original

A file with a translation has Japanese as the original and English as the translation. These are the targets.

- The delivered files that contain text (documents, role prompts, skills, and package.fragment.json).
- The comments of the tool declaration harness-tools.toml and of the git hook.
- The seeds of the template.

A derived repository receives the translation in the language of `[language] repository` in the settings if there is
one, and the original otherwise
(→ [Filling in the settings / The display language is decided by the environment and the settings](./configuration.md#the-display-language-is-decided-by-the-environment-and-the-settings)).

The comments that are not translated are those of the bootstrap (its comments are in English, and its messages have
both languages) and of the wiring, which has none.

- Place translations under `src/agents_harness/locales/<language>/`, at the same relative path as the original.
- Fix a document from the original. Do not fix only the translation first.
- These files must have a translation: every `.md` file in the delivery list, package.fragment.json,
  harness-tools.toml, the git hook (`githooks/pre-commit`), and the seeds of the template whose original contains
  Japanese.
- When adding a `.md` file to a delivered location, or a seed that contains Japanese, place its translation in the same
  commit and add it to the table with `translations <path of the original>`.
- A translation that is not `.md` (package.fragment.json) has no headings, so the whole file is one section, held in
  the table as one row with empty slugs.
- In JSON, keep the part outside `_comment` (scripts and devDependencies) the same as the original.
- harness-tools.toml and the git hook take the same form: keep the lines outside comments (tool versions, command
  lines, the shebang) the same as the original. Change a version or a command in both the original and the translation.

Translations of the seeds of the template (the `.seed` files under `src/agents_harness/template/`) take this form.

- Place them under `src/agents_harness/locales/<language>/template/` with the same names.
- Divide a Markdown seed into sections by headings. Write its links with the paths of the clone of a derived repository
  (they point to the delivered locations and to other seeds; when the destination has a translation, use its slug).
- Treat other seeds as one section for the whole file, and translate only the comments and the value parts of lines
  that contain Japanese.
- Keep the number of lines outside comments, and the key and command parts, the same as the original. Only the
  `repository` line of `[language]` in the settings has the value of that language.
- After adding or fixing a translation of a seed, run `git add` and then `template-ledger` to update the version column
  of the ledger too.

The identifier of a section is only `<path>#<heading>` of the original.

- Write code comments, `{ref:…}` in messages, and the introduction methods of checks with the slug of the original. Do
  not write the slug of a translation.
- The table maps them to the slug of the translation when a translation is delivered and when a reference is drawn.
- Write links in a translation in a form that resolves in a clone of the harness repository. Point to the translation
  and its slug if the destination has one, and to the original and its slug if not. On delivery they are rewritten to
  point to the same document at the delivered location.

The table is `src/agents_harness/locales/<language>/sections.toml`. For each heading of a translated file it holds, in
heading order, the slugs of the original and the translation and the hashes of the sections.

- The headings of the original and the translation are paired by position, so keep their order and levels the same.
- Do not write the table by hand; the development subcommand `translations` writes it. When adding a translated file,
  run `translations <path of the original>`.
- After fixing a section of the original, fix the section of the translation, run `translations`, and put the diff of
  the table in the same commit.
- Run it also when the translation needs no fix, as with a typo. The sections where only the original changed are
  listed, so you can confirm that the translation needs no fix.

`translations --check` (the docs lane of the harness's own checks, which also runs for commits of documents only) stops
a commit in the following cases. On a list that does not block, an old translation would go unnoticed
(→ [The approach to checks / A non-blocking list has no automatic reader](./checks.md#a-non-blocking-list-has-no-automatic-reader)).

- A section of the original or the translation differs from the table.
- The order of headings does not match.
- The link destinations of a translation do not match the original.
- A file that should have a translation has none.
