//! What a reader hands the panel, with every string that reaches the screen made safe to show (`external_text::one_line`). Session names, commit subjects, request
//! paths of a dev server's log, the text of a status page: all of it enters the panel through `WatchPanel::apply` and `push_event`, so it is cleaned there once
//! instead of at each reader (→ docs/decisions/events.md#外から来る文字列は端末の制御文字を除いてから出す). Every type is taken apart without `..`: a field added later does not
//! compile until it says here whether it is text.

use super::section::Section;
use super::types::{
    clone::{AccessPane, AccessRow, IncomingCommit, IncomingView, RepoView, WatchServerRow},
    cloud::{CloudTask, CloudWorkerRow},
    event::WatchEvent,
    machine::{ServiceCard, SshAgentCard, ToolVersionRow},
    quota::{QuotaCard, QuotaSessionModeRow, QuotaSessionSend, QuotaWindowView},
    session::AgentSessionRow,
};
use crate::external_text::one_line;
use crate::tasks::core::state::TaskCell;

fn text(value: &mut String) {
    let cleaned = one_line(value);
    if cleaned != *value {
        *value = cleaned;
    }
}

fn texts<'a>(values: impl IntoIterator<Item = &'a mut String>) {
    values.into_iter().for_each(text);
}

/// Cleans one event: the line of the event pane, the line printed off a terminal, and the line kept in `watch.jsonl`.
pub fn event(event: &mut WatchEvent) {
    let WatchEvent {
        at_ms: _,
        mark: _,
        text: line,
        tone: _,
    } = event;
    text(line);
}

/// Cleans what one reader returned. The sections of numbers and times only (activity, resources, trend) have nothing to clean.
pub fn section(section: &mut Section) {
    match section {
        Section::Sessions(rows) => rows.iter_mut().for_each(session),
        Section::Tasks(cells) => cells.iter_mut().flat_map(|cells| cells.values_mut()).for_each(task),
        Section::CloudWorkers(rows) => rows.iter_mut().for_each(cloud_worker),
        Section::Quota { cards, sessions } => {
            cards.iter_mut().for_each(quota);
            sessions.iter_mut().for_each(quota_session);
        }
        Section::Tools(rows) => rows.iter_mut().for_each(tool),
        Section::Services(cards) => cards.iter_mut().for_each(service),
        Section::Ssh(card) => card.iter_mut().for_each(ssh),
        Section::Tree(tree) => {
            tree.repo.iter_mut().for_each(repo);
            tree.servers.iter_mut().for_each(server);
            tree.access.values_mut().for_each(access);
            tree.incoming.iter_mut().for_each(incoming);
            // The keys of the access panes are server names, shown as titles.
            tree.access = std::mem::take(&mut tree.access)
                .into_iter()
                .map(|(name, pane)| (one_line(&name), pane))
                .collect();
        }
        Section::SettingsFile(line) => *line = one_line(line),
        Section::SessionActivity(_) | Section::Resources(_) | Section::Trend(_) => {}
    }
}

fn cloud_worker(row: &mut CloudWorkerRow) {
    let CloudWorkerRow { name, repo, task } = row;
    texts([name, repo]);
    match task {
        CloudTask::Held {
            issue,
            phase: _,
            pr: _,
            since_ms: _,
        } => text(issue),
        CloudTask::Unread | CloudTask::Free => {}
    }
}

fn session(row: &mut AgentSessionRow) {
    let AgentSessionRow {
        pid: _,
        agent,
        name,
        tree,
        cwd,
        session_id,
        role,
        status: _,
        model,
        context_tokens: _,
        idle_seconds: _,
        status_at_ms: _,
        version,
        is_self: _,
        pane,
        restartable: _,
        unrecorded: _,
        started_seconds_ago: _,
        resume,
    } = row;
    texts([agent, name, tree, cwd]);
    texts([session_id, role, model, version, pane, resume].into_iter().flatten());
}

fn task(cell: &mut TaskCell) {
    let TaskCell { issue, phase: _ } = cell;
    text(issue);
}

