//! What was found, and how it is told. No name and no address is written.

use crate::msg;
use crate::private_names::{self, Name};

/// The number of places a report lists.
const PLACES: usize = 10;

#[derive(Debug, Default)]
pub struct Findings {
    places: Vec<String>,
    /// An address that is not a noreply one is among them.
    address: bool,
}

impl Findings {
    pub fn add(&mut self, place: String) {
        if !self.places.contains(&place) {
            self.places.push(place);
        }
    }

    pub fn add_address(&mut self, place: String) {
        self.address = true;
        self.add(place);
    }

    pub fn is_empty(&self) -> bool {
        self.places.is_empty()
    }

    /// The author or the committer of the commit about to be made.
    pub fn ident(&mut self, author: bool, name: &str, address: &str, names: &[Name]) {
        if !private_names::is_noreply(address) {
            self.add_address(if author {
                msg!(
                    "publish_check.ident_author",
                    "作者のアドレスが GitHub の noreply でない"
                )
            } else {
                msg!(
                    "publish_check.ident_committer",
                    "コミッターのアドレスが GitHub の noreply でない"
                )
            });
        }
        for (_, entry) in private_names::hits(&format!("{name} {address}"), names) {
            self.add(msg!(
                "publish_check.ident_name",
                "作者かコミッターの名前かアドレス（一覧の {entry} 行目）",
                entry = entry
            ));
        }
    }

    fn print(&self, head: &str) -> i32 {
        if self.is_empty() {
            return 0;
        }
        eprintln!("{head}");
        for place in self.places.iter().take(PLACES) {
            eprintln!("  {place}");
        }
        if self.places.len() > PLACES {
            let count = self.places.len() - PLACES;
            eprintln!("  {}", msg!("publish_check.more", "ほか {count} 件", count = count));
        }
        if self.address {
            eprintln!(
                "{}",
                msg!(
                    "publish_check.set_address",
                    "アドレスは `git config user.email '<ID>+<ユーザ名>@users.noreply.github.com'` で設定する（ID とユーザ名は https://github.com/settings/emails に出る）。`--author` で指定する作者も noreply にする。"
                )
            );
        }
        1
    }

    pub fn stop_commit(self) -> i32 {
        self.print(&msg!(
            "publish_check.stopped_commit",
            "公開しない名前かアドレスがあるので、commit を停止した:"
        ))
    }

    pub fn stop_push(self, commits: usize) -> i32 {
        self.print(&msg!(
            "publish_check.stopped_push",
            "公開しない名前かアドレスがあるので、push を停止した（相手にまだ無い commit は {commits} 件）:",
            commits = commits
        ))
    }
}
