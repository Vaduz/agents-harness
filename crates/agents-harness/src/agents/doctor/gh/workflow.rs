//! Reading a workflow by indentation, not by a YAML parser. Only the range the GH-token check uses is read.

/// The beginning of the labels of the runners GitHub provides.
const HOSTED_RUNNERS: [&str; 3] = ["ubuntu-", "windows-", "macos-"];

/// A form that cannot be read (form name, line number).
type Flaw = (&'static str, usize);

/// One line of a workflow. Comments and blank lines are not kept; block strings and continuation lines are folded into
/// the value.
#[derive(Debug)]
struct YamlLine {
    /// The line number counted from 1.
    number: usize,
    /// The column of the key (of the string of a sequence item if it is not a key).
    col: usize,
    /// If this is the head line of a sequence item (`- `), the column of `-`.
    dash: Option<usize>,
    key: Option<String>,
    /// The value (for a line of an unreadable form, the characters as written on that line).
    value: String,
    /// The name of the unreadable form.
    flaw: Option<&'static str>,
}

/// How the start of a value is read.
enum Inline {
    Empty,
    /// A block string (folded `>` if true, `|` if false).
    Block(bool),
    Scalar(String),
    Flaw(&'static str),
}

/// The number of leading spaces (counting spaces only).
fn yaml_indent(raw: &str) -> usize {
    raw.len() - raw.trim_start_matches(' ').len()
}

/// Splits a workflow into lines. There is no YAML parser; only the range a workflow uses is read (block-form maps and
/// sequences, quotes, and block strings), following the same policy as `layout` in crates/agents-harness/src/start/layout.rs.
/// Flow forms, anchors, aliases, tags, tabs, merge keys, and quotes spanning lines get a mark of an unreadable form on
/// that line, and the deeper lines below it are not read (a tab in the indentation makes `yaml_workflow` skip the whole
/// file).
fn yaml_lines(text: &str) -> Vec<YamlLine> {
    let raws = crate::pytext::splitlines(text);
    let mut out = Vec::new();
    let mut index = 0;
    while index < raws.len() {
        let raw = raws[index];
        let number = index + 1;
        index += 1;
        let body = raw.trim_start_matches([' ', '\t']);
        let indent = raw.len() - body.len();
        if body.trim().is_empty() || body.starts_with('#') {
            continue;
        }
        if indent == 0 && (body == "---" || body.starts_with("--- ") || body == "...") {
            continue;
        }
        let mut flaw = raw[..indent].contains('\t').then_some("tab");
        let (dash, col, body) = match body.strip_prefix('-') {
            Some(rest) if rest.is_empty() || rest.starts_with([' ', '\t']) => {
                let item = rest.trim_start_matches([' ', '\t']);
                let gap = &rest[..rest.len() - item.len()];
                if gap.contains('\t') {
                    flaw = flaw.or(Some("tab"));
                }
                (Some(indent), indent + 1 + gap.len(), item)
            }
            _ => (None, indent, body),
        };
        let (key, value) = if body.starts_with(['{', '[', '&', '*', '!']) {
            (None, body)
        } else {
            match yaml_key(body) {
                Some((key, value)) => (Some(key), value),
                None => (None, body),
            }
        };
        if key.as_deref() == Some("<<") {
            flaw = flaw.or(Some("merge key"));
        }
        // The boundary of the lines where a value continues. The value of a key continues over lines deeper than the
        // key; a sequence item with no key continues over lines deeper than `-`.
        let parent = if key.is_some() { col } else { dash.unwrap_or(col) };
        let mut line = YamlLine {
            number,
            col,
            dash,
            key,
            value: String::new(),
            flaw,
        };
        match yaml_inline(value) {
            Inline::Empty => {}
            Inline::Scalar(mut text) => {
                while let Some(next) = deeper_line(&raws, index, parent) {
                    text.push(' ');
                    text.push_str(&yaml_plain(raws[next].trim()));
                    index = next + 1;
                }
                line.value = text;
            }
            Inline::Block(folded) => {
                let (text, next) = yaml_block(&raws, index, parent, folded);
                line.value = text;
                index = next;
            }
            Inline::Flaw(form) => {
                line.flaw = line.flaw.or(Some(form));
                line.value = value.trim().to_string();
                while index < raws.len() && (raws[index].trim().is_empty() || yaml_indent(raws[index]) > parent) {
                    index += 1;
                }
            }
        }
        out.push(line);
    }
    out
}

/// The first line from `from` that is deeper than `parent` (blank lines in between are skipped. It stops at a comment
/// line).
fn deeper_line(raws: &[&str], from: usize, parent: usize) -> Option<usize> {
    let next = (from..raws.len()).find(|&at| !raws[at].trim().is_empty())?;
    let raw = raws[next];
    (yaml_indent(raw) > parent && !raw.trim_start().starts_with('#')).then_some(next)
}

/// A block string (lines deeper than `parent`, and blank lines). Returns the content and the position of the next line.
fn yaml_block(raws: &[&str], from: usize, parent: usize, folded: bool) -> (String, usize) {
    let mut next = from;
    let mut body: Vec<&str> = Vec::new();
    while let Some(raw) = raws.get(next) {
        if raw.trim().is_empty() {
            body.push("");
        } else if yaml_indent(raw) > parent {
            body.push(raw);
        } else {
            break;
        }
        next += 1;
    }
    while body.last() == Some(&"") {
        body.pop();
    }
    let base = body
        .iter()
        .filter(|raw| !raw.is_empty())
        .map(|raw| yaml_indent(raw))
        .min()
        .unwrap_or(0);
    let lines: Vec<&str> = body.iter().map(|raw| raw.get(base..).unwrap_or("")).collect();
    if !folded {
        return (lines.join("\n"), next);
    }
    let mut text = String::new();
    let mut plain_before = false;
    for line in lines {
        if line.is_empty() {
            text.push('\n');
            plain_before = false;
            continue;
        }
        let plain = !line.starts_with([' ', '\t']);
        if plain_before && plain {
            text.push(' ');
        } else if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(line);
        plain_before = plain;
    }
    (text, next)
}

/// For the form `key: value`, the key (quotes removed) and the value part. None if it is not a key.
fn yaml_key(body: &str) -> Option<(String, &str)> {
    let separated = |value: &str| value.is_empty() || value.starts_with([' ', '\t']);
    if let Some(quote @ ('"' | '\'')) = body.chars().next() {
        let close = body[1..].find(quote)? + 1;
        let value = body[close + 1..].trim_start_matches(' ').strip_prefix(':')?;
        return separated(value).then(|| (body[1..close].to_string(), value));
    }
    let mut from = 0;
    while let Some(found) = body[from..].find(':') {
        let at = from + found;
        let value = &body[at + 1..];
        if separated(value) {
            let key = &body[..at];
            if key.contains(" #") || key.contains("\t#") {
                return None;
            }
            return Some((key.trim_end().to_string(), value));
        }
        from = at + 1;
    }
    None
}

/// Reads the start of a value.
fn yaml_inline(value: &str) -> Inline {
    let value = value.trim_start_matches([' ', '\t']);
    let Some(first) = value.chars().next() else {
        return Inline::Empty;
    };
    match first {
        '#' => Inline::Empty,
        '{' | '[' => Inline::Flaw("flow"),
        '&' => Inline::Flaw("anchor"),
        '*' => Inline::Flaw("alias"),
        '!' => Inline::Flaw("tag"),
        '|' | '>' => {
            let header = value[1..].split(" #").next().unwrap_or("").trim();
            if header.chars().all(|ch| ch == '+' || ch == '-' || ch.is_ascii_digit()) {
                Inline::Block(first == '>')
            } else {
                Inline::Flaw("block header")
            }
        }
        '"' | '\'' => yaml_quoted(&value[1..], first),
        _ => Inline::Scalar(yaml_plain(value)),
    }
}

/// A plain string (a comment starts at a `#` after whitespace).
fn yaml_plain(value: &str) -> String {
    let cut = [value.find(" #"), value.find("\t#")]
        .into_iter()
        .flatten()
        .min()
        .unwrap_or(value.len());
    value[..cut].trim_end().to_string()
}

/// A quoted string. If it does not close on the same line, it becomes an unreadable form.
fn yaml_quoted(rest: &str, quote: char) -> Inline {
    let mut out = String::new();
    let mut chars = rest.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == quote {
            if quote == '\'' && chars.peek() == Some(&'\'') {
                chars.next();
                out.push('\'');
                continue;
            }
            return Inline::Scalar(out);
        }
        if quote == '"' && ch == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some(other) => out.push(other),
                None => break,
            }
            continue;
        }
        out.push(ch);
    }
    Inline::Flaw("quote")
}

