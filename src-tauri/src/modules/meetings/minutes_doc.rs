//! The minutes as an editable document (plan v6, D-099): made from the summary — its sections, in
//! its order and titles (the meeting type's template, 0.13.4), around the furniture of minutes
//! (facts, attendees, circulation, signatures) — in the editor's JSON, edited on A4 pages, printed
//! to PDF in the meeting's brand. Kept per meeting (`minutes`); what they were before a
//! regeneration, a labels change or a rewritten summary in `minutes_version` (the last 10).
//! Made-from-the-summary minutes follow the summary; edited ones are kept as a version when the
//! summary is written again, and only then replaced.

use std::path::Path;

use anyhow::{Context, Result};
use chrono::{DateTime, Local, NaiveTime, SecondsFormat, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use specta::Type;
use sqlx::SqlitePool;

use super::summarise::{self, Section, SectionKind, SummaryDoc};
use super::templates;
use crate::kernel::brand::brands::{self, Brand, Labels};
use crate::kernel::export::model;
use crate::modules::meetings::Meeting;

/// Versions kept per meeting.
const KEEP_VERSIONS: i64 = 10;

/// The version an edited document becomes when the summary is written again.
const REWRITTEN: &str = "Before the summary was rewritten";

#[derive(Debug, Clone, Serialize, Type)]
pub struct Minutes {
    pub meeting_id: String,
    /// The brand chosen for these minutes (None: the meeting's entity's, else the default).
    pub brand_id: Option<String>,
    /// The brand they're shown in (chosen, else the entity's, else the default).
    pub brand: Brand,
    pub labels: Labels,
    /// The editor's document (JSON).
    pub doc: String,
    /// True once the owner edited them.
    pub edited: bool,
    /// The summary changed since they were made (only edited minutes stay behind).
    pub stale: bool,
    /// Made again for a rewritten summary: the owner's edits are the latest version.
    pub replaced: bool,
    pub versions: u32,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Type, sqlx::FromRow)]
pub struct MinutesVersion {
    pub id: String,
    pub reason: String,
    pub created_at: String,
}

#[derive(sqlx::FromRow)]
struct Row {
    brand_id: Option<String>,
    labels: String,
    doc_json: String,
    source: String,
    summary_at: Option<String>,
    updated_at: String,
}

fn labels_of(text: &str) -> Labels {
    match text {
        "en" => Labels::En,
        "vi" => Labels::Vi,
        _ => Labels::EnVi,
    }
}

fn labels_text(labels: Labels) -> &'static str {
    match labels {
        Labels::En => "en",
        Labels::Vi => "vi",
        Labels::EnVi => "en_vi",
    }
}

/// A label in the document's language: "Summary · Tóm tắt điều hành", "Summary" or the Vietnamese.
fn l(labels: Labels, en: &str, vi: &str) -> String {
    match labels {
        Labels::EnVi => format!("{en} · {vi}"),
        Labels::En => en.to_owned(),
        Labels::Vi => vi.to_owned(),
    }
}

// ---- the document's nodes (the editor's JSON) -------------------------------------------------

fn text(s: &str) -> Value {
    json!({ "type": "text", "text": s })
}

/// A paragraph; one that is a `[placeholder]` is set in italics (it waits for the owner).
fn para(s: &str) -> Value {
    let s = s.trim();
    if s.is_empty() {
        return json!({ "type": "paragraph" });
    }
    if s.starts_with('[') && s.ends_with(']') {
        return json!({ "type": "paragraph", "content": [{ "type": "text", "text": s, "marks": [{ "type": "italic" }] }] });
    }
    json!({ "type": "paragraph", "content": [text(s)] })
}

fn heading(level: u8, s: &str) -> Value {
    json!({ "type": "heading", "attrs": { "level": level }, "content": [text(s)] })
}

fn cell(header: bool, s: &str) -> Value {
    let paras: Vec<Value> = s.split('\n').map(para).collect();
    json!({ "type": if header { "tableHeader" } else { "tableCell" }, "content": paras })
}

/// A table: `head` its header row, `rows` its body; `kind` sets its column widths (and the
/// print page's, so a table split across pages keeps them).
fn table(kind: &str, head: &[String], rows: Vec<Vec<String>>) -> Value {
    let mut content = vec![json!({ "type": "tableRow", "content": head.iter().map(|h| cell(true, h)).collect::<Vec<_>>() })];
    content.extend(rows.into_iter().map(|r| json!({ "type": "tableRow", "content": r.iter().map(|c| cell(false, c)).collect::<Vec<_>>() })));
    json!({ "type": "table", "attrs": { "kind": kind }, "content": content })
}

/// The facts table: a label cell and a value cell a row.
fn facts(rows: Vec<(String, String)>) -> Value {
    json!({
        "type": "table",
        "attrs": { "kind": "facts" },
        "content": rows.iter().map(|(label, value)| json!({ "type": "tableRow", "content": [cell(true, label), cell(false, value)] })).collect::<Vec<_>>(),
    })
}

fn bullets(items: &[String]) -> Value {
    json!({ "type": "bulletList", "content": items.iter().map(|i| json!({ "type": "listItem", "content": [para(i)] })).collect::<Vec<_>>() })
}

// ---- generation -------------------------------------------------------------------------------

