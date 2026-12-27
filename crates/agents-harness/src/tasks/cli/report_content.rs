//! The judgement of whether a `harness tasks report` has anything to say: a report with no content is refused before anything is sent or recorded (→ docs/decisions/tasks.md#内容の無い報告は断る).

use super::args::Common;
use crate::msg;

/// The refusal for a report with no content, or None; `--record-only` sends no message, so it is outside this judgement.
pub fn empty_refusal(summary: Option<&str>, extra: Option<&str>, common: &Common) -> Option<String> {
    if common.record_only.is_some() || has_content(summary, extra) {
        return None;
    }
    Some(msg!(
        "tasks.report_empty",
        "報告に内容が無い。Organizer が受け入れるか差し戻すかを決める材料として、回した検査とその結果・指示から外れた点を、--summary '<1 行>'、--body-file <パス>、--stdin のどれかで渡す。内容は harness message ではなく、この harness tasks report に渡す（メッセージだけで送ると、記録が作業中のまま残り、受け入れが断られる）。何も送らず、何も記録していない"
    ))
}

/// Whether a report carries something besides what the command writes itself: a summary or an extra text that is not empty after trimming.
fn has_content(summary: Option<&str>, extra: Option<&str>) -> bool {
    summary.is_some_and(|text| !text.trim().is_empty()) || extra.is_some_and(|text| !text.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::has_content;

    #[test]
    fn a_report_has_content_only_from_a_summary_or_an_extra_text_that_is_not_blank() {
        // Passing: a summary, an extra text, or both.
        assert!(has_content(Some("終わった"), None));
        assert!(has_content(None, Some("検査は通った\n")));
        assert!(has_content(Some("終わった"), Some("")));
        // Failing: nothing, or only blanks.
        assert!(!has_content(None, None));
        assert!(!has_content(None, Some("")));
        assert!(!has_content(None, Some(" \n\t\n")));
        assert!(!has_content(Some("  "), Some("\n")));
    }
}
