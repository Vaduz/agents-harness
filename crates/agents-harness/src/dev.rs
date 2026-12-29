//! Hidden subcommands for development (not shown in the `--help` table. -> docs/architecture.md#サブコマンドの規則).
//!
//! Prints the answers of the library parts (config, pin, delivery, githooks, languages) as JSON (keys sorted, indent 2). Both the read-only
//! forms and the writing forms (`__pin install`, `__githooks write`, `__languages install`, etc.) are run by the integration tests
//! (crates/agents-harness/tests/lib_*.rs) with a closed mise and a temporary clone.
//! The target clone is decided from cwd (`config::repo_root::root()`).

use std::collections::BTreeSet;
use std::io::Write;
use std::path::Path;

use serde_json::{Map, Value as Json, json};

use crate::config::{self, defaults, value::Value};
use crate::delivery::rewrite::{keeps, references};
use crate::delivery::{self, seed};
use crate::{data, githooks, hooks, languages, pin, sha256};

const USAGE: &str = "使い方: harness __config defaults|values|audit|template|scaffold|root
       harness __pin [where [<バージョン>]|install [<バージョン>]|ensure [<バージョン>]|latest|providers|write <バージョン>]
       harness __delivery ledger|tables|content [<配布先>]|rewrite|missing|seed
       harness __githooks [write]
       harness __languages [group <パス>...|install <ツール>...]
       harness __hooks literals
       harness __commands
       harness __test-run | __test-record <dir> <executable> [args...]";

/// The answer. Whether JSON is printed, the output was printed as is (exit code), or a usage error.
enum Out {
    Json(Json),
    Done(i32),
    Usage,
}

/// Launches a hidden subcommand. None if the name is unknown.
pub fn run(name: &str, rest: &[String]) -> Option<i32> {
    let what = rest.first().map_or("", String::as_str);
    let args = rest.get(1..).unwrap_or(&[]);
    let out = match name {
        "__config" => config_case(what),
        "__pin" => pin_case(what, args),
        "__delivery" => delivery_case(what, args),
        "__githooks" => githooks_case(what),
        "__languages" => languages_case(what, args),
        "__hooks" => hooks_case(what),
        "__commands" => commands_case(what),
        // Both take their arguments as they are (→ crate::testrun).
        "__test-run" => Out::Done(crate::testrun::plain_command(config::repo_root::root())),
        "__test-record" => Out::Done(crate::testrun::record_command(rest)),
        _ => return None,
    };
    Some(match out {
        Out::Json(value) => {
            println!("{}", serde_json::to_string_pretty(&value).unwrap_or_default());
            0
        }
        Out::Done(code) => code,
        Out::Usage => {
            eprintln!("{USAGE}");
            2
        }
    })
}

/// The table of the string literals in the bodies of the bundled hooks and the translations of their text (→ docs/decisions/doctor.md#t08-は同梱した-hook-の本体の文字列リテラルの表を読む, docs/decisions/i18n.md#文面は-msg-の印と英語の訳の表で持ち自己検査が欠けと古さを止める). Rows are {"file", "line", "text"}
/// and the translation follows the literal's file and line. The doctor T08 of a derived repository makes the binary in the pinned version's location
/// print this and reads it.
fn hooks_case(what: &str) -> Out {
    match what {
        "literals" => Out::Json(Json::Array(
            hooks::literals::rows()
                .into_iter()
                .map(|row| json!({"file": row.file, "line": row.line, "text": row.text}))
                .collect(),
        )),
        _ => Out::Usage,
    }
}

/// The names and kinds of the table of subcommands (`cli::COMMANDS`), as rows of {"name", "kind"}. The decision table that stops every
/// subcommand on an unknown flag reads it, so that a subcommand added to the table without a row there fails.
fn commands_case(what: &str) -> Out {
    if !what.is_empty() {
        return Out::Usage;
    }
    Out::Json(Json::Array(
        crate::cli::COMMANDS
            .iter()
            .map(|command| {
                let kind = match command.kind {
                    crate::cli::Kind::Module => "module",
                    crate::cli::Kind::Bun(_) => "bun",
                    crate::cli::Kind::Dev => "dev",
                    crate::cli::Kind::Hook => "hook",
                };
                json!({"name": command.name, "kind": kind})
            })
            .collect(),
    ))
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().to_string()
}

