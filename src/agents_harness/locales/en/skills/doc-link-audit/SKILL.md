---
name: doc-link-audit
description: The procedure for a semantic audit of links between documents (reading each link one by one and judging whether the target matches the claim of the referring text). Defines how to build the ledger, the forms that can be swept by machine and the conditions for excluding from them, the vocabulary of verdicts, the line for citing withdrawn decisions, the pitfalls in judgment, the form of records, and how to divide the work among several people and run a blind recheck. It is heavy work done a few times a year and is not part of the checks before a commit.
---

# Semantic audit of links between documents

Starting from the table of contents, follow the links of `.md` files recursively and judge, one link at a time,
whether the target matches the claim of the referring text.

# Why people read them

What machines guarantee is only that the target exists; nobody checks that the target is what the referring text
says it is. The document check (`harness docs`) looks at the existence of files and anchors, but cannot judge
whether the contents of that section match the claim of the referring text. This work fills that gap.

Do not confirm the same thing twice. The existence of link targets and anchors is checked at every commit, so it
is not rechecked here.

# Build the ledger

Run `harness link-inventory` at the root of the repository. Pass the output destination of the ledger (`.tsv`) as
the first argument.
The root can be passed as the second argument (the default is the working directory).

- Do not rely on `line`. It shifts as soon as someone adds a line.
- The tuple `(src, target, anchor, text)` is not a key either. The same tuple appears many times in one file.
  Including `nth` makes it unique. To point to a row, use `id`, or the tuple including `nth`.
- `id` is assigned in order, so the numbers can move when the ledger is rebuilt. Records do not rely on `id` alone.
- Record the commit at which the ledger was built. Documents move, so without knowing which clone was read, they
  cannot be matched later.

# Sweep by machine

Run `harness link-sweep` with the ledger (`.tsv`). Pass the ledger through it before reading by hand, to cut down
the range of manual work. There are 5 forms of sweeping: A to C are verdicts, and D and E are not verdicts but a
sorting of candidates to read. What each looks at is defined authoritatively by the description at the start of
the tool, shown by `harness link-sweep --help`.

Forms that fail although they are normal are excluded. When changing the conditions for exclusion, first confirm
that breaking something on purpose makes it fail (it can be tried by rewriting one line of `text` in the ledger).
The decision table holds them in pairs.

# Vocabulary of verdicts

For each link, read the sentences around the link in the referring text (what it says it points to) and the
relevant part of the target (if there is an anchor, from that heading to the next heading at the same or a higher
level; otherwise the whole file), and classify it.

- `ok` — the claim of the referring text matches the target.
- `broken` — the target does not have what the referring text says is "here". It has moved, disappeared, or never
  existed.
- `drift` — it exists in the target, but the summary in the referring text disagrees with the contents of the
  target. The referring side is outdated.
- `wrong-number` — the number or file name that the link text points to differs from the actual target.
- `withdrawn` — the target is a decision that has been withdrawn or replaced, yet it is cited as current.
- `no-section` — the referring text names a specific section, but the link points to the whole file.
  It is recorded but not treated as a defect. Writing an anchor when pointing to a section is the convention, and
  pointing to a whole file is itself within the convention. Forms that name 2 or more sections also go here.
- `example` — a sample inside a code block or inline code that is not a link. Not a defect.
- `unknown` — cannot be judged. Write the reason in the note.

Notes use 2 prefixes.

- `target outdated:` — the link is connected, but the body of the target has been overwritten by another decision.
  Keep the verdict `ok` and do not add vocabulary. The verdict column holds only verdicts on links; mixing in the
  decay of documents would put things with different people and places to fix in the same column.
- `borderline:` — you were unsure which way to decide. Write the side you chose and the reason.

Do not go to the implementation to verify that the target is outdated. Limit it to what can be known from the
documents alone. If you start checking the implementation, this work never ends. For things you are not sure
about, add "unconfirmed" to the note.

# The line for citing withdrawn decisions

Depending on where the citing side writes it, the same "points to something withdrawn" can be a defect or `ok`.
There are 3 levels.

