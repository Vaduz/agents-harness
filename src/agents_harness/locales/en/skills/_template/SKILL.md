---
name: _template
description: A template for writing a new skill. This description only shows that it is a template and is not a condition for use. When copying it, match name to the directory name and rewrite description in terms of when to read the skill.
---

# Template for a new skill

Copy this directory to create `.agents/skills/<name>/SKILL.md`. This skill has no condition for use, so leaving the contents
unchanged does no harm.

The frontmatter is checked by the "skill frontmatter" item of `harness doctor`.

# Rules for frontmatter

At start, hosts read the `description` of every `SKILL.md` and decide which skill to read when. This is why `AGENTS.md` has no list
of skills. If the frontmatter breaks as YAML, the condition for use is lost without an error. The body can still be read, so nobody
notices without passing it through a parser.

- Write a block enclosed in `---` at the top of the file. Without it, hosts do not read the frontmatter.
- `name` must exactly match the directory name. If they differ, hosts cannot resolve the skill.
- Do not leave `description` empty. Only `description` is the condition for use.
- Write the values of `name` and `description` on one line each. The check does not read a value folded over several lines.
- When an unquoted value matches any of the following, enclose it in single or double quotes.
  - It holds ` #` (a space and `#`). The rest is treated as a comment and is not read.
  - It holds `: ` (a colon and a space). It may be read as a mapping.
  - It starts with `[` `]` `{` `}` `&` `*` `!` `|` `>` `%` `@` `` ` `` or `,`. It becomes a YAML indicator.

# How to write the body

- Write "when to read it" (the condition for use) at the start. It is written both in `description` and in the body because some
  hosts do not read `description`.
- Write only rules and procedures in the body. Put lists, specifications and setting values in the files that define them, and refer
  to them from the skill.
- Relative links are resolved from the location of `SKILL.md` (`.agents/skills/<name>/`).
