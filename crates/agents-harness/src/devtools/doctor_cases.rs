//! Entry point of doctor-cases.

use std::process::Command;

use crate::{config, msg, pin};

/// The description for `doctor-cases -h`.
pub fn description() -> String {
    msg!(
        "doctor_cases.help",
        "点検の判定表を回す。

    harness doctor-cases [<テストの名前の絞り込み>...]

点検の判定表は crate の統合テスト（crates/agents-harness/tests/doctor.rs）なので、clone のルートで
`mise exec -- cargo test --quiet --test doctor` を起動し、終了コードをそのまま返す（check --harness の rust の工程と同じ起動方法）。
引数はテストの名前の絞り込みとして cargo test に渡す。`-` で始まる引数は絞り込みでないので、何も回さず終了コード 2 で止める。

crate（crates/agents-harness/Cargo.toml）か mise が無い clone では、回していないことを 1 行出して 0 で終わる（道具が無いマシンで
赤くしない）。ハーネスのリポジトリでだけ回る（入口の開発用の下位コマンド）。"
    )
}

/// Location of the crate (relative to the clone root).
const CRATE_MANIFEST: &str = "crates/agents-harness/Cargo.toml";

pub fn main(args: &[String]) -> i32 {
    // The arguments are test-name filters, so a flag is a usage error and nothing runs (cargo test would answer it with 101).
    if let Some(code) = crate::args::refuse_unknown_flag("doctor-cases", args) {
        return code;
    }
    let root = config::repo_root::root();
    if !root.join(CRATE_MANIFEST).is_file() {
        println!("doctor-cases: {CRATE_MANIFEST} が無いので回していない");
        return 0;
    }
    let Some(mise) = pin::mise::find_mise() else {
        println!(
            "doctor-cases: mise が無いので回していない（Rust の判定表は mise の cargo で回す。入れる: https://mise.jdx.dev/）"
        );
        return 0;
    };
    let mut command = Command::new(mise);
    command
        .args(["exec", "--", "cargo", "test", "--quiet", "--test", "doctor"])
        .current_dir(root);
    if !args.is_empty() {
        command.arg("--").args(args);
    }
    match command.status() {
        Ok(status) => status.code().unwrap_or(1),
        Err(err) => {
            eprintln!("doctor-cases: cargo を起動できない: {err}");
            1
        }
    }
}
