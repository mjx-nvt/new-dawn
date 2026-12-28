//! Summary templates (D-106): the sections a meeting's summary has, in order — and so its
//! minutes, which show the same sections on paper. A meeting type holds one (in its
//! `summary_structure_json`, unused since migration 0001); a type without one is Standard. The
//! built-ins adapt Meetily's (MIT, THIRD_PARTY_NOTICES.md), shortened, with English and
//! Vietnamese titles.

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use specta::Type;
use sqlx::SqlitePool;

use super::summarise::SectionKind;
use crate::error::AppError;

/// Points under one discussion topic.
pub const POINTS_PER_TOPIC: usize = 2;
const MAX_SECTIONS: usize = 8;
const MAX_CUSTOM: usize = 4;
const MAX_TITLE: usize = 60;
const MAX_INSTRUCTION: usize = 160;
const MAX_ITEMS: u8 = 20;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct TemplateSection {
    /// What fills it: the summary's overview, the discussion's topics, the checked decisions,
    /// to-dos, finished work or open questions — or, for `custom`, the instruction.
    pub kind: SectionKind,
    pub title: String,
    /// For Vietnamese or bilingual minutes ("" = the kind's usual Vietnamese).
    #[serde(default)]
    pub title_vi: String,
    /// Sentences (overview), topics (discussion), items (the others); 0 = all.
    #[serde(default)]
    pub max: u8,
    /// `custom` only: what to look for, one line.
    #[serde(default)]
    pub instruction: String,
    /// `custom` only: a list (else a paragraph).
    #[serde(default)]
    pub list: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct Template {
    /// The built-in it started from.
    pub base: String,
    pub sections: Vec<TemplateSection>,
    /// The minutes end with the signatures.
    #[serde(default)]
    pub signatures: bool,
    /// The minutes list who gets them and where they're filed.
    #[serde(default)]
    pub circulation: bool,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct BuiltinTemplate {
    pub id: String,
    pub name: String,
    pub description: String,
    pub template: Template,
}

fn s(kind: SectionKind, title: &str, title_vi: &str, max: u8) -> TemplateSection {
    TemplateSection { kind, title: title.into(), title_vi: title_vi.into(), max, instruction: String::new(), list: false }
}

fn custom(title: &str, title_vi: &str, max: u8, list: bool, instruction: &str) -> TemplateSection {
    TemplateSection { kind: SectionKind::Custom, title: title.into(), title_vi: title_vi.into(), max, instruction: instruction.into(), list }
}

fn builtin(id: &str, name: &str, description: &str, sections: Vec<TemplateSection>, signatures: bool, circulation: bool) -> BuiltinTemplate {
    BuiltinTemplate {
        id: id.into(),
        name: name.into(),
        description: description.into(),
        template: Template { base: id.into(), sections, signatures, circulation },
    }
}

/// The built-in templates; the first is Standard, what a type without one uses.
pub fn builtins() -> Vec<BuiltinTemplate> {
    use SectionKind::*;
    vec![
        builtin(
            "standard",
            "Standard",
            "A short summary, the decisions, the to-dos, what's still open, the discussion.",
            vec![
                s(Overview, "Summary", "Tóm tắt", 3),
                s(Decisions, "Decisions", "Kết luận và quyết định", 0),
                s(ActionItems, "Action items", "Phân công công việc", 0),
                s(OpenQuestions, "Open questions", "Vấn đề còn mở", 5),
                s(Discussion, "Discussion", "Nội dung trao đổi", 5),
            ],
            true,
            false,
        ),
        builtin(
            "formal",
            "Formal minutes (Biên bản)",
            "The full minutes: summary, discussion, decisions, actions, open issues, circulation and signatures.",
            vec![
                s(Overview, "Summary", "Tóm tắt điều hành", 5),
                s(Discussion, "Discussion", "Nội dung trao đổi", 8),
                s(Decisions, "Decisions", "Kết luận và quyết định", 0),
                s(ActionItems, "Actions", "Phân công công việc tiếp theo", 0),
                s(OpenQuestions, "Open issues", "Các vấn đề tồn đọng cần làm rõ", 0),
            ],
            true,
            true,
        ),
        builtin(
            "standup",
            "Daily standup",
            "What got done, what's next, what's in the way.",
            vec![
                s(Done, "Done", "Đã hoàn thành", 0),
                s(ActionItems, "Next", "Việc tiếp theo", 0),
                custom("Blockers", "Vướng mắc", 5, true, "What is blocking someone's work, and who can unblock it"),
            ],
            false,
            false,
        ),
        builtin(
            "project_sync",
            "Project sync",
            "Progress, milestones, risks, decisions and to-dos.",
            vec![
                s(Overview, "Progress", "Tiến độ", 3),
                custom("Milestones and status", "Mốc và tình trạng", 6, true, "Each milestone or deliverable mentioned, with its status and date if said"),
                custom("Risks", "Rủi ro", 5, true, "Risks or problems raised, with their impact and who handles them if said"),
                s(Decisions, "Decisions", "Quyết định", 0),
                s(ActionItems, "Action items", "Việc cần làm", 0),
            ],
            false,
            false,
        ),
        builtin(
            "client",
            "Client meeting",
            "What the client wants, the commercial terms, their concerns, the next steps.",
            vec![
                s(Overview, "Summary", "Tóm tắt", 3),
                custom("Client goals", "Mục tiêu của khách hàng", 3, false, "What the client wants to achieve and how they will judge success"),
                custom("Commercial terms", "Điều khoản thương mại", 5, true, "Prices, fees, payment terms, contract points or service levels discussed"),
                custom("Concerns", "Mối quan ngại", 5, true, "The client's concerns, objections or blockers"),
                s(ActionItems, "Next steps", "Bước tiếp theo", 0),
            ],
            false,
            false,
        ),
        builtin(
            "retro",
            "Retrospective",
            "What went well, what to change, what to try, and the actions.",
            vec![
                custom("Went well", "Điều làm tốt", 5, true, "What went well and should continue"),
                custom("To change", "Cần thay đổi", 5, true, "What did not work and should stop or change"),
                custom("To try", "Cần thử", 5, true, "New ideas or experiments to start"),
                s(ActionItems, "Action items", "Việc cần làm", 0),
            ],
            false,
            false,
        ),
    ]
}

/// Standard: what a meeting without a type, or a type without a template, is written in.
pub fn standard() -> Template {
    builtins().swap_remove(0).template
}

/// The built-in's name ("Standard"), or the id when it's gone.
pub fn name_of(base: &str) -> String {
    builtins().into_iter().find(|b| b.id == base).map_or_else(|| base.to_owned(), |b| b.name)
}

/// A kind's usual Vietnamese title, for sections that have none.
pub fn kind_vi(kind: SectionKind) -> &'static str {
    match kind {
        SectionKind::Overview => "Tóm tắt",
        SectionKind::KeyPoints => "Nội dung chính",
        SectionKind::Discussion => "Nội dung trao đổi",
        SectionKind::Decisions => "Kết luận và quyết định",
        SectionKind::ActionItems => "Phân công công việc",
        SectionKind::NextSteps => "Bước tiếp theo",
        SectionKind::Done => "Đã hoàn thành",
        SectionKind::OpenQuestions => "Vấn đề còn mở",
        SectionKind::Custom | SectionKind::Other => "",
    }
}

/// A stored template, or Standard for `[]` (a type from before templates) and anything unreadable.
pub fn parse(json: &str) -> Template {
    serde_json::from_str::<Template>(json).ok().filter(|t| check(t).is_ok()).unwrap_or_else(standard)
}

/// The template's rules: 1–8 sections, each fixed kind once, at most 4 custom ones with a
/// one-line instruction, titles of 1–60 characters, no two the same.
pub fn check(t: &Template) -> Result<()> {
    if t.sections.is_empty() || t.sections.len() > MAX_SECTIONS {
        bail!(AppError::invalid(format!("A template has 1 to {MAX_SECTIONS} sections")));
    }
    let mut seen = Vec::new();
    let mut titles: Vec<String> = Vec::new();
    let mut customs = 0;
    for s in &t.sections {
        let title = s.title.trim();
        if title.is_empty() || title.chars().count() > MAX_TITLE || s.title_vi.trim().chars().count() > MAX_TITLE {
            bail!(AppError::invalid(format!("Each section needs a title of 1–{MAX_TITLE} characters")));
        }
        // Edits kept across re-runs find their section by its title.
        if titles.contains(&title.to_lowercase()) {
            bail!(AppError::invalid(format!("Two sections are called “{title}”")));
        }
        titles.push(title.to_lowercase());
        if s.max > MAX_ITEMS {
            bail!(AppError::invalid(format!("“{title}”: at most {MAX_ITEMS}")));
        }
        match s.kind {
            SectionKind::KeyPoints | SectionKind::NextSteps | SectionKind::Other => {
                bail!(AppError::invalid(format!("“{title}” can't be made from this meeting")))
            }
            SectionKind::Custom => {
                customs += 1;
                let instruction = s.instruction.trim();
                if instruction.is_empty() || instruction.chars().count() > MAX_INSTRUCTION {
                    bail!(AppError::invalid(format!("“{title}” needs a one-line instruction of up to {MAX_INSTRUCTION} characters")));
                }
            }
            kind if seen.contains(&kind) => bail!(AppError::invalid(format!("“{title}”: that kind of section is already in the template"))),
            kind => seen.push(kind),
        }
    }
    if customs > MAX_CUSTOM {
        bail!(AppError::invalid(format!("At most {MAX_CUSTOM} sections of your own")));
    }
    Ok(())
}

/// Trimmed; the instruction and list switch only where they mean something.
fn tidy(mut t: Template) -> Template {
    for s in &mut t.sections {
        s.title = s.title.trim().to_owned();
        s.title_vi = s.title_vi.trim().to_owned();
        s.instruction = s.instruction.trim().replace('\n', " ");
        if s.kind != SectionKind::Custom {
            s.instruction.clear();
            s.list = false;
        }
    }
    t
}

/// A meeting type's template.
pub async fn of_type(pool: &SqlitePool, type_id: Option<&str>) -> Result<Template> {
    let Some(id) = type_id else { return Ok(standard()) };
    let row: Option<(String,)> = sqlx::query_as("SELECT summary_structure_json FROM meeting_type WHERE id = ?").bind(id).fetch_optional(pool).await?;
    Ok(row.map_or_else(standard, |(json,)| parse(&json)))
}

/// The template a meeting is written in: its type's.
pub async fn of_meeting(pool: &SqlitePool, meeting_id: &str) -> Result<Template> {
    let type_id: Option<(Option<String>,)> = sqlx::query_as("SELECT meeting_type_id FROM meeting WHERE id = ?").bind(meeting_id).fetch_optional(pool).await?;
    of_type(pool, type_id.and_then(|(t,)| t).as_deref()).await
}

/// Saves a type's template after the checks.
pub async fn set(pool: &SqlitePool, type_id: &str, template: Template) -> Result<()> {
    let template = tidy(template);
    check(&template)?;
    let done = sqlx::query("UPDATE meeting_type SET summary_structure_json = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?")
        .bind(serde_json::to_string(&template)?)
        .bind(type_id)
        .execute(pool)
        .await?;
    if done.rows_affected() == 0 {
        bail!(AppError::not_found("No such meeting type"));
    }
    Ok(())
}

/// English section titles in Vietnamese, by Apple's translator on this Mac (D-046).
pub async fn translate_titles(pool: &SqlitePool, titles: &[String]) -> Result<Vec<String>> {
    crate::kernel::ai::translate::translate(pool, None, "templates", "en", "vi", titles).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_builtin_passes_its_own_rules() {
        let all = builtins();
        assert_eq!(all[0].id, "standard");
        for b in &all {
            check(&b.template).unwrap_or_else(|e| panic!("{}: {e:#}", b.id));
            assert!(b.template.sections.iter().all(|s| !s.title_vi.is_empty()), "{} has its Vietnamese titles", b.id);
            assert_eq!(parse(&serde_json::to_string(&b.template).unwrap()), b.template);
        }
    }

    #[test]
    fn a_type_from_before_templates_is_standard_and_bad_ones_are_refused() {
        assert_eq!(parse("[]"), standard());
        assert_eq!(parse("not json"), standard());
        let mut t = standard();
        t.sections.push(t.sections[0].clone());
        assert!(check(&t).is_err(), "the overview twice");
        let mut t = standard();
        t.sections.push(custom("Risks", "", 5, true, ""));
        assert!(check(&t).is_err(), "a section of your own needs its instruction");
        let mut t = standard();
        t.sections = (0..5).map(|i| custom(&format!("C{i}"), "", 3, true, "Something")).collect();
        assert!(check(&t).is_err(), "at most 4 of your own");
        let mut t = standard();
        t.sections.push(custom("risks ", "", 3, true, "What could go wrong"));
        t.sections.push(custom("Risks", "", 3, true, "What else could go wrong"));
        assert!(check(&t).is_err(), "two sections with one title");
        let mut t = standard();
        t.sections[0].kind = SectionKind::KeyPoints;
        assert!(check(&t).is_err(), "key points belong to old summaries");
        t.sections.clear();
        assert!(check(&t).is_err());
    }

    #[test]
    fn a_saved_template_keeps_only_what_its_kinds_use() {
        let mut t = standard();
        t.sections[0].instruction = "ignored".into();
        t.sections[0].title = "  Summary  ".into();
        let t = tidy(t);
        assert_eq!((t.sections[0].title.as_str(), t.sections[0].instruction.as_str()), ("Summary", ""));
    }
}