fn object<K: ToString, I: IntoIterator<Item = (K, Json)>>(items: I) -> Json {
    Json::Object(
        items
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect::<Map<_, _>>(),
    )
}

fn values_json(values: &[(String, Value)]) -> Json {
    object(values.iter().map(|(name, value)| (name, value.to_json())))
}

fn config_case(what: &str) -> Out {
    let sections = defaults::section_defaults();
    Out::Json(match what {
        "defaults" => object(sections.iter().map(|(section, defaults)| {
            (
                section,
                object(defaults.iter().map(|(name, value)| (name, value.to_json()))),
            )
        })),
        "values" => {
            let values = object(
                sections
                    .iter()
                    .map(|(section, defaults)| (section, values_json(&config::section::values(section, defaults)))),
            );
            let written = object(
                sections
                    .iter()
                    .map(|(section, _)| (section, json!(config::section::section_written(section)))),
            );
            json!({"values": values, "warning": config::load::warning(), "written": written})
        }
        "audit" => config::audit::audit(&sections),
        "template" => {
            print!("{}", config::template::template());
            return Out::Done(0);
        }
        // The template that init places (only the repository line of [language] takes effect). The language is that of the cwd clone's settings.
        "scaffold" => {
            print!("{}", config::template::scaffold_in(crate::i18n::language::repository()));
            return Out::Done(0);
        }
        "root" => {
            let root = config::repo_root::root();
            json!({
                "root": path_text(root),
                "declares_harness": config::repo_root::declares_harness(root),
                "ledger": path_text(&config::repo_root::ledger_path(delivery::template_ledger::ledger::LEDGER, root)),
            })
        }
        _ => return Out::Usage,
    })
}

fn pin_case(what: &str, args: &[String]) -> Out {
    let root = config::repo_root::root();
    let version = args.first().map_or("", String::as_str);
    let reason = |result: Result<Json, String>| match result {
        Ok(value) => json!({"value": value, "reason": ""}),
        Err(why) => json!({"value": null, "reason": why}),
    };
    Out::Json(match what {
        "" => {
            let samples = ["v0.3.0", "0.3.0", "v0.0.2-probe", "probe-121", " v1.2 ", ""];
            let pairs = [
                ("v0.3.1", "v0.3.0"),
                ("v0.3.0", "v0.3.0"),
                ("v0.10.0", "v0.9.9"),
                ("probe", "v0.3.0"),
            ];
            json!({
                "conf_text": pin::files::conf_text("v0.0.0", crate::i18n::language::repository()),
                "find_mise": pin::mise::find_mise().map_or_default(|path| path_text(&path)),
                "header": pin::files::header(crate::i18n::language::repository()),
                "newer": pairs.iter().map(|(a, b)| json!([a, b, pin::version::newer(a, b)])).collect::<Vec<_>>(),
                "read": pin::files::read(root).map(|table| serde_json::to_value(table).unwrap_or(Json::Null)),
                "read_version": pin::files::read_version(root),
                "spec": pin::mise::spec(""),
                "spec_version": pin::mise::spec("v1.2.3"),
                "version_key": object(samples.iter().map(|text| (text, json!(pin::version::version_key(text))))),
            })
        }
        "where" => {
            let place = pin::mise::where_place(root, version);
            let found = place.as_ref().ok().map(|place| {
                json!({"place": path_text(place), "version": pin::exe::place_version(place), "runs_from": pin::exe::runs_from(place)})
            });
            json!({"where": reason(place.map(|place| json!(path_text(&place)))), "place": found})
        }
        "install" => reason(pin::mise::install(root, version).map(|()| json!(true))),
        "ensure" => reason(pin::mise::ensure_installed(root, version).map(|()| json!(true))),
        "latest" => reason(pin::mise::latest(root).map(Json::from)),
        "providers" => reason(
            pin::mise::providers(root).map(|paths| json!(paths.iter().map(|path| path_text(path)).collect::<Vec<_>>())),
        ),
        "write" if !version.is_empty() => {
            return Out::Done(
                match pin::files::write_version(root, version, crate::i18n::language::repository()) {
                    Ok(()) => 0,
                    Err(err) => {
                        eprintln!("{}: {err}", pin::CONF_D);
                        1
                    }
                },
            );
        }
        _ => return Out::Usage,
    })
}

