//! Helpers that the groups of the decision table share (running doctor on a clone, reading a row, building the settings).

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use crate::common;
use crate::common::*;
use serde_json::Value;

pub const CONFIG: &str = ".config/agent-harness.toml";

pub const HARNESS_CARGO: &str = "[package]\nname = \"agents-harness\"\nversion = \"0.0.0\"\n";

pub const OTHER_PYPROJECT: &str = "[project]\nname = \"derived-app\"\nversion = \"0.0.0\"\n";

pub const PASS: &str = "pass";

pub const FAIL: &str = "fail";

pub const MISSING: &str = "missing";

// A cell that doctor does not check is `null` in `--json` (the reason is in evidence.notCheckedHere); `cell` returns
// "null" for it.
pub const UNCHECKED: &str = "null";

pub const CELLS: [&str; 3] = ["configured", "installed", "invocation"];

pub const NODE_ITEMS: [&str; 4] = ["C16", "C17", "C18", "C19"];

pub const VERSION: &str = "v0.0.0";

/// Rows of `doctor --json` (id → row), from the result of the run.
pub fn rows_of(done: &Output) -> Rows {
    let rows: Vec<Value> = serde_json::from_slice(&done.stdout).unwrap_or_else(|err| {
        panic!(
            "cannot read the doctor JSON ({err}): {}{}",
            text(&done.stdout),
            text(&done.stderr)
        )
    });
    rows.into_iter()
        .map(|row| (row["id"].as_str().expect("id").to_string(), row))
        .collect()
}

/// Runs `doctor --json` on a clone (without reading the user's git config or the tools on PATH).
pub fn doctor(root: &Path) -> Rows {
    let rows = rows_of(&run_isolated(root, &["doctor", "--json"], &[]));
    assert_t03_passes(&rows);
    rows
}

/// T03 looks at the report of doctor itself, so it passes in every clone these tests build, whatever defects the clone has
/// (a defect is reported with its fix; an `implemented` item hands the user nothing to do beyond a note).
pub fn assert_t03_passes(rows: &Rows) {
    if let Some(row) = rows.get("T03") {
        let tasks: Vec<String> = row["evidence"]["taskOnImplemented"].as_array().map_or_default(|ids| {
            ids.iter()
                .filter_map(Value::as_str)
                .map(|id| format!("{id}: {}", field(&rows[id], "remediation")))
                .collect()
        });
        assert_eq!(field(row, "invocation"), PASS, "T03: {} {tasks:?}", row["evidence"]);
    }
}

pub fn cells(rows: &Rows, id: &str) -> [String; 3] {
    let row = rows.get(id).unwrap_or_else(|| panic!("there is no row for {id}"));
    CELLS.map(|cell| field(row, cell))
}

pub fn cell(rows: &Rows, id: &str, name: &str) -> String {
    field(rows.get(id).unwrap_or_else(|| panic!("there is no row for {id}")), name)
}

/// The `state` of an item (implemented, defect, partial, missing, disabled, skipped).
pub fn state(rows: &Rows, id: &str) -> String {
    cell(rows, id, "state")
}

pub fn evidence<'a>(rows: &'a Rows, id: &str) -> &'a Value {
    &rows.get(id).unwrap_or_else(|| panic!("there is no row for {id}"))["evidence"]
}

pub fn strings(value: &Value) -> Vec<String> {
    value.as_array().map_or_default(|items| {
        items
            .iter()
            .filter_map(|item| item.as_str().map(str::to_string))
            .collect()
    })
}

/// Settings in the distributed form (the all-comment template. What init places).
pub fn template(scratch: &Scratch) -> String {
    let done = run_isolated(&scratch.path, &["__config", "template"], &[]);
    assert_eq!(
        done.status.code(),
        Some(0),
        "cannot print the template: {}",
        text(&done.stderr)
    );
    text(&done.stdout)
}

/// Rewrites one line that is still a comment, keeping it a comment (shifts the value while keeping it the target of
/// T09).
pub fn comment_set(body: &str, old: &str, new: &str) -> String {
    let old = format!("# {old}\n");
    assert!(body.contains(&old), "the template has no line to rewrite: {old}");
    body.replacen(&old, &format!("# {new}\n"), 1)
}

/// Drops one whole comment line (the state where an update added a key).
pub fn comment_drop(body: &str, line: &str) -> String {
    let old = format!("# {line}\n");
    assert!(body.contains(&old), "the template has no line to drop: {old}");
    body.replacen(&old, "", 1)
}

