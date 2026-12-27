//! The model and effort of a Worker, chosen by the Worker's number: the odd-numbered Workers and the even-numbered Workers each have a profile in `[launch]`
//! (`worker_odd_model`, `worker_odd_effort`, `worker_even_model`, `worker_even_effort`). A profile carries a model and an effort and nothing else: no other flag can be given per Worker.
//! The profile replaces the `--model` and `--effort` of `worker_flags` where they are, and is appended only when there are none.
//! Claude only: a Codex Worker has no profile (→ docs/decisions/restart.md#worker-のモデルと-effort-は番号が奇数か偶数かで設定のプロファイルを選ぶ).

use std::path::Path;

use crate::config::typed::python_text;
use crate::config::value::Value;
use crate::msg;

/// The effort levels `--effort` and the effort slider of Claude Code take (Claude Code 2.1.325).
pub const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

/// The model and the effort a Worker is to run with. A part that is `None` is left to `worker_flags`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    pub model: Option<String>,
    pub effort: Option<String>,
}

impl Profile {
    /// Whether the profile says nothing (neither a model nor an effort).
    pub fn is_empty(&self) -> bool {
        self.model.is_none() && self.effort.is_none()
    }

    /// The profile in words, `model sonnet, effort high` (a missing part is left out).
    pub fn describe(&self) -> String {
        let mut parts = Vec::new();
        if let Some(model) = &self.model {
            parts.push(format!("model {model}"));
        }
        if let Some(effort) = &self.effort {
            parts.push(format!("effort {effort}"));
        }
        if parts.is_empty() {
            "-".to_string()
        } else {
            parts.join(", ")
        }
    }
}

/// The number of the Worker whose clone is `clone`, for the Organizer's clone `org_root`: the clone is `<name><number>` under the same parent (`agents-harness2` is 2 for `agents-harness`). The name of the Organizer's clone is
/// taken off first, so that a name that ends in digits (`app1` → `app12`) gives 2 and not 12. None for any other directory, the Organizer's own clone included.
pub fn number_in(org_root: &Path, clone: &Path) -> Option<u32> {
    crate::worker_clone::clone_number(
        clone,
        crate::worker_clone::clones_parent(org_root),
        &crate::worker_clone::repo_name(org_root),
    )
    .map(|(number, _)| number)
}

/// Whether `model` is written the way Claude Code takes a model (an alias such as `sonnet`, or an id such as `claude-sonnet-5-5` or `opus[1m]`), so that it is one word to the shell and to the picker.
fn model_is_plain(model: &str) -> bool {
    !model.is_empty()
        && !model.starts_with('-')
        && model
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-' | '[' | ']' | ':'))
}

/// Where a value that is checked came from, for the sentence that refuses it: a key of `[launch]`, or an argument of a command (`--model`). The sentence names it in the display language, so that the one who typed it can find it.
#[derive(Clone, Copy, Debug)]
pub enum Place<'a> {
    Setting(&'a str),
    Argument(&'a str),
}

impl Place<'_> {
    fn named(self) -> String {
        match self {
            Place::Setting(key) => msg!("launch.profile_place_key", "[launch] の {key}", key = key),
            Place::Argument(flag) => msg!("launch.profile_place_arg", "引数 {flag}", flag = flag),
        }
    }
}

/// A checked effort or model from the text of a key or an argument (empty is "not written"). Err is the reason the value is refused.
fn checked(place: Place, text: &str, is_effort: bool) -> Result<Option<String>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    if is_effort {
        if EFFORTS.contains(&text) {
            return Ok(Some(text.to_string()));
        }
        return Err(msg!(
            "launch.profile_bad_effort",
            "{place} が {value} になっている（書けるのは {allowed}）",
            place = place.named(),
            value = text,
            allowed = EFFORTS.join(" / ")
        ));
    }
    if model_is_plain(text) {
        return Ok(Some(text.to_string()));
    }
    Err(msg!(
        "launch.profile_bad_model",
        "{place} が {value} になっている（モデルは、別名か id を 1 語で書く。空白と先頭の - は書けない）",
        place = place.named(),
        value = text
    ))
}

/// The profile of a model and an effort as written (empty is "not written"), each checked and named by its own place in the sentence that refuses it.
pub fn checked_profile(model: (Place, &str), effort: (Place, &str)) -> Result<Profile, String> {
    Ok(Profile {
        model: checked(model.0, model.1, false)?,
        effort: checked(effort.0, effort.1, true)?,
    })
}

