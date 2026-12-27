# Writing documents

The readers are agents. The documents for humans are `README.md` at the root and the documents it points to (in the
harness repository, `docs/install.md`, `docs/upgrade.md`, `docs/dashboard.md`, `docs/commands.md`, `docs/doctor.md`, `CONTRIBUTING.md`, and `SECURITY.md`, plus the Japanese
`README.ja.md` and the English translations under `docs/en/`), and all other documents are written for agents.

The procedure for writing is in `src/agents_harness/skills/doc-maintenance/SKILL.md` (in a derived repository,
the one of that repository).
This document holds the forms and their reasons, and that skill holds the procedure together with the
conditions under which it is used.

# AGENTS.md holds only a table of contents

`AGENTS.md` is loaded in every session as the entry point of the common instructions. If body text is placed
there, it always consumes context, including the instructions that the session does not use.

The other problem is that it becomes unclear where a given thing is written. When a rule can be written both
in `AGENTS.md` and in `docs/`, it gets written in both, and one of them goes out of date.

- Do not write instructions in `AGENTS.md`. It holds 3 things: the title and its position, the table of
  contents (`# 目次`), and how to write explanations (`# 説明の書き方`). Only the section on how to write
  explanations has body text (rules for writing have no effect unless they are read before writing).
- Place body text under `docs/`, and divide it into headings at a granularity that the table of contents can
  point to. One rule = one heading.
- People arrange the table of contents, and only its coverage is checked by machine. Generating the table of
  contents by machine is not adopted, because it would mean holding two places: the generator and the
  generated output.

# Write links with the file and the heading

A link that points to a whole file is vague about where the thing is written. The reader has to read the
whole text to find it, and the writer can avoid thinking about which part of the document is meant.

Requiring a heading makes the writer think once about which section is meant. That is where the value lies.

- Add `#` to links to `.md` files. External URLs, `mailto:`, and anything other than `.md` are excluded
  (sources and settings have no headings).
- When code points to a document, write the path relative to the repository root. The location of a comment
  can move, so a path relative to the referring file breaks at every move.
- Do not write "that section of that document" in prose. It cannot follow renames.
- Mentions of the entry files do not require `#`. These are the table of contents (`[docs] index`), the entry
  for humans (`README.md` at the root), and the entry for Claude (`CLAUDE.md` at the root, which has only the
  line `@AGENTS.md` and no headings). Such a mention points to the document as a whole and does not cite
  anything inside it. If `#` were required, the writer would pick an arbitrary section, and the rule itself
  would create the "reference that is vague about where things are written" that it is meant to prevent. In
  fact, in all 3 cases, the writer avoided the rule by rephrasing without writing the file name, and the text
  became worse.
- Mentions and links are treated separately. A link (the form `[text](../../../docs/README.md)`) is a
  commitment about its destination, so a heading is required even for entry files. The checker holds the set
  of entry files as a closed set, and it cannot be extended by settings. Anyone can claim "this is a mention,
  not a citation", so limiting the exception to a small closed set is the condition that keeps it from
  eroding.

The sources and documents bundled with the harness do not name headings of documents that a derived
repository writes itself. These are files whose contents are rewritten after they are copied, such as
`AGENTS.md`, `README.md`, and `docs/directories.md`. If a heading that exists in the template is named, the
reference breaks in a derived repository that does not have that heading. Moreover, only the naming side,
that is, the harness, can fix it, and the derived repository has no way around it. The exclusion tables apply
only to the repository's own documents and do not reach the checks that scan sources. Entry files can be named
without a heading, so write them in that form. When something that is not an entry file needs to be pointed
to, stop naming it and describe it instead.

Links from the documents delivered by the harness (under `docs/`) point only to documents in the same
location. Things outside that location (skills, the hook README, the tool README, and the documents of the
derived repository) are not linked but named. A skill is named by its skill name, and a README is called by
what it is the README of, such as the hook README or the tool README. When a section is meant, the heading text
is enclosed in quotation marks as it is. Commands that start tools are treated in the same way: the body text
writes them in the form `harness <subcommand>`, and the bootstrap path is written only inside examples in code
blocks. The reason is that the locations of the documents and of the bootstrap in this repository differ from
those in a derived repository, so neither the relative paths from the location to the outside nor the
bootstrap path match in both. This is an exception to the rule above of not writing "that section of that
document" in prose, and the checks do not follow renames of the named headings, so naming something outside
the location is limited to what the reader opens next.