/// What the minutes are made from.
pub struct Input<'a> {
    pub meeting: &'a Meeting,
    pub doc: &'a SummaryDoc,
    pub start: DateTime<chrono::FixedOffset>,
    pub meeting_type: Option<&'a str>,
    pub day_seq: u32,
    pub brand: &'a Brand,
    /// The owner's name (Settings), when the brand signs with no name of its own.
    pub owner: &'a str,
    pub labels: Labels,
    /// The meeting type's template asks for them.
    pub signatures: bool,
    pub circulation: bool,
}

/// A section's title in the document's labels: its Vietnamese title, else its kind's, else the
/// title alone.
fn title_of(labels: Labels, section: &Section) -> String {
    let vi = if section.title_vi.trim().is_empty() { templates::kind_vi(section.kind) } else { section.title_vi.trim() };
    if vi.is_empty() || vi == section.title {
        return section.title.clone();
    }
    l(labels, &section.title, vi)
}

/// A table without the optional columns (`optional`) that no row fills ("Not set" fills nothing);
/// an empty table keeps them all, to be filled in.
fn table_pruned(kind: &str, head: &[String], rows: Vec<Vec<String>>, optional: &[usize]) -> Value {
    let unused = |c: usize| !rows.is_empty() && rows.iter().all(|r| matches!(r[c].trim(), "" | "Not set"));
    let keep: Vec<usize> = (0..head.len()).filter(|&c| !(optional.contains(&c) && unused(c))).collect();
    let pick = |r: &[String]| keep.iter().map(|&c| r[c].clone()).collect::<Vec<_>>();
    table(kind, &pick(head), rows.iter().map(|r| pick(r)).collect())
}

/// The minutes' document from the summary: its sections numbered in its order, between the
/// meeting's facts and attendees and (as the template asks) the circulation and signatures.
pub fn generate(input: &Input) -> Value {
    let (doc, t, lb) = (input.doc, &input.brand.tokens, input.labels);
    let name = if t.signature_name.trim().is_empty() { input.owner.trim() } else { t.signature_name.trim() };
    let minute_taker = match (name.is_empty(), t.signature_title.trim().is_empty()) {
        (true, _) => "[ ]".to_owned(),
        (false, true) => name.to_owned(),
        (false, false) => format!("{name} — {}", t.signature_title.trim()),
    };
    let none = || para(&format!("[{}]", l(lb, "None recorded", "Không có")));
    let mut out: Vec<Value> = Vec::new();
    out.push(json!({ "type": "eyebrow", "content": [text(&l(lb, "Meeting minutes", "Biên bản cuộc họp"))] }));
    out.push(heading(1, &input.meeting.title));
    let mut fact_rows = vec![
        (l(lb, "Date and time", "Thời gian"), model::datetime(input.start, input.meeting.duration_ms)),
        // "[ ]": a field to fill; the canvas names it (Venue, Chair…), the paper leaves it blank.
        (l(lb, "Venue", "Địa điểm"), "[ ]".into()),
        (l(lb, "Meeting type", "Loại cuộc họp"), input.meeting_type.map_or("[ ]".into(), str::to_owned)),
        (l(lb, "Chair", "Chủ trì"), "[ ]".into()),
        (l(lb, "Minute-taker", "Thư ký / Người lập biên bản"), minute_taker),
        (l(lb, "Reference no.", "Số hiệu văn bản"), reference(&t.reference_prefix, input.start, input.day_seq)),
    ];
    if !t.classification.trim().is_empty() {
        fact_rows.push((l(lb, "Classification", "Phân loại"), t.classification.clone()));
    }
    out.push(facts(fact_rows));

    // Who attended (only those attending, D-039).
    out.push(heading(2, &l(lb, "Attendees", "Thành phần tham dự")));
    let attending: Vec<Vec<String>> = doc
        .attendees
        .iter()
        .filter(|a| a.attending)
        .map(|a| {
            let role = [a.title.trim(), a.organisation.trim()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
            vec![a.name.clone(), role, if a.attendance.trim().is_empty() { "Present".into() } else { a.attendance.clone() }]
        })
        .collect();
    if attending.is_empty() {
        out.push(none());
    } else {
        out.push(table(
            "attendees",
            &[l(lb, "Name", "Họ và tên"), l(lb, "Title and organisation", "Chức danh, đơn vị"), l(lb, "Attendance", "Tham dự")],
            attending,
        ));
    }

    // The summary's sections, in its order and words. A summary from before templates kept its
    // topics outside its sections: they stay in its minutes, after the overview, as they were.
    let mut sections = doc.sections.clone();
    if doc.template.is_empty() && !doc.discussion.is_empty() && !sections.iter().any(|s| s.kind == SectionKind::Discussion) {
        let at = sections.iter().position(|s| s.kind == SectionKind::Overview).map_or(0, |i| i + 1);
        sections.insert(at, Section { kind: SectionKind::Discussion, title: "Discussion".into(), title_vi: String::new(), markdown: String::new(), edited: false });
    }
    for (n, section) in sections.iter().enumerate() {
        let n = n + 1;
        out.push(heading(2, &format!("{n}. {}", title_of(lb, section))));
        match section.kind {
            SectionKind::Discussion if !doc.discussion.is_empty() => {
                for (i, topic) in doc.discussion.iter().enumerate() {
                    out.push(heading(3, &format!("{n}.{}  {}", i + 1, topic.topic)));
                    if !topic.points.is_empty() {
                        out.push(bullets(&topic.points));
                    }
                }
            }
            SectionKind::Decisions => out.push(table_pruned(
                "decisions",
                &[l(lb, "#", "STT"), l(lb, "Decision", "Nội dung kết luận"), l(lb, "Decided by", "Người quyết định"), l(lb, "Condition / note", "Điều kiện / ghi chú")],
                doc.decisions.iter().enumerate().map(|(i, d)| vec![format!("QĐ-{:02}", i + 1), d.text.clone(), d.decided_by.clone(), d.condition.clone()]).collect(),
                &[2, 3],
            )),
            SectionKind::ActionItems => out.push(table_pruned(
                "actions",
                &[l(lb, "ID", "Mã"), l(lb, "Action", "Nội dung công việc"), l(lb, "Owner", "Đầu mối"), l(lb, "Due", "Thời hạn"), l(lb, "Status", "Trạng thái")],
                doc.action_items
                    .iter()
                    .enumerate()
                    .map(|(i, a)| vec![format!("CV-{:02}", i + 1), a.item.clone(), a.owner.clone(), a.due.clone(), if a.done { "Done".into() } else if a.waiting { "Waiting".into() } else { "Open".into() }])
                    .collect(),
                &[3],
            )),
            SectionKind::OpenQuestions => out.push(table_pruned(
                "issues",
                &[l(lb, "#", "STT"), l(lb, "Issue", "Vấn đề"), l(lb, "Who can answer", "Người trả lời"), l(lb, "By", "Hạn")],
                doc.open_issues.iter().enumerate().map(|(i, q)| vec![format!("{}", i + 1), q.issue.clone(), q.who.clone(), q.by.clone()]).collect(),
                &[2, 3],
            )),
            // Written sections: their list as bullets, their sentences as paragraphs.
            _ => {
                let text = model::plain(&section.markdown);
                if text.trim().is_empty() || matches!(text.trim(), "Not discussed." | "Không được đề cập.") {
                    out.push(none());
                    continue;
                }
                let mut list: Vec<String> = Vec::new();
                for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
                    if let Some(item) = line.strip_prefix("• ") {
                        list.push(item.to_owned());
                        continue;
                    }
                    if !list.is_empty() {
                        out.push(bullets(&std::mem::take(&mut list)));
                    }
                    out.push(para(line));
                }
                if !list.is_empty() {
                    out.push(bullets(&list));
                }
            }
        }
    }
    if !doc.next_focus.trim().is_empty() {
        out.push(para(&format!("{}: {}", l(lb, "Next focus", "Trọng tâm tiếp theo"), doc.next_focus.trim())));
    }

    if input.circulation {
        out.push(heading(2, &l(lb, "Circulation and filing", "Gửi và lưu trữ")));
        out.push(table(
            "circulation",
            &[l(lb, "Step", "Bước"), l(lb, "Detail", "Chi tiết"), l(lb, "Done", "Đã làm")],
            vec![
                vec![l(lb, "Draft to attendees", "Gửi dự thảo"), "[Names] — on [date]".into(), "☐".into()],
                vec![l(lb, "Signed copy filed", "Lưu bản ký"), "[Folder path]".into(), "☐".into()],
                vec![l(lb, "Next meeting", "Cuộc họp tiếp theo"), "[Date, or “none planned”]".into(), "☐".into()],
            ],
        ));
    }
    if input.signatures {
        // Two cells side by side — the role, the hint, room to sign, the name.
        let sign = |role: String, who: &str| format!("{role}\n({})\n\n\n\n{who}", l(lb, "Signature and full name", "Ký, ghi rõ họ tên"));
        out.push(json!({
            "type": "table",
            "attrs": { "kind": "signatures" },
            "content": [{ "type": "tableRow", "content": [
                cell(false, &sign(l(lb, "Minute-taker", "Thư ký cuộc họp"), if name.is_empty() { "[Full name]" } else { name })),
                cell(false, &sign(l(lb, "Chair", "Chủ trì cuộc họp"), "[Full name]")),
            ] }],
        }));
    }
    json!({ "type": "doc", "content": out })
}