/// Uncomments a line and writes a value (an operation the user performs). The section-heading comment before it is also
/// uncommented.
pub fn uncomment(body: &str, old: &str, new: &str) -> String {
    let mut lines: Vec<String> = body.split('\n').map(str::to_string).collect();
    let index = lines
        .iter()
        .position(|line| line.trim() == format!("# {old}"))
        .unwrap_or_else(|| panic!("the template has no {old}"));
    lines[index] = new.to_string();
    for line in lines[..index].iter_mut().rev() {
        let stripped = line.trim();
        if stripped.starts_with('[') {
            break;
        }
        if let Some(head) = stripped.strip_prefix("# [") {
            *line = format!("[{head}");
            break;
        }
    }
    lines.join("\n")
}

/// A clone in the harness form (places crates/agents-harness/Cargo.toml with the name agents-harness, and tracks
/// `files`).
pub fn harness_tree(scratch: &Scratch, files: &[(&str, &str)]) -> std::path::PathBuf {
    let mut all = vec![(common::HARNESS_MARKER, HARNESS_CARGO)];
    all.extend_from_slice(files);
    git_tree(scratch, &all)
}

pub fn package_file(rel: &str) -> String {
    fs::read_to_string(repo_root().join(rel)).unwrap_or_else(|err| panic!("cannot read {rel}: {err}"))
}

/// The declarations of harness-tools.toml without the line of `tool`. It does not depend on the pinned version, and panics when there is no such line.
pub fn without_tool(tools: &str, tool: &str) -> String {
    let declaration = format!("{tool} = ");
    let kept: String = tools
        .split_inclusive('\n')
        .filter(|line| !line.starts_with(&declaration))
        .collect();
    assert_ne!(kept, tools, "there is no declaration for {tool}");
    kept
}

/// The reason of the condition `id` of an item in `--json` (empty when it has none).
pub fn condition_reason(rows: &Rows, item: &str, id: &str) -> String {
    rows.get(item).unwrap_or_else(|| panic!("there is no row for {item}"))["conditions"]
        .as_array()
        .and_then(|list| list.iter().find(|c| c["id"] == id))
        .map(|c| field(c, "reason"))
        .map_or_else(
            || panic!("{item} has no condition {id}"),
            |reason| if reason == UNCHECKED { String::new() } else { reason },
        )
}

/// The results of the conditions of an item as (id, result), in the order of the row.
pub fn results_of(rows: &Rows, item: &str) -> Vec<(String, String)> {
    conditions_of(rows, item)
        .into_iter()
        .map(|(_, id, result)| (id, result))
        .collect()
}

/// The result of a condition of an item (None when the row has no such condition) and its reason.
pub fn condition(rows: &Rows, item: &str, id: &str) -> Option<(String, String)> {
    rows[item]["conditions"]
        .as_array()?
        .iter()
        .find(|c| field(c, "id") == id)
        .map(|c| (field(c, "result"), c["reason"].as_str().unwrap_or("").to_string()))
}

/// Writes with execute permission (a child process writes. `write_exec` in common).
pub fn write_executable(root: &Path, rel: &str, body: &str) {
    write_exec(&root.join(rel), body);
}

/// In a derived-form clone, changes the distributed-form settings with `edit` and then runs.
pub fn templated_rows(label: &str, files: &[(&str, &str)], edit: impl Fn(String) -> String) -> Rows {
    let scratch = Scratch::new(label);
    let body = edit(template(&scratch));
    let mut all = vec![(CONFIG, body.as_str())];
    all.extend_from_slice(files);
    doctor(&git_tree(&scratch, &all))
}

pub const STEPS: &str = "steps = [{ id = \"own\", cmd = \"true\", lane = \"static\" }]";

pub const SKILL: &str = "---\nname: a\ndescription: 説明。\n---\n\n本文。\n";

/// A derived clone that `init` made, with the two things that keep the exit code at 0 on a machine that has not run
/// `mise install` taken out of the way: the tools that C31 declares are reported as installed by a `mise` in front on
/// PATH (everything but `ls --current` goes to the real mise), and C32's linters that have a target (taplo, and yamllint and actionlint for the delivered workflow and layout) are skipped by
/// the settings. What is left is the rule of the exit code itself. `config` is the whole settings file.
pub const CLEAN_CONFIG: &str =
    "[guard]\nname = \"probe\"\n\n[linters]\nskip = [\"taplo\", \"yamllint\", \"actionlint\"]\n";

pub struct CleanTree<'a> {
    pub tree: DerivedTree<'a>,
    pub path: String,
    /// The PATH with a `mise` whose `ls --current` fails (the observation of the environment fails).
    pub broken_path: String,
}

