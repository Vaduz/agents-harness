//! Reading the body of a message to send, from the flag, a file, or standard input.

use std::io::Read;

use super::args::BodySource;
use crate::msg;

/// The body from its source. The reason if it cannot be read: a file that is missing or not UTF-8, or standard input that is a terminal (waiting for a person would hang an agent's command).
pub fn read_body(source: &BodySource) -> Result<String, String> {
    match source {
        BodySource::Inline(text) => Ok(text.clone()),
        BodySource::File(path) => std::fs::read_to_string(path).map_err(|err| {
            msg!(
                "message.body_file",
                "--body-file {path} を読めない: {err}",
                path = path,
                err = err
            )
        }),
        BodySource::Stdin => {
            // SAFETY: isatty only inspects the descriptor.
            if unsafe { libc::isatty(libc::STDIN_FILENO) } == 1 {
                return Err(msg!(
                    "message.stdin_tty",
                    "本文が無い。--body、--body-file、標準入力のどれかで渡して、もう一度実行する（標準入力がターミナルなので、入力を待たない）"
                ));
            }
            let mut text = String::new();
            std::io::stdin()
                .read_to_string(&mut text)
                .map_err(|err| msg!("message.stdin_read", "標準入力を読めない: {err}", err = err))?;
            Ok(text)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;

    #[test]
    fn a_body_comes_from_the_flag_or_a_file_and_a_missing_file_stops() {
        assert_eq!(read_body(&BodySource::Inline("本文".into())), Ok("本文".to_string()));
        let scratch = TempDir::new("message-body-").unwrap();
        let path = scratch.path.join("body.txt");
        std::fs::write(&path, "ファイルの本文\n").unwrap();
        assert_eq!(
            read_body(&BodySource::File(path.display().to_string())),
            Ok("ファイルの本文\n".to_string())
        );
        assert!(read_body(&BodySource::File(scratch.path.join("none").display().to_string())).is_err());
        std::fs::write(&path, [0xff, 0xfe]).unwrap();
        assert!(read_body(&BodySource::File(path.display().to_string())).is_err());
    }
}
