---
name: _template
description: A skeleton for writing a new skill. This description only shows that it is a skeleton and is not a condition for use. When copying it, match name to the directory name and rewrite description in terms of when to read the skill.
---

# Skeleton for writing a new skill

Copy this directory to create `.agents/skills/<name>/SKILL.md`.
Leaving the contents unchanged does no harm (this skill has no condition for use).

The check is run by `harness doctor` (the "skill frontmatter" item).

# Rules for frontmatter

At start, hosts read the `description` of every `SKILL.md` and decide which skill to read when.
This is why `AGENTS.md` has no list of skills. The premise is that the whole `description` is read, so if it
breaks as YAML, the condition for use silently disappears.

- A leading block enclosed in `---` is required. Without it, hosts do not read the frontmatter.
- `name` must exactly match the directory name. If they differ, hosts cannot resolve it.
- Do not leave `description` empty. It is the only condition for use.
- In an unquoted value, YAML cuts the value at the following characters. If even one applies, enclose the value in
  single or double quotes:
  - ` #` (a space + `#`) — the rest is treated as a line comment and is not read.
    In the exporting repository, there was actually a skill of which only the first 13 characters of the
    description were read because of this.
  - `: ` (a colon + a space) — it may be interpreted as a mapping.
  - A leading `[` `]` `{` `}` `&` `*` `!` `|` `>` `%` `@` `` ` `` `,` — it becomes a YAML indicator.
- Write the value on one line. The checker does not read a form folded over multiple lines.

Even when it breaks, the body is intact, so nobody notices unless it goes through a parser. That is why the
checker looks at it.

# How to write the body

- Write "when to read it" (the condition for use) at the start. It is written both in `description` and in the
  body for hosts that do not read `description`.
- Place only rules and procedures. Lists, specifications, and setting values go in the files that hold the
  authoritative sources, and are only pointed to from here.
- Relative links are resolved from the location of `SKILL.md` (starting at `.agents/skills/<name>/`).