1. A procedure document cites it as a current rule → defect. A reader who follows it fails.
2. The status line of a decision guides "the current answer is here" → defect. The status line is a living part
   and is updated at replacement. That the part that should be updated was not updated is the form of the defect.
3. The body or the related lines of a decision cite it as the topic or as material for the judgment at that time →
   `ok`. A decision freezes and keeps the material for the judgment at that time.

The difference between 2 and 3 is whether it is a part that gets updated. Status lines and related lines look
similar and are easy to confuse.

Inside a decision document there is more than one kind of content. There are "records at the time of the
decision" and "updates added later", and the updates are written in the present tense. Inside an appended section,
treat it like 1, not 3 (it says "it works like this now"). Which sections are appended is sorted by machine
(form E of the sweeping tool).

# Pitfalls in judgment

All of these are cases where a judgment almost went the wrong way and was stopped.

- Do not decide by the title of the target alone. Even with one decision per file, the title may name only one
  aspect of the decision. What the referring text claims may be in another section of the body. Always open the
  body down to the headings.
- The title of a decision is frozen at the time of the decision. Even if numbers or names in the title differ from
  the current state, that alone is not a defect. It is different from a document that states numbers as the
  current state.
- Do not classify per file, as "it is a decision record, so it is history". In an actual case, classifying that way
  led to reporting most of them as "normal" while missing one place. Read and confirm.
- Matching from display strings does not catch confusion between files with the same name. It matches by file name
  only, so for names that occur more than once, such as `README.md`, the display string alone does not determine
  the target.
- For the same pattern right after finding one real case, always confirm with the primary source. The eye is set
  on looking for the same form and jumps at a mere word match. There is a form in which only a "part" was
  abolished while the word itself is still current.

# Form of records

One file per referring path. The columns are `id` / `verdict` / `source_quote` / `target_quote` / `note`.
Write the column names in the first row.

- Each file has only one owner. Do not write in someone else's file. That is why there are no conflicts.
- Write one row for every assigned link. Write `ok` rows too. The purpose is to keep what was checked, as a record
  so that the same links are not reread next time.
- Take quotes from both the referring text and the target. Fill them in on `ok` rows too. Without evidence of
  reading both sides, it cannot later be told apart from an "`ok` without reading". Rows without both quotes are
  not registered as defects.
- The quote of the target is the line of the body that supports the claim of the referring text. Do not write only
  the heading. That the anchor exists is checked by machine, so writing it as the quote is not evidence.
- Do not leave fields empty. Put `-` in rows without a note. Collapse tabs and line breaks into a single space.

# When dividing among several people

- Assign by file. Write the results in each person's file. With one person per file, there are no conflicts.
- This skill is the authoritative source of the rules for verdicts. If interpretations varied by person, the
  results could not be matched later.

# Blind recheck

Check whether `ok` verdicts are reproduced with the same rules, and whether the quote fields serve as "evidence of
reading".

- Build the population from the `ok` rows and sample by stratum. Do not write in the sample how many are in each
  stratum (it would affect the verdicts).
- Distribute to people other than the original judges. Only the person who matches the results knows who judged
  what.
- Do not put the original verdicts and quotes in the sample. The person rechecking does not open the original
  verdicts for their share. Seeing them would bias the recheck and make it meaningless.
- The person judging does not know whether their verdict matched the original. They do not write it in the report
  either. One person does the matching.

# What not to do

- Do not fix documents. This work only reads. Do not make fixes along the way either.
- Register later. Do not file Issues in the middle of the audit. After reading everything, file them together based
  on the records.

# Measurements (a derived repository, 2026-09-20)

Measured values for estimating the scale. Measure again in your own repository.

- 4 people read 240 files and 2086 links and found 21 defects. All were of the form "the target exists, but the
  claim of the referring text is outdated", and 0 had a missing target.
- The machine sweep found 4 out of 553 for form A, 0 out of 1438 for form B, and 0 out of 365 for form C.
  Form D had 11 decisions and 119 links pointing to them, and form E had 41 links in 28 files.
  B and C are 0 because the correspondence between numbers and anchors has been kept by machine, and the remaining
  defects are only where machines do not look.
- A blind recheck of 60 links sampled from the `ok` verdicts had 0 reversals.