fn delivery_case(what: &str, args: &[String]) -> Out {
    let ledger = match delivery::list::ledger() {
        Ok(ledger) => ledger,
        Err(why) => {
            eprintln!("{why}");
            return Out::Done(1);
        }
    };
    let root = config::repo_root::root();
    let files = delivery::list::delivered_files(&ledger);
    Out::Json(match what {
        "ledger" => json!({
            "files": object(files.iter().map(|(dest, source)| (dest, json!(source)))),
            "trees": delivery::list::delivered_trees(&ledger),
            "symlinks": object(ledger.symlink.iter().map(|(to, target)| (to, json!(target)))),
            "executable": ledger.executable.iter().collect::<BTreeSet<_>>(),
            "moves": delivery::list::moves(&ledger),
            "merge": ledger.merge.iter().map(|item| json!({"from": item.from, "to": item.to, "keys": item.keys})).collect::<Vec<_>>(),
        }),
        "tables" => json!({
            "files": object(delivery::required::FILES.iter().map(|(rel, kind)| (rel, json!(kind)))),
            "trees": object(delivery::required::TREES.iter().map(|(source, dest, kind)| (source, json!([dest, kind])))),
            "skills": delivery::required::SKILLS,
            "links": object(delivery::required::LINKS.iter().map(|(rel, target)| (rel, json!(target)))),
            "merged": object(delivery::required::MERGED.iter().map(|(rel, keys)| (rel, json!(keys)))),
            "claude_wiring": delivery::required::CLAUDE_WIRING,
            "allow_subcommands": delivery::required::ALLOW_SUBCOMMANDS,
            "retired_places": delivery::retired::RETIRED_PLACES,
            "retired_files": delivery::retired::RETIRED_FILES,
            "rewrite_suffixes": references::REWRITE_SUFFIXES,
            "keep_sections": keeps::KEEP_SECTIONS,
            "keep_spots": keeps::KEEP_SPOTS,
        }),
        "content" => match args.first() {
            Some(dest) => {
                let body = files.iter().find(|(key, _)| key == dest).and_then(|(_, source)| {
                    delivery::list::content(&ledger, source, crate::i18n::language::repository())
                });
                let Some(body) = body else {
                    eprintln!("配布するファイルに無い: {dest}");
                    return Out::Done(1);
                };
                let _ = std::io::stdout().write_all(&body);
                return Out::Done(0);
            }
            None => object(files.iter().map(|(dest, source)| {
                (
                    dest,
                    json!(sha256::hex(
                        &delivery::list::content(&ledger, source, crate::i18n::language::repository())
                            .unwrap_or_default()
                    )),
                )
            })),
        },
        "rewrite" => {
            let pairs = delivery::list::moves(&ledger);
            let left = object(
                files
                    .iter()
                    .filter(|(_, source)| source.ends_with(".md"))
                    .map(|(_, source)| {
                        let text = data::text(source).unwrap_or_default();
                        (source, json!(references::rewrite(source, text, &pairs).1))
                    }),
            );
            json!({"left": left, "stale_keeps": keeps::stale_keeps()})
        }
        "missing" => json!(delivery::required::missing(root)),
        "seed" => {
            let probes = ["AGENTS.md", ".github/workflows/ci.yml", ".github", "src/x.py"];
            json!({"seed": seed::seed(root), "is_seed": object(probes.iter().map(|rel| (rel, json!(seed::is_seed(rel, root)))))})
        }
        _ => return Out::Usage,
    })
}