impl<'a> CleanTree<'a> {
    pub fn new(mise: &'a ClosedMise, config: &str) -> CleanTree<'a> {
        let cases = "[[config]]\nexpect = \"deny\"\ncommand = \"git add -A\"\n";
        let tree = DerivedTree::init(
            mise,
            VERSION,
            &[(".config/agent-harness-cases.toml", cases), (CONFIG, config)],
            true,
        );
        // Every tool the harness declares, and the pinned harness, are installed.
        let declared: toml::Table = fs::read_to_string(tree.root.join(".config/mise/conf.d/harness-tools.toml"))
            .expect("harness-tools.toml")
            .parse()
            .expect("cannot read harness-tools.toml");
        let mut names: Vec<String> = declared["tools"].as_table().expect("[tools]").keys().cloned().collect();
        names.push(TOOL.to_string());
        let listing: serde_json::Map<String, Value> = names
            .into_iter()
            .map(|name| (name, serde_json::json!([{"installed": true}])))
            .collect();
        let fake = mise.scratch.path.join("fake-mise");
        fs::create_dir_all(&fake).expect("fake-mise");
        write(&fake, "ls.json", &Value::Object(listing).to_string());
        write_executable(
            &fake,
            "mise",
            &format!(
                "#!/bin/sh\nif [ \"$1\" = ls ] && [ \"$2\" = --current ]; then cat \"${{0%/*}}/ls.json\"; exit 0; fi\nexec \"{}\" \"$@\"\n",
                mise.mise.display()
            ),
        );
        let original = mise
            .env
            .iter()
            .find(|(key, _)| key == "PATH")
            .map(|(_, value)| value.clone())
            .expect("PATH");
        let broken = mise.scratch.path.join("broken-mise");
        fs::create_dir_all(&broken).expect("broken-mise");
        write_executable(
            &broken,
            "mise",
            &format!(
                "#!/bin/sh\nif [ \"$1\" = ls ] && [ \"$2\" = --current ]; then echo boom >&2; exit 1; fi\nexec \"{}\" \"$@\"\n",
                mise.mise.display()
            ),
        );
        CleanTree {
            tree,
            path: format!("{}:{original}", fake.display()),
            broken_path: format!("{}:{original}", broken.display()),
        }
    }

    pub fn run(&self, args: &[&str]) -> Output {
        self.tree.run_env(None, args, &[("PATH", self.path.as_str())])
    }

    pub fn rows(&self) -> (Rows, i32) {
        let done = self.run(&["doctor", "--json"]);
        let code = done.status.code().unwrap_or(-1);
        (rows_of(&done), code)
    }
}

impl CleanTree<'_> {
    /// Like `rows`, but runs with the PATH of the closed mise as it is: the real `mise` says that the tools C31 declares
    /// are not installed (the state of a machine that has not run `mise install`).
    pub fn rows_without_the_tools(&self) -> (Rows, i32) {
        let done = self.tree.run(None, &["doctor", "--json"]);
        let code = done.status.code().unwrap_or(-1);
        (rows_of(&done), code)
    }

    /// Like `rows`, but `mise ls --current` fails, so the list of the installed tools cannot be read.
    pub fn rows_with_an_unreadable_list(&self) -> (Rows, i32) {
        let done = self
            .tree
            .run_env(None, &["doctor", "--json"], &[("PATH", self.broken_path.as_str())]);
        let code = done.status.code().unwrap_or(-1);
        (rows_of(&done), code)
    }

    pub fn settings(&self, body: &str) {
        write(&self.tree.root, CONFIG, body);
    }
}

/// The ids of the items whose state makes the exit code 1.
pub fn failing_items(rows: &Rows) -> Vec<String> {
    rows.iter()
        .filter(|(_, row)| matches!(row["state"].as_str(), Some("defect" | "partial")))
        .map(|(id, _)| id.clone())
        .collect()
}

/// The conditions of an item that are not "pass", as (cell, id).
pub fn not_passed(rows: &Rows, item: &str) -> Vec<(String, String)> {
    conditions_of(rows, item)
        .into_iter()
        .filter(|(_, _, result)| result != PASS)
        .map(|(cell, id, _)| (cell, id))
        .collect()
}

/// The (cell, id) pairs of the conditions of an item whose result is `result`, in the order of the row.
pub fn ids_with(rows: &Rows, item: &str, result: &str) -> Vec<(String, String)> {
    conditions_of(rows, item)
        .into_iter()
        .filter(|(_, _, got)| got == result)
        .map(|(cell, id, _)| (cell, id))
        .collect()
}

