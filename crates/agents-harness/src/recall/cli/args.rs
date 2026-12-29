//! The arguments of `harness recall`.

use crate::msg;
use crate::period::{self, Conflict, MAX_DAYS, Period};
use crate::recall::core::item::Who;

/// How many characters of context a hit shows on each side of the match, when `--width` is not given.
pub const DEFAULT_WIDTH: usize = 60;

/// How many hits a search shows, when `--limit` is not given (the newest).
pub const DEFAULT_LIMIT: usize = 50;

/// What narrows the sessions and the items, for every verb that reads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Narrow {
    pub period: Option<Period>,
    pub role: Option<String>,
    pub clone: Option<String>,
    pub worker: Option<u32>,
    pub agent: Option<String>,
    pub session: Option<String>,
    pub issue: Option<String>,
    pub who: Vec<Who>,
    pub all: bool,
    pub json: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Search {
        terms: Vec<String>,
        narrow: Narrow,
        width: usize,
        limit: usize,
    },
    Show {
        session: String,
        narrow: Narrow,
    },
    List {
        narrow: Narrow,
    },
    Sweep,
    Import {
        check: bool,
        agent: Option<String>,
        json: bool,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    Help,
    Run(Box<Command>),
}

fn need_value(flag: &str) -> String {
    msg!("recall.need_value", "{flag} には値が要る", flag = flag)
}

/// `YYYY-MM-DD` that is a date of the calendar.
fn date(flag: &str, text: &str) -> Result<String, String> {
    period::date(text).ok_or_else(|| {
        msg!(
            "recall.bad_date",
            "{flag} は YYYY-MM-DD の日付で書く（{value} は読めない）",
            flag = flag,
            value = text
        )
    })
}

fn bad_number(flag: &str, text: &str, least: u64, most: u64) -> String {
    msg!(
        "recall.bad_number",
        "{flag} は {least} 以上 {most} 以下の整数（{value} は読めない）",
        flag = flag,
        least = least,
        most = most,
        value = text
    )
}

fn number(flag: &str, text: &str, least: u64, most: u64) -> Result<u64, String> {
    text.parse::<u64>()
        .ok()
        .filter(|value| (least..=most).contains(value))
        .ok_or_else(|| bad_number(flag, text, least, most))
}

/// The flags that narrow, taken out of `args`; what is left is returned in order (the words of a search, the session of `show`) with the flags of the verb that were not taken.
///
/// What `narrow` takes out of the arguments: the narrowing, the arguments left, and the flags of the verb it did not take (with their values).
type Taken = (Narrow, Vec<String>, Vec<(String, Option<String>)>);

fn narrow(args: &[String], own: &[&str]) -> Result<Taken, String> {
    let mut narrow = Narrow::default();
    let (mut days, mut since, mut until) = (None, None, None);
    let mut rest: Vec<String> = Vec::new();
    let mut taken: Vec<(String, Option<String>)> = Vec::new();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        let mut value = |flag: &str| iter.next().cloned().ok_or_else(|| need_value(flag));
        match arg.as_str() {
            "--all" => narrow.all = true,
            "--json" => narrow.json = true,
            "--days" => {
                let text = value("--days")?;
                days = Some(period::days(&text).ok_or_else(|| bad_number("--days", &text, 1, u64::from(MAX_DAYS)))?);
            }
            "--since" => since = Some(date("--since", &value("--since")?)?),
            "--until" => until = Some(date("--until", &value("--until")?)?),
            "--role" => narrow.role = Some(value("--role")?),
            "--clone" => narrow.clone = Some(value("--clone")?),
            "--worker" => narrow.worker = Some(number("--worker", &value("--worker")?, 1, 999)? as u32),
            "--agent" => {
                let agent = value("--agent")?;
                if !["claude", "codex"].contains(&agent.as_str()) {
                    return Err(msg!(
                        "recall.bad_agent",
                        "--agent は claude か codex（{value} は知らない）",
                        value = agent
                    ));
                }
                narrow.agent = Some(agent);
            }
            "--session" => narrow.session = Some(value("--session")?),
            "--issue" => narrow.issue = Some(value("--issue")?),
            "--who" => {
                let word = value("--who")?;
                narrow.who.push(Who::parse(&word).ok_or_else(|| {
                    msg!(
                        "recall.bad_who",
                        "--who は user・notice・agent・command のどれか（{value} は知らない）",
                        value = word
                    )
                })?);
            }
            flag if own.contains(&flag) => taken.push((flag.to_string(), Some(value(flag)?))),
            flag if flag.starts_with("--") => {
                return Err(msg!(
                    "recall.unknown_arg",
                    "知らない引数: {arg}（使えるフラグは harness recall --help）",
                    arg = flag
                ));
            }
            other => rest.push(other.to_string()),
        }
    }
    narrow.period = match period::from_flags(days, since, until) {
        Ok(period) => period,
        Err(Conflict::DaysAndDates) => {
            return Err(msg!(
                "recall.days_and_dates",
                "--days と --since・--until は一緒に使えない"
            ));
        }
        Err(Conflict::UntilAlone) => return Err(msg!("recall.until_alone", "--until は --since と一緒に使う")),
        Err(Conflict::UntilBeforeSince) => {
            return Err(msg!(
                "recall.until_before_since",
                "--until は --since と同じか、それより後の日付にする"
            ));
        }
    };
    if narrow.issue.is_some() && narrow.all {
        return Err(msg!(
            "recall.issue_and_all",
            "--issue はコマンドを実行したリポジトリの担当の記録で絞るので、--all とは一緒に使えない"
        ));
    }
    if narrow.worker.is_some() && narrow.clone.is_some() {
        return Err(msg!(
            "recall.worker_and_clone",
            "--worker と --clone は一緒に使えない（どちらも clone を決める）"
        ));
    }
    Ok((narrow, rest, taken))
}