/// "BB-27122026-01": the brand's prefix, the meeting's local day, its place in that day.
fn reference(prefix: &str, start: DateTime<chrono::FixedOffset>, day_seq: u32) -> String {
    let prefix = if prefix.trim().is_empty() { "BB" } else { prefix.trim() };
    format!("{prefix}-{}-{:02}", start.format("%d%m%Y"), day_seq)
}

/// The meeting's place among those held the same local day (1-based).
pub(crate) async fn day_seq(pool: &SqlitePool, id: &str, held_on: &str, start: DateTime<chrono::FixedOffset>) -> Result<u32> {
    let midnight = start
        .with_time(NaiveTime::MIN)
        .single()
        .unwrap_or(start)
        .with_timezone(&Utc)
        .to_rfc3339_opts(SecondsFormat::Millis, true);
    let (n,): (u32,) = sqlx::query_as("SELECT count(*) FROM meeting WHERE held_on >= ?1 AND (held_on < ?2 OR (held_on = ?2 AND id <= ?3))")
        .bind(midnight)
        .bind(held_on)
        .bind(id)
        .fetch_one(pool)
        .await?;
    Ok(n.max(1))
}

// ---- storage ----------------------------------------------------------------------------------

async fn row(pool: &SqlitePool, meeting_id: &str) -> Result<Option<Row>> {
    Ok(sqlx::query_as("SELECT brand_id, labels, doc_json, source, summary_at, updated_at FROM minutes WHERE meeting_id = ?")
        .bind(meeting_id)
        .fetch_optional(pool)
        .await?)
}