/// The ids of the conditions of an item, sorted (every result).
pub fn all_ids(rows: &Rows, item: &str) -> Vec<String> {
    let mut ids: Vec<String> = conditions_of(rows, item).into_iter().map(|(_, id, _)| id).collect();
    ids.sort();
    ids
}

/// The ids (sorted) of the conditions of the cell of an item.
pub fn cell_ids(rows: &Rows, item: &str, cell: &str) -> Vec<String> {
    let mut ids: Vec<String> = conditions_of(rows, item)
        .into_iter()
        .filter(|(own, _, _)| own == cell)
        .map(|(_, id, _)| id)
        .collect();
    ids.sort();
    ids
}

pub const C31_DECLARATION: &str = ".config/mise/conf.d/harness-tools.toml";

/// Links the skills of both hosts to the harness's own `src/agents_harness/skills` and Codex's `hooks.json` to `.agents/hooks.json`, and stages the links (the layout of the harness repository).
pub fn link_agent_tools(root: &Path) {
    use std::os::unix::fs::symlink;
    fs::create_dir_all(root.join(".claude")).unwrap();
    fs::create_dir_all(root.join(".codex")).unwrap();
    symlink("../src/agents_harness/skills", root.join(".claude/skills")).unwrap();
    symlink("../src/agents_harness/skills", root.join(".agents/skills")).unwrap();
    symlink("../.agents/hooks.json", root.join(".codex/hooks.json")).unwrap();
    git(
        root,
        &["add", "--", ".claude/skills", ".agents/skills", ".codex/hooks.json"],
    );
}

/// A clone in the harness form in which C01 to C06 all pass (C02 has no condition for the invocation cell): AGENTS.md imported by
/// CLAUDE.md with the record of a session that loaded both, a skill, the 3 symlinks (tracked), the wiring of Claude Code
/// and Codex that launches a bootstrap which hands `git add -A` to the built binary, and a `[guard]` with a script. `edit` may
/// change it before doctor runs.
pub fn c0_clone(label: &str, guard: &str, edit: impl Fn(&Path)) -> Rows {
    let scratch = Scratch::new(label);
    doctor(&c0_root(&scratch, guard, edit))
}

/// The clone of `c0_clone`, before doctor runs.
pub fn c0_root(scratch: &Scratch, guard: &str, edit: impl Fn(&Path)) -> PathBuf {
    let bootstrap = "src/agents_harness/bin/bootstrap";
    let wired = |matcher: &str, extra: &str| {
        format!(
            "{{\"hooks\":{{\"PreToolUse\":[{{\"matcher\":\"{matcher}\",\"hooks\":[{{\"type\":\"command\",\"command\":\"\\\"$CLAUDE_PROJECT_DIR/{bootstrap}\\\" hook guard\"}}]}}]{extra}}}}}\n"
        )
    };
    let instructions = ",\"InstructionsLoaded\":[{\"hooks\":[{\"type\":\"command\",\"command\":\"\\\"$CLAUDE_PROJECT_DIR/.agents/harness/bin/bootstrap\\\" hook instructions-loaded\"}]}]";
    let claude = wired("Bash|Write|Edit|MultiEdit|NotebookEdit", instructions);
    let codex = wired("Bash|apply_patch|Edit|Write", "");
    let root = harness_tree(
        scratch,
        &[
            ("AGENTS.md", "# 目次\n"),
            ("CLAUDE.md", "@AGENTS.md\n"),
            ("src/agents_harness/skills/a/SKILL.md", SKILL),
            (".claude/settings.json", &claude),
            (".agents/hooks.json", &codex),
            (CONFIG, guard),
        ],
    );
    let forward = format!("#!/bin/sh\nexec \"{}\" \"$@\"\n", bin().display());
    write_executable(&root, bootstrap, &forward);
    link_agent_tools(&root);
    write(
        &root,
        "log/agent/s1.instructions",
        "4102444800\tCLAUDE.md\tsession_start\t\n4102444801\tAGENTS.md\tinclude\tCLAUDE.md\n",
    );
    edit(&root);
    root
}

pub const C0_GUARD: &str = "[guard]\nname = \"probe\"\nirreversible_scripts = [\"deploy\"]\n";

pub const HOOK_BODY: &str = "#!/bin/sh\nexec .agents/harness/bin/bootstrap check hook\n";

