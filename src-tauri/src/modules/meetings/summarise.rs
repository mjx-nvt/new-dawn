//! A meeting's summary (D-105): the run around `extract`'s checked pipeline — its place kept
//! window by window (D-048), the owner's examples and notes, the people and names checks, the
//! email; and the summary's view, edits and mail.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Deserializer, Serialize};
use specta::Type;
use sqlx::SqlitePool;
use tauri::{AppHandle, Manager};
use tauri_specta::Event;

use super::email::{self, EmailContext};
use super::review;
use super::{Meeting, MeetingStatus, Speaker, TranscriptSegment};
use crate::error::AppError;
use crate::events::{SummaryFinished, SummaryProgress};
use crate::kernel::ai::ollama::{self, TextSession};
use crate::kernel::ai::queue::{JobKind, Lane, Task};
use crate::kernel::ai::whisper::Language;
use crate::kernel::hub::Hub;
use crate::kernel::profile::{self, Owner};
use crate::modules::agents::{self, Agent};
use crate::modules::feedback::{self, Feedback, Kind, Source};
use crate::modules::people::{self, Person};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum SectionKind {
    Overview,
    /// Summaries before 0.13.4 (D-106 merged them into the discussion).
    KeyPoints,
    /// The topics and their points (`SummaryDoc::discussion`).
    Discussion,
    Decisions,
    ActionItems,
    NextSteps,
    /// Work said to be finished.
    Done,
    OpenQuestions,
    /// A template's own section, written to its instruction (D-106).
    Custom,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct Section {
    pub kind: SectionKind,
    pub title: String,
    /// Its title in Vietnamese or bilingual minutes, from the template ("" before 0.13.4).
    #[serde(default)]
    pub title_vi: String,
    pub markdown: String,
    /// Changed by hand; a re-run keeps it unless the user discards edits (D-025).
    #[serde(default)]
    pub edited: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct ActionItem {
    /// "Unassigned" when the model left it out, as the prompt asks for nobody's tasks.
    #[serde(default = "unassigned")]
    pub owner: String,
    /// An item the model sent without it is dropped (`shape`).
    #[serde(default)]
    pub item: String,
    #[serde(default = "not_set")]
    pub due: String,
    /// Ticked off in the to-do list (D-038).
    #[serde(default)]
    pub done: bool,
    /// Its task in Tasks (0.7.3); kept while the item stays the same (`review::carry_links`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    /// Something the owner's side waits for from `owner` (D-105): shown as "Waiting on …", never
    /// the owner's task.
    #[serde(default)]
    pub waiting: bool,
    /// Where it was said ("04:47"), the evidence (D-105); "" for summaries before 0.13.3.
    #[serde(default)]
    pub at: String,
}

/// Someone the meeting involves (D-039). `attending` marks the attendees — the only people the
/// minutes list; the app records without a bot, so the owner confirms who was there.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(default)]
pub struct Attendee {
    pub name: String,
    pub organisation: String,
    /// Job title, as said.
    pub title: String,
    pub attendance: String,
    /// In the attendees (and the minutes). Summaries saved before D-039 have no flag and read
    /// as attending, so their minutes don't change.
    pub attending: bool,
}

impl Default for Attendee {
    fn default() -> Self {
        Attendee {
            name: String::new(),
            organisation: String::new(),
            title: String::new(),
            attendance: String::new(),
            attending: true,
        }
    }
}

/// One agenda item / topic and what was said about it.
#[derive(Debug, Clone, Default, Serialize, Deserialize, Type)]
#[serde(default)]
pub struct Topic {
    pub topic: String,
    pub points: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Type)]
pub struct Decision {
    pub text: String,
    pub decided_by: String,
    pub condition: String,
    /// Where it was said ("04:47"); "" before 0.13.3.
    pub at: String,
}

/// Summaries written before P3.2 stored decisions as plain strings.
impl<'de> Deserialize<'de> for Decision {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Text(String),
            Full {
                #[serde(default, alias = "decision")]
                text: String,
                #[serde(default)]
                decided_by: String,
                #[serde(default)]
                condition: String,
                #[serde(default)]
                at: String,
            },
        }
        Ok(match Raw::deserialize(deserializer)? {
            Raw::Text(text) => Decision {
                text,
                ..Decision::default()
            },
            Raw::Full {
                text,
                decided_by,
                condition,
                at,
            } => Decision {
                text,
                decided_by,
                condition,
                at,
            },
        })
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, Type)]
#[serde(default)]
pub struct OpenIssue {
    pub issue: String,
    /// Who can answer it.
    pub who: String,
    /// By when.
    pub by: String,
    /// Where it was raised ("04:47"); "" before 0.13.3.
    pub at: String,
}

/// What `summary.sections_json` holds. The structured lists feed the email sections and the
/// minutes document; fields added in P3.2 default to empty for older summaries.
#[derive(Debug, Clone, Default, Serialize, Deserialize, Type)]
pub struct SummaryDoc {
    pub sections: Vec<Section>,
    #[serde(default)]
    pub attendees: Vec<Attendee>,
    #[serde(default)]
    pub discussion: Vec<Topic>,
    pub decisions: Vec<Decision>,
    pub action_items: Vec<ActionItem>,
    #[serde(default)]
    pub open_issues: Vec<OpenIssue>,
    #[serde(default)]
    pub next_focus: String,
    /// What the owner flagged in their notes, each tied to what the meeting said (D-035).
    #[serde(default)]
    pub highlights: Vec<String>,
    /// When the AI wrote it (ISO-8601 UTC); transcript edits after this mean it's out of date.
    #[serde(default)]
    pub generated_at: String,
    /// The template it was written in ("Standard"; "" before 0.13.4, D-106).
    #[serde(default)]
    pub template: String,
}

#[cfg(test)]
pub struct SectionSpec {
    pub kind: SectionKind,
    pub title: String,
}

/// The sections of a summary before templates (0.13.4): the tests' fixture.
#[cfg(test)]
pub fn default_structure(language: Language) -> Vec<SectionSpec> {
    let vi = language == Language::Vi;
    let spec = |kind, en: &str, vi_title: &str| SectionSpec {
        kind,
        title: (if vi { vi_title } else { en }).to_owned(),
    };
    vec![
        spec(
            SectionKind::Overview,
            "Overview",
            "Tổng quan",
        ),
        spec(
            SectionKind::KeyPoints,
            "Key points",
            "Nội dung chính",
        ),
        spec(
            SectionKind::Decisions,
            "Decisions",
            "Quyết định",
        ),
        spec(
            SectionKind::ActionItems,
            "Action items",
            "Việc cần làm",
        ),
        spec(
            SectionKind::OpenQuestions,
            "Open questions",
            "Câu hỏi còn mở",
        ),
    ]
}

/// Summaries, their email and the minutes are written in English, whatever was spoken, from the
/// lines as spoken (D-046): one language to read and compare; the Summary tab translates on request.
pub(super) const SUMMARY_LANGUAGE: Language = Language::En;

pub(super) fn not_discussed(language: Language) -> &'static str {
    if language == Language::Vi {
        "Không được đề cập."
    } else {
        "Not discussed."
    }
}

/// The bracket slips models make in long JSON (D-045), mended so the answer reads without asking
/// again: a list left open before the next key (`…}, "highlights": [`) or the object's end
/// (`"…"}` for `"…"]}`), `}]` for `]}`, `]` for `}]`, a trailing comma, and closing brackets
/// left off at the end. `answer` runs from the first `{`; reading stops where that object
/// closes. Text inside strings is left alone; an answer that ends inside a string is returned as
/// it was (a cut answer fails earlier, `output_truncated`). Best effort: the caller parses the
/// result and keeps its first error.
pub(super) fn mend_brackets(answer: &str) -> String {
    // Closes with `closer`, dropping a trailing comma before it.
    fn close(out: &mut String, closer: char) {
        let end = out.trim_end().len();
        if out[..end].ends_with(',') {
            out.truncate(end - 1);
        }
        out.push(closer);
    }
    let mut out = String::with_capacity(answer.len() + 8);
    let mut open = Vec::new();
    let (mut in_string, mut escaped, mut last_string) = (false, false, 0);
    // The last brace closed a list too, so a `]` right after it is the rest of a `}]`.
    let mut swapped = false;
    for c in answer.chars() {
        if in_string {
            out.push(c);
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => in_string = false,
                _ => {}
            }
            continue;
        }
        if c.is_whitespace() {
            out.push(c);
            continue;
        }
        let after_swap = std::mem::take(&mut swapped);
        match c {
            '"' => {
                in_string = true;
                last_string = out.len();
                out.push(c);
            }
            '{' | '[' => {
                open.push(c);
                out.push(c);
            }
            '}' => {
                while open.last() == Some(&'[') {
                    open.pop();
                    close(&mut out, ']');
                    swapped = true;
                }
                if open.pop().is_some() {
                    close(&mut out, '}');
                }
            }
            ']' if open.last() == Some(&'[') => {
                open.pop();
                close(&mut out, ']');
            }
            ']' if after_swap => {}
            ']' if open.contains(&'[') => {
                // An object left open inside a list: it closes first.
                while open.pop() == Some('{') {
                    close(&mut out, '}');
                }
                close(&mut out, ']');
            }
            ']' => {} // nothing to close
            ':' if open.last() == Some(&'[') => {
                // A key inside a list: the lists end before the key's comma.
                let mut at = out[..last_string].trim_end().len();
                if out[..at].ends_with(',') {
                    at -= 1;
                }
                while open.last() == Some(&'[') {
                    open.pop();
                    out.insert(at, ']');
                }
                out.push(c);
            }
            _ => out.push(c),
        }
        if open.is_empty() && !out.is_empty() {
            return out;
        }
    }
    if in_string {
        return answer.to_owned();
    }
    while let Some(c) = open.pop() {
        close(&mut out, if c == '[' { ']' } else { '}' });
    }
    out
}