fn githooks_case(what: &str) -> Out {
    let root = config::repo_root::root();
    Out::Json(match what {
        "" => {
            let decided = |expect: bool| {
                let (state, reason) = githooks::decide(root, expect);
                json!([state.name(), reason])
            };
            json!({
                "hooks_dir": githooks::hooks_dir(root),
                "entry": githooks::entry(root),
                "current": githooks::current(root),
                "provider": githooks::provider(root),
                "default_hooks_dir": githooks::default_hooks_dir(root).map(|path| path_text(&path)),
                "other_hooks": githooks::other_hooks(root),
                "decide": decided(false),
                "decide_expect": decided(true),
                "steps_for": githooks::steps_for("<理由>"),
            })
        }
        "write" => json!({"wrote": githooks::write(root)}),
        _ => return Out::Usage,
    })
}

fn languages_case(what: &str, args: &[String]) -> Out {
    let root = config::repo_root::root();
    let either = |result: Result<Json, String>| result.unwrap_or_else(|why| json!({"error": why}));
    Out::Json(match what {
        "" => {
            let active: Vec<String> = languages::linters::active(root)
                .into_iter()
                .map(str::to_string)
                .collect();
            let all: Vec<String> = languages::linters::LINTERS
                .iter()
                .map(|spec| spec.name.to_string())
                .collect();
            let targets = languages::tools::install_targets(&active);
            let node_places = languages::node::PLACES
                .iter()
                .flat_map(|(_, places)| places.iter().copied())
                .collect::<Vec<_>>();
            let probes = [
                concat!(crate::data::package_dir!(), "/code/x.ts"),
                "tsconfig.json",
                "tsconfig.json/x",
                concat!(crate::data::package_dir!(), "/codex"),
            ];
            json!({
                "enabled": either(languages::node::enabled("node", root).map(|(flag, why)| json!([flag, why]))),
                "runner": either(languages::node::runner("node", root).map(Json::from)),
                "checks": either(languages::node::checks("node").map(|items| items.iter().map(Value::to_json).collect())),
                "unknown_language": either(languages::node::enabled("cobol", root).map(|(flag, why)| json!([flag, why]))),
                "missing_places": languages::node::missing_places(root, None),
                "is_under": object(probes.iter().map(|token| (token, json!(languages::node::is_under(&node_places, token))))),
                "linters": object(languages::linters::LINTERS.iter().map(|spec| {
                    (spec.name, json!({
                        "extensions": spec.extensions, "prefix": spec.prefix, "tool": spec.tool,
                        "requires": spec.requires, "uses": spec.uses, "command": spec.command,
                    }))
                })),
                "lint_enabled": languages::linters::enabled(),
                "install_enabled": languages::linters::install_enabled(),
                "skipped": languages::linters::skipped(),
                "group": object(languages::linters::group(&languages::tracked_files(root)).into_iter().map(|(name, hits)| (name, json!(hits)))),
                "active": active,
                "install_targets": targets,
                "install_hint": languages::tools::install_hint(&targets),
                "missing_tools": languages::tools::missing_tools(root, &active),
                "resolve": object(languages::tools::install_targets(&all).into_iter().map(|tool| {
                    let (path, source) = languages::tools::resolve(root, &tool);
                    (tool, json!([path, source]))
                })),
                "linked_tools": object(all.iter().map(|name| (name, json!(languages::tools::linked_tools(root, name))))),
                "path_with": languages::tools::path_with(&["/a/bin/x".to_string(), "y".to_string()], "/usr/bin"),
            })
        }
        "group" => object(
            languages::linters::group(args)
                .into_iter()
                .map(|(name, hits)| (name, json!(hits))),
        ),
        "install" => {
            let (ok, message) = languages::tools::install(root, args, languages::tools::INSTALL_TIMEOUT);
            json!({"ok": ok, "message": message})
        }
        _ => return Out::Usage,
    })
}
