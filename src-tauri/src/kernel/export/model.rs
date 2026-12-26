//! Words for documents and mail from a meeting: its date and time, and Markdown as plain text.

use chrono::{DateTime, Duration, FixedOffset};
use pulldown_cmark::{Event, Parser, Tag, TagEnd};

/// "Friday, 24/10/2026 — 10:00–11:30" (end time only when the duration is known).
pub fn datetime(start: DateTime<FixedOffset>, duration_ms: Option<u32>) -> String {
    let mut text = start.format("%A, %d/%m/%Y — %H:%M").to_string();
    if let Some(ms) = duration_ms.filter(|&ms| ms > 0) {
        let end = start + Duration::milliseconds(i64::from(ms));
        text.push_str(&end.format("–%H:%M").to_string());
    }
    text
}

/// Markdown → plain text for a template field: paragraphs and list items on their own lines,
/// bullets as "• ", emphasis dropped.
pub fn plain(markdown: &str) -> String {
    let mut out = String::new();
    for event in Parser::new_ext(markdown, pulldown_cmark::Options::ENABLE_TASKLISTS) {
        match event {
            Event::TaskListMarker(done) => {
                if out.ends_with("• ") {
                    out.truncate(out.len() - "• ".len());
                }
                out.push_str(if done { "☑ " } else { "☐ " });
            }
            Event::Text(text) | Event::Code(text) => out.push_str(&text),
            Event::SoftBreak => out.push(' '),
            Event::HardBreak
            | Event::Start(Tag::List(_))
            | Event::End(TagEnd::Paragraph | TagEnd::Item) => out.push('\n'),
            Event::Start(Tag::Item) => out.push_str("• "),
            _ => {}
        }
    }
    out.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_items_read_as_boxes() {
        assert_eq!(plain("- [ ] send agenda\n- [x] book room"), "☐ send agenda\n☑ book room");
    }

    #[test]
    fn date_and_time_with_the_end_when_known() {
        let start = DateTime::parse_from_rfc3339("2026-10-24T10:00:00+07:00").unwrap();
        assert_eq!(datetime(start, Some(90 * 60_000)), "Saturday, 24/10/2026 — 10:00–11:30");
        assert_eq!(datetime(start, None), "Saturday, 24/10/2026 — 10:00");
    }
}