pub fn node_rows(checks: Option<&str>) -> Rows {
    let scratch = Scratch::new("doctor-node");
    let mut files = vec![("README.md", "# probe\n")];
    let config = checks.map(|list| format!("[node]\nchecks = {list}\n"));
    if let Some(body) = &config {
        files.push(("package.json", "{\"name\": \"probe\", \"private\": true}\n"));
        files.push((CONFIG, body));
    }
    doctor(&git_tree(&scratch, &files))
}

/// A clone with `package.json` and the given `[node]` settings (the text of `.config/agent-harness.toml`). With `modules`, the clone has a
/// `node_modules` directory (the dependencies are installed). `path_head` is put in front of the PATH of the run.
pub fn node_rows_in(config: &str, modules: bool, path_head: Option<&Path>) -> Rows {
    let scratch = Scratch::new("doctor-node-run");
    let tree = git_tree(
        &scratch,
        &[
            ("README.md", "# probe\n"),
            ("package.json", "{\"name\": \"probe\", \"private\": true}\n"),
            (CONFIG, config),
        ],
    );
    if modules {
        std::fs::create_dir_all(tree.join("node_modules")).unwrap();
    }
    let mut path = bare_path(&scratch.path);
    if let Some(head) = path_head {
        path = format!("{}:{path}", head.display());
    }
    rows_of(&run_isolated(&tree, &["doctor", "--json"], &[("PATH", path)]))
}

pub const IGNORE_RULES: &str = "log/*\n!log/.gitkeep\ntmp/*\n!tmp/.gitkeep\n";

/// The rows of a derived clone that has `log/`, `tmp/`, and the settings file as the template places them, except for what
/// `skip` names (a root-relative path) and what `change` replaces (path, content). The settings file is tracked unless `skip`
/// names it; `untracked` then writes it without adding it to git.
pub fn t01_rows(skip: &[&str], change: &[(&str, &str)], untracked: bool) -> Rows {
    let scratch = Scratch::new("doctor-t01");
    let body = template(&scratch);
    let all = [
        (".gitignore", IGNORE_RULES),
        ("log/.gitkeep", ""),
        ("tmp/.gitkeep", ""),
        (CONFIG, body.as_str()),
    ];
    let files: Vec<(&str, &str)> = all
        .iter()
        .filter(|(rel, _)| !skip.contains(rel) && (!untracked || *rel != CONFIG))
        .map(|(rel, content)| {
            let replaced = change.iter().find(|(name, _)| name == rel);
            (*rel, replaced.map_or(*content, |(_, text)| *text))
        })
        .collect();
    let root = git_tree(&scratch, &files);
    if untracked {
        write(&root, CONFIG, &body);
    }
    doctor(&root)
}

/// A clone in the harness form that has every Node place (the 4 checkers, the fragment and the files around them). `edit` changes
/// the files before the clone is made.
pub fn t05_rows(label: &str, edit: impl Fn(&mut Vec<(String, String)>)) -> Rows {
    let scratch = Scratch::new(label);
    let files = t05_files(edit);
    let borrowed: Vec<(&str, &str)> = files.iter().map(|(rel, body)| (rel.as_str(), body.as_str())).collect();
    doctor(&harness_tree(&scratch, &borrowed))
}

pub const FEATURES: &str = "src/agents_harness/harness-features.toml";

/// Builds the T14 clone in `scratch` (see `t14_rows`) and returns its root.
pub fn t14_root(scratch: &Scratch, change: Option<(&str, bool)>, extra: &[(&str, &str, bool)]) -> PathBuf {
    let ledger = package_file("src/agents_harness/harness-delivery.toml");
    t14_root_with_ledger(scratch, change, extra, Some(&ledger))
}

/// A derived clone whose `[watch]` section is `watch`, with a fake CLI that prints `output` for `--version` (None: no CLI), and its own temp directory (`TMPDIR`)
/// so that the cache file of the answers from GitHub is this test's alone and does not outlive it. `gh` is the body of a fake `gh` on PATH (None: no `gh`).
pub struct T15Tree {
    pub bin: Scratch,
    pub _scratch: Scratch,
    pub root: PathBuf,
    pub command: String,
    pub tmp: PathBuf,
    pub path: String,
}