/// The profile for the Worker `number`, read from the four keys of `[launch]`: the odd keys for an odd number, the even keys for an even one. Err is the reason a written value is refused.
pub fn profile_for(values: &[(String, Value)], number: u32) -> Result<Profile, String> {
    let (model_key, effort_key) = if number % 2 == 1 {
        ("WORKER_ODD_MODEL", "WORKER_ODD_EFFORT")
    } else {
        ("WORKER_EVEN_MODEL", "WORKER_EVEN_EFFORT")
    };
    let (model_name, effort_name) = (model_key.to_lowercase(), effort_key.to_lowercase());
    checked_profile(
        (Place::Setting(&model_name), &python_text(values, model_key)),
        (Place::Setting(&effort_name), &python_text(values, effort_key)),
    )
}

/// The flags with the profile applied: the `--model` and `--effort` the profile names are replaced where `flags` has them (both `--model <v>` and `--model=<v>`; the first one is replaced in its place, the others are removed),
/// and appended only when `flags` has none. Nothing is relied on of "the last flag wins". Nothing is changed when the profile is empty, so a repository that writes no profile keeps its launch line as it was.
pub fn apply(flags: &[String], profile: &Profile) -> Vec<String> {
    if profile.is_empty() {
        return flags.to_vec();
    }
    let mut out = Vec::with_capacity(flags.len() + 4);
    let (mut model_done, mut effort_done) = (false, false);
    let mut index = 0;
    while index < flags.len() {
        let flag = flags[index].as_str();
        index += 1;
        let (name, has_value) = match flag.split_once('=') {
            Some((name, _)) => (name, true),
            None => (flag, false),
        };
        let slot = match (name, profile.model.as_ref(), profile.effort.as_ref()) {
            ("--model", Some(model), _) => Some((&mut model_done, "--model", model)),
            ("--effort", _, Some(effort)) => Some((&mut effort_done, "--effort", effort)),
            _ => None,
        };
        let Some((done, name, value)) = slot else {
            out.push(flag.to_string());
            continue;
        };
        // `--model <v>`: the value belongs to the flag that is replaced or removed.
        if !has_value {
            index += 1;
        }
        if !*done {
            *done = true;
            out.extend([name.to_string(), value.clone()]);
        }
    }
    if let (Some(model), false) = (&profile.model, model_done) {
        out.extend(["--model".to_string(), model.clone()]);
    }
    if let (Some(effort), false) = (&profile.effort, effort_done) {
        out.extend(["--effort".to_string(), effort.clone()]);
    }
    out
}

#[cfg(test)]
mod tests {
    //! Checks the number of a clone, the odd and even keys, the values that are refused, and how a profile replaces the flags.
    use super::*;
    use crate::test_support::strings;

    /// The values of `[launch]` as the settings fill them (every key of the table), with the pairs written over the defaults.
    fn values(pairs: &[(&str, &str)]) -> Vec<(String, Value)> {
        crate::config::defaults::defaults("launch")
            .into_iter()
            .map(|(key, value)| {
                let written = pairs.iter().find(|(name, _)| *name == key);
                (key.to_string(), written.map_or(value, |(_, text)| Value::str(text)))
            })
            .collect()
    }

    #[test]
    fn a_worker_number_is_read_after_the_name_of_the_organizers_clone() {
        // (description, the Organizer's clone, the directory, number). Failing examples: the Organizer's own clone, another repository, a number with a leading zero.
        let rows: &[(&str, &str, &str, Option<u32>)] = &[
            (
                "passing example: 1 digit",
                "/x/agents-harness",
                "/x/agents-harness2",
                Some(2),
            ),
            (
                "passing example: 2 digits",
                "/x/agents-harness",
                "/x/agents-harness12",
                Some(12),
            ),
            (
                "passing example: a name that ends with a digit",
                "/x/app1",
                "/x/app12",
                Some(2),
            ),
            (
                "passing example: a directory under the clone",
                "/x/agents-harness",
                "/x/agents-harness3/src",
                Some(3),
            ),
            (
                "failing example: the clone of the Organizer itself",
                "/x/agents-harness",
                "/x/agents-harness",
                None,
            ),
            (
                "failing example: the clone of the Organizer itself, with a name that ends with a digit",
                "/x/app1",
                "/x/app1",
                None,
            ),
            (
                "failing example: another repository",
                "/x/agents-harness",
                "/x/other2",
                None,
            ),
            (
                "failing example: a leading 0",
                "/x/agents-harness",
                "/x/agents-harness02",
                None,
            ),
            ("failing example: 0", "/x/agents-harness", "/x/agents-harness0", None),
            (
                "failing example: a different parent",
                "/x/agents-harness",
                "/y/agents-harness2",
                None,
            ),
        ];
        for (label, org, dir, want) in rows {
            assert_eq!(number_in(Path::new(org), Path::new(dir)), *want, "{label}");
        }
    }

