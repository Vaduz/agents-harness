//! What is new on GitHub, told to the Organizer of a repository by the watch: comments on Issues and pull requests, comments on lines, and reviews (→ docs/decisions/github-news.md#watch-は-github-の新しいコメントと-review-を-organizer-へ知らせこのマシンのエージェントが書いた分は-guard-の記録で除く).
//!
//! GitHub does not tell the writers of one machine apart, so the guard leaves a digest of every body an agent here sends (`io::written`), and what has that digest is not told. No text that somebody wrote on GitHub
//! is in the notice. `watch::cli::github_news` decides when a repository is read; `io::poll` reads it once.

pub mod core;
pub mod io;
