//! A stand-in for tmux that gives no answer to one named call and is the real tmux for every other. It refuses in words that do not say that anything is absent, so it takes the path of a timeout
//! without waiting for one (→ docs/decisions/architecture.md#tmux-が答えないことは無いことと分ける).

use std::path::Path;

/// What the stand-in refuses with, and so what a command says when it stops.
pub const LOST: &str = "lost server";

/// Puts a `tmux` into `bindir` (first on the PATH of what a table runs) that fails every call whose arguments hold `call`.
pub fn answer_lost(bindir: &Path, call: &str) {
    refuse(bindir, call, LOST);
}

/// The same stand-in, refusing with `words`: with words of tmux that say a thing is absent, it is a refusal and not a lost answer.
pub fn refuse(bindir: &Path, call: &str, words: &str) {
    let real = std::env::var_os("PATH")
        .and_then(|path| {
            std::env::split_paths(&path)
                .map(|dir| dir.join("tmux"))
                .find(|tmux| tmux.is_file())
        })
        .expect("tmux on PATH");
    super::write_exec(
        &bindir.join("tmux"),
        &format!(
            "#!/bin/sh\ncase \"$*\" in\n  *'{call}'*) echo \"{words}\" >&2; exit 1 ;;\nesac\nexec '{}' \"$@\"\n",
            real.display()
        ),
    );
}
