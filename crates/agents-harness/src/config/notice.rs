//! The line a subcommand writes before it runs when the settings file is there and cannot be read, and the mark that keeps
//! the processes started under it from writing it again (→ docs/decisions/config.md#読めない設定ファイルはサブコマンドの入口で標準エラー出力に知らせる).

use std::ffi::OsString;

use super::load;

/// The environment variable that holds the path of the settings file whose line has been written already.
pub const ENV: &str = "AGENTS_HARNESS_SETTINGS_NOTICED";

/// The line to write (None when there is none: the file is missing or was read).
pub fn line() -> Option<String> {
    Some(load::unreadable_warning()).filter(|line| !line.is_empty())
}

/// Writes the line on standard error, unless a process above this one has written it for the same file.
pub fn write() {
    write_unless(std::env::var_os(ENV), |line| eprintln!("{line}"));
}

fn write_unless(noticed: Option<OsString>, write: impl FnOnce(&str)) {
    if let Some(line) = line()
        && noticed.as_deref() != Some(load::config_path().as_os_str())
    {
        write(&line);
    }
}

/// The variable to give a process whose output is shown together with this one's (None when there is no line). It holds the
/// path, so that a process working on another repository still writes its own line.
pub fn child_env() -> Option<(&'static str, OsString)> {
    line().map(|_| (ENV, load::config_path().into_os_string()))
}
