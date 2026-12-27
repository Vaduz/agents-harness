# Security policy

## Supported versions

Only the [latest Release](https://github.com/Vaduz/agents-harness/releases/latest) is supported.

## Reporting a vulnerability

Do not write a vulnerability in an Issue: Issues are public.

Use private vulnerability reporting on GitHub: open the [security advisories](https://github.com/Vaduz/agents-harness/security/advisories) of this repository and click "Report a vulnerability". If the button is not there, open an Issue that only asks for a private channel, without any details.

Include the output of `harness version`, the steps to reproduce, and what an attacker can do with it.

## What to report

A file, hook or workflow of the harness that lets someone else run code on your machine or in your CI, or read your data.

## What is not a vulnerability

The guard stops forms of commands and file writes that have led to accidents. It is not a security boundary: the same operation written in another way can get past it (see [the guard is not a boundary](./src/agents_harness/locales/en/docs/hooks.md#the-guard-stops-forms-that-tend-to-cause-accidents-it-is-not-a-boundary)). The following are documented limits, not vulnerabilities in themselves:

- A command inside the string given to `bash -c`, `sh -c` or `eval` gets past the guard.
- A script that is written to a file and then run gets past the guard.
- A tool that the guard does not see gets past the guard.
- The rules that keep Claude Code from reading `.env` files cover only its Read tool and some file names. Reading with Bash, and reading from Codex, are not covered.
- Commands and flags that a repository sets in its own files (`.config/agent-harness.toml`, `.config/tmuxp.yaml`) take effect as documented. Read those files before you use the harness in a repository that you do not trust.