When a label is written in the form `<destination name> / <heading>`, what it names must also match the
destination. Even when the destination is correct, the label may name a different document, and because the
path and the anchor are correct, the other checks do not notice it. This always happens when documents are
split or renamed.

The name must be something that identifies the destination uniquely. It is one of the following.

- The H1 of the destination.
- A path relative to the repository root (`src/agents_harness/docs/layout.md`).
- A file name (`README.md`).
- A skill name (the directory name when pointing to a `SKILL.md`, such as `tmp-workspace`).
- `ADR NNNN` (when pointing under `docs/adr/`. The number is taken from the file name).

The heading part is the same text as the heading that the anchor points to. Do not shorten it. If shortening
were allowed, a label naming another heading that shares words would pass, and the gap that this rule is meant
to close would remain.

Labels that are not in the form `A / B` are not checked. The rule applies only to the form that carries this
commitment. When the heading itself contains ` / ` (`Behavior on / off also goes in the settings`), the whole
label matches the heading, so it is not checked.

# Do not write Issue numbers; point to the decision record

An Issue lives outside the repository. When the repository is published, moved, or its Issues are tidied away, only the number
remains and the content can no longer be read, so a reference written as the grounds of a decision stops working as grounds. Write
the symptom, the content, and the reason of a decision in a decision record inside the repository, and have comments and documents
point to that record instead of to a number. Each repository decides where its decision records live. An ADR is a record of a large
decision, and a decision record has the granularity of what one Issue held, so the two have separate places.

- A code comment points with `→ <record location>/<file>.md#<heading>`, relative to the repository root. This is the same rule as
  pointing from code to a document (the section above), and a check looks at whether the target exists.
- A document in the same location as the records uses a link.
- The documents, translations, seeds, role prompts, and bootstrap that the harness delivers do not use a link. The decision records
  are in a location that is not delivered, so a link would break in a derived repository. Explain the content of the decision in
  words. When naming one, write the repository name and the heading string of the record as they are. A check does not follow a
  rename of a named heading, so name one only when it is where the reader opens next.
- For an Issue of another repository, do not write the number; write the content in one sentence. When the number overlaps with a
  number of the repository itself, the two get mixed up.
- Make the heading of a record a phrase that states the decision, and do not rename it. A heading named after an implementation
  name (a function name) rots with every refactoring.

The location and the shape of one entry are decided for each repository. How the harness repository itself decides them is in the
documents for developing the harness.

# Keep the source of the terms in terms.md