async fn summary_at(pool: &SqlitePool, meeting_id: &str) -> Result<Option<String>> {
    let at: Option<(String,)> = sqlx::query_as("SELECT updated_at FROM summary WHERE meeting_id = ?").bind(meeting_id).fetch_optional(pool).await?;
    Ok(at.map(|(a,)| a))
}

/// The brand the minutes are in: chosen for them, else the meeting entity's, else the default.
async fn brand_for(pool: &SqlitePool, library: &Path, meeting_id: &str, chosen: Option<&str>) -> Result<Brand> {
    if let Some(id) = chosen {
        if let Ok(brand) = brands::get(pool, library, id).await {
            return Ok(brand);
        }
    }
    brands::of_meeting(pool, library, meeting_id).await
}

/// Makes the document for a meeting from its summary in `labels`.
async fn make(pool: &SqlitePool, library: &Path, meeting_id: &str, owner: &str, labels: Labels, chosen: Option<&str>) -> Result<Value> {
    let meeting = super::get(pool, meeting_id).await?;
    let summary = summarise::view(pool, meeting_id)
        .await?
        .ok_or_else(|| anyhow::anyhow!(crate::error::AppError::invalid("Write the summary first: the minutes are made from it")))?;
    let start = DateTime::parse_from_rfc3339(&meeting.held_on)
        .with_context(|| format!("reading the meeting time {}", meeting.held_on))?
        .with_timezone(&Local)
        .fixed_offset();
    let meeting_type: Option<(String,)> = sqlx::query_as("SELECT name FROM meeting_type WHERE id = ?")
        .bind(&meeting.meeting_type_id)
        .fetch_optional(pool)
        .await?;
    let brand = brand_for(pool, library, meeting_id, chosen).await?;
    let template = templates::of_meeting(pool, meeting_id).await?;
    Ok(generate(&Input {
        meeting: &meeting,
        doc: &summary.doc,
        start,
        meeting_type: meeting_type.as_ref().map(|(n,)| n.as_str()),
        day_seq: day_seq(pool, &meeting.id, &meeting.held_on, start).await?,
        brand: &brand,
        owner,
        labels,
        signatures: template.signatures,
        circulation: template.circulation,
    }))
}

/// What the minutes are now, kept (with their brand and labels) before they change.
async fn keep_version(pool: &SqlitePool, meeting_id: &str, r: &Row, reason: &str) -> Result<()> {
    sqlx::query("INSERT INTO minutes_version (id, meeting_id, brand_id, labels, reason, doc_json) VALUES (?, ?, ?, ?, ?, ?)")
        .bind(uuid::Uuid::now_v7().to_string())
        .bind(meeting_id)
        .bind(&r.brand_id)
        .bind(&r.labels)
        .bind(reason)
        .bind(&r.doc_json)
        .execute(pool)
        .await?;
    sqlx::query(
        "DELETE FROM minutes_version WHERE meeting_id = ?1 AND id NOT IN \
         (SELECT id FROM minutes_version WHERE meeting_id = ?1 ORDER BY created_at DESC, id DESC LIMIT ?2)",
    )
    .bind(meeting_id)
    .bind(KEEP_VERSIONS)
    .execute(pool)
    .await?;
    Ok(())
}

async fn store(pool: &SqlitePool, meeting_id: &str, doc: &Value, labels: Labels, edited: bool, summary_at: Option<&str>) -> Result<()> {
    sqlx::query(
        "INSERT INTO minutes (meeting_id, labels, doc_json, source, summary_at) VALUES (?1, ?2, ?3, ?4, ?5) \
         ON CONFLICT (meeting_id) DO UPDATE SET labels = ?2, doc_json = ?3, source = ?4, summary_at = coalesce(?5, minutes.summary_at), \
         updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
    )
    .bind(meeting_id)
    .bind(labels_text(labels))
    .bind(doc.to_string())
    .bind(if edited { "edited" } else { "generated" })
    .bind(summary_at)
    .execute(pool)
    .await?;
    Ok(())
}

/// A meeting's minutes: made the first time; made again when they were made from the summary and
/// it changed since; edited ones are kept (and say they're behind).
pub async fn get(pool: &SqlitePool, library: &Path, meeting_id: &str, owner: &str) -> Result<Minutes> {
    let now_summary = summary_at(pool, meeting_id).await?;
    match row(pool, meeting_id).await? {
        None => {
            let labels = brand_for(pool, library, meeting_id, None).await?.tokens.labels;
            let doc = make(pool, library, meeting_id, owner, labels, None).await?;
            store(pool, meeting_id, &doc, labels, false, now_summary.as_deref()).await?;
        }
        Some(r) if r.source == "generated" && r.summary_at != now_summary => {
            let labels = labels_of(&r.labels);
            let doc = make(pool, library, meeting_id, owner, labels, r.brand_id.as_deref()).await?;
            store(pool, meeting_id, &doc, labels, false, now_summary.as_deref()).await?;
        }
        Some(_) => {}
    }
    read(pool, library, meeting_id, now_summary.as_deref()).await
}