    #[test]
    fn odd_numbers_read_the_odd_keys_and_even_numbers_the_even_keys() {
        let written = values(&[
            ("WORKER_ODD_MODEL", "opus"),
            ("WORKER_ODD_EFFORT", "high"),
            ("WORKER_EVEN_MODEL", "sonnet"),
            ("WORKER_EVEN_EFFORT", "medium"),
        ]);
        let want = |model: &str, effort: &str| Profile {
            model: Some(model.to_string()),
            effort: Some(effort.to_string()),
        };
        for number in [1, 3, 5, 7] {
            assert_eq!(profile_for(&written, number), Ok(want("opus", "high")), "{number}");
        }
        for number in [2, 4, 6, 8] {
            assert_eq!(profile_for(&written, number), Ok(want("sonnet", "medium")), "{number}");
        }
        // Failing example: nothing written is an empty profile, so the launch line is as it was.
        assert_eq!(profile_for(&values(&[]), 2), Ok(Profile::default()));
        assert!(profile_for(&values(&[]), 3).unwrap().is_empty());
        // A key of the other parity is not read.
        let only_even = values(&[("WORKER_EVEN_MODEL", "haiku")]);
        assert!(profile_for(&only_even, 3).unwrap().is_empty());
        assert_eq!(profile_for(&only_even, 2).unwrap().model.as_deref(), Some("haiku"));
    }

    #[test]
    fn a_value_that_is_not_a_model_or_an_effort_is_refused_with_its_key() {
        // (description, key, value, the key named in the reason). Failing examples: each is refused. Passing examples: an alias, an id with a suffix, every effort.
        let refused: &[(&str, &str, &str, &str)] = &[
            (
                "failing example: a model with a space",
                "WORKER_ODD_MODEL",
                "sonnet --x",
                "worker_odd_model",
            ),
            (
                "failing example: a model that starts with -",
                "WORKER_EVEN_MODEL",
                "--dangerously-skip-permissions",
                "worker_even_model",
            ),
            (
                "failing example: an unknown effort",
                "WORKER_ODD_EFFORT",
                "ultra",
                "worker_odd_effort",
            ),
            (
                "failing example: another flag in effort",
                "WORKER_EVEN_EFFORT",
                "high --x",
                "worker_even_effort",
            ),
        ];
        for (label, key, value, named) in refused {
            let number = if key.contains("ODD") { 3 } else { 2 };
            let why = profile_for(&values(&[(key, value)]), number).expect_err(label);
            assert!(why.contains(named), "{label}: {why}");
        }
        for model in ["sonnet", "claude-sonnet-5-5", "opus[1m]", "fable"] {
            assert!(
                profile_for(&values(&[("WORKER_ODD_MODEL", model)]), 3).is_ok(),
                "{model}"
            );
        }
        for effort in EFFORTS {
            assert!(
                profile_for(&values(&[("WORKER_ODD_EFFORT", effort)]), 3).is_ok(),
                "{effort}"
            );
        }
    }

    #[test]
    fn a_profile_replaces_the_model_and_effort_of_the_flags_and_nothing_else() {
        let words = |text: &str| strings(&text.split_whitespace().collect::<Vec<_>>());
        let profile = |model: Option<&str>, effort: Option<&str>| Profile {
            model: model.map(str::to_string),
            effort: effort.map(str::to_string),
        };
        // (description, flags, the profile, the result).
        let rows: &[(&str, &str, Profile, &str)] = &[
            (
                "failing example: replaces both at their positions. Other flags keep their order and values",
                "--model sonnet --effort high --advisor opus --remote-control",
                profile(Some("haiku"), Some("low")),
                "--model haiku --effort low --advisor opus --remote-control",
            ),
            (
                "failing example: removes the = form too",
                "--model=sonnet --effort=high --x",
                profile(Some("opus"), Some("max")),
                "--model opus --effort max --x",
            ),
            (
                "failing example: however many times it is written, replaced with 1 at the first position",
                "--model a --model b --effort low",
                profile(Some("c"), None),
                "--model c --effort low",
            ),
            (
                "failing example: appended at the end if not in the flags",
                "--advisor opus",
                profile(Some("sonnet"), Some("medium")),
                "--advisor opus --model sonnet --effort medium",
            ),
            (
                "passing example: a profile with only effort does not touch --model",
                "--model sonnet --effort high",
                profile(None, Some("medium")),
                "--model sonnet --effort medium",
            ),
            (
                "passing example: an empty profile changes nothing",
                "--model sonnet --effort high --x",
                Profile::default(),
                "--model sonnet --effort high --x",
            ),
            (
                "passing example: does not remove another flag that resembles --model",
                "--model-x 1 --effort-y 2",
                profile(Some("a"), Some("low")),
                "--model-x 1 --effort-y 2 --model a --effort low",
            ),
        ];
        for (label, flags, given, want) in rows {
            assert_eq!(apply(&words(flags), given), words(want), "{label}");
        }
    }
}
