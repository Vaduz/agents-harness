# Writing documents

The readers are agents. The documents for humans are `README.md` at the root and the documents it points to, and
agents read all other documents.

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
(`Turning on / off`), the whole label matches the heading, so it is not checked.

Heading slugs look at the category of each character and keep `L` / `N` / `M`
(`slugify_heading` in crates/agents-harness/src/doc/slug.rs of agents-harness).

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
- For an Issue of another repository, do not write the number; write the content in one sentence. A number that
  overlaps with one of your own repository gets mixed up.
- Make the heading of a record a phrase that states the decision, and do not rename it. A heading named after a
  function stops matching at each refactoring.

Each repository decides the location and the form of one entry. How the harness repository decides them is in the
documents for developing the harness.

# Terms are defined in terms.md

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

# State the measurement conditions of external tools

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

# Allowed markup

The allowed markup is headings (`#` / `##` / `###`), lists, numbered lists, inline code, code blocks, and links.

Tables, ASCII-art directory trees, bold text, and warning icons do not help an agent that reads the document, and they
consume tokens.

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
- Write an excluded document, with a reason, in `[docs.markup_exempt]` of the settings.
- The README.md of each directory remains a target. The table of contents and documents point to it, and its readers
  are agents.

The set of symbols is judged by the Unicode general category, not by listing characters one by one.

- `U+2192` (rightwards arrow) passes. It is used as punctuation.
- `U+2713` (check mark), `U+2588` (full block), and emoji are rejected.

# The document checks

The four have different roles.

- `harness docs` (crates/agents-harness/src/doc/check_docs/ of agents-harness): existence of references. It blocks a
  commit.
- `harness markup` (crates/agents-harness/src/doc/check_markup.rs, also of agents-harness): markup. It blocks a commit.
- `harness terms` (crates/agents-harness/src/doc/check_terms.rs, also of agents-harness): old terms. It blocks a commit.
  The list of words is the source of the terms
  (→ [Terms are defined in terms.md](./documentation.md#terms-are-defined-in-termsmd)).
- `harness claims` (crates/agents-harness/src/doc/doc_claims.rs, also of agents-harness): periodic review. Only the
  identifier side blocks a commit.

The description of each tool (`--help`) is authoritative for what it checks.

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

The default of `[docs] roots`, the targets of the table of contents coverage, points to the derived repository's own documents and
does not include the harness documents.

# Path references must match exactly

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

# Only identifiers block a commit in the periodic review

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
(→ [doctor and checks / When a check blocks a commit](./checks.md#when-a-check-blocks-a-commit)).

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

# When writing examples in documents

A document that explains paths and references can fail the checks because of its own examples.

Do not use names that look real in examples. The angle-bracket form (`<name>.ts`, `<document>#<heading>`) is not
checked, so it passes. When pointing to a real thing, write it in full, relative to the repository root.

When a document points to a newly created file, run `git add` first. The existence of references is matched against
tracked files, so an untracked file is treated as not existing.