async fn read(pool: &SqlitePool, library: &Path, meeting_id: &str, now_summary: Option<&str>) -> Result<Minutes> {
    let r = row(pool, meeting_id).await?.context("the minutes are missing")?;
    let (versions,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM minutes_version WHERE meeting_id = ?").bind(meeting_id).fetch_one(pool).await?;
    let latest: Option<(String,)> = sqlx::query_as("SELECT reason FROM minutes_version WHERE meeting_id = ? ORDER BY created_at DESC, id DESC LIMIT 1")
        .bind(meeting_id)
        .fetch_optional(pool)
        .await?;
    Ok(Minutes {
        meeting_id: meeting_id.to_owned(),
        brand: brand_for(pool, library, meeting_id, r.brand_id.as_deref()).await?,
        brand_id: r.brand_id,
        labels: labels_of(&r.labels),
        edited: r.source == "edited",
        stale: r.source == "edited" && r.summary_at.as_deref() != now_summary,
        replaced: r.source == "generated" && latest.is_some_and(|(reason,)| reason == REWRITTEN),
        doc: r.doc_json,
        versions: versions as u32,
        updated_at: r.updated_at,
    })
}

/// The owner's edit (the editor's JSON).
pub async fn save(pool: &SqlitePool, library: &Path, meeting_id: &str, doc: &str) -> Result<Minutes> {
    let parsed: Value = serde_json::from_str(doc).context("reading the minutes")?;
    if parsed["type"] != "doc" {
        anyhow::bail!(crate::error::AppError::invalid("That isn't a minutes document"));
    }
    let r = row(pool, meeting_id).await?.context("open the minutes first")?;
    store(pool, meeting_id, &parsed, labels_of(&r.labels), true, None).await?;
    read(pool, library, meeting_id, summary_at(pool, meeting_id).await?.as_deref()).await
}

/// Made again from the summary (in `labels`, else theirs); what they were is kept as a version.
pub async fn regenerate(pool: &SqlitePool, library: &Path, meeting_id: &str, owner: &str, labels: Option<Labels>, reason: &str) -> Result<Minutes> {
    let r = row(pool, meeting_id).await?;
    if let Some(r) = &r {
        keep_version(pool, meeting_id, r, reason).await?;
    }
    let labels = labels.unwrap_or_else(|| r.as_ref().map_or(Labels::EnVi, |r| labels_of(&r.labels)));
    let chosen = r.as_ref().and_then(|r| r.brand_id.clone());
    let doc = make(pool, library, meeting_id, owner, labels, chosen.as_deref()).await?;
    let at = summary_at(pool, meeting_id).await?;
    store(pool, meeting_id, &doc, labels, false, at.as_deref()).await?;
    read(pool, library, meeting_id, at.as_deref()).await
}

/// The summary was written again (0.13.4): edited minutes are kept as a version and made again from
/// it the next time they open, so the minutes always have the summary's sections.
pub async fn summary_rewritten(pool: &SqlitePool, meeting_id: &str) -> Result<()> {
    if let Some(r) = row(pool, meeting_id).await?.filter(|r| r.source == "edited") {
        keep_version(pool, meeting_id, &r, REWRITTEN).await?;
        // Only the document just kept: an edit saved in between stays edited (and behind).
        sqlx::query("UPDATE minutes SET source = 'generated', summary_at = NULL WHERE meeting_id = ? AND source = 'edited' AND doc_json = ?")
            .bind(meeting_id)
            .bind(&r.doc_json)
            .execute(pool)
            .await?;
    }
    Ok(())
}

/// The brand for these minutes (None: back to the entity's). Minutes made from the summary are made
/// again in it (its reference prefix, classification and signature); edited ones keep their words.
pub async fn set_brand(pool: &SqlitePool, library: &Path, meeting_id: &str, owner: &str, brand_id: Option<&str>) -> Result<Minutes> {
    if let Some(id) = brand_id {
        brands::get(pool, library, id).await?;
    }
    let r = row(pool, meeting_id).await?.context("open the minutes first")?;
    sqlx::query("UPDATE minutes SET brand_id = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE meeting_id = ?")
        .bind(brand_id)
        .bind(meeting_id)
        .execute(pool)
        .await?;
    let at = summary_at(pool, meeting_id).await?;
    if r.source == "generated" {
        let labels = labels_of(&r.labels);
        let doc = make(pool, library, meeting_id, owner, labels, brand_id).await?;
        store(pool, meeting_id, &doc, labels, false, at.as_deref()).await?;
    }
    read(pool, library, meeting_id, at.as_deref()).await
}

pub async fn versions(pool: &SqlitePool, meeting_id: &str) -> Result<Vec<MinutesVersion>> {
    Ok(sqlx::query_as("SELECT id, reason, created_at FROM minutes_version WHERE meeting_id = ? ORDER BY created_at DESC, id DESC")
        .bind(meeting_id)
        .fetch_all(pool)
        .await?)
}

/// A version back, in the brand and labels it was in (what's there now is kept as a version first).
/// Restored minutes count as edited: the summary no longer replaces them.
pub async fn restore(pool: &SqlitePool, library: &Path, meeting_id: &str, version_id: &str) -> Result<Minutes> {
    let (brand_id, labels, doc): (Option<String>, String, String) =
        sqlx::query_as("SELECT brand_id, labels, doc_json FROM minutes_version WHERE id = ? AND meeting_id = ?")
            .bind(version_id)
            .bind(meeting_id)
            .fetch_optional(pool)
            .await?
            .context("that version is gone")?;
    let r = row(pool, meeting_id).await?.context("open the minutes first")?;
    keep_version(pool, meeting_id, &r, "before restoring").await?;
    sqlx::query(
        "UPDATE minutes SET brand_id = ?, labels = ?, source = 'edited', doc_json = ?, \
         updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE meeting_id = ?",
    )
    .bind(brand_id)
    .bind(labels)
    .bind(doc)
    .bind(meeting_id)
    .execute(pool)
    .await?;
    read(pool, library, meeting_id, summary_at(pool, meeting_id).await?.as_deref()).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::meetings::summarise::{ActionItem, Attendee, Decision, Topic};

    fn brand() -> Brand {
        Brand {
            id: "b".into(),
            name: "Northwind".into(),
            organisation: "Northwind".into(),
            tokens: brands::BrandTokens { reference_prefix: "SM".into(), signature_title: "Growth Manager".into(), ..Default::default() },
            palette: brands::Palette { accent: String::new(), deep: String::new(), tint97: String::new(), tint93: String::new(), tint88: String::new(), tint78: String::new(), table: String::new(), rule: String::new() },
            folder: String::new(),
        }
    }

    fn texts(v: &Value, out: &mut Vec<String>) {
        if let Some(t) = v["text"].as_str() {
            out.push(t.to_owned());
        }
        for c in v["content"].as_array().into_iter().flatten() {
            texts(c, out);
        }
    }

    fn test_meeting() -> Meeting {
        Meeting {
            id: "m1".into(),
            meeting_type_id: None,
            title: "Weekly sync".into(),
            held_on: "2026-12-27T03:00:00Z".into(),
            language: crate::modules::meetings::Language::En,
            audio_path: None,
            duration_ms: Some(3_600_000),
            status: crate::modules::meetings::MeetingStatus::Summarised,
            notes_md: None,
            created_at: String::new(),
            updated_at: String::new(),
            format: crate::modules::meetings::MeetingFormat::Discussion,
            presenter: None,
            tasks_at: None,
            reference: false,
            entity_id: None,
            names_wait_until: None,
            minutes_sent_at: None,
            project_id: None,
            project_by: None,
        }
    }

    /// A summary in a template's sections, each with some text.
    fn sections_of(t: &templates::Template) -> Vec<Section> {
        t.sections.iter().map(|s| Section { kind: s.kind, title: s.title.clone(), title_vi: s.title_vi.clone(), markdown: "- A line".into(), edited: false }).collect()
    }

    fn headings(v: &Value) -> Vec<String> {
        v["content"].as_array().unwrap().iter().filter(|n| n["type"] == "heading" && n["attrs"]["level"] == 2).map(|n| n["content"][0]["text"].as_str().unwrap().to_owned()).collect()
    }

    #[test]
    fn minutes_follow_the_summary_in_its_labels() {
        let meeting = test_meeting();
        let doc = SummaryDoc {
            sections: sections_of(&templates::standard()),
            attendees: vec![Attendee { name: "Kim Lee".into(), title: "CFO".into(), organisation: "Acme".into(), attending: true, ..Default::default() }],
            discussion: vec![Topic { topic: "Pilot scope".into(), points: vec!["Start in January".into()] }],
            decisions: vec![Decision { text: "Start on 15 Jan".into(), decided_by: "Kim Lee".into(), condition: String::new(), at: String::new() }],
            action_items: vec![ActionItem { owner: "Minh".into(), item: "Send the plan".into(), due: "Friday".into(), done: false, task_id: None, waiting: false, at: String::new() }],
            ..Default::default()
        };
        let start = DateTime::parse_from_rfc3339("2026-12-27T10:00:00+07:00").unwrap();
        let b = brand();
        let input = |labels| Input { meeting: &meeting, doc: &doc, start, meeting_type: Some("Weekly"), day_seq: 2, brand: &b, owner: "Alex Morgan", labels, signatures: true, circulation: false };
        let mut all = Vec::new();
        texts(&generate(&input(Labels::EnVi)), &mut all);
        for want in [
            "Meeting minutes · Biên bản cuộc họp",
            "Weekly sync",
            "SM-27122026-02",
            "Alex Morgan — Growth Manager",
            "Attendees · Thành phần tham dự",
            "1. Summary · Tóm tắt",
            "5. Discussion · Nội dung trao đổi",
            "5.1  Pilot scope",
            "Start in January",
            "QĐ-01",
            "Kim Lee",
            "CV-01",
            "Friday",
            "[ ]",
            "CFO, Acme",
        ] {
            assert!(all.iter().any(|t| t == want), "{want} in {all:?}");
        }
        assert!(!all.iter().any(|t| t.starts_with("Session ") || t.contains("Circulation")), "no agenda row, no circulation unasked");
        let mut en = Vec::new();
        texts(&generate(&input(Labels::En)), &mut en);
        assert!(en.iter().any(|t| t == "1. Summary") && !en.iter().any(|t| t.contains("Tóm tắt")));
        let mut vi = Vec::new();
        texts(&generate(&input(Labels::Vi)), &mut vi);
        assert!(vi.iter().any(|t| t == "1. Tóm tắt") && vi.iter().any(|t| t == "2. Kết luận và quyết định"));
        // Nothing written: the sections stay, saying so.
        let empty = SummaryDoc { sections: vec![Section { kind: SectionKind::Overview, title: "Summary".into(), title_vi: String::new(), markdown: "Not discussed.".into(), edited: false }], ..Default::default() };
        let mut none = Vec::new();
        texts(&generate(&Input { doc: &empty, ..input(Labels::En) }), &mut none);
        assert!(none.iter().filter(|t| *t == "[None recorded]").count() == 2 && none.iter().any(|t| t == "1. Summary"), "{none:?}");
        // A summary from before templates: its topics stay in the minutes, after the overview.
        let legacy = SummaryDoc { sections: vec![Section { kind: SectionKind::Overview, title: "Overview".into(), title_vi: String::new(), markdown: "Done.".into(), edited: false }], ..doc.clone() };
        let mut old = Vec::new();
        texts(&generate(&Input { doc: &legacy, ..input(Labels::En) }), &mut old);
        assert!(old.iter().any(|t| t == "2. Discussion") && old.iter().any(|t| t == "2.1  Pilot scope"), "{old:?}");
    }

    /// Every built-in template: the minutes' numbered sections are the summary's, in its order and
    /// titles, in each label mode (0.13.4: one template, two views).
    #[test]
    fn the_minutes_have_the_summary_sections_for_every_template() {
        let meeting = test_meeting();
        let start = DateTime::parse_from_rfc3339("2026-12-27T10:00:00+07:00").unwrap();
        let b = brand();
        for builtin in templates::builtins() {
            let t = &builtin.template;
            let doc = SummaryDoc { sections: sections_of(t), ..Default::default() };
            for labels in [Labels::En, Labels::Vi, Labels::EnVi] {
                let out = generate(&Input { meeting: &meeting, doc: &doc, start, meeting_type: None, day_seq: 1, brand: &b, owner: "", labels, signatures: t.signatures, circulation: t.circulation });
                let numbered: Vec<String> = headings(&out).into_iter().filter(|h| h.as_bytes()[0].is_ascii_digit()).collect();
                let want: Vec<String> = doc.sections.iter().enumerate().map(|(i, s)| format!("{}. {}", i + 1, l(labels, &s.title, &s.title_vi))).collect();
                assert_eq!(numbered, want, "{} in {labels:?}", builtin.id);
                let kinds: Vec<&str> = out["content"].as_array().unwrap().iter().filter_map(|n| n["attrs"]["kind"].as_str()).collect();
                assert_eq!(kinds.contains(&"signatures"), t.signatures, "{}", builtin.id);
                assert_eq!(kinds.contains(&"circulation"), t.circulation, "{}", builtin.id);
            }
        }
    }

    /// The decisions, actions and issues tables the canvas adds rows to (`minutes/rows.ts` mirrors
    /// their headers): numbered QĐ-nn, CV-nn and 1, 2…, in each label mode; columns no row fills
    /// are left out, an empty table keeps them to be filled.
    #[test]
    fn the_three_tables_in_each_label_mode() {
        let meeting = test_meeting();
        let section = |kind, title: &str| Section { kind, title: title.into(), title_vi: String::new(), markdown: String::new(), edited: false };
        let doc = SummaryDoc {
            sections: vec![section(SectionKind::Decisions, "Decisions"), section(SectionKind::ActionItems, "Actions"), section(SectionKind::OpenQuestions, "Open issues")],
            decisions: vec![Decision { text: "Go".into(), ..Default::default() }, Decision { text: "Wait".into(), ..Default::default() }],
            action_items: vec![ActionItem { owner: "Unassigned".into(), item: "Send".into(), due: String::new(), done: false, task_id: None, waiting: false, at: String::new() }],
            open_issues: vec![crate::modules::meetings::summarise::OpenIssue { issue: "Budget?".into(), by: "Not set".into(), ..Default::default() }],
            ..Default::default()
        };
        let start = DateTime::parse_from_rfc3339("2026-12-27T10:00:00+07:00").unwrap();
        let b = brand();
        let header = |table: &Value| -> Vec<String> {
            table["content"][0]["content"].as_array().unwrap().iter().map(|c| { let mut t = Vec::new(); texts(c, &mut t); t.concat() }).collect()
        };
        for (labels, heading, first) in [
            (Labels::En, "1. Decisions", "#"),
            (Labels::Vi, "1. Kết luận và quyết định", "STT"),
            (Labels::EnVi, "1. Decisions · Kết luận và quyết định", "# · STT"),
        ] {
            let out = generate(&Input { meeting: &meeting, doc: &doc, start, meeting_type: None, day_seq: 1, brand: &b, owner: "", labels, signatures: true, circulation: true });
            let blocks = out["content"].as_array().unwrap();
            let at = blocks.iter().position(|n| n["content"][0]["text"] == heading).unwrap_or_else(|| panic!("{heading} in {:?}", headings(&out)));
            let table = &blocks[at + 1];
            assert_eq!(table["attrs"]["kind"], "decisions");
            let first_cell = |row: usize| {
                let mut t = Vec::new();
                texts(&table["content"][row]["content"][0], &mut t);
                t.concat()
            };
            assert_eq!((first_cell(0).as_str(), first_cell(1).as_str(), first_cell(2).as_str()), (first, "QĐ-01", "QĐ-02"));
            assert_eq!(header(table).len(), 2, "nobody decided, no condition: those columns go");
            let kinds: Vec<&str> = blocks.iter().filter_map(|n| n["attrs"]["kind"].as_str()).collect();
            assert_eq!(kinds, ["facts", "decisions", "actions", "issues", "circulation", "signatures"]);
            let actions = blocks.iter().find(|n| n["attrs"]["kind"] == "actions").unwrap();
            assert_eq!(header(actions).len(), 4, "no due date: the column goes; owner and status stay");
            let issues = blocks.iter().find(|n| n["attrs"]["kind"] == "issues").unwrap();
            assert_eq!(header(issues).len(), 2);
            let mut all = Vec::new();
            texts(&out, &mut all);
            assert!(all.iter().any(|t| t == "CV-01") && all.iter().any(|t| t == "Budget?"));
            assert_eq!(all.iter().filter(|t| *t == "[ ]").count(), 4, "venue, type, chair, minute-taker to fill");
        }
        // Nothing decided: the table is there to fill, with all its columns.
        let empty = SummaryDoc { sections: doc.sections.clone(), ..Default::default() };
        let out = generate(&Input { meeting: &meeting, doc: &empty, start, meeting_type: None, day_seq: 1, brand: &b, owner: "", labels: Labels::En, signatures: false, circulation: false });
        let decisions = out["content"].as_array().unwrap().iter().find(|n| n["attrs"]["kind"] == "decisions").unwrap().clone();
        assert_eq!(header(&decisions).len(), 4);
        assert_eq!(decisions["content"].as_array().unwrap().len(), 1, "the header row only");
    }

    #[test]
    fn minutes_keep_edits_versions_and_their_brand() {
        use crate::kernel::hub::Hub;
        use crate::kernel::upgrade::library_dir;
        use crate::modules::meetings::summarise::Section;
        let root = std::env::temp_dir().join(format!("newdawn-minutes-{}", uuid::Uuid::now_v7()));
        tauri::async_runtime::block_on(async {
            let hub = Hub::open(root.clone()).await.unwrap();
            assert!(hub.open_library().await.unwrap());
            let (pool, library) = (hub.pool().unwrap(), library_dir(hub.root()));
            sqlx::query("INSERT INTO meeting (id, title, held_on) VALUES ('m1', 'Weekly', '2026-12-01T03:00:00Z')").execute(&pool).await.unwrap();
            assert!(get(&pool, &library, "m1", "Alex").await.is_err(), "no summary, no minutes");
            let summary = |text: &str| {
                serde_json::to_string(&SummaryDoc {
                    sections: vec![Section { kind: SectionKind::Overview, title: "Overview".into(), title_vi: String::new(), markdown: text.into(), edited: false }],
                    ..Default::default()
                })
                .unwrap()
            };
            let write = |text: String| {
                let pool = pool.clone();
                async move {
                    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                    crate::modules::meetings::save_summary(&pool, "m1", &text, "", "", None, false, None).await.unwrap();
                }
            };
            write(summary("First take")).await;
            let has = |m: &Minutes, t: &str| m.doc.contains(t);

            let first = get(&pool, &library, "m1", "Alex").await.unwrap();
            assert!(has(&first, "First take") && has(&first, "Weekly") && !first.edited && first.labels == Labels::EnVi);
            assert_eq!(first.brand.id, "", "no entity, no Default: the plain look");
            write(summary("Second take")).await;
            assert!(has(&get(&pool, &library, "m1", "Alex").await.unwrap(), "Second take"), "made ones follow the summary");

            let mine = r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"My words"}]}]}"#;
            let edited = save(&pool, &library, "m1", mine).await.unwrap();
            assert!(edited.edited && !edited.stale);
            assert!(save(&pool, &library, "m1", "[]").await.is_err(), "not a document");
            write(summary("Third take")).await;
            let behind = get(&pool, &library, "m1", "Alex").await.unwrap();
            assert!(has(&behind, "My words") && behind.stale, "edits are never overwritten; they say they're behind");

            let again = regenerate(&pool, &library, "m1", "Alex", None, "before making them again").await.unwrap();
            assert!(has(&again, "Third take") && !again.edited && !again.stale && again.versions == 1);
            let english = regenerate(&pool, &library, "m1", "Alex", Some(Labels::En), "before changing the labels").await.unwrap();
            assert!(english.labels == Labels::En && has(&english, "1. Overview") && !has(&english, "Tóm tắt"));

            let input = crate::modules::entities::EntityInput { name: "Other".into(), color: String::new(), meeting_type_id: None };
            let other = crate::modules::entities::create(&pool, input).await.unwrap().brand_id;
            let branded = set_brand(&pool, &library, "m1", "Alex", Some(&other)).await.unwrap();
            assert_eq!((branded.brand.id.as_str(), branded.brand_id.as_deref()), (other.as_str(), Some(other.as_str())));

            let list = versions(&pool, "m1").await.unwrap();
            assert_eq!(list.len(), 2);
            let back = restore(&pool, &library, "m1", &list[1].id).await.unwrap();
            assert!(has(&back, "My words") && back.edited && back.labels == Labels::EnVi, "the version, in its labels");
            assert_eq!((back.brand_id.as_deref(), back.brand.name.as_str()), (None, "Other"), "and its choice: none, so the Default entity's");
            assert_eq!(back.versions, 3, "what was there is kept first");

            // The summary written again: the edited minutes become a version and follow it.
            write(summary("Fourth take")).await;
            summary_rewritten(&pool, "m1").await.unwrap();
            let rewritten = get(&pool, &library, "m1", "Alex").await.unwrap();
            assert!(has(&rewritten, "Fourth take") && !rewritten.edited && !rewritten.stale && rewritten.replaced && rewritten.versions == 4);
            assert_eq!(versions(&pool, "m1").await.unwrap()[0].reason, REWRITTEN);
            summary_rewritten(&pool, "m1").await.unwrap();
            assert_eq!(get(&pool, &library, "m1", "Alex").await.unwrap().versions, 4, "made ones aren't kept again");

            for _ in 0..12 {
                regenerate(&pool, &library, "m1", "Alex", None, "again").await.unwrap();
            }
            assert_eq!(versions(&pool, "m1").await.unwrap().len(), KEEP_VERSIONS as usize, "the last 10 are kept");
        });
        std::fs::remove_dir_all(root).ok();
    }
}
