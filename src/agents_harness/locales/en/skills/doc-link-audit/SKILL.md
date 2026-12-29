---
name: doc-link-audit
description: Read when doing a semantic audit of links between documents (reading each link one by one and judging whether the target matches the claim of the referring text), including when dividing the audit among several people and when rechecking verdicts blind. It is time-consuming work done a few times a year and is not part of the checks before a commit.
---

# Semantic audit of links between documents

Read, one at a time, the `.md` links that can be followed from `AGENTS.md`, and judge whether the content of each target matches the
claim of the referring text. This is time-consuming work done a few times a year. Do not put it in the checks before a commit.

# Why people read them

`harness docs` confirms that files and anchors exist. It cannot judge whether the content of a section matches the claim of the
referring text. This audit checks that.

That link targets and anchors exist is checked at every commit, so the audit does not check it again.

# Build the list of links

1. Run `harness link-inventory <list.tsv>` at the root of the repository. The arguments and columns are in
   `harness link-inventory -h`.
2. Record the commit at which the list was made. Documents change, so without knowing which state was read, results cannot be
   compared later.

Rules for pointing to a row.

- Do not use `line`. It shifts when a line is added.
- Point with `id`, or with the combination of `src`, `target`, `anchor`, `text` and `nth`. Without `nth`, a row is not unique.
- Records do not rely on `id` alone. `id` changes when the list is made again.

# Print first the mismatches that a command can judge

Before reading by hand, run `harness link-sweep <list.tsv>` to reduce what has to be read by hand. The forms it prints are in
`harness link-sweep -h`. A to C are judgments of mismatches, and D and E are candidates to read.

# Vocabulary of verdicts

For each link, read the following two and classify it.

- The sentences around the link in the referring text: what they say it points to.
- The relevant part of the target. With an anchor, from that heading to the next heading at the same or a higher level. Without an
  anchor, the whole file.

The verdict is one of the following.

- `ok` — the claim of the referring text matches the content of the target.
- `broken` — the target does not have what the referring text says is "here". It has moved, was deleted, or never existed.
- `drift` — it is in the target, but the summary in the referring text disagrees with the content of the target. The referring side
  is out of date.
- `wrong-number` — the number or file name that the link label points to differs from the actual target.
- `withdrawn` — the target is a decision that has been withdrawn or replaced, yet it is referred to as current.
- `no-section` — the referring text names a specific section, but the link points to the whole file. A form that names two or more
  sections also goes here. It is recorded but is not a defect. The convention is to write an anchor when pointing to a section, and
  pointing to a whole file is itself within the convention.
- `example` — a sample inside a code block or inline code that is not a link. Not a defect.
- `unknown` — cannot be judged. Write the reason in the note.

Notes use two prefixes.

- `target outdated:` — the link is correct, but the body of the target has been overtaken by another decision. Keep the verdict `ok`
  and do not add to the vocabulary. The verdict column holds only the verdict on the link. Outdated content of a document is fixed
  by other people in another place.
- `borderline:` — you were unsure which verdict to give. Write the verdict you chose and the reason.

Do not read the implementation to check whether the target is out of date. Keep to what can be known from the documents alone. If
you check the implementation too, the audit does not end. For what you are not sure about, add "unconfirmed" to the note.

# Verdicts when a withdrawn decision is referred to

A "link that points to a withdrawn decision" is a defect or `ok` depending on where in the referring text it is written.

1. A procedure document refers to it as a current rule → defect. A reader who follows it fails.
2. The status line of a decision says "the current answer is here" → defect. The status line is a part that is updated when the
   decision is replaced.
3. The body or a related line of a decision refers to it as a topic or as material for the judgment at that time → `ok`. A decision
   keeps the material for the judgment at that time unchanged.

Status lines and related lines look alike and are easy to confuse. Separate the second and third cases by whether the part is one
that gets updated later.

A decision document holds the record at the time of the decision and updates added later. Updates are written in the present tense.

- Treat a link inside an appended section like the first case, not the third, because it says "it works like this now".
- Form E of `harness link-sweep` prints which sections are appended.

# Where judgments easily go wrong

- Do not judge by the title of the target alone. Even with one decision per file, the title may show only one side of the decision.
  The claim of the referring text may be about another section of the body, so always open the body down to the headings.
- The title of a decision is left as it was at the time of the decision. That numbers or names in the title differ from the current
  state alone is not a defect. It is treated differently from a document that states current numbers.
- Do not classify by file, as "a decision record, so past history". Read and confirm.
- Comparing label text does not find a confusion between files with the same name, because only file names are compared. Where
  several files have the same name, such as `README.md`, the label alone does not determine the target.
- Right after finding one real defect, always confirm in the original document what looks like the same form. It is easy to judge a
  defect on a mere word match. There are cases where only part was abolished and the word itself is still in use.

# Form of records

Make one file for each referring path. The columns are `id` / `verdict` / `source_quote` / `target_quote` / `note`, with the column
names on the first row.

- Each file has only one owner. Do not write in another person's file.
- Write one row for every assigned link. Write `ok` too. With a record of what has been checked, the same links need not be reread
  next time.
- Take quotes from both the referring text and the target. Write them on `ok` rows too. Without quotes, the row cannot be told from
  an `ok` given without reading.
- A row that does not have both quotes is not registered as a defect.
- The quote of the target is the line of the body that supports the claim of the referring text. Do not write only a heading.
  `harness docs` confirms that the anchor exists, so a heading is not evidence of reading.
- Leave no field empty. Write `-` on a row without a note. Turn tabs and line breaks into one space.

# When dividing among several people

- Assign by file, and write the results in a file per person. If one person holds each file, there are no conflicts.
- The rules for verdicts are defined in this skill. If each person reads them differently, the results cannot be compared later.

# Blind recheck

Check that `ok` verdicts come out the same under the same rules, and that the quote columns are evidence of reading. One person
does the comparison of the results.

1. Take the `ok` rows as the population and draw a sample by stratum.
2. Do not write the number in each stratum in the sample. It affects the judgment.
3. Do not put the original verdicts and quotes in the sample.
4. Give it to people other than the original judges. Only the person who compares knows who judged what.
5. The person who rechecks does not open the original verdicts for their share. Seeing them affects the judgment, and the recheck
   loses its meaning.
6. The person who rechecks is not told whether a verdict matched the original, and does not write it in the report.

# What not to do

- Do not fix documents. This audit only reads; make no fixes along the way either.
- Do not create Issues in the middle of the audit. Read everything, then create them together from the records.