/// A local server that stands in for GitHub: every request is answered with a `releases/latest` of `tag`, and the requests are counted. Returns the
/// address of the API and the counter.
pub fn serve_latest(tag: &str) -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
    let Recorder { address, count, .. } =
        serve_recording(github_reply("200 OK", "", &format!(r#"{{"tag_name":"{tag}"}}"#)));
    (address, count)
}

/// `[watch]` that watches only the fake CLI, against the API at `api`.
pub fn t15_watch(command: &str, api: &str) -> String {
    format!("[watch]\ntool_repos = [\"{command}=owner/fake\"]\ngithub_api = \"{api}\"\n")
}

pub const SEED_WORKFLOW: &str = "src/agents_harness/ci/harness-checks.yml";

pub const TOKEN_ITEM: &str = "GH-token";

/// `doctor_with_gh` with the body of the fake `gh` given as it is (it can answer differently by its arguments: the workflow file
/// is `$4` of `gh run list --workflow <file> ...`).
pub fn doctor_with_gh_script(scratch: &Scratch, root: &Path, body: &str, args: &[&str], env: &[(&str, &str)]) -> Rows {
    let bin = scratch.path.join("fakegh");
    fs::create_dir_all(&bin).expect("directory for the fake gh");
    common::fake_bin(&bin, "gh", body);
    let mut all = vec!["doctor", "--json"];
    all.extend_from_slice(args);
    let mut vars = vec![("PATH", format!("{}:{}", bin.display(), common::bare_path(root)))];
    vars.extend(env.iter().map(|(key, value)| (*key, (*value).to_string())));
    rows_of(&run_isolated(root, &all, &vars))
}

pub fn gh_run(status: &str, conclusion: &str) -> String {
    format!(
        "{{\"status\":\"{status}\",\"conclusion\":\"{conclusion}\",\"url\":\"https://example.invalid/run/{status}-{conclusion}\",\"createdAt\":\"2026-10-19T00:00:00Z\",\"headBranch\":\"main\"}}"
    )
}

/// The conditions of an item that are not `pass`: (id, result).
pub fn not_passed_with_result(rows: &Rows, item: &str) -> Vec<(String, String)> {
    conditions_of(rows, item)
        .into_iter()
        .filter(|(_, _, result)| result != PASS)
        .map(|(_, id, result)| (id, result))
        .collect()
}

impl T15Tree {
    pub fn new(label: &str, watch: &dyn Fn(&str) -> String, output: Option<&str>, gh: Option<&str>) -> T15Tree {
        let bin = Scratch::new(&format!("doctor-t15-bin-{label}"));
        let command = bin.path.join("fake-claude").display().to_string();
        if let Some(output) = output {
            fake_bin(&bin.path, "fake-claude", &format!("echo '{output}'"));
        }
        if let Some(gh) = gh {
            fake_bin(&bin.path, "gh", gh);
        }
        let scratch = Scratch::new(&format!("doctor-t15-{label}"));
        let config = watch(&command);
        let root = git_tree(&scratch, &[("README.md", "# probe\n"), (CONFIG, config.as_str())]);
        let tmp = scratch.path.join("tmp");
        fs::create_dir_all(&tmp).expect("TMPDIR");
        let path = format!("{}:{}", bin.path.display(), bare_path(&scratch.path));
        T15Tree {
            bin,
            _scratch: scratch,
            root,
            command,
            tmp,
            path,
        }
    }

    /// The same clone, but its runs share the temp directory (and so the cache file) of `other`: a second repository on the same machine.
    pub fn on_the_machine_of(mut self, other: &T15Tree) -> T15Tree {
        self.tmp.clone_from(&other.tmp);
        self
    }

    /// One run of `doctor` (a new process each time) with `env` added, in the JSON form. Returns the rows, and everything it printed.
    pub fn doctor(&self, env: &[(&str, &str)]) -> (Rows, String) {
        let mut given = vec![
            ("TMPDIR", self.tmp.display().to_string()),
            ("PATH", self.path.clone()),
            ("HOME", self.root.display().to_string()),
        ];
        given.extend(env.iter().map(|(key, value)| (*key, value.to_string())));
        let done = run_isolated(&self.root, &["doctor", "--json"], &given);
        let printed = format!("{}{}", text(&done.stdout), text(&done.stderr));
        (rows_of(&done), printed)
    }

    /// The cache file of GitHub's answers, if one was written.
    pub fn cache(&self) -> Option<Value> {
        // SAFETY: getuid has no preconditions and cannot fail.
        let uid = unsafe { libc::getuid() };
        let file = self
            .tmp
            .join(format!("agents-harness-{uid}"))
            .join("releases")
            .join("github-releases.json");
        serde_json::from_str(&fs::read_to_string(file).ok()?).ok()
    }
}

pub const READ_SECRET: &str = "${{ secrets.READ_TOKEN }}";

/// A derived repository's linters.yml (the form of 2026-10-02, after fixing it to pass the token as MISE_GITHUB_TOKEN).
/// The comments also contain the names `mise install` and MISE_GITHUB_TOKEN, and before the install step there is a
/// `mise install uv` step.
pub const DERIVED_LINTERS: &str = r#"# ハーネスの道具は bootstrap（.agents/harness/bin/harness）をパスで呼ぶ。CI の PATH に mise の shims が
# 在るとは限らないため。
name: linters

on:
  schedule:
    - cron: '47 19 * * *'
  workflow_dispatch:

permissions:
  contents: read

concurrency:
  group: linters-${{ github.ref }}
  cancel-in-progress: true

jobs:
  linters:
    runs-on: ubuntu-latest
    steps:
      # linter は `git ls-files` で対象を集めるので作業ツリーが要る。深さは 1 でよい。
      - uses: actions/checkout@v7

      - uses: jdx/mise-action@v4
        with:
          # ここでは mise を置くだけ。素の `mise install` は使わない（プロジェクトの
          # `.config/mise.toml` の道具まで入れてしまう）。入れるのは次の工程。
          install: false

      - name: install uv
        run: |
          mise install uv
          dirname "$(mise which uv)" >> "$GITHUB_PATH"

      # token は MISE_GITHUB_TOKEN で渡す。mise-action はこの workflow 自身の token（このリポジトリしか読めない）を
      # 後の工程の MISE_GITHUB_TOKEN に書き出し、mise は GITHUB_TOKEN より MISE_GITHUB_TOKEN を先に読む。
      - name: install the pinned harness
        env:
          MISE_GITHUB_TOKEN: ${{ secrets.READ_TOKEN }}
        run: .agents/harness/bin/harness install

      - name: delivered files match the pinned version
        run: .agents/harness/bin/harness sync --check

      - uses: oven-sh/setup-bun@v2
        with:
          bun-version: '1.4'

      - name: check:linters
        run: bun run check:linters -- --install
"#;

/// The skeleton of the same derived repository's bun-audit.yml (a workflow with no step that installs the harness).
pub const DERIVED_AUDIT: &str = "name: bun audit\non:\n  push:\n    branches: [main]\njobs:\n  audit:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v7\n      - run: bun install --frozen-lockfile\n      - run: bun cli/deps/audit-issue.ts\n        env:\n          GH_TOKEN: ${{ secrets.GITHUB_TOKEN }}\n";

/// A workflow (jobs are placed under `jobs:`).
pub fn token_workflow(jobs: &[String]) -> String {
    format!("name: probe\non:\n  workflow_dispatch:\njobs:\n{}", jobs.concat())
}

/// One job (runs-on, and the steps placed as they are under steps).
pub fn token_job(name: &str, runs_on: &str, steps: &str) -> String {
    format!("  {name}:\n    runs-on: {runs_on}\n    steps:\n{CHECKOUT_STEP}{steps}")
}

/// A step's env (a list of `name: value`).
pub fn step_env(pairs: &[(&str, &str)]) -> String {
    let mut lines = String::new();
    for (name, value) in pairs {
        let _ = writeln!(lines, "          {name}: {value}");
    }
    format!("        env:\n{lines}")
}

/// Runs on a clone in the derived form (writes no settings = [github] workflows is the default, true).
pub fn token_rows(label: &str, files: &[(&str, &str)]) -> Rows {
    let scratch = Scratch::new(label);
    doctor(&git_tree(&scratch, files))
}

/// The files of the clone of `t05_rows`, after `edit`.
pub fn t05_files(edit: impl Fn(&mut Vec<(String, String)>)) -> Vec<(String, String)> {
    let mut files: Vec<(String, String)> = [
        "src/agents_harness/code/check-exports.ts",
        "src/agents_harness/code/check-cycles.ts",
        "src/agents_harness/code/check-mocks.ts",
        "src/agents_harness/deps/check-deps.ts",
        "src/agents_harness/_lib/git.ts",
        "tests/package.json",
        "tests/bun.lock",
        ".config/eslint.config.mjs",
        ".config/prettier.json",
        ".config/prettierignore",
        "tsconfig.json",
        "bunfig.toml",
    ]
    .iter()
    .map(|rel| ((*rel).to_string(), "export {};\n".to_string()))
    .collect();
    files.push((
        "src/agents_harness/package.fragment.json".to_string(),
        package_file("src/agents_harness/package.fragment.json"),
    ));
    edit(&mut files);
    files
}

/// `t14_root` with the ledger the clone tracks replaced by `tracked_ledger` (None: the clone has no ledger). The files whose
/// permission the clone sets still come from this clone's real ledger, so that only the ledger under test differs.
pub fn t14_root_with_ledger(
    scratch: &Scratch,
    change: Option<(&str, bool)>,
    extra: &[(&str, &str, bool)],
    tracked_ledger: Option<&str>,
) -> PathBuf {
    let ledger = package_file("src/agents_harness/harness-delivery.toml");
    let sources = executable_sources(&ledger);
    assert!(
        sources.contains(&"src/agents_harness/bin/bootstrap".to_string()),
        "bootstrap is not in the list: {sources:?}"
    );
    let mut files: Vec<(&str, &str, bool)> = sources.iter().map(|rel| (rel.as_str(), "#!/bin/sh\n", true)).collect();
    files.extend_from_slice(&T14_FILES);
    files.extend_from_slice(extra);
    if let Some((rel, runnable)) = change {
        let slot = files
            .iter_mut()
            .find(|(known, _, _)| *known == rel)
            .expect("entry to replace");
        slot.2 = runnable;
    }
    let mut tracked: Vec<(&str, &str)> = files.iter().map(|(rel, body, _)| (*rel, *body)).collect();
    if let Some(text) = tracked_ledger {
        tracked.push(("src/agents_harness/harness-delivery.toml", text));
    }
    let root = harness_tree(scratch, &tracked);
    for (rel, _, runnable) in &files {
        git(
            &root,
            &[
                "update-index",
                if *runnable { "--chmod=+x" } else { "--chmod=-x" },
                "--",
                rel,
            ],
        );
    }
    root
}

/// A local server that stands in for GitHub: every request is answered with `reply` (raw bytes), the requests are counted, and what each one said is kept.
/// It stays until the test process ends.
pub fn serve_recording(reply: String) -> Recorder {
    use std::io::{Read, Write};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("port");
    let address = format!("http://{}", listener.local_addr().expect("address"));
    let count = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&count);
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&seen);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut request = Vec::new();
            let mut chunk = [0u8; 1024];
            while !request.windows(4).any(|window| window == b"\r\n\r\n") {
                match stream.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(read) => request.extend_from_slice(&chunk[..read]),
                }
            }
            log.lock()
                .expect("log")
                .push(String::from_utf8_lossy(&request).into_owned());
            counted.fetch_add(1, Ordering::SeqCst);
            let _ = stream.write_all(reply.as_bytes());
        }
    });
    Recorder { address, count, seen }
}

