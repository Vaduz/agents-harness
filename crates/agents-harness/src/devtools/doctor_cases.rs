//! Entry point of doctor-cases.

use std::process::Command;

use crate::{config, msg, pin};

/// The description for `doctor-cases -h`.
pub fn description() -> String {
    msg!(
        "doctor_cases.help",
        "点検のテーブルテストを実行する。

    harness doctor-cases [<テストの名前の絞り込み>...]

実行するもの:
- clone のルートで `mise exec -- cargo test --quiet --test doctor` を実行する（crates/agents-harness/tests/doctor.rs）。
- 引数はテストの名前の絞り込みとして cargo test に渡す。`-` で始まる引数は受け付けない。

出力は cargo test の出力。crate（crates/agents-harness/Cargo.toml）か mise が無い clone では、実行していないことを 1 行出す。

終了コード:
    0  テストが成功した。crate か mise が無いときも 0
    2  引数の誤り、ハーネスのリポジトリでない
    ほかは cargo test の終了コード。mise を起動できないときは 1

詳細は {ref:docs/development.md#rust-のテスト}。"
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
        println!("doctor-cases: {CRATE_MANIFEST} が無いので実行していない");
        return 0;
    }
    let Some(mise) = pin::mise::find_mise() else {
        println!(
            "doctor-cases: mise が無いので実行していない（Rust のテストは mise の cargo で実行する。インストール: https://mise.jdx.dev/）"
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