/// The end of the range of the children of the line `at` (from `at + 1`, up to where lines deeper than the key and
/// sequence items at or beyond the column of the key continue).
fn yaml_children_end(lines: &[YamlLine], at: usize) -> usize {
    let col = lines[at].col;
    (at + 1..lines.len())
        .find(|&next| !lines[next].dash.map_or(lines[next].col > col, |dash| dash >= col))
        .unwrap_or(lines.len())
}

/// The key lines of the maps lined up in `start..end` (deeper lines are skipped).
fn yaml_entries(lines: &[YamlLine], start: usize, end: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut index = start;
    while index < end {
        out.push(index);
        index = yaml_children_end(lines, index).clamp(index + 1, end);
    }
    out
}

/// A map of keys and string values (env and with).
#[derive(Debug, Default)]
pub(super) struct YamlMap {
    pub(super) pairs: Vec<(String, String)>,
    /// Unreadable inside the map, or the map itself is unreadable (including a map whose value is an expression).
    pub(super) flaw: Option<Flaw>,
}

impl YamlMap {
    pub(super) fn get(&self, name: &str) -> Option<&str> {
        self.pairs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

/// The map under the key at `at`.
fn yaml_map(lines: &[YamlLine], at: usize) -> YamlMap {
    let end = yaml_children_end(lines, at);
    let mut map = YamlMap {
        flaw: lines[at..end]
            .iter()
            .find_map(|line| line.flaw.map(|form| (form, line.number))),
        ..YamlMap::default()
    };
    if map.flaw.is_none() && !lines[at].value.is_empty() {
        map.flaw = Some(("expression", lines[at].number));
    }
    for index in yaml_entries(lines, at + 1, end) {
        match &lines[index].key {
            Some(key) => map.pairs.push((key.clone(), lines[index].value.clone())),
            None => {
                map.flaw.get_or_insert(("form", lines[index].number));
            }
        }
    }
    map
}

/// One step of a workflow.
#[derive(Debug, Default)]
pub(super) struct WorkflowStep {
    pub(super) line: usize,
    pub(super) name: String,
    pub(super) uses: String,
    pub(super) run: String,
    pub(super) with: YamlMap,
    pub(super) env: YamlMap,
    /// The kind of the step cannot be read (the step itself, uses, run).
    pub(super) flaw: Option<Flaw>,
}

/// Reads one sequence item of `start..end` as a step.
fn yaml_step(lines: &[YamlLine], start: usize, end: usize) -> WorkflowStep {
    let head = &lines[start];
    let mut step = WorkflowStep {
        line: head.number,
        ..WorkflowStep::default()
    };
    if head.key.is_none() {
        step.flaw = head.flaw.map(|form| (form, head.number));
        if step.flaw.is_some() || !head.value.is_empty() {
            return step;
        }
    }
    let from = if head.key.is_some() { start } else { start + 1 };
    for index in yaml_entries(lines, from, end) {
        let line = &lines[index];
        let own = line.flaw.map(|form| (form, line.number));
        match line.key.as_deref() {
            Some("name") => step.name.clone_from(&line.value),
            Some("uses") => {
                step.uses.clone_from(&line.value);
                step.flaw = step.flaw.or(own);
            }
            Some("run") => {
                step.run.clone_from(&line.value);
                step.flaw = step.flaw.or(own);
            }
            Some("with") => step.with = yaml_map(lines, index),
            Some("env") => step.env = yaml_map(lines, index),
            Some("<<") => step.flaw = step.flaw.or(own),
            _ => {}
        }
    }
    step
}

/// One job of a workflow.
#[derive(Debug, Default)]
pub(super) struct WorkflowJob {
    pub(super) name: String,
    /// The value of runs-on (a sequence is folded into the form `[a, b]`).
    pub(super) runs_on: String,
    /// Whether runs-on is a single label of a runner GitHub provides.
    pub(super) hosted: bool,
    pub(super) env: YamlMap,
    pub(super) steps: Vec<WorkflowStep>,
    /// The job itself or its steps cannot be read.
    pub(super) flaw: Option<Flaw>,
}

/// Reads the part under the key at `at` as a job.
fn yaml_job(lines: &[YamlLine], at: usize) -> WorkflowJob {
    let head = &lines[at];
    let mut job = WorkflowJob {
        name: head.key.clone().unwrap_or_default(),
        ..WorkflowJob::default()
    };
    if let Some(form) = head.flaw {
        job.flaw = Some((form, head.number));
        return job;
    }
    let end = yaml_children_end(lines, at);
    for index in yaml_entries(lines, at + 1, end) {
        let line = &lines[index];
        match line.key.as_deref() {
            Some("runs-on") if line.flaw.is_none() && !line.value.is_empty() => {
                job.runs_on.clone_from(&line.value);
                job.hosted = HOSTED_RUNNERS.iter().any(|head| line.value.starts_with(head));
            }
            Some("runs-on") if line.flaw.is_some() => job.runs_on.clone_from(&line.value),
            Some("runs-on") => {
                let labels: Vec<&str> = lines[index + 1..yaml_children_end(lines, index)]
                    .iter()
                    .map(|label| label.value.as_str())
                    .collect();
                job.runs_on = format!("[{}]", labels.join(", "));
            }
            Some("env") => job.env = yaml_map(lines, index),
            Some("steps") => yaml_steps(lines, index, &mut job),
            Some("<<") => job.flaw = job.flaw.or(Some(("merge key", line.number))),
            _ => {}
        }
    }
    job
}

/// Reads the sequence under the steps at `at` as steps and adds them to the job.
fn yaml_steps(lines: &[YamlLine], at: usize, job: &mut WorkflowJob) {
    let head = &lines[at];
    if let Some(form) = head.flaw.or((!head.value.is_empty()).then_some("expression")) {
        job.flaw = job.flaw.or(Some((form, head.number)));
        return;
    }
    let end = yaml_children_end(lines, at);
    let mut index = at + 1;
    while index < end {
        let Some(dash) = lines[index].dash else {
            job.flaw = job.flaw.or(Some(("form", lines[index].number)));
            return;
        };
        let next = (index + 1..end)
            .find(|&at| lines[at].dash.map_or(lines[at].col <= dash, |other| other <= dash))
            .unwrap_or(end);
        job.steps.push(yaml_step(lines, index, next));
        index = next;
    }
}

/// The part of a workflow that this item reads (the workflow's env and jobs).
#[derive(Debug, Default)]
pub(super) struct Workflow {
    pub(super) env: YamlMap,
    pub(super) jobs: Vec<WorkflowJob>,
    /// jobs cannot be read.
    pub(super) flaw: Option<Flaw>,
}

pub(super) fn yaml_workflow(text: &str) -> Workflow {
    let lines = yaml_lines(text);
    let mut workflow = Workflow::default();
    // A tab in the indentation is not allowed by YAML and the column of the line cannot be decided, so the whole file
    // is not read.
    if let Some(line) = lines.iter().find(|line| line.flaw == Some("tab")) {
        workflow.flaw = Some(("tab", line.number));
        return workflow;
    }
    for (index, line) in lines.iter().enumerate() {
        if line.col != 0 || line.dash.is_some() {
            continue;
        }
        match line.key.as_deref() {
            Some("env") => workflow.env = yaml_map(&lines, index),
            Some("jobs") => {
                if let Some(form) = line.flaw.or((!line.value.is_empty()).then_some("expression")) {
                    workflow.flaw = Some((form, line.number));
                    continue;
                }
                let end = yaml_children_end(&lines, index);
                for job in yaml_entries(&lines, index + 1, end) {
                    if lines[job].key.is_some() {
                        workflow.jobs.push(yaml_job(&lines, job));
                    }
                }
            }
            _ => {}
        }
    }
    workflow
}