The words to use when more than one word can name the same thing are held by one file, terms.md, in the harness
documents (→ [Terms and writing style / Terms](./terms.md#terms)). The role prompts and the "How to write
explanations" section of `AGENTS.md` do not copy the words; they point to terms.md. If the words were also written
in a role prompt or in `AGENTS.md`, there would be two places to fix, and one of them would silently rot.

- When you decide on a term, write the decision in the decision records, add an entry to "Terms" in terms.md, and
  run an Issue that replaces the existing wording. Add one sentence to the end of the decision that points to the
  entry in terms.md. The history is in the decision records, and the current list is in terms.md.
- The form of an entry is at the head of "Terms" in terms.md. Write a word that is not used as a phrase long
  enough not to be contained in a word of another meaning, and put it in inline code instead of writing it bare in
  prose. The check does not look inside inline code, so terms.md itself does not fail the check.
- Put only the words that are limited to the harness's meaning in the "also checked in derived repositories" field.
  Do not put a word that can have another meaning in a derived repository.
- Terms specific to a derived repository are held by the derived repository in its own documents. Do not add them to
  terms.md.

# Do not copy setting values and lists into documents

When setting values, thresholds, or lists of keys are copied, two places have to be fixed from that moment on,
and one of them silently goes out of date. Point to the authoritative file instead. To change them, edit the
code.

For the same reason, procedures for items that are checked by machine are not written in prose either. The
dividing line is whether the problem can be fixed with the failure message of the check alone. Do not write
lists of where to register things or the spelling of anchors (the failure message names the target and how to
fix it). Keep the range of choices and the reasons for it (a check only says "a table was used", so the range
and the reasons cannot be read from it).

# Attach the measurement conditions to the behavior of external tools

When writing about the behavior of tools outside this repository, such as `git` / `gh` / `bun` / Claude Code /
Codex, attach the conditions under which it was measured. The conditions are "based on what, as of when", and
they cover both what you measured yourself and what you read in the official documentation.

The difference from the rule above is whether there is something to point to. Internal values have an
authoritative file, so it can be pointed to. External tools have nothing to point to, so the only option is
to write the conditions. External tools change independently of the commits of this repository, so the
checks cannot follow them either.

- If you measured it yourself, write either the version of the tool or the date of the measurement.
  Put the version and the observed result side by side, as in `measured with bun 1.4.2: exit 1 when there are 0 items`.
  For services that do not state a version (such as calling GitHub through `gh`), use the date.
- If you only read the official documentation, write its URL and the date you read it. The source is also
  part of the conditions, and it serves the same purpose as a measurement. The page will be rewritten at some
  point, so a date is needed in the same way.
- Distinguish between what was measured and what was read. Do not call something "measured" if it was not
  measured. If you only read it, you have not confirmed that it actually behaves that way with the version at
  hand. If the distinction is lost, it can no longer be read what needs to be confirmed again when measuring
  later.
- Do not leave assertions without conditions. When a reader tries to confirm them, they cannot do so without
  knowing when and on what basis.
- For things that cannot be measured again, do not assert them; write "not confirmed". Knowing that something
  is unknown is more useful to the reader than a number whose origin is unknown.
- When the version changes and the result changes too, write both without deleting the old observation. The
  version in which it changed is a useful clue
  (→ [Locations of bundled items / Some tools skip directories that start with a dot](./layout.md#some-tools-skip-directories-that-start-with-a-dot)).

# Fix existing documents that contradict newly written text in the same change

When newly written text and an existing passage cannot both be true, or a reader of only the existing passage would act
against the new text, fix that passage in the same change. The fix is inside the scope of your task even if the Issue does
not name the document. Fix only the contradicting passages, and list the fixed documents and the reasons in the body of the
pull request and in the report (in the report only, in the push flow).

The reason. Someone who writes later may write the new document correctly and still leave the earlier one as it is. Then
what a reader does depends on which one they opened (in an experiment that had documents written one conversation at a
time, the older document was the wrong or insufficient side in most of the contradicting pairs). Whether this rule reduces
contradictions has not been measured.

Fix only the contradicting passages. These do not count: missing detail, wording, style, and other subjects nearby.

- Before fixing, find out which side is wrong. You can say the new text "describes the implementation correctly" only after
  checking it against the code or a measurement, not against memory. When you cannot decide, ask the Organizer (the user
  when there is none).
- When the implementation is what is wrong, or you notice a stale passage on a subject you did not write about, do not fix
  it under this rule; make it a separate Issue. This rule only edits documents, never code.
- Revise a decision record by the rules of that record. When the new text contradicts the decision itself, send it to the
  Organizer before editing.
- Do not edit files that the harness delivered (the ones `sync` overwrites); report them to the Organizer.
- Tell the Organizer before editing a file that another task holds.

# Only 6 kinds of markup are allowed

Headings (`#` / `##` / `###`), lists, numbered lists, inline code, code blocks, and links.

The readers are agents, yet formatting for humans keeps increasing. Tables, ASCII-art directory trees, bold
text, and warning icons have no effect on the readers and only consume tokens. ASCII art in particular is a
sequence of ruled lines and arrows, and there is no guarantee that its meaning can be recovered. Bold text
stops working as emphasis once everything is emphasized.

- The authoritative source for the names of the blocking rules is `RULES` in
  crates/agents-harness/src/doc/check_markup.rs of agents-harness, and for the body of their decisions it is the
  directory of the same name, crates/agents-harness/src/doc/check_markup/.
- All sections use top-level headings (`#`). `##` / `###` are used only inside a `#` section, and levels are
  not skipped.
- List items start with `-`. Hierarchy is expressed with nested lists, and each row of a table becomes one list
  item.
- Arrows (`→`) are not rejected. They are punctuation rather than markup, they are used often in prose, and
  forbidding them would cost more in rephrasing.
- When a symbol itself is the content (a glyph shown in a UI, or log output), put it in inline code. The check
  does not look inside code, so this is the way out.
- If specific symbols are used as content in prose, such as unit symbols, add them to `markup_allow_symbols`
  in `[docs]`. Only the symbol rule is lifted, and the other rules for that file remain (an exclusion per file
  would remove all markup checks for that file).

Rejected alternatives. Forbidding only tables and keeping bold text is not adopted. The problem is the state
in which everything is emphasized, so keeping part of it leads back to the same state. Writing the markup
rules as recommendations without checking them by machine is not adopted either. A rule that is written down
is not followed if violations are not reported by machine.

Only the documents for humans are excluded. `README.md` at the root is the entry point for humans, and in the harness
repository `docs/install.md`, `docs/upgrade.md`, `docs/dashboard.md`, `docs/commands.md`, `docs/doctor.md`, `CONTRIBUTING.md`, and `SECURITY.md`, which it points to, as well as `README.ja.md` and the
translations under `docs/en/`, are excluded for the same reason. Their readers are humans, so the reason of saving tokens does not apply. A document is excluded by writing it,
with a reason, in `[docs.markup_exempt]`. The README.md in each directory is pointed to from the table of contents and
from documents, and its readers are agents, so it remains a target.

# Define symbols by Unicode category

The set of symbols is defined by the Unicode general category, not by listing characters one by one. A list
misses each new symbol that is added. Characters whose category is `So` (other symbol) are rejected, and only
the ranges that `So` misses are added (`SYMBOL_RE` and `SYMBOL_RANGES` in
crates/agents-harness/src/doc/check_markup/line.rs of agents-harness).

- `U+2192` (rightwards arrow) is `Sm`, so it passes. It is used as punctuation.
- `U+2713` (check mark), `U+2588` (full block), and emoji are `So`, so they are rejected.
- Some geometric shapes are `Sm` (such as `U+25FB`) and are missed by `So`. They are added as ranges.
- New emoji that are newer than the Unicode tables built into the checker (determined by the version of the
  regex crate) become `Cn` (unassigned) and are also missed. They are added as ranges.
- `U+FE0F` (variation selector-16) is `Mn`, so it is rejected explicitly (`VARIATION_SELECTOR_16` in the same
  file).

Heading slugs also look at the category of each character for the same reason (`L` / `N` / `M` are kept.
`slugify_heading` in crates/agents-harness/src/doc/slug.rs of agents-harness).

# There are 4 document checks

They are separate because their roles differ.

- `harness docs` (crates/agents-harness/src/doc/check_docs/ of agents-harness): existence of references. A
  gate.
- `harness markup` (crates/agents-harness/src/doc/check_markup.rs, also of agents-harness): markup. A gate.
- `harness terms` (crates/agents-harness/src/doc/check_terms.rs, also of agents-harness): old terms. The list of words
  is the source of truth for the terms (→ [Keep the source of the terms in terms.md](./documentation.md#keep-the-source-of-the-terms-in-termsmd)).
  A gate.
- `harness claims` (crates/agents-harness/src/doc/doc_claims.rs, also of agents-harness): periodic review.
  Only the identifier side is a gate.

What each tool checks and how is defined authoritatively by the description of each tool (the description
shown by `--help`). The way the 4 tools read the shared settings and the set of target documents are in
crates/agents-harness/src/doc/common.rs of agents-harness, and the decisions are not shared (if the decisions
were moved to the shared part, fixing one tool would change the results of all 4).

The first tool, which checks the existence of references, also checks the ADR conventions. The form defined by
`docs/adr/README.md` (the status, the source, and the referrers at the top; a replacement is written in the
status) is not kept by promises in prose alone. It checks 2 things, neither of which is the decision itself; each
is whether what is written holds. These are the consistency between the status and the index (including a status
that points to a withdrawn ADR) and back links from the documents named as referrers. Besides the ADRs, it also checks
whether the command names listed in procedure documents exist in `scripts` of `package.json` (inside the language
guard).

Files excluded by `[docs.exempt]` and `[docs.exempt_dirs]` drop out not only of the checks of .md files but also of the
other checks of this first tool. These are the references to documents and the named names inside the comments of code
and config files, and the ADR checks (the status, the match with the list, and back links from referrers). A location of
ADRs whose status or list differs from the form the harness reads, as with MADR, stops the ADR checks when the whole
location is excluded. When only the file of the list is excluded, only the match with the list drops out, and the
checks of the ADR bodies remain.

The same first tool also checks the naming of names in code. Documents and comments name a name in the form
`<file>` の `<name>` (in English, `<name>` in/of `<file>`). The existence of the named file is checked by the
existence of references, and whether an identifier is anywhere in the source is checked by the periodic audit, but
when a name is moved to another file, both pass. So the first tool checks whether the named `.rs` file has a
definition of the name, and stops the commit if it does not. As with the existence of references, a machine can say
for certain whether what is written holds, and the fix on a failure is one thing (change the naming to where the
name is now), so it is on the blocking side. It is not put in the periodic audit: only identifiers block there, and
adding the check of namings would rewrite that rule. The shape of a definition differs per language, so only the
languages with a row in the table (now Rust) are checked. A file that is not in the table and a file that is not
tracked (the check of paths reports whether it exists) are counted as out of scope.

doctor has no separate item for this. C21 is the item that checks whether this checker works, and the
decisions themselves belong to the checker. If the items were split, two items would report the result of one
tool, and it would be unclear which one to look at.

The targets of the checks are all tracked `.md` files minus the exclusion tables. If a list were kept and files
were added to it, a file that someone forgot to add would silently drop out of the checks without failing. An
exclusion cannot be added without a reason.

The targets are collected with `git ls-files`, so the harness documents are not excluded even when placed
under a location that starts with a dot (`.agents/harness/docs/`) (even after the location was changed, the numbers of documents, paths, and
references that the first tool checks were the same as before the move). For the harness documents, coverage of
the table of contents (whether the table of contents points to every heading directly under `[docs] roots`) is
checked through `roots` in `[docs]` of the harness repository's own settings (`.config/agent-harness.toml`).
The default `roots` is for the derived repository's own documents, and the harness documents were not covered
by the default even before the move.

# Matching is exact by default

File paths inside backquotes are matched as exact paths relative to the repository root. Allowing suffix
matches makes it ambiguous which file is meant. `[docs] allow_suffix_match` remains as a way out, but its
default is false, and when the check fails, fix the written side before relaxing the settings.

Paths that need not exist are written in `[docs.path_placeholders]` with a reason. Citing an external
document as a source is a legitimate way of writing, so it is declared rather than forbidden.

The existence check applies to the whole source text, and the anchor requirement applies only to comments. A
heading cannot be demanded for default setting values (values that hold the file name of the table of
contents), but strings that show the reader where to go next, such as `remediation`, lose their destination
when the heading is renamed.

# Write external ADRs with the repository name

A mention that has only a number has no file name, so path matching cannot pick it up. If a number from the
exporting repository remains as it is, the reader looks for the decision in this repository and does not find
it.

Instead of forbidding it, one way of writing is fixed. Write an external ADR as `<repository name>'s ADR NNNN`.
When writing in Japanese, write `<リポジトリ名> の ADR NNNN`. The check accepts both forms at all times,
regardless of the language of the settings.
When listing numbers, do not add `ADR` to the second and later ones. It can be turned off with
`[docs] require_adr_qualifier`.

It applies only to comments. The convention is not applied to display strings such as deny messages (→
[hooks.md / Do not write repository-specific values back into deny messages](./hooks.md#do-not-write-repository-specific-values-back-into-deny-messages)).

# Of the periodic review, only identifiers block a commit

What does not block is the side of countable claims. The two things that the periodic review (`harness claims`)
reports differ in nature, so they are handled separately, and only the identifier side blocks a commit.

- Leftover identifiers block a commit. The noise is finite, and every case has a reason (names of other
  products, OS constants, function names used as examples). Anything not in the declarations with reasons
  (`[docs.identifier_placeholders]`) fails. If something appears for which no reason can be written, it is a
  real leftover, so fix the document. A declaration with an empty reason is not treated as a declaration. This
  follows the same practice as `[docs.exempt]` and `[docs.path_placeholders]`.
- Claims that include numbers do not block. The source of N differs for each claim and cannot be matched by
  machine, and trying to match them produces more false positives than benefit. If the check failed on counts,
  the list itself would stop being read.

There are two ways to exclude a file, and they exclude different ranges. Excluding it with the shared
`[docs.exempt]` family also removes it from the existence check of references. For files such as decision
records, where it is normal that the identifiers of that time remain but the link destinations should still
exist today, write them in the `[docs.claims_exempt]` family, which excludes them only from this tool. Both
identifiers and countable claims are excluded; the measured values recorded at that time are not something to
recount either, so excluding them from the whole tool fits the actual situation better.

Blocking is the default, and opting out is explicit (`--no-gate`). A form that blocks only when a flag is added
is not adopted. If the flag were forgotten, the check would silently stop working (→
[The approach to checks / Whether to block](./checks.md#whether-to-block)).
`--json` has machine readers, so it always exits 0 and reports on stderr that it does not block.

There are two ways to read the output. Identifiers that do not exist in the sources are candidates for fixing;
if one is an API name of your own repository, it is a leftover, so fix the document. Countable claims are a
starting point for recounting; recount the written numbers yourself.

The unit words to pick up are specific to each repository, so the default is empty. When it is empty, that
section is not shown.

There is one more tool to read periodically. `harness drift` (crates/agents-harness/src/doc/doc_drift.rs of
agents-harness) counts, for each section, the commits that touched the code the section refers to without
fixing the document that contains the section, and lists the sections in descending order of that count. What
it shows is not evidence that a section is out of date but a ranking of how many chances it had to go out of
date, and it is a starting point for deciding the order of rereading. It does not block commits.

There are three points for reading it. Look at absolute numbers, not rates (if documents are fixed in separate
commits, the rate stays at 100%). ADRs are not included (they are records of decisions, so showing how many
times the code changed does not lead to any action). Sections with more referenced paths rank higher (they also
have more places that can break, so this is generally reasonable).

The history before a rename is also counted (`git log --follow`). Otherwise, for documents whose location was
moved, every commit that changed only the code before the move would be counted as "a time the document
was not fixed", and the ranking would be distorted.

Comparing the last update of a section with the last update of the code is not adopted. It becomes useless
right after documents are rewritten in bulk. What can be measured is the date the text was touched, not the
date the claim was confirmed.

The effect was measured in the exporting repository. In the run on 2026-09-21, 5 outdated statements (in 4
sections) were found in the top 10 sections, and 0 were found in the 5 sections just at the threshold. All 5
were omissions in enumerations or moved locations, which are outside the kinds of problems that the existence
check of references and the identifier side of the periodic review look at in every commit.

# When writing examples in documents

Documents that discuss paths and references fail the checks because of their own examples. This has actually
happened many times.

Do not use names that look real in examples. If they are written in angle-bracket form (`<name>.ts`,
`<document>#<heading>`), the checks already exclude them, so they pass as they are. When pointing to a real
thing, write the full path relative to the repository root.

When pointing to a newly created file from a document, run `git add` first. The existence of references is
matched against tracked files, so a file that exists only in the working tree is treated as nonexistent.

# Translations are kept in pairs with the sections of the original

The delivered files that contain text (the documents, the role prompts, the skills, and package.fragment.json), the
comments of the tool declaration harness-tools.toml and of the git hook, and
the seeds of the template are written in Japanese as the original, and English is kept as a translation. A
derived repository receives the translation in the language of `[language] repository` in the settings if one
exists, and otherwise the original (→
[Filling in the settings / The display language is decided by the environment and the settings](./configuration.md#the-display-language-is-decided-by-the-environment-and-the-settings)).
The only comments that are not translated are those of the bootstrap (its comments are in English, and its messages
have both languages) and of the wiring, which has none.

- Translations are placed under the location for each language, `src/agents_harness/locales/<language>/`, at
  the same relative path as the original. Documents are fixed on the original side, and a translation is not
  fixed ahead of the original.
- Every `.md` file in the delivery list, package.fragment.json, harness-tools.toml, the git hook
  (`githooks/pre-commit`), and the seeds of the template whose original
  contains Japanese must have a translation. When adding a `.md` file to a delivered location, and when adding a
  seed that contains Japanese, place its translation in the same commit and add it to the table with
  `translations <path of the original>`.
- A translation that is not `.md` (package.fragment.json) has no headings, so the whole file is one section, held
  in the table as one row with empty slugs. For JSON, the part outside `_comment` (scripts and devDependencies) is
  kept the same as the original. harness-tools.toml and the git hook take the same form, and the lines outside
  comments (tool versions, command lines, the shebang) are kept the same as the original. A version or command is
  changed in both the original and the translation.
- The seeds of the template (the `.seed` files under `src/agents_harness/template/`) also have translations in the
  same form, placed under `src/agents_harness/locales/<language>/template/` with the same names.
  A Markdown seed is divided into sections by headings, and its links are written with the paths of the clone of a
  derived repository (they point to the delivered locations and to other seeds; when the destination has a
  translation, to the slug of the translation). Any other seed is one section for the whole file, and only the
  comments and the value parts of the lines that contain Japanese are translated (the number of lines outside the
  comments and the parts for keys and commands are kept the same as the original; only the `repository` line of
  `[language]` in the settings holds the value of its own language). After adding or fixing a translation of a
  seed, run `git add` and then `template-ledger` to update the version columns of the ledger as well.
- The identifier of a section is only `<path>#<heading>` of the original. Code comments, `{ref:…}` in messages,
  and the setup instructions of doctor are written with the slug of the original, never with the slug of a
  translation. When a translation is delivered and when a reference is rendered, the slug is mapped to the slug
  of the translation with the table below.
- Links in a translation are written so that they resolve in the clone of the harness repository. If the
  destination has a translation, they point to that translation and its slug; otherwise, to the original and
  the slug of the original. On delivery, they are rewritten into a form that points to the same document in
  the destination.
- The table `src/agents_harness/locales/<language>/sections.toml` holds, for each heading of a translated file
  and in the order of the headings, the slugs of the original and the translation and the hashes of the
  sections. The headings of the original and the translation are paired by position, so their order and levels
  must match. The table is not written by hand; the development subcommand `translations` writes it. To add a
  translated file, run `translations <path of the original>`.
- After fixing a section of the original, fix the section of the translation as well, then run `translations`
  and include the diff of the table in the same commit. Run it even for fixes that do not require changing the
  translation (such as typos). It lists the sections where only the original changed, so confirm there that the
  translation does not need to be changed.

`translations --check` (in the docs lane of the checks of the harness itself, which runs even for commits that
change only documents) blocks the commit when a section of the original or the translation differs from the
table, when the order of the headings no longer matches, when the link destinations of a translation do not match
the original, or when a file that should have a translation has none. If these were put in a non-blocking list,
translations would silently go out of date (→
[The approach to checks / A non-blocking list has no automatic reader](./checks.md#a-non-blocking-list-has-no-automatic-reader)).

Rejected alternatives. Giving headings language-independent ids (such as HTML `<a id>`) is not adopted. It falls
outside the allowed markup. Placing translations under `src/agents_harness/docs/` is not adopted either. The
delivery list copies whole directories, so the translations would be mixed into the destination of the
originals.
