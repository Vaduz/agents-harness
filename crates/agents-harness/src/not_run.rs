//! The record of the tests that did not run, or not all of their cases, because the machine lacks something. A test calls
//! `tool` or `case`; `check --harness` reads the records and says what did not run (→ `crate::testrun`). libtest drops
//! what a passing test prints, so the record goes to a file: the runner names one per test executable in
//! `RECORD_ENV`. Without the variable (plain `cargo test`) a call only prints.
//!
//! The file is part of the binary (the runner reads the records) and of the decision tables (`tests/common` includes
//! it by `#[path]`), so that the two sides share one form.

/// The variable that names the file of the records.
pub const RECORD_ENV: &str = "AGENTS_HARNESS_NOT_RUN";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// A tool is missing.
    Tool,
    /// The machine cannot set up the case, although no tool is missing.
    Case,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Record {
    pub kind: Kind,
    /// The missing tool, or the reason the case cannot be set up.
    pub thing: String,
    /// The name of the test (the name of its thread).
    pub test: String,
}

impl Record {
    fn word(kind: Kind) -> &'static str {
        match kind {
            Kind::Tool => "tool",
            Kind::Case => "case",
        }
    }

    #[cfg(test)]
    pub fn line(&self) -> String {
        let clean = |text: &str| text.replace(['\t', '\n'], " ");
        format!(
            "{}\t{}\t{}\n",
            Record::word(self.kind),
            clean(&self.thing),
            clean(&self.test)
        )
    }

    pub fn parse(line: &str) -> Option<Record> {
        let mut fields = line.split('\t');
        let word = fields.next()?;
        let kind = [Kind::Tool, Kind::Case]
            .into_iter()
            .find(|kind| Record::word(*kind) == word)?;
        Some(Record {
            kind,
            thing: fields.next()?.to_string(),
            test: fields.next()?.to_string(),
        })
    }
}

#[cfg(test)]
fn write(kind: Kind, thing: &str, what: &str) {
    use std::io::Write as _;

    let record = Record {
        kind,
        thing: thing.to_string(),
        test: std::thread::current().name().unwrap_or("?").to_string(),
    };
    let test = &record.test;
    match kind {
        Kind::Tool => eprintln!("{test}: {what}: not run because {thing} is missing"),
        Kind::Case => eprintln!("{test}: {what}: not run because this machine cannot set up the case ({thing})"),
    }
    let Some(path) = std::env::var_os(RECORD_ENV) else {
        return;
    };
    // One write of one line to a file opened for appending, so that tests that run side by side do not mix their lines.
    let written = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .and_then(|mut file| file.write_all(record.line().as_bytes()));
    if let Err(err) = written {
        panic!("cannot record that {what} is not run: {err}");
    }
}

/// Why a case that takes the right to read away from a file cannot be set up. The one text for all of them, so that
/// `check --harness` counts them in one line.
#[cfg(test)]
pub const READS_ANY_MODE: &str = "this user reads whatever the mode (root)";

/// Says that `what` is not run because `tool` is missing.
#[cfg(test)]
pub fn tool(tool: &str, what: &str) {
    write(Kind::Tool, tool, what);
}

/// Says that `what` is not run because the machine cannot set up the case, for the reason `why`.
#[cfg(test)]
pub fn case(why: &str, what: &str) {
    write(Kind::Case, why, what);
}

/// Whether every tool is there. Each one is a name and whether it was found; every missing one is said.
#[cfg(test)]
pub fn have(tools: &[(&str, bool)], what: &str) -> bool {
    let missing: Vec<&str> = tools
        .iter()
        .filter(|(_, found)| !found)
        .map(|(name, _)| *name)
        .collect();
    for name in &missing {
        tool(name, what);
    }
    missing.is_empty()
}