/// Small models drift from the shape: `null` for "", numbers for text, an object where a
/// sentence was asked for. Make every leaf a string and every list item that should be text a
/// string, so one odd field doesn't fail the whole summary. `text_items`: inside a list of
/// sentences (`points`, `highlights`).
pub(crate) fn lenient(value: &mut serde_json::Value, text_items: bool) {
    use serde_json::Value;
    match value {
        Value::Null => *value = Value::String(String::new()),
        Value::Number(n) => *value = Value::String(n.to_string()),
        Value::Bool(b) => *value = Value::String(b.to_string()),
        Value::Object(map) if text_items => {
            let joined = map
                .values()
                .filter_map(|v| match v {
                    Value::String(s) => Some(s.clone()),
                    Value::Number(n) => Some(n.to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join(" — ");
            *value = Value::String(joined);
        }
        Value::Object(map) => {
            for (key, v) in map.iter_mut() {
                // Flags stay flags: the merge prompt shows them, so the model may echo them
                // ("true", "x" and "yes" read as set).
                if matches!(key.as_str(), "done" | "attending") {
                    let set = match v {
                        Value::Bool(b) => *b,
                        Value::String(s) => {
                            matches!(s.trim().to_lowercase().as_str(), "true" | "yes" | "x" | "1")
                        }
                        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
                        _ => false,
                    };
                    *v = Value::Bool(set);
                    continue;
                }
                // A list field the model sent as a single string or object: wrap it.
                let is_list = matches!(
                    key.as_str(),
                    "attendees"
                        | "discussion"
                        | "decisions"
                        | "action_items"
                        | "open_issues"
                        | "points"
                        | "highlights"
                        | "replacements"
                        | "people"
                        | "heard_as"
                );
                if is_list && !v.is_array() {
                    *v = match v.take() {
                        Value::Null => Value::Array(Vec::new()),
                        other => Value::Array(vec![other]),
                    };
                }
                lenient(
                    v,
                    matches!(key.as_str(), "points" | "highlights" | "heard_as"),
                );
                // A section's text as a list of lines, `[]` for "leave it empty" (D-087): one
                // text, bullets staying one list and anything else reading as paragraphs.
                if key == "markdown" {
                    if let Value::Array(lines) = v {
                        let lines: Option<Vec<&str>> = lines.iter().map(Value::as_str).collect();
                        if let Some(lines) = lines {
                            let bullets = lines.iter().all(|l| l.trim_start().starts_with('-'));
                            let text = lines.join(if bullets { "\n" } else { "\n\n" });
                            *v = Value::String(text);
                        }
                    }
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                lenient(item, text_items);
            }
        }
        Value::String(_) => {}
    }
}

/// No tokenize endpoint in Ollama 0.40: estimate conservatively (measured 4–5 chars/token for
/// English and Vietnamese; 3 leaves margin). `context_overflow` from the gateway is the backstop.
pub fn estimate_tokens(text: &str) -> u32 {
    (text.chars().count() as u32).div_ceil(3)
}

/// Who spoke a line, as the summary and the tasks agent read it: the voice's name ("Owen: ",
/// "Speaker 2: "), else "{owner}: " for the owner (their microphone, or their voice), "Call: " for
/// the call, nothing when not known.
pub(crate) fn speaker_label(s: &TranscriptSegment, owner: Option<&str>) -> String {
    if let Some(name) = &s.speaker_name {
        return format!("{name}: ");
    }
    match s.speaker {
        Some(Speaker::You) => format!("{}: ", owner_label(owner)),
        Some(Speaker::Them) => "Call: ".to_owned(),
        None => String::new(),
    }
}

/// The owner's name for those labels ("Owner" before it's set in Settings).
fn owner_label(owner: Option<&str>) -> &str {
    owner
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or("Owner")
}

fn unassigned() -> String {
    "Unassigned".into()
}

fn not_set() -> String {
    "Not set".into()
}

/// "- [ ] **Owner** — task — *due*" lines, a to-do list (the format review.rs reads back).
/// Before the owner of something the owner's side waits for (D-105), in the Action items text.
pub(super) const WAITING_ON: &str = "Waiting on ";

pub(super) fn action_items_markdown(items: &[ActionItem]) -> String {
    items
        .iter()
        .map(|a| {
            // No date, no third part (0.13.4): "Owner — task" reads back as "Not set".
            let due = a.due.trim();
            format!(
                "- [{}] {}**{}** — {}{}",
                if a.done { "x" } else { " " },
                if a.waiting { WAITING_ON } else { "" },
                a.owner,
                a.item,
                if due.is_empty() || due == "Not set" { String::new() } else { format!(" — *{due}*") }
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Applies the people memory to a fresh summary (names, titles, organisations) and refreshes the
/// Action items text, which shows the owners.
fn apply_people(doc: &mut SummaryDoc, people: &[Person], language: Language) {
    people::correct(doc, people);
    let markdown = action_items_markdown(&doc.action_items);
    for section in doc
        .sections
        .iter_mut()
        .filter(|s| s.kind == SectionKind::ActionItems)
    {
        section.markdown = if markdown.is_empty() {
            not_discussed(language).to_owned()
        } else {
            markdown.clone()
        };
    }
}

/// Words that are titles, not names ("Mr. Tom" is found by "tom").
pub(super) const HONORIFICS: &[&str] = &[
    "mr", "mrs", "ms", "miss", "dr", "madame", "madam", "sir", "anh", "chi", "em", "ong", "ba",
    "co", "chu",
];

/// The whole words of folded text.
fn word_set(folded: &str) -> std::collections::HashSet<&str> {
    folded
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect()
}

/// The words a name is known by (folded): those of three letters or more that aren't a title;
/// a name with no such word ("Hà", "Chi") keeps the words it has.
pub(super) fn name_words(name: &str) -> Vec<String> {
    let folded = people::fold(name);
    let all: Vec<&str> = folded
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let strong: Vec<&str> = all
        .iter()
        .copied()
        .filter(|w| w.chars().count() >= 3 && !HONORIFICS.contains(w))
        .collect();
    let words = if strong.is_empty() { all } else { strong };
    words.into_iter().map(str::to_owned).collect()
}

/// Whether `name` (or one of the person's other spellings) is among `words` (folded).
// ponytail: folded Vietnamese names often equal common words ("Thị" = "thì"), so such names
// usually pass — lenient on purpose; a real check needs names tagged in the transcript.
fn mentioned(name: &str, people: &[Person], words: &std::collections::HashSet<&str>) -> bool {
    let mut spellings = vec![name.to_owned()];
    if let Some(p) = people::find(people, name) {
        spellings.push(p.name.clone());
        spellings.extend(p.aliases.iter().cloned());
    }
    spellings
        .iter()
        .any(|s| name_words(s).iter().any(|w| words.contains(w.as_str())))
}

/// Common Vietnamese family names and the middle names "Văn" / "Thị" (folded): shared by too
/// many people to tell anyone apart on their own.
pub(super) const FAMILY_NAMES: &[&str] = &[
    "nguyen", "tran", "le", "pham", "hoang", "huynh", "phan", "vu", "vo", "dang", "bui", "do",
    "ho", "ngo", "duong", "ly", "van", "thi",
];

/// Whether two names are the same person: the same name (folded), or every name word of one is
/// in the other ("Lan" and "Dr. Lan"; "Khoa Pham" and "Phạm Văn Khoa"). A shared surname
/// isn't enough — "Phạm Thị Lan" is someone else, and so is "Mr. Pham", who has nothing
/// but a family name.
pub(crate) fn same_person(a: &str, b: &str) -> bool {
    let (words_a, words_b) = (name_words(a), name_words(b));
    let within = |x: &[String], y: &[String]| {
        x.iter().any(|w| !FAMILY_NAMES.contains(&w.as_str())) && x.iter().all(|w| y.contains(w))
    };
    !words_a.is_empty()
        && !words_b.is_empty()
        && (people::fold(a) == people::fold(b)
            || within(&words_a, &words_b)
            || within(&words_b, &words_a))
}

/// What the meeting says (folded), for `keep_mentioned`: the lines' own words and the owner's
/// notes — not the speaker labels, or the owner's name on each of their lines would keep every
/// namesake (and "Call:" a "Call participant").
fn mention_corpus(segments: &[TranscriptSegment], notes: Option<&str>) -> String {
    let mut said: Vec<&str> = segments.iter().map(|s| s.text.as_str()).collect();
    said.extend(notes);
    // A voice recognised or named (D-093) was there, whether or not anyone said their name; an
    // unnamed "Speaker 2" says nothing about who.
    let voices: std::collections::BTreeSet<&str> = segments
        .iter()
        .filter_map(|s| s.speaker_name.as_deref())
        .filter(|n| {
            n.strip_prefix("Speaker ")
                .is_none_or(|k| k.parse::<u32>().is_err())
        })
        .collect();
    said.extend(voices);
    people::fold(&said.join("\n"))
}

/// The harness check on people (D-038): the model is shown the people memory for spelling and
/// sometimes lists them as attendees of a meeting they weren't in. Keep only attendees the
/// transcript, the owner's notes or the presenter field mention; tasks owned by someone never
/// mentioned become "Unassigned". The presenter and the owner (who recorded it, `owner`) are in
/// the meeting even when nobody says their name.
fn keep_mentioned(
    doc: &mut SummaryDoc,
    people: &[Person],
    corpus: &str,
    presenter: Option<&str>,
    owner: Option<&str>,
) {
    let words = word_set(corpus);
    let is_there = |name: &str| {
        [presenter, owner]
            .into_iter()
            .flatten()
            .any(|p| same_person(name, p))
    };
    doc.attendees
        .retain(|a| is_there(&a.name) || mentioned(&a.name, people, &words));
    for item in &mut doc.action_items {
        let who = item.owner.trim();
        if !who.is_empty()
            && who != "Unassigned"
            && !is_there(who)
            && !mentioned(who, people, &words)
        {
            item.owner = "Unassigned".to_owned();
        }
    }
}

/// Who attends (D-039): everyone the meeting involves when `everyone_attends`, else only the
/// presenter. Then the owner — they recorded it — attends, first, with their title in this
/// library: run after `apply_people`, so the people memory can't overwrite it. Their own row
/// is the one with their name — a namesake ("Lê Minh") may be listed before "Đỗ Minh" — else
/// another spelling of them ("Khoa").
pub(super) fn settle_attendees(
    doc: &mut SummaryDoc,
    everyone_attends: bool,
    presenter: Option<&str>,
    owner: Option<&Owner>,
) {
    for a in &mut doc.attendees {
        a.attending = everyone_attends || presenter.is_some_and(|p| same_person(&a.name, p));
    }
    let Some(owner) = owner else {
        return;
    };
    let mine = doc
        .attendees
        .iter()
        .position(|a| people::fold(&a.name) == people::fold(&owner.name))
        .or_else(|| {
            doc.attendees
                .iter()
                .position(|a| same_person(&a.name, &owner.name))
        });
    let me = match mine {
        Some(i) => {
            let mut a = doc.attendees.remove(i);
            a.name.clone_from(&owner.name);
            if a.title.trim().is_empty() {
                a.title.clone_from(&owner.title);
            }
            if a.organisation.trim().is_empty() {
                a.organisation.clone_from(&owner.organisation);
            }
            a.attending = true;
            a
        }
        None => Attendee {
            name: owner.name.clone(),
            title: owner.title.clone(),
            organisation: owner.organisation.clone(),
            attendance: "Present".to_owned(),
            attending: true,
        },
    };
    doc.attendees.insert(0, me);
}

/// Progress callback: (stage, part, parts, tokens so far in this call).
type Report<'a> = &'a (dyn Fn(SummaryStage, u32, u32, u32) + Send + Sync);

/// A summary's place, next to the meeting's recording (D-048): the windows read so far, saved
/// after each, so a quit or a turn given away loses at most one window. Resumed after a quit;
/// deleted once the summary is saved.
pub const CHECKPOINT: &str = "summarising.json";

/// The windows of the last finished summary (0.13.4): a re-run with new notes or another
/// template reads them instead of the transcript, unless the owner asks for a fresh reading.
pub const KEPT: &str = "windows.json";

/// Estimated tokens of transcript in one window when Claude Haiku reads it (D-107): a 1-hour
/// meeting in two windows rather than six to eight.
const HAIKU_WINDOW: u32 = 8000;

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Checkpoint {
    /// How the run was asked for, so a resume asks the same.
    pub deep: bool,
    pub keep_edits: bool,
    /// What the windows were read from (prompts, transcript, people, model): anything else
    /// starts over. The notes and the template only shape the writing, after the windows.
    key: String,
    /// The windows the pipeline has read (D-105).
    #[serde(default)]
    windows: Vec<super::extract::Part>,
    /// Runs that started from this file; launches stop resuming after the third.
    pub attempts: u32,
}

impl Checkpoint {
    pub fn read(path: &Path) -> Option<Self> {
        serde_json::from_slice(&std::fs::read(path).ok()?).ok()
    }

    fn write(&self, path: &Path) -> Result<()> {
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec(self)?)?;
        std::fs::rename(&tmp, path).context("saving the summary's place")
    }

    /// Saves the place; a failure costs only the resume, not the summary.
    fn save(&self, path: &Path) {
        if let Err(err) = self.write(path) {
            tracing::warn!("{err:#}");
        }
    }
}

fn fingerprint(text: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The short summary's style (D-105): the Summary agent's guide, then the sections the owner
/// rewrote in earlier summaries of the same kind of meeting, as examples (D-049).
fn style(guide: &str, examples: &str) -> String {
    if examples.is_empty() {
        return guide.to_owned();
    }
    format!(
        "{guide}\n\nThe meeting owner rewrote these sections of earlier summaries of the same kind of meeting, inside <example> tags. Match how they write them (length, tone, what they include), whatever language they are in; never take facts, names or figures from them:\n{examples}"
    )
}

/// How the owner rewrote sections of earlier summaries of this meeting's type (D-049): their own
/// edits from the ledger (not the Corrections agent's), the last version of each, up to three,
/// newest first, cut to 600 characters and fenced like any meeting text. Sections the model fills
/// from its lists (topics, decisions, action items, open questions) and empty ones are left out.
async fn owner_examples(pool: &SqlitePool, meeting: &Meeting) -> Result<String> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT json_extract(f.context_json, '$.section'), f.after_text FROM feedback f \
         JOIN meeting m ON m.id = f.meeting_id \
         WHERE f.agent = 'summary' AND f.kind = 'section_edited' \
           AND m.id != ? AND m.meeting_type_id IS ? \
           AND coalesce(json_extract(f.context_json, '$.kind'), '') \
               NOT IN ('key_points', 'discussion', 'decisions', 'action_items', 'done', 'open_questions') \
           AND f.created_at = (SELECT max(g.created_at) FROM feedback g \
               WHERE g.meeting_id = f.meeting_id AND g.kind = 'section_edited' \
                 AND json_extract(g.context_json, '$.section') = json_extract(f.context_json, '$.section')) \
         ORDER BY f.created_at DESC LIMIT 12",
    )
    .bind(&meeting.id)
    .bind(&meeting.meeting_type_id)
    .fetch_all(pool)
    .await?;
    let fence = |text: &str| text.replace('<', "‹").replace('>', "›");
    let examples: Vec<String> = rows
        .iter()
        .filter(|(_, text)| {
            let text = text.trim().trim_end_matches('.').to_lowercase();
            !text.is_empty() && text != "not discussed"
        })
        .take(3)
        .map(|(section, text)| {
            let text: String = text.trim().chars().take(600).collect();
            format!(
                "<example section=\"{}\">\n{}\n</example>",
                fence(section),
                fence(&text)
            )
        })
        .collect();
    Ok(examples.join("\n"))
}

/// At a checkpoint: a higher lane waits for the AI (Corrections, say), so it goes first (D-048).
pub(super) async fn make_way(session: &mut TextSession<'_>, report: Report<'_>) {
    if session.wanted() {
        report(SummaryStage::Queued, 0, 0, 0);
        session.make_way().await;
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum SummaryStage {
    Queued,
    Writing,
    Merging,
    /// The naming agent is checking the people named.
    Naming,
    /// The email agent is writing the cover note.
    Email,
    /// The tasks agent is finding the owner's action items (0.7.3).
    Tasks,
}

/// Cancel flags of running summary jobs, by meeting id.
#[derive(Default)]
pub struct SummaryJobs(Mutex<HashMap<String, Arc<AtomicBool>>>);

impl SummaryJobs {
    pub fn contains(&self, meeting_id: &str) -> bool {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains_key(meeting_id)
    }

    /// Some meeting is being summarised (or waits for its turn).
    pub fn any(&self) -> bool {
        !self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_empty()
    }

    pub fn cancel(&self, meeting_id: &str) {
        if let Some(flag) = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(meeting_id)
        {
            flag.store(true, Ordering::Relaxed);
        }
    }
}

/// Starts summarising a transcribed meeting in the background (`deep` = thinking on;
/// `keep_edits` = hand-edited sections survive the re-run; `reread` = read the transcript again
/// even when the last summary's windows still fit).
pub async fn start(
    app: &AppHandle,
    meeting_id: &str,
    deep: bool,
    keep_edits: bool,
    reread: bool,
) -> Result<()> {
    let pool = app.state::<Hub>().pool()?;
    let meeting = super::get(&pool, meeting_id).await?;
    if !matches!(
        meeting.status,
        MeetingStatus::Transcribed | MeetingStatus::Summarised
    ) {
        bail!(AppError::invalid(
            "Transcribe the meeting before summarising it"
        ));
    }
    // A summary started (by hand, "Skip and summarise", the last name, the wait running out) ends
    // the wait for names (D-109) — before the job is registered, so a failure here leaves no job.
    sqlx::query("UPDATE meeting SET names_wait_until = NULL WHERE id = ? AND names_wait_until IS NOT NULL")
        .bind(meeting_id)
        .execute(&pool)
        .await?;
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let jobs = app.state::<SummaryJobs>();
        let mut jobs = jobs.0.lock().unwrap_or_else(PoisonError::into_inner);
        if jobs.contains_key(meeting_id) {
            bail!(AppError::invalid(
                "This meeting is already being summarised"
            ));
        }
        jobs.insert(meeting_id.to_owned(), cancel.clone());
    }
    let (app, meeting_id) = (app.clone(), meeting_id.to_owned());
    tauri::async_runtime::spawn(async move {
        let title = meeting.title.clone();
        let result = run(&app, pool, meeting, deep, keep_edits, reread, cancel).await;
        let to_confirm = result.as_ref().ok().copied().unwrap_or(0);
        app.state::<SummaryJobs>()
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&meeting_id);
        let cancelled = matches!(&result, Err(e) if e.downcast_ref::<AppError>().is_some_and(|a| a.code == "cancelled"));
        if let Err(err) = &result {
            tracing::warn!("summary of {meeting_id} ended: {err:#}");
        }
        if !cancelled {
            let heading = if result.is_ok() {
                "Summary ready"
            } else {
                "Summary failed"
            };
            let body = match to_confirm {
                0 => title.clone(),
                1 => format!("{title} · 1 name to confirm"),
                n => format!("{title} · {n} names to confirm"),
            };
            crate::kernel::notify::show(&app, heading, &body);
        }
        // The Projects expert reads the new summary in the background (D-054); others' action
        // items become proposed commitments (D-055). First, names given while it was written
        // replace their "Speaker n" (D-109).
        if result.is_ok() {
            super::speakers::relabel_all(&app, &meeting_id).await;
            crate::modules::projects::follow(&app, &meeting_id);
            crate::modules::crm::follow(&app, &meeting_id);
            crate::modules::crm_agent::follow(&app, &meeting_id);
        }
        let error = result.err().map(AppError::from);
        let _ = SummaryFinished {
            meeting_id,
            error,
        }
        .emit(&app);
    });
    Ok(())
}

/// The clean-up every new summary gets: only people the meeting mentions, the presenter first,
/// spellings and roles from the people memory, who attends by default.
fn tidy(
    doc: &mut SummaryDoc,
    meeting: &Meeting,
    people: &[Person],
    segments: &[TranscriptSegment],
    owner: Option<&Owner>,
    everyone_attends: bool,
) {
    let corpus = mention_corpus(segments, meeting.notes_md.as_deref());
    keep_mentioned(
        doc,
        people,
        &corpus,
        meeting.presenter.as_deref(),
        owner.map(|o| o.name.as_str()),
    );
    // Before apply_people, so the people memory fills the presenter's title and organisation.
    if let Some(presenter) = meeting
        .presenter
        .as_deref()
        .filter(|p| !p.trim().is_empty())
    {
        if !doc
            .attendees
            .iter()
            .any(|a| same_person(&a.name, presenter))
        {
            doc.attendees.insert(
                0,
                Attendee {
                    name: presenter.to_owned(),
                    attendance: "Present".to_owned(),
                    ..Attendee::default()
                },
            );
        }
    }
    apply_people(doc, people, SUMMARY_LANGUAGE);
    settle_attendees(doc, everyone_attends, meeting.presenter.as_deref(), owner);
}

/// In a presentation (D-039), a line no voice was put to is the presenter's: the pipeline
/// reads "I will send the slides" as theirs.
fn presented(mut segments: Vec<TranscriptSegment>, meeting: &Meeting) -> Vec<TranscriptSegment> {
    if let (super::MeetingFormat::Presentation, Some(presenter)) = (meeting.format, meeting.presenter.as_deref()) {
        for s in segments.iter_mut().filter(|s| s.speaker.is_none() && s.speaker_name.is_none()) {
            s.speaker_name = Some(presenter.to_owned());
        }
    }
    segments
}

/// The model check's summary (D-050): this meeting summarised with `model` exactly as a run would
/// write it — guide, examples, people, clean-up — in the Background lane, nothing saved. Returns
/// the summary and how long the model took.
pub async fn trial(
    app: &AppHandle,
    meeting_id: &str,
    model: &str,
    task: Task,
    cancel: &AtomicBool,
) -> Result<(SummaryDoc, u32)> {
    let hub = app.state::<Hub>();
    let pool = hub.pool()?;
    let library = hub.folder();
    let settings = profile::get(&hub).await?;
    let owner = profile::owner(&hub, Some(meeting_id)).await?;
    let meeting = super::get(&pool, meeting_id).await?;
    let segments = presented(super::transcript(&pool, meeting_id).await?, &meeting);
    if segments.is_empty() {
        bail!(AppError::invalid("The transcript is empty"));
    }
    let people = people::list(&pool).await?;
    let guide = agents::guide(Path::new(&library), Agent::Summary);
    let examples = owner_examples(&pool, &meeting).await.unwrap_or_default();
    if crate::kernel::ai::cloud::text_model().is_some() {
        bail!(AppError::invalid("Model checks compare models on this Mac — choose “On this Mac” in Settings → Models first"));
    }
    let mut session = ollama::session(
        app,
        pool.clone(),
        Some(meeting_id),
        Some(model.to_owned()),
        Lane::Background,
        task,
    )
    .await?;
    session.patient();
    // Ollama would quietly answer with the app's model if the candidate went missing.
    if session.model() != model {
        bail!(AppError::invalid(format!(
            "Ollama doesn't have {model} any more"
        )));
    }
    if cancel.load(Ordering::Relaxed) {
        bail!(AppError::new("cancelled", "Model check cancelled"));
    }
    session.for_agent("check");
    let started = std::time::Instant::now();
    let mut doc = super::extract::summarise(
        &mut session,
        &style(&guide, &examples),
        &segments,
        owner.as_ref().map(|o| o.name.as_str()),
        &people,
        meeting.notes_md.as_deref().unwrap_or_default().trim(),
        &super::templates::of_meeting(&pool, meeting_id).await?,
        &super::extract::Knobs::default(),
        cancel,
        &|_, _, _, _| {},
        &mut Vec::new(),
        &mut |_| {},
    )
    .await?
    .doc;
    let ms = started.elapsed().as_millis() as u32;
    tidy(
        &mut doc,
        &meeting,
        &people,
        &segments,
        owner.as_ref(),
        settings.everyone_attends,
    );
    Ok((doc, ms))
}

/// Marks `summarising`, writes the summary + email, then runs the naming check; on any failure
/// restores the previous status. Returns how many names wait for the owner.
async fn run(
    app: &AppHandle,
    pool: SqlitePool,
    meeting: Meeting,
    deep: bool,
    keep_edits: bool,
    reread: bool,
    cancel: Arc<AtomicBool>,
) -> Result<usize> {
    let previous = meeting.status;
    // Only a meeting's first summary feeds Tasks: older summaries aren't scanned, and a re-run
    // leaves its new items to "Add to Tasks".
    let feeds_tasks =
        meeting.tasks_at.is_none() && super::summary(&pool, &meeting.id).await?.is_none();
    // What each stage usually takes, for the time-left estimate in the UI.
    let cloud = crate::kernel::ai::cloud::text_model();
    let model = match &cloud {
        Some(model) => model.clone(),
        None => agents::model_for(&pool, Agent::Summary).await.unwrap_or_else(ollama::model),
    };
    // A summary call, and a window of the pipeline: its items, who does them, its points (D-105);
    // a model that reads the whole meeting makes one call (D-107).
    let call = agents::typical(&pool, "summary", &model).await;
    let per_window = if cloud.as_deref().is_some_and(crate::kernel::ai::cloud::reads_whole) { 1 } else { super::extract::CALLS_PER_WINDOW };
    let window = (call.0 * per_window, 0);
    // That read answers the naming, email and tasks agents too: no calls of their own (D-108).
    let follows = per_window > 1;
    let typical = [
        call,
        if follows { agents::typical(&pool, "naming", &model).await } else { (0, 0) },
        if follows { agents::typical(&pool, "email", &model).await } else { (0, 0) },
        // Only a meeting that feeds Tasks asks the tasks agent.
        if feeds_tasks && follows {
            agents::typical(&pool, "tasks", &model).await
        } else {
            (0, 0)
        },
    ];
    let report = {
        let (app, meeting_id) = (app.clone(), meeting.id.clone());
        // This run's own pace once a window is read: the first run on a model has only another
        // model's (or the old one-call summary's) times to go by.
        // (started, its first window, the window now, ms at which it began)
        let pace = Mutex::new(None::<(std::time::Instant, u32, u32, u32)>);
        move |stage, part, parts, tokens| {
            let (expected_ms, expected_tokens) = match stage {
                SummaryStage::Writing => {
                    let mut pace = pace.lock().unwrap_or_else(PoisonError::into_inner);
                    let (started, from, now, at) = pace.get_or_insert((std::time::Instant::now(), part, part, 0));
                    if part != *now {
                        (*now, *at) = (part, started.elapsed().as_millis() as u32);
                    }
                    if *now > *from { (*at / (*now - *from), 0) } else { window }
                }
                SummaryStage::Naming => typical[1],
                SummaryStage::Email => typical[2],
                SummaryStage::Tasks => typical[3],
                _ => typical[0],
            };
            // What still follows this stage (the names check, the cover note, the tasks).
            let later_ms = match stage {
                SummaryStage::Tasks => 0,
                SummaryStage::Email => typical[3].0,
                SummaryStage::Naming => typical[2].0 + typical[3].0,
                _ => typical[1].0 + typical[2].0 + typical[3].0,
            };
            let event = SummaryProgress {
                meeting_id: meeting_id.clone(),
                stage,
                part,
                parts,
                tokens,
                expected_ms,
                expected_tokens,
                later_ms,
            };
            let _ = event.emit(&app);
        }
    };
    report(SummaryStage::Queued, 0, 0, 0);
    let checkpoint = super::job_file(app, &meeting.id, CHECKPOINT).await?;
    super::set_status(&pool, &meeting.id, MeetingStatus::Summarising).await?;

    let outcome: Result<usize> = async {
        let hub = app.state::<Hub>();
        let library = hub.folder();
        // Who attends by default, and the owner (who recorded it) — read once for the run.
        let settings = profile::get(&hub).await?;
        let owner = profile::owner(&hub, Some(&meeting.id)).await?;
        // Before reading the transcript: a correction made during the run still shows as newer.
        let generated_at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        // Fresh: notes saved just before Re-run, a rename during the run.
        let meeting = super::get(&pool, &meeting.id).await?;
        let segments = presented(super::transcript(&pool, &meeting.id).await?, &meeting);
        if segments.is_empty() {
            bail!(AppError::invalid("The transcript is empty"));
        }
        // Read either way: ticked tasks carry over even when hand edits are discarded.
        let previous = view(&pool, &meeting.id).await?.map(|v| v.doc);
        // The people memory goes in with the owner's notes: correct spellings and roles.
        let people = people::list(&pool).await?;
        let notes = meeting.notes_md.as_deref().unwrap_or_default().trim();
        let guide = agents::guide(std::path::Path::new(&library), Agent::Summary);
        let kept = checkpoint.with_file_name(KEPT);
        if reread {
            super::transcribe::forget(Some(&kept));
        }
        let mut place = Checkpoint::read(&checkpoint).or_else(|| Checkpoint::read(&kept)).unwrap_or_default();
        let template = super::templates::of_meeting(&pool, &meeting.id).await?;
        place.deep = deep;
        place.keep_edits = keep_edits;
        place.attempts += 1;
        place.save(&checkpoint);
        // The whole run (summary → names check → cover note) stays on the Summary agent's model.
        let model = agents::model_for(&pool, Agent::Summary).await;
        let task = Task::job(
            JobKind::Summary,
            format!("Writing the summary of “{}”", meeting.title),
                        &meeting.id,
        );
        let mut session = ollama::session(
            app,
            pool.clone(),
            Some(&meeting.id),
            model,
            Lane::Foreground,
            task,
        )
        .await?;
        session.for_agent("summary").patient();
        if cancel.load(Ordering::Relaxed) {
            bail!(AppError::new("cancelled", "Summary cancelled")); // cancelled while queued
        }
        let owner_name = owner.as_ref().map(|o| o.name.as_str());
        let examples = owner_examples(&pool, &meeting).await.unwrap_or_else(|err| {
            tracing::warn!("no examples from earlier summaries: {err:#}");
            String::new()
        });
        let style = style(&guide, &examples);
        // Claude Haiku reads the windowed way too, in windows four times as long (D-107).
        let window = if session.is_cloud() { HAIKU_WINDOW } else { super::extract::Knobs::default().window };
        let knobs = super::extract::Knobs { think: deep, window, ..Default::default() };
        let names: Vec<String> = people.iter().map(|p| format!("{}|{}", p.name, p.aliases.join("|"))).collect();
        let key = fingerprint(&format!(
            "{}\0{}\0{}\0{}",
            super::extract::numbered(&segments, owner_name),
            names.join("\0"),
            super::extract::recipe(&knobs),
            session.model()
        ));
        if place.key != key {
            // Another run: its tries count from this one.
            place.key = key;
            place.windows.clear();
            place.attempts = 1;
            place.save(&checkpoint);
        }
        let mut windows = std::mem::take(&mut place.windows);
        if !windows.is_empty() {
            tracing::info!("summary goes on after window {}", windows.len());
        }
        let mut saved = |done: &[super::extract::Part]| {
            place.windows = done.to_vec();
            place.save(&checkpoint);
        };
        let extracted = if session.reads_whole() {
            // Claude Opus or Sonnet, Gemini Flash: the whole meeting in one call (D-107), the
            // follow-up agents' answers in it too (D-108).
            let folder = Path::new(&library);
            let asks = super::extract::oneread::Asks {
                naming: agents::guide(folder, Agent::Naming),
                email: agents::guide(folder, Agent::Email),
                tasks: agents::guide(folder, Agent::Tasks),
            };
            session.set_effort(Some(if deep { "high" } else { "medium" }));
            let read = super::extract::oneread::summarise(&session, &style, &segments, owner_name, &people, notes, &template, Some(&asks), &cancel, &report).await;
            session.set_effort(None);
            read?
        } else {
            super::extract::summarise(
                &mut session,
                &style,
                &segments,
                owner_name,
                &people,
                notes,
                &template,
                &knobs,
                &cancel,
                &report,
                &mut windows,
                &mut saved,
            )
            .await?
        };
        let (mut doc, follow) = (extracted.doc, extracted.follow);
        place.windows = windows;
        place.attempts = 0;
        let model_name = session.model().to_owned();
        doc.generated_at = generated_at;
        tidy(
            &mut doc,
            &meeting,
            &people,
            &segments,
            owner.as_ref(),
            settings.everyone_attends,
        );
        let corpus = mention_corpus(&segments, meeting.notes_md.as_deref());
        let ai_version = serde_json::to_string(&doc)?;
        if let Some(previous) = &previous {
            if keep_edits {
                review::keep_edits(&mut doc, previous);
            }
            review::carry_ticks(&mut doc, &previous.action_items);
            review::carry_links(&mut doc.action_items, &previous.action_items);
            // Who the owner ticked as attending stays so across re-runs; only people the
            // transcript or notes still mention come back.
            let words = word_set(&corpus);
            review::carry_attending(&mut doc, &previous.attendees, &people, |name| {
                mentioned(name, &people, &words)
            });
        }
        let meeting = super::get(&pool, &meeting.id).await?; // renamed while writing?
        let label = crate::modules::entities::label(&pool, &meeting.id).await?;
        let ctx = EmailContext {
            label: &label,
            title: &meeting.title,
            held_on: &meeting.held_on,
            language: SUMMARY_LANGUAGE,
            owner: owner.as_ref(),
        };
        let (subject, body) = email::render(&doc, &ctx);
        super::save_summary(
            &pool,
            &meeting.id,
            &serde_json::to_string(&doc)?,
            &subject,
            &body,
            Some(&model_name),
            doc.sections.iter().any(|s| s.edited),
            Some(&ai_version),
        )
        .await?;
        super::transcribe::forget(Some(&checkpoint));
        place.save(&kept);
        // Generated minutes follow the new summary; edited ones go to Versions first.
        if let Err(err) = super::minutes_doc::summary_rewritten(&pool, &meeting.id).await {
            tracing::warn!("minutes not marked for the new summary: {err:#}");
        }
        // The summary is saved: the agents that follow are best effort, on the same session
        // (Whisper isn't reloaded in between); a higher lane may go first between them.
        let folder = std::path::Path::new(&library);
        make_way(&mut session, &report).await;
        report(SummaryStage::Naming, 0, 0, 0);
        session.for_agent("naming");
        // The owner counts as known: never a name to confirm.
        let known = people::with_owner(people, owner.as_ref());
        let answered = follow.as_ref().map(|f| f.names.clone().ok_or_else(|| anyhow::anyhow!("the summary's read gave no names list")));
        let naming = super::naming::review(&session, folder, &meeting, &doc, &known, &segments, &cancel, answered).await;
        let count = naming.suspects.len();
        let json = if count == 0 {
            None
        } else {
            serde_json::to_string(&naming).ok()
        };
        if let Err(err) = super::set_naming(&pool, &meeting.id, json.as_deref()).await {
            tracing::warn!("could not store the naming check: {err:#}");
        }
        make_way(&mut session, &report).await;
        report(SummaryStage::Email, 0, 0, 0);
        session.for_agent("email");
        // The one read's key points in the rendered note, else the agent's email; a read without
        // points keeps the rendered note rather than spend a call (D-108).
        let composed = match &follow {
            Some(f) if f.email_points.is_empty() => Err(anyhow::anyhow!("the summary's read wrote no key points that pass the checks")),
            Some(f) => Ok(email::render_with(&doc, &ctx, &f.email_points)),
            None => email::compose(&session, folder, &doc, &ctx, &cancel).await,
        };
        match composed {
            Ok((subject, body)) => {
                if let Err(err) = super::save_email(&pool, &meeting.id, &subject, &body).await {
                    tracing::warn!("could not save the email: {err:#}");
                }
            }
            Err(err) => tracing::warn!("email agent skipped (the rendered note stands): {err:#}"),
        }
        // The owner's action items go to Tasks (once per meeting); the links are saved.
        make_way(&mut session, &report).await;
        if owner.is_some() && feeds_tasks {
            report(SummaryStage::Tasks, 0, 0, 0);
        }
        session.for_agent("tasks");
        if let Err(err) = super::tasks::find(
            &session,
            folder,
            &pool,
            &meeting,
            &mut doc,
            owner.as_ref().filter(|_| feeds_tasks),
            &known,
            &segments,
            &cancel,
            follow.as_ref().map(|f| &f.mine),
        )
        .await
        {
            tracing::warn!("tasks skipped: {err:#}");
        }
        drop(session);
        super::set_status(&pool, &meeting.id, MeetingStatus::Summarised).await?;
        Ok(count)
    }
    .await;

    if let Err(err) = &outcome {
        // Cancelled: nothing to resume. An error keeps the place, so a re-run goes on from it.
        if err
            .downcast_ref::<AppError>()
            .is_some_and(|e| e.code == "cancelled")
        {
            super::transcribe::forget(Some(&checkpoint));
        }
        let restore = if previous == MeetingStatus::Summarised {
            previous
        } else {
            MeetingStatus::Transcribed
        };
        if let Err(e) = super::set_status(&pool, &meeting.id, restore).await {
            tracing::warn!("could not reset meeting status: {e:#}");
        }
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An edit goes to the ledger, and the next summary of the same kind of meeting sees how the
    /// owner wrote it (D-049).
    #[test]
    fn an_edit_is_recorded_and_teaches_the_next_summary() {
        use crate::kernel::hub::Hub;
        let root = std::env::temp_dir().join(format!("newdawn-ledger-{}", uuid::Uuid::now_v7()));
        tauri::async_runtime::block_on(async {
            let hub = Hub::open(root.clone()).await.unwrap();
            assert!(hub.open_library().await.unwrap());
            let pool = hub.pool().unwrap();
            for (id, at) in [("m1", 0), ("m2", 86_400)] {
                super::super::create(
                    &pool,
                    super::super::NewMeeting {
                        id,
                        meeting_type_id: None,
                        title: "Weekly",
                        held_at_unix: at,
                        language: Language::En,
                        audio_path: "/nowhere.wav",
                        status: MeetingStatus::Summarised,
                    },
                )
                .await
                .unwrap();
            }
            let doc = SummaryDoc {
                sections: vec![Section {
                    kind: SectionKind::Overview,
                    title: "Overview".into(),
                    title_vi: String::new(),
                    markdown: "The AI's overview.".into(),
                    edited: false,
                }],
                ..SummaryDoc::default()
            };
            super::super::save_summary(
                &pool,
                "m1",
                &serde_json::to_string(&doc).unwrap(),
                "S",
                "B",
                None,
                false,
                Some("{}"),
            )
            .await
            .unwrap();
            update_section(&pool, "m1", 0, "The owner's overview.")
                .await
                .unwrap();

            let rows: Vec<(String, String, String, String)> =
                sqlx::query_as("SELECT agent, kind, before_text, after_text FROM feedback")
                    .fetch_all(&pool)
                    .await
                    .unwrap();
            let rows: Vec<_> = rows
                .iter()
                .map(|(a, k, b, f)| (a.as_str(), k.as_str(), b.as_str(), f.as_str()))
                .collect();
            assert_eq!(
                rows,
                [(
                    "summary",
                    "section_edited",
                    "The AI's overview.",
                    "The owner's overview."
                )]
            );

            // Saved again as it is: not an edit, nothing recorded.
            update_section(&pool, "m1", 0, "The owner's overview.")
                .await
                .unwrap();
            let (count,): (u32,) = sqlx::query_as("SELECT count(*) FROM feedback")
                .fetch_one(&pool)
                .await
                .unwrap();
            assert_eq!(count, 1);
            let (ai,): (Option<String>,) =
                sqlx::query_as("SELECT ai_sections_json FROM summary WHERE meeting_id = 'm1'")
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            assert_eq!(ai.as_deref(), Some("{}"), "an edit keeps the AI's version");
            let next = super::super::get(&pool, "m2").await.unwrap();
            let examples = owner_examples(&pool, &next).await.unwrap();
            assert!(
                examples.contains("<example section=\"Overview\">\nThe owner's overview."),
                "{examples}"
            );
            let same = super::super::get(&pool, "m1").await.unwrap();
            assert!(
                owner_examples(&pool, &same).await.unwrap().is_empty(),
                "never its own edits"
            );
            let prompt = style("Guide", &examples);
            assert!(
                prompt.contains("never take facts") && prompt.contains("The owner's overview.")
            );
            hub.close_all().await;
        });
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn people_the_meeting_never_mentions_are_dropped() {
        let known = vec![Person {
            id: "1".into(),
            name: "Đạt".into(),
            title: String::new(),
            organisation: String::new(),
            aliases: vec!["Dean".into()],
            updated_at: String::new(),
        }];
        let mut doc = SummaryDoc {
            attendees: vec![
                Attendee {
                    name: "Đạt".into(),
                    ..Attendee::default()
                },
                Attendee {
                    name: "Ms. Chi".into(),
                    ..Attendee::default()
                },
                Attendee {
                    name: "Dr. Lan".into(),
                    ..Attendee::default()
                },
                Attendee {
                    name: "Khoa".into(),
                    title: "Director".into(),
                    ..Attendee::default()
                },
            ],
            action_items: vec![
                ActionItem {
                    owner: "Legal teams".into(),
                    item: "review".into(),
                    due: String::new(),
                    done: false,
                    task_id: None, waiting: false, at: String::new(),
                },
                ActionItem {
                    owner: "Dean".into(),
                    item: "send".into(),
                    due: String::new(),
                    done: false,
                    task_id: None, waiting: false, at: String::new(),
                },
                ActionItem {
                    owner: "Phạm Văn Khoa".into(),
                    item: "send the deck".into(),
                    due: String::new(),
                    done: false,
                    task_id: None, waiting: false, at: String::new(),
                },
            ],
            ..SummaryDoc::default()
        };
        let corpus = people::fold("[00:01] Dean will send the agenda. I'll send the deck.");
        keep_mentioned(
            &mut doc,
            &known,
            &corpus,
            Some("Dr. Lan"),
            Some("Phạm Văn Khoa"),
        );
        let names: Vec<_> = doc.attendees.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["Đạt", "Dr. Lan", "Khoa"],
            "heard as Dean; the presenter and the owner stay unnamed; Ms. Chi was never mentioned"
        );
        assert_eq!(doc.attendees[2].title, "Director", "the title said is kept");
        assert_eq!(doc.action_items[0].owner, "Unassigned");
        assert_eq!(doc.action_items[1].owner, "Dean");
        assert_eq!(doc.action_items[2].owner, "Phạm Văn Khoa");

        // Short names and names that are also titles stay when said (here only in the notes).
        let mut doc = SummaryDoc {
            attendees: vec![
                Attendee {
                    name: "Ms. Chi".into(),
                    ..Attendee::default()
                },
                Attendee {
                    name: "Hà".into(),
                    ..Attendee::default()
                },
                Attendee {
                    name: "Lan".into(),
                    ..Attendee::default()
                },
            ],
            ..SummaryDoc::default()
        };
        let corpus = people::fold("[00:01] Chi will send it\nNotes: ask Ha about the budget");
        keep_mentioned(&mut doc, &[], &corpus, Some("Dr. Lan"), None);
        let names: Vec<_> = doc.attendees.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["Ms. Chi", "Hà", "Lan"],
            "Lan is the presenter (Dr. Lan)"
        );

        // A live discussion's speaker labels aren't mentions: the owner's name on their lines
        // doesn't keep a namesake, nor "Call:" a "Call participant".
        let line = |speaker, text: &str| TranscriptSegment {
            speaker: Some(speaker),
            text: text.into(),
            ..TranscriptSegment::default()
        };
        let segments = [
            line(Speaker::You, "Em sẽ gửi báo cáo."),
            line(Speaker::Them, "Cảm ơn anh."),
        ];
        let mut doc = SummaryDoc {
            attendees: ["Phạm Thị Lan", "Call participant", "Khoa"]
                .map(|name| Attendee {
                    name: name.into(),
                    ..Attendee::default()
                })
                .to_vec(),
            action_items: vec![ActionItem {
                owner: "Phạm Thị Lan".into(),
                item: "send the report".into(),
                due: String::new(),
                done: false,
                task_id: None, waiting: false, at: String::new(),
            }],
            ..SummaryDoc::default()
        };
        let owner = "Phạm Văn Khoa";
        let corpus = mention_corpus(&segments, None);
        keep_mentioned(&mut doc, &[], &corpus, None, Some(owner));
        let names: Vec<_> = doc.attendees.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, vec!["Khoa"], "only the owner stays");
        assert_eq!(doc.action_items[0].owner, "Unassigned");
    }

    #[test]
    fn the_owner_attends_first_and_the_rest_follow_the_setting() {
        let owner = Owner {
            name: "Phạm Văn Khoa".into(),
            title: "Head of Hub".into(),
            organisation: "Contoso".into(),
        };
        let doc_with = |names: &[&str]| SummaryDoc {
            attendees: names
                .iter()
                .map(|n| Attendee {
                    name: (*n).into(),
                    ..Attendee::default()
                })
                .collect(),
            ..SummaryDoc::default()
        };
        let row = |a: &Attendee| {
            (
                a.name.clone(),
                a.title.clone(),
                a.organisation.clone(),
                a.attending,
            )
        };

        // Off: only the presenter and the owner attend; a shared surname isn't the owner.
        let mut doc = doc_with(&["Phạm Thị Lan", "Dr. Minh"]);
        settle_attendees(&mut doc, false, Some("Minh"), Some(&owner));
        let got: Vec<_> = doc.attendees.iter().map(row).collect();
        assert_eq!(
            got,
            vec![
                (
                    "Phạm Văn Khoa".into(),
                    "Head of Hub".into(),
                    "Contoso".into(),
                    true
                ),
                ("Phạm Thị Lan".into(), String::new(), String::new(), false),
                ("Dr. Minh".into(), String::new(), String::new(), true),
            ]
        );
        assert_eq!(doc.attendees[0].attendance, "Present");

        // On: everyone attends; the model's "Khoa" is the owner — their spelling, moved first,
        // the title the meeting stated kept, the organisation filled.
        let mut doc = doc_with(&["Lan", "Khoa"]);
        doc.attendees[1].title = "Director".into();
        settle_attendees(&mut doc, true, None, Some(&owner));
        let got: Vec<_> = doc.attendees.iter().map(row).collect();
        assert_eq!(
            got,
            vec![
                (
                    "Phạm Văn Khoa".into(),
                    "Director".into(),
                    "Contoso".into(),
                    true
                ),
                ("Lan".into(), String::new(), String::new(), true),
            ]
        );

        // No name in the profile yet: the flags only.
        let mut doc = doc_with(&["Lan"]);
        settle_attendees(&mut doc, false, None, None);
        assert_eq!(doc.attendees.len(), 1);
        assert!(!doc.attendees[0].attending);

        assert!(same_person("Mr. Khoa Pham", "Phạm Văn Khoa"));
        assert!(!same_person("", "Lan"));
        // A family name alone is nobody in particular: "Ms. Pham" isn't the owner.
        assert!(!same_person("Mr. Pham", "Phạm Văn Khoa"));
        assert!(!same_person("Phạm Văn Khoa", "Phạm"));
        assert!(same_person("Phạm", "Pham"));
        let mut doc = doc_with(&["Ms. Pham"]);
        doc.attendees[0].title = "Director".into();
        settle_attendees(&mut doc, true, None, Some(&owner));
        let got: Vec<_> = doc.attendees.iter().map(row).collect();
        assert_eq!(
            got,
            vec![
                (
                    "Phạm Văn Khoa".into(),
                    "Head of Hub".into(),
                    "Contoso".into(),
                    true
                ),
                ("Ms. Pham".into(), "Director".into(), String::new(), true),
            ],
            "the owner is added, not swapped in for her"
        );
    }

    #[test]
    fn a_presenters_unlabelled_lines_are_theirs() {
        let mut meeting = Meeting {
            id: "m1".into(),
            meeting_type_id: None,
            title: "Talk".into(),
            held_on: String::new(),
            language: Language::En,
            audio_path: None,
            duration_ms: None,
            status: MeetingStatus::Transcribed,
            notes_md: None,
            created_at: String::new(),
            updated_at: String::new(),
            format: super::super::MeetingFormat::Presentation,
            presenter: Some("Lan".into()),
            tasks_at: None,
            reference: false,
            entity_id: None,
            names_wait_until: None,
            minutes_sent_at: None,
            project_id: None,
            project_by: None,
        };
        let line = |speaker, name: Option<&str>| TranscriptSegment { speaker, speaker_name: name.map(str::to_owned), ..TranscriptSegment::default() };
        let lines = || vec![line(None, None), line(Some(Speaker::You), None), line(None, Some("Minh"))];
        let names = |v: Vec<TranscriptSegment>| v.into_iter().map(|s| s.speaker_name).collect::<Vec<_>>();
        assert_eq!(names(presented(lines(), &meeting)), [Some("Lan".into()), None, Some("Minh".into())]);
        meeting.format = super::super::MeetingFormat::Discussion;
        assert_eq!(names(presented(lines(), &meeting)), [None, None, Some("Minh".into())]);
    }

    #[test]
    fn mends_the_bracket_slips_models_make() {
        let reads = |answer: &str| {
            let v: serde_json::Value = serde_json::from_str(&mend_brackets(answer)).unwrap();
            v
        };
        // A list left open before the next key (qwen3.5:4b, every failed summary).
        let v = reads(r#"{"sections": [{"title": "A", "markdown": "x"}, "highlights": ["h",] }"#);
        assert_eq!(v["sections"][0]["title"], "A");
        assert_eq!(v["highlights"][0], "h");
        // `}]` for `]}`, and a list closed by the object's brace (qwen3.5:9b).
        let v = reads(r#"{"a": [{"b": ["c", "d"}], "e": ["f"}"#);
        assert_eq!(v["a"][0]["b"][1], "d");
        assert_eq!(v["e"][0], "f");
        assert_eq!(reads(r#"{"x": [1, 2}] and some words"#)["x"][1], 2);
        // `]` for `}]`: the object closes first, and what follows stays outside it.
        let v = reads(r#"{"s": [{"t": "A", "m": "x"], "n": 1}"#);
        assert_eq!(
            (v["s"][0]["m"].as_str(), v["n"].as_i64()),
            (Some("x"), Some(1))
        );
        // The closing brackets left off at the end (qwen3.5:9b); a stray `]` is dropped.
        assert_eq!(reads(r#"{"a": ["b", "c"]"#)["a"][1], "c");
        assert_eq!(reads(r#"{"a": {"b": 1]}"#)["a"]["b"], 1);
        // An answer that stops inside a string isn't guessed at.
        assert!(
            serde_json::from_str::<serde_json::Value>(&mend_brackets(r#"{"a": ["b", "c"#)).is_err()
        );
        // Brackets inside strings are text; valid JSON stays as it was.
        let fine = r#"{"a": "x]}{[", "b": [1, {"c": "\"]"}]}"#;
        assert_eq!(mend_brackets(fine), fine);
    }

}

/// What the Summary tab shows: the document, each section as safe HTML, and the email.
#[derive(Debug, Clone, Serialize, Type)]
pub struct SummaryView {
    pub doc: SummaryDoc,
    /// A transcript segment was corrected after the AI wrote this summary.
    pub transcript_changed: bool,
    pub sections_html: Vec<String>,
    pub email_subject: String,
    pub email_md: String,
    pub model: Option<String>,
    pub edited_at: Option<String>,
    pub updated_at: String,
    /// Names the naming agent wants confirmed (None once done).
    pub naming: Option<super::naming::NamingReview>,
    /// This meeting's tasks still in Tasks (not deleted): an action item whose `task_id` is one
    /// of them is "In Tasks"; a deleted one's item offers "Add to Tasks" again.
    pub in_tasks: Vec<String>,
}

pub async fn view(pool: &SqlitePool, meeting_id: &str) -> Result<Option<SummaryView>> {
    let Some(row) = super::summary(pool, meeting_id).await? else {
        return Ok(None);
    };
    let doc: SummaryDoc =
        serde_json::from_str(&row.sections_json).context("reading the stored summary")?;
    // Summaries from before P3.3 have no `generated_at`; their last save is close enough.
    let written = if doc.generated_at.is_empty() {
        &row.updated_at
    } else {
        &doc.generated_at
    };
    let (transcript_changed,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM transcript_segment WHERE meeting_id = ? AND updated_at > ?)",
    )
    .bind(meeting_id)
    .bind(written)
    .fetch_one(pool)
    .await?;
    let in_tasks: Vec<(String,)> =
        sqlx::query_as("SELECT id FROM task WHERE meeting_id = ? AND deleted_at IS NULL")
            .bind(meeting_id)
            .fetch_all(pool)
            .await?;
    Ok(Some(SummaryView {
        transcript_changed,
        sections_html: doc
            .sections
            .iter()
            .map(|s| email::to_html(&s.markdown))
            .collect(),
        doc,
        // The subject follows the meeting's entity and title (stored ones may predate a change).
        email_subject: {
            let meeting = super::get(pool, meeting_id).await?;
            email::subject_line(&crate::modules::entities::label(pool, meeting_id).await?, &meeting.title, &meeting.held_on)
        },
        email_md: row.email_md.unwrap_or_default(),
        model: row.model,
        edited_at: row.edited_at,
        updated_at: row.updated_at,
        naming: row
            .naming_json
            .as_deref()
            .and_then(|j| serde_json::from_str(j).ok())
            .filter(|n: &super::naming::NamingReview| !n.suspects.is_empty()),
        in_tasks: in_tasks.into_iter().map(|(id,)| id).collect(),
    }))
}

/// Saves a hand-edited section (and the list behind it, so the minutes follow) and re-renders
/// the email from the edited summary.
pub async fn update_section(
    pool: &SqlitePool,
    meeting_id: &str,
    index: u32,
    markdown: &str,
) -> Result<SummaryView> {
    let meeting = super::get(pool, meeting_id).await?;
    if meeting.status == MeetingStatus::Summarising {
        bail!(AppError::invalid(
            "A summary is being written — edit it when it's done"
        ));
    }
    let mut current = view(pool, meeting_id)
        .await?
        .ok_or_else(|| AppError::not_found("This meeting has no summary yet"))?;
    let before = current
        .doc
        .sections
        .get(index as usize)
        .map(|s| s.markdown.clone())
        .unwrap_or_default();
    // A tick isn't an edit: the email isn't flagged as older than the summary.
    let edited = review::apply_edit(&mut current.doc, index as usize, markdown)?;
    super::save_sections(
        pool,
        &meeting.id,
        &serde_json::to_string(&current.doc)?,
        edited,
    )
    .await?;
    if edited {
        let section = &current.doc.sections[index as usize];
        feedback::record(
            pool,
            Feedback {
                meeting_id: Some(meeting_id),
                source: Source::Summary,
                kind: Kind::SectionEdited,
                before: &before,
                after: &section.markdown,
                context: serde_json::json!({ "section": section.title, "kind": section.kind }),
            },
        )
        .await;
    }
    // A tick here ticks the item's task in Tasks too.
    if current.doc.sections[index as usize].kind == SectionKind::ActionItems {
        crate::modules::tasks::follow(pool, &meeting.id, &current.doc.action_items).await?;
    }
    view(pool, meeting_id)
        .await?
        .context("summary vanished while saving")
}

/// Saves a hand-changed document; the email keeps its text (Rewrite email refreshes it).
pub async fn save_doc(
    pool: &SqlitePool,
    meeting: &Meeting,
    doc: &SummaryDoc,
) -> Result<()> {
    super::save_sections(
        pool,
        &meeting.id,
        &serde_json::to_string(doc)?,
        doc.sections.iter().any(|s| s.edited),
    )
    .await
}

/// Writes the cover note again with the email agent (the summary as it is now) and saves it.
pub async fn rewrite_email(app: &AppHandle, meeting_id: &str) -> Result<SummaryView> {
    let hub = app.state::<Hub>();
    let pool = hub.pool()?;
    let library = hub.folder();
    let meeting = super::get(&pool, meeting_id).await?;
    let current = view(&pool, meeting_id)
        .await?
        .ok_or_else(|| AppError::not_found("This meeting has no summary yet"))?;
    let owner = profile::owner(&hub, Some(meeting_id)).await?;
    let label = crate::modules::entities::label(&pool, &meeting.id).await?;
    let ctx = EmailContext {
        label: &label,
        title: &meeting.title,
        held_on: &meeting.held_on,
        language: SUMMARY_LANGUAGE,
        owner: owner.as_ref(),
    };
    let cancel = AtomicBool::new(false);
    let model = agents::model_for(&pool, Agent::Email).await;
    let task = Task::meeting("Rewriting the email", meeting_id);
    let mut session = ollama::session(
        app,
        pool.clone(),
        Some(meeting_id),
        model,
        Lane::Interactive,
        task,
    )
    .await?;
    session.for_agent("email");
    let (subject, body) = email::compose(
        &session,
        std::path::Path::new(&library),
        &current.doc,
        &ctx,
        &cancel,
    )
    .await?;
    drop(session);
    super::save_email(&pool, meeting_id, &subject, &body).await?;
    feedback::record(
        &pool,
        Feedback {
            meeting_id: Some(meeting_id),
            source: Source::Email,
            kind: Kind::EmailRewritten,
            before: &current.email_md,
            after: &body,
            context: serde_json::json!({}),
        },
    )
    .await;
    view(&pool, meeting_id)
        .await?
        .context("summary vanished while saving")
}

/// (subject, plain Markdown body, HTML body) for the clipboard or Mail.
pub async fn email_parts(pool: &SqlitePool, meeting_id: &str) -> Result<(String, String, String)> {
    let current = view(pool, meeting_id)
        .await?
        .ok_or_else(|| AppError::not_found("This meeting has no summary yet"))?;
    let html = email::to_html(&current.email_md);
    Ok((current.email_subject, current.email_md, html))
}

/// A new message in Mail with the cover note and the minutes' PDF attached (the newest one made
/// since the minutes last changed, D-099); `mailto:` when Mail can't be driven. Returns whether a
/// file was attached.
pub async fn open_in_mail(hub: &Hub, meeting_id: &str) -> Result<bool> {
    let pool = hub.pool()?;
    let (subject, plain, _) = email_parts(&pool, meeting_id).await?;
    let attachment = super::minutes::fresh_pdf(hub, meeting_id).await?.map(|p| p.display().to_string());
    let body = crate::kernel::export::model::plain(&plain);
    match super::mail::compose(&subject, &body, attachment.as_deref()).await {
        Ok(()) => Ok(attachment.is_some()),
        Err(err) => {
            tracing::warn!("Mail could not be driven ({err:#}); opening mailto: instead");
            tauri_plugin_opener::open_url(mailto(&subject, &plain), None::<&str>)?;
            Ok(false)
        }
    }
}

/// `mailto:` URL with the subject and plain body, percent-encoded (RFC 6068).
pub fn mailto(subject: &str, body: &str) -> String {
    fn encode(text: &str) -> String {
        text.bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                    (b as char).to_string()
                }
                _ => format!("%{b:02X}"),
            })
            .collect()
    }
    format!(
        "mailto:?subject={}&body={}",
        encode(subject),
        encode(&body.replace('\n', "\r\n"))
    )
}

#[cfg(test)]
mod mailto_tests {
    #[test]
    fn encodes_mailto() {
        assert_eq!(
            super::mailto("[Contoso] Họp — 1", "a&b\nc"),
            "mailto:?subject=%5BContoso%5D%20H%E1%BB%8Dp%20%E2%80%94%201&body=a%26b%0D%0Ac"
        );
    }
}

#[cfg(test)]
mod eval_tests {
    use std::time::Instant;

    use serde_json::json;

    use super::*;
    use crate::kernel::ai::queue::{AiQueue, Lane, Task};
    use crate::modules::meetings::eval;

    /// Model comparison, step 2 (see `modules::meetings::eval`): a meeting's automatic run on
    /// `NEWDAWN_EVAL_MODEL` exactly as `run` does it — summary, names check, cover note, tasks —
    /// over the transcript in `NEWDAWN_EVAL_SEGMENTS`. With `NEWDAWN_EVAL_DOC` (the summary a run
    /// wrote) the summary step is skipped and the three agents work from that one, so each agent
    /// can be compared on the same input. `cargo test eval_meeting_agents -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn eval_meeting_agents() {
        let model = eval::use_model();
        let segments_path = eval::var("NEWDAWN_EVAL_SEGMENTS").expect("set NEWDAWN_EVAL_SEGMENTS");
        let fixed = eval::var("NEWDAWN_EVAL_DOC");
        tauri::async_runtime::block_on(async {
            let setup = eval::setup(Some(&segments_path)).await;
            let (pool, meeting, segments) = (&setup.pool, &setup.meeting, &setup.segments);
            let owner = eval::owner();
            let library = setup.hub.folder();
            let folder = std::path::Path::new(&library);
            let people = people::list(pool).await.unwrap();
            let queue = AiQueue::default();
            let mut session = ollama::TextSession::for_test(
                queue.acquire(Lane::Foreground, Task::new("test")).await,
                pool.clone(),
            );
            let cancel = AtomicBool::new(false);
            let mut seconds = serde_json::Map::new();

            // The summary, with what `run` puts around it.
            let mut summary_error = None;
            let mut doc = match &fixed {
                Some(path) => {
                    let saved: serde_json::Value =
                        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
                    serde_json::from_value(saved["summary"].clone()).unwrap()
                }
                None => {
                    let guide = agents::guide(folder, Agent::Summary);
                    session.for_agent("summary");
                    let started = Instant::now();
                    let notes = meeting.notes_md.as_deref().unwrap_or_default().trim();
                    let result = super::super::extract::summarise(
                        &mut session,
                        &guide,
                        segments,
                        Some(&owner.name),
                        &people,
                        notes,
                        &super::super::templates::standard(),
                        &super::super::extract::Knobs::default(),
                        &cancel,
                        &|_, _, _, _| {},
                        &mut Vec::new(),
                        &mut |_| {},
                    )
                    .await
                    .map(|x| x.doc);
                    seconds.insert("summary".into(), json!(started.elapsed().as_secs_f64()));
                    match result {
                        Ok(mut doc) => {
                            let corpus = mention_corpus(segments, None);
                            keep_mentioned(&mut doc, &people, &corpus, None, Some(&owner.name));
                            apply_people(&mut doc, &people, SUMMARY_LANGUAGE);
                            // "Everyone involved attends" was off in the user's settings.
                            settle_attendees(&mut doc, false, None, Some(&owner));
                            doc
                        }
                        Err(err) => {
                            summary_error = Some(format!("{err:#}"));
                            SummaryDoc::default()
                        }
                    }
                }
            };
            let label = crate::modules::entities::label(pool, "m1").await.unwrap();
            let ctx = EmailContext {
                label: &label,
                title: &meeting.title,
                held_on: &meeting.held_on,
                language: SUMMARY_LANGUAGE,
                owner: Some(&owner),
            };
            let (subject, body) = email::render(&doc, &ctx);
            let json_doc = serde_json::to_string(&doc).unwrap();
            super::super::save_summary(
                pool,
                "m1",
                &json_doc,
                &subject,
                &body,
                Some(&model),
                false,
                None,
            )
            .await
            .unwrap();

            // The names check, the cover note and the tasks, on the same session.
            let known = people::with_owner(people.clone(), Some(&owner));
            session.for_agent("naming");
            let started = Instant::now();
            let naming = super::super::naming::review(
                &session, folder, meeting, &doc, &known, segments, &cancel, None,
            )
            .await;
            seconds.insert("naming".into(), json!(started.elapsed().as_secs_f64()));
            session.for_agent("email");
            let started = Instant::now();
            let email = email::compose(&session, folder, &doc, &ctx, &cancel).await;
            seconds.insert("email".into(), json!(started.elapsed().as_secs_f64()));
            session.for_agent("tasks");
            let started = Instant::now();
            let tasks_result = super::super::tasks::find(
                &session,
                folder,
                pool,
                meeting,
                &mut doc,
                Some(&owner),
                &known,
                segments,
                &cancel,
                None,
            )
            .await;
            seconds.insert("tasks".into(), json!(started.elapsed().as_secs_f64()));
            drop(session);
            let tasks: Vec<(String, String, String, String)> = sqlx::query_as(
                "SELECT title, owner, due_text, reason FROM task WHERE deleted_at IS NULL ORDER BY created_at",
            )
            .fetch_all(pool)
            .await
            .unwrap();
            eval::write(&json!({
                "model": model,
                "fixed_summary": fixed,
                "seconds": seconds,
                "summary_error": summary_error,
                "summary": doc,
                "naming": naming,
                "email": match &email {
                    Ok((subject, body)) => json!({ "subject": subject, "body": body }),
                    Err(err) => json!({ "error": format!("{err:#}"), "rendered": body }),
                },
                "tasks": tasks.iter().map(|(title, owner, due, reason)| json!({ "title": title, "owner": owner, "due": due, "reason": reason })).collect::<Vec<_>>(),
                "tasks_error": tasks_result.err().map(|e| format!("{e:#}")),
                "calls": eval::usage(pool).await,
            }));
            setup.finish().await;
        });
    }
}