/// The flags of `import`: `--check`, `--agent claude|codex` and `--json`. It takes no other argument, and no narrowing (what it takes in is decided by where the sessions worked).
fn import(args: &[String]) -> Result<Command, String> {
    let (mut check, mut json, mut agent) = (false, false, None);
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--check" => check = true,
            "--json" => json = true,
            "--agent" => {
                let name = iter.next().cloned().ok_or_else(|| need_value("--agent"))?;
                if !["claude", "codex"].contains(&name.as_str()) {
                    return Err(msg!(
                        "recall.bad_agent",
                        "--agent は claude か codex（{value} は知らない）",
                        value = name
                    ));
                }
                agent = Some(name);
            }
            flag if flag.starts_with("--") => {
                return Err(msg!(
                    "recall.unknown_arg",
                    "知らない引数: {arg}（使えるフラグは harness recall --help）",
                    arg = flag
                ));
            }
            other => {
                return Err(msg!(
                    "recall.unexpected_import",
                    "余分な引数: {arg}（import が取るのは --check・--agent・--json だけ）",
                    arg = other
                ));
            }
        }
    }
    Ok(Command::Import { check, agent, json })
}

pub fn read_request(args: &[String]) -> Result<Request, String> {
    let Some((verb, rest)) = args.split_first() else {
        return Err(msg!(
            "recall.no_verb",
            "search・show・list・sweep・import のどれかを書く（harness recall --help）"
        ));
    };
    if matches!(verb.as_str(), "-h" | "--help") || rest.iter().any(|arg| matches!(arg.as_str(), "-h" | "--help")) {
        return Ok(Request::Help);
    }
    Ok(Request::Run(Box::new(match verb.as_str() {
        "search" => {
            let (narrow, terms, taken) = narrow(rest, &["--width", "--limit"])?;
            if terms.is_empty() {
                return Err(msg!("recall.no_term", "search には探す語が 1 つ以上要る"));
            }
            let mut width = DEFAULT_WIDTH;
            let mut limit = DEFAULT_LIMIT;
            for (flag, value) in taken {
                let value = value.unwrap_or_default();
                if flag == "--width" {
                    width = number("--width", &value, 0, 2000)? as usize;
                } else {
                    limit = number("--limit", &value, 1, 100_000)? as usize;
                }
            }
            Command::Search {
                terms,
                narrow,
                width,
                limit,
            }
        }
        "show" => {
            let (narrow, mut rest, _) = narrow(rest, &[])?;
            if rest.len() != 1 {
                return Err(msg!(
                    "recall.show_one",
                    "show にはセッションを 1 つ渡す（識別子か、その先頭。harness recall list で探す）"
                ));
            }
            Command::Show {
                session: rest.remove(0),
                narrow,
            }
        }
        "list" => {
            let (narrow, rest, _) = narrow(rest, &[])?;
            if let Some(extra) = rest.first() {
                return Err(msg!(
                    "recall.unexpected",
                    "余分な引数: {arg}（list は引数を取らない。絞るにはフラグを使う）",
                    arg = extra
                ));
            }
            Command::List { narrow }
        }
        "import" => import(rest)?,
        "sweep" => {
            if let Some(extra) = rest.first() {
                return Err(msg!(
                    "recall.unexpected_sweep",
                    "余分な引数: {arg}（sweep は引数を取らない。コマンドを実行したリポジトリだけを回収する）",
                    arg = extra
                ));
            }
            Command::Sweep
        }
        other => {
            return Err(msg!(
                "recall.unknown_verb",
                "知らない動詞: {verb}（search・show・list・sweep・import）",
                verb = other
            ));
        }
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(args: &[&str]) -> Result<Request, String> {
        read_request(&args.iter().map(ToString::to_string).collect::<Vec<_>>())
    }

    fn search(args: &[&str]) -> (Vec<String>, Narrow, usize, usize) {
        match read(args).unwrap() {
            Request::Run(command) => match *command {
                Command::Search {
                    terms,
                    narrow,
                    width,
                    limit,
                } => (terms, narrow, width, limit),
                other => panic!("{other:?}"),
            },
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_search_takes_its_words_and_the_flags_that_narrow_in_any_order() {
        let (terms, narrow, width, limit) = search(&[
            "search",
            "保管",
            "--role",
            "worker",
            "hook",
            "--worker",
            "2",
            "--who",
            "agent",
            "--who",
            "user",
            "--since",
            "2026-11-01",
            "--json",
            "--width",
            "10",
            "--limit",
            "5",
        ]);
        assert_eq!(terms, ["保管", "hook"]);
        assert_eq!((narrow.role.as_deref(), narrow.worker), (Some("worker"), Some(2)));
        assert_eq!(narrow.who, [Who::Agent, Who::User]);
        assert_eq!(
            narrow.period,
            Some(Period::Dates {
                since: "2026-11-01".into(),
                until: None
            })
        );
        assert!(narrow.json && !narrow.all);
        assert_eq!((width, limit), (10, 5));
        // With no flag: the defaults, and every repository's is not asked for.
        let (_, narrow, width, limit) = search(&["search", "x"]);
        assert_eq!(
            (narrow, width, limit),
            (Narrow::default(), DEFAULT_WIDTH, DEFAULT_LIMIT)
        );
        assert!(search(&["search", "x", "--all"]).1.all);
    }

    #[test]
    fn show_list_and_sweep_take_what_they_need_and_help_is_told_anywhere() {
        assert!(matches!(
            read(&["show", "claude-0a1b"]),
            Ok(Request::Run(command)) if matches!(*command, Command::Show { .. })
        ));
        assert!(matches!(
            read(&["list", "--role", "worker"]),
            Ok(Request::Run(command)) if matches!(*command, Command::List { .. })
        ));
        assert_eq!(read(&["sweep"]), Ok(Request::Run(Box::new(Command::Sweep))));
        for args in [&["-h"][..], &["--help"], &["search", "-h"], &["list", "--help"]] {
            assert_eq!(read(args), Ok(Request::Help), "{args:?}");
        }
    }

    #[test]
    fn import_takes_check_agent_and_json_and_nothing_that_narrows() {
        assert_eq!(
            read(&["import"]),
            Ok(Request::Run(Box::new(Command::Import {
                check: false,
                agent: None,
                json: false
            })))
        );
        assert_eq!(
            read(&["import", "--json", "--check", "--agent", "codex"]),
            Ok(Request::Run(Box::new(Command::Import {
                check: true,
                agent: Some("codex".into()),
                json: true
            })))
        );
        // Failing: an agent that is not known, a missing value, a narrowing flag, `--all`, and a word.
        for (args, word) in [
            (&["import", "--agent", "gemini"][..], "gemini"),
            (&["import", "--agent"], "--agent"),
            (&["import", "--role", "worker"], "--role"),
            (&["import", "--all"], "--all"),
            (&["import", "claude-0a1b"], "claude-0a1b"),
        ] {
            let err = read(args).unwrap_err();
            assert!(err.contains(word), "{args:?}: {err}");
        }
        assert_eq!(read(&["import", "--help"]), Ok(Request::Help));
    }

    #[test]
    fn a_wrong_argument_is_refused_with_its_name() {
        let rows: [(&[&str], &str); 14] = [
            (&[], "search・show"),
            (&["find"], "find"),
            (&["search"], "語"),
            (&["search", "x", "--wat"], "--wat"),
            (&["search", "x", "--days", "0"], "--days"),
            (&["search", "x", "--days", "3", "--since", "2026-11-01"], "--days"),
            (&["search", "x", "--until", "2026-11-01"], "--until"),
            (
                &["search", "x", "--since", "2026-11-02", "--until", "2026-11-01"],
                "--until",
            ),
            (&["search", "x", "--since", "yesterday"], "yesterday"),
            (&["search", "x", "--agent", "gemini"], "gemini"),
            (&["search", "x", "--who", "robot"], "robot"),
            (&["search", "x", "--issue", "5", "--all"], "--issue"),
            (&["search", "x", "--worker", "2", "--clone", "a"], "--worker"),
            (&["show"], "セッション"),
        ];
        for (args, word) in rows {
            let err = read(args).unwrap_err();
            assert!(err.contains(word), "{args:?}: {err}");
        }
        assert!(read(&["list", "extra"]).is_err());
        assert!(read(&["sweep", "--all"]).is_err());
        // A flag with no value.
        assert!(read(&["search", "x", "--role"]).is_err());
    }
}