/// A reply of `status` with `headers` (each ending in CRLF) and a body.
pub fn github_reply(status: &str, headers: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n{headers}\r\n{body}",
        body.len()
    )
}

/// What `serve_recording` started: the address of the API, the counter of the requests, and the raw requests.
pub struct Recorder {
    pub address: String,
    pub count: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    pub seen: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
}

pub const CHECKOUT_STEP: &str = "      - uses: actions/checkout@v7\n";

/// The locations, in the harness repository, of the files whose execute permission the delivery ledger
/// (harness-delivery.toml) declares.
pub fn executable_sources(ledger: &str) -> Vec<String> {
    let table: toml::Table = ledger.parse().expect("list of delivered files");
    let text = |value: &toml::Value| value.as_str().unwrap_or("").to_string();
    let deliver: Vec<(String, String)> = table["deliver"]
        .as_array()
        .expect("deliver")
        .iter()
        .map(|item| (text(&item["from"]), text(&item["to"])))
        .collect();
    table["executable"]
        .as_array()
        .expect("executable")
        .iter()
        .filter_map(|dest| {
            let dest = text(dest);
            deliver.iter().find_map(|(from, to)| {
                let inner = if to.ends_with('/') {
                    dest.strip_prefix(to.as_str()).map(|rest| format!("{from}{rest}"))
                } else {
                    (dest == *to).then(|| from.clone())
                };
                inner.map(|inner| format!("src/agents_harness/{inner}"))
            })
        })
        .collect()
}

/// In the harness form, the minimal form of a decision table and a part (path, body, execute permission). The file
/// whose execute permission the delivery ledger declares (`executable_sources`) is looked up from this clone's ledger
/// and added (so that the table need not be fixed when the ledger changes).
pub const T14_FILES: [(&str, &str, bool); 3] = [
    ("src/agents_harness/part.py", "X = 1\n", false),
    ("tests/x-cases.py", "#!/usr/bin/python3\n", true),
    ("tests/helper.py", "X = 1\n", false),
];
