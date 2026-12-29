//! The shared part of the subcommands that compare their text with the `-h` output of this executable (`help-comments`,
//! `commands-doc`, `command-forms`): starting this executable with `<name> -h` in a language, a few jobs at a time, and the
//! lines of an output with trailing spaces and trailing blank lines dropped. The source of truth of a subcommand's description is
//! `-h` (→ docs/decisions/docs-checks.md#下位コマンドの説明の正本は--h-でありコードのディスパッチャーのコメントに写す); each of the three reads it through this
//! file, so that no one of them reads another's body.

use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::i18n::{self, Lang};
use crate::{pin, process};

/// The seconds one `<name> -h` may take.
const HELP_TIMEOUT: u64 = 60;

/// The lines of an output with trailing spaces and trailing blank lines dropped.
pub(super) fn output_lines(output: &str) -> Vec<String> {
    let mut lines: Vec<String> = output.lines().map(|line| line.trim_end().to_string()).collect();
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines
}

/// This executable, which gives the `-h` output.
pub(super) fn help_exe() -> Result<std::path::PathBuf, String> {
    pin::exe::current_exe()
        .or_else(|| std::env::current_exe().ok())
        .ok_or_else(|| "この実行ファイルのパスを取得できない".to_string())
}

/// Gets the output of this executable started with `args` (such as `<name> -h`) in `lang`.
pub(super) fn help_output(exe: &Path, root: &Path, args: &[&str], lang: Lang) -> Result<String, String> {
    let shown = args.join(" ");
    let done = process::timed::run_with_env(exe, args, root, HELP_TIMEOUT, &[(i18n::language::ENV, lang.code())])
        .map_err(|_| format!("{shown} を実行できなかった（{HELP_TIMEOUT} 秒でタイムアウトした場合を含む）"))?;
    if !done.success() {
        return Err(format!("{shown} が終了コード {:?} で終わった", done.code));
    }
    Ok(done.stdout)
}

/// Gets the output of every job (the arguments and the language), a few at a time. The outputs are in the order of `jobs`, and the
/// error is the one of the first job in that order that failed, whatever order the jobs finish in.
pub(super) fn help_outputs(exe: &Path, root: &Path, jobs: &[(&[&str], Lang)]) -> Result<Vec<String>, String> {
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<Option<Result<String, String>>>> = Mutex::new(jobs.iter().map(|_| None).collect());
    let workers = std::thread::available_parallelism()
        .map_or(1, std::num::NonZero::get)
        .min(jobs.len());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::SeqCst);
                    let Some((args, lang)) = jobs.get(index) else { break };
                    let output = help_output(exe, root, args, *lang);
                    results.lock().expect("result slots")[index] = Some(output);
                }
            });
        }
    });
    results
        .into_inner()
        .expect("result slots")
        .into_iter()
        .map(|output| output.expect("job result"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The outputs of the parallel start are in the order of the jobs, and when two jobs fail the error is the first one in that
    /// order, even though the later one ends sooner.
    #[test]
    fn help_outputs_keep_the_order_and_report_the_first_failure_in_it() {
        let sh = Path::new("/bin/sh");
        let root = Path::new("/");
        let scripts: Vec<String> = (0..40).map(|n| format!("echo {n}")).collect();
        let jobs: Vec<(Vec<&str>, Lang)> = scripts
            .iter()
            .map(|script| (vec!["-c", script.as_str()], Lang::Ja))
            .collect();
        let jobs: Vec<(&[&str], Lang)> = jobs.iter().map(|(args, lang)| (args.as_slice(), *lang)).collect();
        let outputs = help_outputs(sh, root, &jobs).expect("all succeed");
        let want: Vec<String> = (0..40).map(|n| format!("{n}\n")).collect();
        assert_eq!(outputs, want);

        let slow = ["-c", "sleep 0.3; exit 3"];
        let fast = ["-c", "exit 4"];
        let ok = ["-c", "echo ok"];
        let jobs: Vec<(&[&str], Lang)> = vec![(&ok, Lang::En), (&slow, Lang::En), (&fast, Lang::Ja), (&ok, Lang::Ja)];
        assert_eq!(
            help_outputs(sh, root, &jobs),
            Err("-c sleep 0.3; exit 3 が終了コード Some(3) で終わった".to_string())
        );
        assert_eq!(help_outputs(sh, root, &[]), Ok(Vec::new()));
    }
}