fn quota(card: &mut QuotaCard) {
    let QuotaCard {
        label,
        plan,
        windows,
        error,
        fetched_at_ms: _,
        stale: _,
    } = card;
    text(label);
    texts([plan, error].into_iter().flatten());
    for window in windows {
        let QuotaWindowView {
            name,
            used_percent: _,
            resets_at_ms: _,
        } = window;
        text(name);
    }
}

fn quota_session(row: &mut QuotaSessionModeRow) {
    let QuotaSessionModeRow {
        cli,
        mode: _,
        note,
        next_at_minutes: _,
        send,
    } = row;
    text(cli);
    texts(note.iter_mut());
    let QuotaSessionSend {
        window: _,
        sent_at_ms: _,
        sending: _,
        last_failure,
        retry_at_ms: _,
        gave_up: _,
    } = send;
    texts(last_failure.iter_mut().map(|failure| &mut failure.detail));
}

fn tool(row: &mut ToolVersionRow) {
    let ToolVersionRow {
        name,
        version,
        error,
        latest,
        latest_error,
    } = row;
    text(name);
    texts([version, error, latest, latest_error].into_iter().flatten());
}

fn service(card: &mut ServiceCard) {
    let ServiceCard {
        name,
        page_url,
        indicator: _,
        description,
        degraded,
        error,
    } = card;
    texts([name, page_url, description]);
    texts(degraded);
    texts(error.iter_mut());
}

fn ssh(card: &mut SshAgentCard) {
    let SshAgentCard {
        state: _,
        keys: _,
        error,
    } = card;
    texts(error.iter_mut());
}

fn repo(view: &mut RepoView) {
    let RepoView {
        root,
        branch,
        head,
        remote,
        behind: _,
    } = view;
    texts([root, branch, head, remote]);
}

fn server(row: &mut WatchServerRow) {
    let WatchServerRow {
        server,
        state: _,
        url,
        mode,
        owner,
        uptime_seconds: _,
        log_files,
    } = row;
    text(server);
    texts([url, mode, owner].into_iter().flatten());
    texts(log_files);
}

fn access(pane: &mut AccessPane) {
    let AccessPane { file, rows } = pane;
    texts(file.iter_mut());
    for row in rows {
        let AccessRow {
            at_ms: _,
            method,
            target,
            status: _,
            ms: _,
        } = row;
        texts(method.iter_mut());
        text(target);
    }
}

fn incoming(view: &mut IncomingView) {
    let IncomingView {
        now_ms: _,
        from_sha,
        to_sha,
        commits,
        total_commits: _,
        files,
        total_files: _,
        insertions: _,
        deletions: _,
        plan,
    } = view;
    texts([from_sha, to_sha, plan]);
    texts(files);
    for commit in commits {
        let IncomingCommit {
            sha,
            subject,
            author,
            at_ms: _,
        } = commit;
        texts([sha, subject, author]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::core::types::event::Mark;
    use crate::watch::core::types::panel::WatchPanel;

    #[test]
    fn what_enters_the_panel_carries_nothing_a_terminal_would_act_on() {
        let mut panel = WatchPanel::empty(0, 0, None);
        // Failing example: a conceal sequence, a newline, a C1 control and a title sequence in a session's name and in an event's line.
        let mut row = crate::test_support::session_row();
        row.name = "a\u{1b}[8mb\nc\u{9b}d\u{1b}]0;t\u{7}".to_string();
        row.cwd = "/w/\u{1b}[2J".to_string();
        panel.apply(Section::Sessions(vec![row]));
        panel.push_event(WatchEvent {
            at_ms: 1,
            mark: Mark::Info,
            text: "x\u{1b}[31my\rz".to_string(),
            tone: None,
        });
        let shown = &panel.sessions.as_ref().unwrap()[0];
        assert_eq!((shown.name.as_str(), shown.cwd.as_str()), ("ab cd", "/w/"));
        assert_eq!(panel.events[0].text, "xyz");
        // Passing example: Japanese and emoji stay as they are.
        let mut row = crate::test_support::session_row();
        row.name = "担当 👩\u{200d}💻".to_string();
        panel.apply(Section::Sessions(vec![row]));
        assert_eq!(panel.sessions.as_ref().unwrap()[0].name, "担当 👩\u{200d}💻");
    }
}
