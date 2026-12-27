//! The report as one HTML file. Pure.
//!
//! The file reads nothing from outside: no script, no linked style sheet, no font and no image from a server. The charts are inline SVG and bars made of boxes, drawn here, and the style is in the page, so it looks the
//! same where there is no network. Every figure in a chart is also in a table under it, so nothing depends on seeing a colour. Text from the log (a session name, a clone) is escaped.

mod issues;
mod quota;
mod sessions;

use super::cells::Table;
use super::report::Report;
use super::table::{Sections, head};
use crate::msg;

/// The text of a page being built. `+=` takes a `String`, so a piece that is made with `format!` is added without first making a string only to copy it.
#[derive(Default)]
struct Html(String);

impl std::ops::AddAssign<String> for Html {
    fn add_assign(&mut self, piece: String) {
        self.0.push_str(&piece);
    }
}

impl std::ops::AddAssign<&str> for Html {
    fn add_assign(&mut self, piece: &str) {
        self.0.push_str(piece);
    }
}

/// `&`, `<`, `>`, `"` and `'` as entities.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

const STYLE: &str = r#"
:root{--bg:#fff;--fg:#1d2330;--muted:#5d6678;--line:#d6dbe5;--busy:#2f6fdd;--waiting:#d9822b;--idle:#9aa5b8;--shell:#7a6bd1;--unknown:#c9a8a8;--none:#eef0f5;--work:#2f6fdd;--review:#3aa38c;--quota:#c2410c}
@media (prefers-color-scheme:dark){:root{--bg:#14171f;--fg:#e4e8f1;--muted:#98a1b5;--line:#2d3342;--busy:#6a9bf0;--waiting:#f0a65b;--idle:#6b7690;--shell:#a59af0;--unknown:#a78585;--none:#1d212c;--work:#6a9bf0;--review:#5fcdb2;--quota:#f08a52}}
*{box-sizing:border-box}
body{margin:0;padding:16px;background:var(--bg);color:var(--fg);font:14px/1.5 system-ui,-apple-system,"Segoe UI","Hiragino Sans","Noto Sans JP",sans-serif}
main{max-width:980px;margin:0 auto}
h1{font-size:20px;margin:0 0 8px}h2{font-size:16px;margin:32px 0 8px;border-bottom:1px solid var(--line);padding-bottom:4px}h3{font-size:14px;margin:16px 0 4px}
p,li{margin:2px 0}.muted{color:var(--muted)}
table{border-collapse:collapse;width:100%;margin:8px 0;font-size:13px;font-variant-numeric:tabular-nums}
th,td{text-align:left;padding:3px 8px;border-bottom:1px solid var(--line);vertical-align:top}th{color:var(--muted);font-weight:600}
.scroll{overflow-x:auto}
.legend span{display:inline-block;margin-right:12px}.legend i{display:inline-block;width:10px;height:10px;margin-right:4px;border-radius:2px}
.row{display:flex;align-items:center;gap:8px;margin:2px 0}.row .name{flex:0 0 230px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;font-size:12px}
.bar{display:flex;flex:1;height:14px;background:var(--none);border-radius:2px;overflow:hidden}.bar b{display:block;height:100%}.row .val{flex:0 0 150px;font-size:12px;color:var(--muted)}
.busy{background:var(--busy)}.waiting{background:var(--waiting)}.idle{background:var(--idle)}.shell{background:var(--shell)}.unknown{background:var(--unknown)}.work{background:var(--work)}.review{background:var(--review)}
svg{max-width:100%;height:auto}svg text{fill:var(--muted);font-size:11px}svg .grid{stroke:var(--line)}svg .cycle{stroke:var(--line);stroke-dasharray:3 3}svg .line{fill:none;stroke:var(--quota);stroke-width:1.6}
@media (max-width:640px){.row .name{flex-basis:120px}.row .val{display:none}}
"#;

fn legend(items: &[(&str, String)]) -> String {
    let parts: Vec<String> = items
        .iter()
        .map(|(class, label)| format!("<span><i class=\"{class}\"></i>{}</span>", escape(label)))
        .collect();
    format!("<p class=\"legend\">{}</p>", parts.join(""))
}

fn table_html(table: &Table) -> String {
    let mut out = Html::default();
    out += "<div class=\"scroll\"><table><thead><tr>";
    for cell in &table.head {
        out += format!("<th>{}</th>", escape(cell));
    }
    out += "</tr></thead><tbody>";
    for row in &table.rows {
        out += "<tr>";
        for cell in row {
            out += format!("<td>{}</td>", escape(cell));
        }
        out += "</tr>";
    }
    out += "</tbody></table></div>";
    out.0
}

fn bar(parts: &[(&str, i64)], scale_ms: i64, title: &str) -> String {
    let scale = scale_ms.max(1) as f64;
    let boxes = parts
        .iter()
        .filter(|(_, ms)| *ms > 0)
        .map(|(class, ms)| {
            format!(
                "<b class=\"{class}\" style=\"width:{:.3}%\"></b>",
                (*ms as f64 / scale * 100.0).min(100.0)
            )
        })
        .collect::<Vec<String>>()
        .concat();
    format!("<div class=\"bar\" title=\"{}\">{boxes}</div>", escape(title))
}

/// The whole page.
pub fn render(report: &Report, scope: &str, sections: Sections) -> String {
    let language = crate::i18n::language::current().code();
    let title = msg!("stats.html_title", "harness stats");
    let mut body = Html::default();
    body += format!("<h1>{}</h1>", escape(&title));
    for line in head(report, scope) {
        body += format!("<p class=\"muted\">{}</p>", escape(&line));
    }
    if sections.issues {
        body += issues::issues(report);
    }
    if sections.sessions {
        body += sessions::sessions(report);
    }
    if sections.waiting {
        body += sessions::waiting(report);
    }
    if sections.quota {
        body += quota::quota(report);
    }
    format!(
        "<!doctype html>\n<html lang=\"{language}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{}</title><style>{STYLE}</style></head><body><main>{}</main></body></html>\n",
        escape(&title),
        body.0
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stats::core::report::sample;

    #[test]
    fn the_page_reads_nothing_from_outside() {
        let page = render(&sample(), "マシン全体", Sections::ALL);
        // Each of these would fetch or run something from outside; none is in the page.
        for forbidden in [
            "<script",
            "<link",
            "@import",
            "url(",
            "http://",
            "https://",
            "<img",
            "<iframe",
            "<object",
            "<embed",
            "src=",
            "href=",
            "xlink:href",
        ] {
            assert!(!page.to_lowercase().contains(forbidden), "{forbidden}");
        }
        assert!(page.starts_with("<!doctype html>") && page.contains("<style>") && page.contains("<svg"));
    }

    #[test]
    fn text_from_the_log_is_escaped() {
        // The sample's Claude session is named `claude-<aaaa>`.
        let page = render(&sample(), "<b>", Sections::ALL);
        assert!(page.contains("claude-&lt;aaaa&gt;") && !page.contains("claude-<aaaa>"));
        assert!(page.contains("&lt;b&gt;") && !page.contains("<b>"));
        assert_eq!(escape("a&b<c>\"d'"), "a&amp;b&lt;c&gt;&quot;d&#39;");
    }

    #[test]
    fn the_four_charts_and_the_log_start_are_in_the_page() {
        let page = render(&sample(), "x", Sections::ALL);
        for title in ["Issue ごとの所要", "セッションの 1 日", "ユーザ待ち", "quota の推移"] {
            assert!(page.contains(title), "{title}");
        }
        assert!(page.contains("<polyline") && page.contains("class=\"bar\""));
        assert!(page.contains("記録の始まり: 2026-11-10 06:00"));
        assert!(page.contains("読めない") && page.contains("記録が無い"));
    }

    #[test]
    fn the_page_follows_the_light_and_dark_setting_of_the_viewer() {
        assert!(render(&sample(), "x", Sections::ALL).contains("prefers-color-scheme:dark"));
    }
}
