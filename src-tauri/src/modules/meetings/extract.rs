//! The one-model pipeline (D-105): a small model (qwen3.5:4b) reads short windows of numbered
//! lines and answers one narrow question at a time; the code checks every answer against the
//! lines it cites and drops what it can't find. The model reads, the code checks.
//!
//! 1. Windows of numbered lines (`L041 [04:47] Kevin: …`), a few lines of overlap.
//! 2. Per window, the items: tasks, things waited for, things done in the meeting, decisions,
//!    open questions — each with the line and the exact words it rests on. Then the window's
//!    2–4 points.
//! 3. The checks: the words must be in that line (or next to it); a deadline must be in those
//!    lines, in English or as Vietnamese says it; a point's figures and names must be in its lines.
//! 4. Who does each task: "I" is the line's speaker, a name is matched to the people memory, the
//!    rest is a multiple-choice question over the lines around it ("Not said" stays Unassigned).
//! 5. The same task said twice is one; a task said to be done in the meeting goes.
//! 6. The short summary is written from the checked points only, and checked once more.

use std::collections::HashSet;
use std::ops::Range;
use std::sync::atomic::AtomicBool;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::TranscriptSegment;

pub mod oneread;
use super::summarise::{
    ActionItem, Attendee, Decision, OpenIssue, Section, SectionKind, SummaryDoc, SummaryStage, Topic,
    action_items_markdown, estimate_tokens, mend_brackets, not_discussed, same_person, speaker_label,
    SUMMARY_LANGUAGE,
};
use super::templates::{POINTS_PER_TOPIC, Template, TemplateSection};
use crate::kernel::ai::ollama::{Message, Request, TextSession, strip_think};
use crate::modules::people::{self, Person};

/// One numbered line of the transcript.
#[derive(Debug, Clone)]
pub struct Line {
    pub n: u32,
    pub at: String,
    /// Who spoke it ("Kevin", "Speaker 2", the owner, "Call"), "" when not known.
    pub who: String,
    pub text: String,
}

pub fn lines(segments: &[TranscriptSegment], owner: Option<&str>) -> Vec<Line> {
    segments
        .iter()
        .enumerate()
        .map(|(k, s)| {
            let secs = s.start_ms / 1000;
            Line {
                n: k as u32 + 1,
                at: format!("{:02}:{:02}", secs / 60, secs % 60),
                who: speaker_label(s, owner).trim_end().trim_end_matches(':').to_owned(),
                text: s.text.trim().to_owned(),
            }
        })
        .collect()
}

fn render(l: &Line) -> String {
    if l.who.is_empty() {
        format!("L{:03} [{}] {}", l.n, l.at, l.text)
    } else {
        format!("L{:03} [{}] {}: {}", l.n, l.at, l.who, l.text)
    }
}

/// What a window's answers depend on besides the transcript: a summary resumed after an update
/// that changed any of it starts over (D-048).
pub fn recipe(knobs: &Knobs) -> String {
    format!("{}\0{POINTS_PROMPT}\0{WHO_PROMPT}\0{knobs:?}", items_prompt(knobs.example))
}

/// The transcript as every step reads it and every item cites it.
pub fn numbered(segments: &[TranscriptSegment], owner: Option<&str>) -> String {
    lines(segments, owner).iter().map(render).collect::<Vec<_>>().join("\n")
}

/// What the comparison tunes (D-105); `Knobs::default()` is the shipped pipeline.
#[derive(Debug, Clone, Serialize)]
pub struct Knobs {
    /// Estimated tokens of transcript in one window.
    pub window: u32,
    /// Lines a window repeats from the one before, so a task said across the cut is seen whole.
    pub overlap: usize,
    /// The model's thinking, on every call.
    pub think: bool,
    pub temperature: f32,
    /// The worked example in the items prompt.
    pub example: bool,
}

impl Default for Knobs {
    fn default() -> Self {
        Knobs { window: 2000, overlap: 3, think: false, temperature: 0.3, example: true }
    }
}

/// What an item is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// To be done after the meeting.
    Task,
    /// The owner's side waits for it from someone else.
    Waiting,
    /// Said to be done already, or dropped, in the meeting.
    Done,
    Decision,
    Question,
}

fn kind_of(text: &str) -> Option<Kind> {
    match people::fold(text).replace([' ', '-'], "_").as_str() {
        "task" | "todo" | "to_do" | "action" => Some(Kind::Task),
        "waiting" | "waiting_on" | "pending" => Some(Kind::Waiting),
        "done" | "dropped" | "cancelled" | "done_in_meeting" => Some(Kind::Done),
        "decision" => Some(Kind::Decision),
        "question" | "open_question" => Some(Kind::Question),
        _ => None,
    }
}

/// What the model answered for one item, before the checks.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Found {
    pub kind: String,
    pub line: Option<u32>,
    pub quote: String,
    pub who: String,
    pub what: String,
    pub when: String,
}

/// A checked item, with its evidence.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    pub kind: Kind,
    pub lines: Vec<u32>,
    pub quote: String,
    /// Who does it, as the model read it ("I", "we", a name, "").
    pub who: String,
    /// The person in charge, resolved ("Unassigned" when not said).
    pub pic: String,
    pub what: String,
    pub due: String,
}

/// A point of the discussion, with the lines it comes from.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Point {
    pub text: String,
    pub lines: Vec<u32>,
}

/// One window's checked items and points: what a run resumed after a quit keeps (D-048).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Part {
    pub items: Vec<Item>,
    pub points: Vec<Point>,
}

/// What the pipeline made: the summary, and what it rests on (the comparison reads it all).
#[derive(Debug, Default, Serialize)]
pub struct Extracted {
    pub doc: SummaryDoc,
    pub items: Vec<Item>,
    pub points: Vec<Point>,
    /// Answers the checks threw away, and why.
    pub dropped: Vec<(Found, &'static str)>,
    pub dropped_points: Vec<String>,
    pub dropped_sentences: Vec<String>,
    pub calls: u32,
    /// The follow-up agents' answers, when the one read gave them (D-108).
    pub follow: Option<oneread::Follow>,
}

/// The calls a window usually takes (items, who does them when the words don't say, points), for
/// the time-left estimate: measured on the comparison's meetings (D-105).
pub const CALLS_PER_WINDOW: u32 = 3;

/// Progress: (stage, part, parts, tokens so far in this call).
pub type Report<'a> = &'a (dyn Fn(SummaryStage, u32, u32, u32) + Send + Sync);

/// The whole pipeline over a transcript. `guide`: the Summary agent's guide, for the short
/// summary's style; `owner`: who recorded it; `notes`: the owner's notes. `done`: the windows
/// already read (a resumed run skips them), `saved` is told after each new one.
#[allow(clippy::too_many_arguments)]
pub async fn summarise(
    session: &mut TextSession<'_>,
    guide: &str,
    segments: &[TranscriptSegment],
    owner: Option<&str>,
    people: &[Person],
    notes: &str,
    template: &Template,
    knobs: &Knobs,
    cancel: &AtomicBool,
    report: Report<'_>,
    done: &mut Vec<Part>,
    saved: &mut (dyn FnMut(&[Part]) + Send),
) -> Result<Extracted> {
    session.set_temperature(knobs.temperature);
    let all = lines(segments, owner);
    let roster = Roster::new(people, &all, owner);
    let spans = windows(&all, knobs.window, knobs.overlap);
    // The progress bar adds the short summary after the last window, as it did a merge.
    let parts = spans.len() as u32;
    let mut out = Extracted::default();
    if done.len() > spans.len() {
        done.clear();
    }
    for (k, span) in spans.iter().enumerate().skip(done.len()) {
        super::summarise::make_way(session, report).await;
        let window = &all[span.clone()];
        // By time, not tokens: a window is a few calls, each counting from zero.
        let progress = |_| report(SummaryStage::Writing, k as u32 + 1, parts, 0);
        // The items; a window whose answer runs out of room is asked again in halves.
        let mut found = Vec::new();
        let mut todo = vec![window];
        while let Some(part) = todo.pop() {
            out.calls += 1;
            let answer = match ask(session, &items_prompt(knobs.example), &block(part), knobs.think, ITEMS_ROOM, cancel, &progress).await {
                Ok(answer) => answer,
                Err(err) if truncated(&err) && part.len() >= 4 => {
                    let half = part.len() / 2;
                    todo.extend([&part[half..], &part[..half]]);
                    continue;
                }
                // A few lines that still run out of room: left out, not the summary.
                Err(err) if truncated(&err) => {
                    tracing::warn!("items of lines {}–{} left out: {err:#}", part[0].n, part[part.len() - 1].n);
                    continue;
                }
                Err(err) => return Err(err),
            };
            for f in read_found(&answer) {
                match check(&f, window) {
                    Ok(item) => found.push(item),
                    Err(why) => out.dropped.push((f, why)),
                }
            }
        }
        // "Call him right now" was done in the meeting; "Ask when…" was a question in it.
        found.retain(|i| !(i.kind == Kind::Task && (NOW.contains(&people::fold(&i.due).as_str()) || asked_in_meeting(&i.what))));
        resolve(session, &mut found, window, &roster, knobs, cancel, &progress, &mut out.calls).await?;
        for item in found.iter_mut().filter(|i| i.kind == Kind::Task) {
            if named_in_task(&item.pic, &item.what) {
                item.pic = "Unassigned".to_owned();
            }
        }
        // The points.
        out.calls += 1;
        let answer = match ask(session, POINTS_PROMPT, &block(window), knobs.think, 1200, cancel, &progress).await {
            Err(err) if truncated(&err) => String::new(), // the window's points are left out, not the summary
            answer => answer?,
        };
        let mut points = Vec::new();
        for p in read_points(&answer, "points") {
            match check_point(p, window, &roster) {
                Ok(p) => points.push(p),
                Err(text) => out.dropped_points.push(text),
            }
        }
        // Decisions and open questions are outcomes of several lines: from the window's overview,
        // checked as its points are, not from the line-by-line pass (which keeps its buckets so
        // they don't fall into the tasks).
        if !answer.is_empty() {
            found.retain(|i| !matches!(i.kind, Kind::Decision | Kind::Question));
        }
        for (key, kind) in [("agreed", Kind::Decision), ("open", Kind::Question)] {
            for p in read_points(&answer, key) {
                match check_point(p, window, &roster) {
                    Ok(p) => found.push(Item {
                        kind,
                        lines: p.lines,
                        quote: String::new(),
                        who: String::new(),
                        pic: String::new(),
                        what: p.text,
                        due: String::new(),
                    }),
                    Err(text) => out.dropped_points.push(text),
                }
            }
        }
        done.push(Part { items: found, points });
        saved(done);
    }
    out.items = merge(done.iter().flat_map(|p| p.items.clone()).collect());
    out.points = done.iter().flat_map(|p| p.points.clone()).collect();
    // The written sections, from the checked points, decisions and tasks only (D-106).
    let source = compose_source(&out.points, &out.items, notes);
    let heard = people::fold(&format!(
        "{source}\n{}",
        all.iter().map(|l| format!("{} {}", l.who, l.text)).collect::<Vec<_>>().join("\n")
    ));
    let progress = |t| report(SummaryStage::Merging, parts, parts, t);
    let composed = compose(session, guide, template, &source, &heard, &out.points, knobs, cancel, report, &progress, &mut out.calls, &mut out.dropped_sentences).await?;
    out.doc = build(&out.items, composed, &all, template);
    Ok(out)
}

/// The template's written sections: the overview, the discussion's topics and its own sections,
/// those three to a call so a small model's answer stays short. An answer cut off at its limit
/// leaves its sections "Not discussed" (the checked points stand in for the discussion).
#[allow(clippy::too_many_arguments)]
async fn compose(
    session: &mut TextSession<'_>,
    guide: &str,
    template: &Template,
    source: &str,
    heard: &str,
    points: &[Point],
    knobs: &Knobs,
    cancel: &AtomicBool,
    report: Report<'_>,
    progress: &(dyn Fn(u32) + Send + Sync),
    calls: &mut u32,
    dropped: &mut Vec<String>,
) -> Result<Composed> {
    let max = |kind| template.sections.iter().find(|s| s.kind == kind).map(|s| s.max);
    let (overview, topics) = (max(SectionKind::Overview), max(SectionKind::Discussion));
    let customs: Vec<&TemplateSection> = template.sections.iter().filter(|s| s.kind == SectionKind::Custom).collect();
    // The decisions, tasks and questions the template lists on their own aren't written again.
    let listed = template.sections.iter().any(|s| matches!(s.kind, SectionKind::Decisions | SectionKind::ActionItems | SectionKind::OpenQuestions));
    let mut composed = Composed { custom: vec![String::new(); customs.len()], ..Composed::default() };
    let groups: Vec<&[&TemplateSection]> = if customs.is_empty() { vec![&[]] } else { customs.chunks(3).collect() };
    for (g, group) in groups.into_iter().enumerate() {
        let (overview, topics) = if g == 0 { (overview, topics) } else { (None, None) };
        if overview.is_none() && topics.is_none() && group.is_empty() {
            continue;
        }
        super::summarise::make_way(session, report).await;
        let prompt = compose_prompt(overview, topics, group, listed);
        let system = if guide.trim().is_empty() { prompt } else { format!("{}\n\n{prompt}", guide.trim()) };
        *calls += 1;
        let answer = match ask(session, &system, source, knobs.think, 2500, cancel, progress).await {
            Err(err) if truncated(&err) => {
                tracing::warn!("a written part of the summary was cut off: {err:#}");
                if topics.is_some() {
                    composed.fallback = points.iter().take(cap(topics.unwrap_or(0)).min(8)).map(|p| p.text.clone()).collect();
                }
                continue;
            }
            answer => answer?,
        };
        read_composed(&answer, heard, dropped, (overview, topics), group, g * 3, &mut composed);
    }
    Ok(composed)
}

/// `max` as a count: 0 is all.
fn cap(max: u8) -> usize {
    if max == 0 { usize::MAX } else { max as usize }
}

/// The compose prompt for these sections: the overview's sentences and the topics as the
/// template caps them, and each section of its own as "c1", "c2"… with its instruction.
fn compose_prompt(overview: Option<u8>, topics: Option<u8>, customs: &[&TemplateSection], listed: bool) -> String {
    let (mut write, mut shape) = (Vec::new(), Vec::new());
    if let Some(n) = overview {
        let n = if n == 0 { 3 } else { n };
        let from = n.div_ceil(2);
        let span = if from == n { n.to_string() } else { format!("{from} to {n}") };
        write.push(format!(
            "- \"overview\": {span} short sentence{}: what the meeting was about and where it ended.{}",
            if n == 1 { "" } else { "s" },
            if listed { " Don't list the decisions, tasks or questions one by one: they are listed on their own." } else { " The main outcomes and what is still open." }
        ));
        shape.push("\"overview\": \"…\"".to_owned());
    }
    if let Some(n) = topics {
        let n = if n == 0 { 8 } else { n };
        write.push(format!(
            "- \"topics\": the main subjects discussed, at most {n}, each a 2 to 5 word title with 1 or 2 short points. Not the decisions or tasks: they are listed on their own."
        ));
        shape.push("\"topics\": [{\"topic\": \"…\", \"points\": [\"…\"]}]".to_owned());
    }
    for (k, s) in customs.iter().enumerate() {
        let key = format!("c{}", k + 1);
        let what = format!("{}: {}.", s.title.trim(), s.instruction.trim().trim_end_matches('.'));
        if s.list {
            let n = if s.max == 0 { 8 } else { s.max };
            write.push(format!("- \"{key}\": {what} A list of at most {n} short sentences; an empty list when the notes don't say."));
            shape.push(format!("\"{key}\": [\"…\"]"));
        } else {
            let n = if s.max == 0 { 3 } else { s.max };
            write.push(format!("- \"{key}\": {what} At most {n} sentences; \"\" when the notes don't say."));
            shape.push(format!("\"{key}\": \"…\""));
        }
    }
    format!(
        "Below are checked notes from one meeting, in order, then its decisions and tasks. Write for a manager who was not there.\n\nWrite:\n{}\n\nRules: use only the notes, decisions and tasks below. Never add a name, number or date that is not in them. Plain English, short sentences, no filler.\n\nAnswer with only JSON, no other text: {{{}}}",
        write.join("\n"),
        shape.join(", ")
    )
}

/// Room for a window's items: a typical answer is 300–700 tokens; one that runs past this is
/// usually looping, and the window is asked again in halves.
const ITEMS_ROOM: u32 = 1600;

/// Deadlines that mean "during this meeting".
const NOW: [&str; 4] = ["now", "right now", "ngay bay gio", "bay gio"];

/// "Ask when the staff will be available": a question raised in the meeting, not a task ("Ask the
/// bank for the letter" is one).
fn asked_in_meeting(what: &str) -> bool {
    let w = words(what);
    w.first().is_some_and(|x| x == "ask")
        && w.get(1).is_some_and(|x| ["about", "when", "whether", "if", "who", "what", "how", "why", "where", "which"].contains(&x.as_str())
            || (x == "for" && w.get(2).is_some_and(|y| y == "clarification")))
}

/// "Mr. Lam — Call Mr. Lam": whoever the task is about doesn't do it (a small model's slip).
fn named_in_task(pic: &str, what: &str) -> bool {
    let task: HashSet<String> = words(what).into_iter().collect();
    pic.split(" and ").any(|name| {
        let w = super::summarise::name_words(name);
        !w.is_empty() && w.iter().all(|x| task.contains(x))
    })
}

fn truncated(err: &anyhow::Error) -> bool {
    err.downcast_ref::<crate::error::AppError>().is_some_and(|e| e.code == "output_truncated")
}

/// Windows of about `budget` estimated tokens, each repeating `overlap` lines of the one before.
fn windows(lines: &[Line], budget: u32, overlap: usize) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut start = 0;
    while start < lines.len() {
        let (mut end, mut used) = (start, 0);
        while end < lines.len() {
            let tokens = estimate_tokens(&render(&lines[end]));
            if end > start && used + tokens > budget {
                break;
            }
            used += tokens;
            end += 1;
        }
        out.push(start..end);
        if end >= lines.len() {
            break;
        }
        start = end.saturating_sub(overlap).max(start + 1);
    }
    out
}

fn block(window: &[Line]) -> String {
    // The meeting text can't close (or open) our data tags.
    let text = window.iter().map(render).collect::<Vec<_>>().join("\n").replace('<', "‹").replace('>', "›");
    format!("<transcript>\n{text}\n</transcript>")
}

/// One call; the answer's text (thinking removed).
#[allow(clippy::too_many_arguments)]
async fn ask(
    session: &TextSession<'_>,
    system: &str,
    user: &str,
    think: bool,
    max_tokens: u32,
    cancel: &AtomicBool,
    progress: &(dyn Fn(u32) + Send + Sync),
) -> Result<String> {
    progress(0);
    let request = Request {
        messages: vec![
            Message { role: "system", content: system.to_owned() },
            Message { role: "user", content: user.to_owned() },
        ],
        think,
        max_tokens: if think { max_tokens + 6000 } else { max_tokens },
    };
    let answer = session.complete(request, cancel, progress).await?;
    Ok(strip_think(&answer.content))
}

// ---- the items ----

const ITEMS_STEPS: &str = "You read part of a meeting transcript and list the tasks, decisions and open questions in it. Work step by step.

Each line looks like `L041 [04:47] Kevin: text`: the line number, the time, who spoke (from voice recognition; it may be missing or be \"Speaker 2\"), then what was said. The text comes from automatic transcription: words and names can be misheard. Lines may be in English or Vietnamese.

Step 1. Read the lines from first to last.
Step 2. Find every place where someone:
- clearly says they will do something after the meeting (\"I'll send\", \"we will check\", \"tôi sẽ\", \"em sẽ gửi\") → kind \"task\";
- clearly asks or tells someone to do something after the meeting (\"can you…\", \"please…\", \"X will…\", \"X needs to…\") → kind \"task\";
- says the team is waiting for something from someone else (\"waiting for X to confirm\", \"pending reply from X\", \"đang chờ\") → kind \"waiting\";
- says something is already done or no longer needed, often in the past tense (\"we sent\", \"was signed\", \"already received\", \"đã gửi\") → kind \"done\", never \"task\";
- agrees or decides something (\"we agreed\", \"let's go with\", \"decided\", \"chốt\") → kind \"decision\";
- asks a question that is not answered in these lines → kind \"question\";
- only talks about something to do: an idea, an option, a wish, a worry, how things work or what someone usually does, a step of a plan that nobody takes on → kind \"talk\", written short: only {\"kind\": \"talk\", \"line\": 16}.
Step 3. For each other one, write:
- \"kind\": one of task, waiting, done, decision, question, talk;
- \"line\": the number of the line, e.g. 41;
- \"quote\": the exact words copied from that line, 5 to 15 words, unchanged;
- \"who\": who will do it, copied from the words, not from the name at the start of the line: \"I\" or \"we\" when the speaker says I or we will do it; the name when the words name someone (\"Hoa will check\" → \"Hoa\"; \"Brian and I will draft\" → \"Brian and I\"); \"you\" when the speaker asks the listener; \"\" when the words don't say. For waiting, the person or company the team waits for;
- \"what\": what is to be done, decided or asked, in one short plain English sentence. For waiting, what the other side must do (\"Send the tax code\");
- \"when\": the deadline as said, in English (\"next week\", \"by Friday\", \"16 November\"; \"sáng mai\" is \"tomorrow morning\"), or \"\" when no deadline is said. Never work out a date.
Step 4. Check every item: the quote must be copied from that line, and someone must really have said it. Remove any item that is not in the lines. A task needs a clear promise or a clear request: when unsure, use \"talk\". Do not add anything from outside the lines. Small talk and talk about the meeting software are not tasks.

Answer with only JSON, no other text: {\"items\": [{\"kind\": \"task\", \"line\": 41, \"quote\": \"…\", \"who\": \"…\", \"what\": \"…\", \"when\": \"\"}]}. When there is nothing, answer {\"items\": []}.";

const ITEMS_EXAMPLE: &str = "

Example. For these lines:
L010 [03:02] Minh: The landlord sent the draft lease yesterday. I'll review it and send comments by Friday.
L011 [03:15] Speaker 2: Good. Can Lan ask the bank for the guarantee letter?
L012 [03:20] Lan: Yes, I'll do it. We are still waiting for the tax code from Mr. Hai.
L013 [03:41] Minh: The signage quote is already approved, so that's done. Let's go with the blue design.
L014 [03:55] Speaker 2: Who pays for the parking cards? Nobody knows yet.
L015 [04:10] Minh: Hoa from IT will check the Wi-Fi with Ms. Thu. We sent the floor plans to the bank on Monday.
L016 [04:31] Lan: Maybe one day we could also look for a cheaper cleaning company.
the answer is:
{\"items\": [{\"kind\": \"task\", \"line\": 10, \"quote\": \"I'll review it and send comments by Friday\", \"who\": \"I\", \"what\": \"Review the draft lease and send comments\", \"when\": \"by Friday\"}, {\"kind\": \"task\", \"line\": 12, \"quote\": \"Yes, I'll do it\", \"who\": \"I\", \"what\": \"Ask the bank for the guarantee letter\", \"when\": \"\"}, {\"kind\": \"waiting\", \"line\": 12, \"quote\": \"still waiting for the tax code from Mr. Hai\", \"who\": \"Mr. Hai\", \"what\": \"Send the tax code\", \"when\": \"\"}, {\"kind\": \"done\", \"line\": 13, \"quote\": \"The signage quote is already approved, so that's done\", \"who\": \"\", \"what\": \"Approve the signage quote\", \"when\": \"\"}, {\"kind\": \"decision\", \"line\": 13, \"quote\": \"Let's go with the blue design\", \"who\": \"I\", \"what\": \"The blue design was chosen\", \"when\": \"\"}, {\"kind\": \"question\", \"line\": 14, \"quote\": \"Who pays for the parking cards? Nobody knows yet\", \"who\": \"\", \"what\": \"Who pays for the parking cards?\", \"when\": \"\"}, {\"kind\": \"task\", \"line\": 15, \"quote\": \"Hoa from IT will check the Wi-Fi with Ms. Thu\", \"who\": \"Hoa\", \"what\": \"Check the Wi-Fi with Ms. Thu\", \"when\": \"\"}, {\"kind\": \"done\", \"line\": 15, \"quote\": \"We sent the floor plans to the bank on Monday\", \"who\": \"we\", \"what\": \"Send the floor plans to the bank\", \"when\": \"\"}, {\"kind\": \"talk\", \"line\": 16}]}";

fn items_prompt(example: bool) -> String {
    if example { format!("{ITEMS_STEPS}{ITEMS_EXAMPLE}") } else { ITEMS_STEPS.to_owned() }
}

/// The answer's JSON: from its first `{` or `[`, mended if a bracket slipped.
fn json_of(answer: &str) -> Option<Value> {
    let start = answer.find(['{', '['])?;
    let text = &answer[start..];
    serde_json::from_str(text)
        .ok()
        .or_else(|| serde_json::Deserializer::from_str(text).into_iter::<Value>().next()?.ok())
        .or_else(|| serde_json::from_str(&mend_brackets(text)).ok())
}

fn field(v: &Value, key: &str) -> String {
    match v.get(key) {
        Some(Value::String(s)) => s.trim().to_owned(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn line_number(v: Option<&Value>) -> Option<u32> {
    match v? {
        Value::Number(n) => n.as_u64().map(|n| n as u32),
        Value::String(s) => s.trim_start_matches(['L', 'l']).trim().parse().ok(),
        Value::Array(list) => line_number(list.first()),
        _ => None,
    }
}

fn read_found(answer: &str) -> Vec<Found> {
    let Some(value) = json_of(answer) else {
        tracing::warn!("the items answer wasn't JSON");
        return Vec::new();
    };
    let list = match &value {
        Value::Array(list) => list.clone(),
        v => v.get("items").and_then(Value::as_array).cloned().unwrap_or_default(),
    };
    list.iter()
        .map(|i| Found {
            kind: field(i, "kind"),
            line: line_number(i.get("line").or_else(|| i.get("lines"))),
            quote: field(i, "quote"),
            who: field(i, "who"),
            what: field(i, "what"),
            when: field(i, "when"),
        })
        .collect()
}

/// Folded words (letters and digits).
fn words(text: &str) -> Vec<String> {
    people::words(text)
}

/// Whether the words of `quote` are in `text`: as a run, or (for a longer quote) 80 % of them.
fn holds(text: &[String], quote: &[String]) -> bool {
    if quote.is_empty() {
        return false;
    }
    let (t, q) = (format!(" {} ", text.join(" ")), format!(" {} ", quote.join(" ")));
    if t.contains(&q) {
        return true;
    }
    if quote.len() < 4 {
        return false;
    }
    let set: HashSet<&String> = text.iter().collect();
    let hits = quote.iter().filter(|w| set.contains(w)).count();
    hits * 5 >= quote.len() * 4
}

/// Words that carry no deadline of their own.
const FILLER: [&str; 17] = ["by", "the", "on", "at", "before", "until", "in", "of", "a", "an", "to", "within", "for", "from", "or", "and", "than"];

/// How a Vietnamese meeting says a deadline's English words (folded): "chiều mai" is tomorrow afternoon.
/// Always two words: folded, "mai" is also the name Mai, "tuan" Tuấn, "nay" "này", "toi" "tôi", "dau" "đâu".
// ponytail: a phrase can still serve a word it doesn't mean ("sau nay" is "later" as well as "Friday this");
// it never makes up the day or the unit, which need their own phrase.
const SAID_IN_VIETNAMESE: &[(&str, &[&str])] = &[
    ("today", &["hom nay", "trong ngay"]),
    ("tonight", &["toi nay", "dem nay"]),
    ("tomorrow", &["ngay mai", "sang mai", "trua mai", "chieu mai", "toi mai"]),
    ("morning", &["sang nay", "sang mai", "buoi sang", "sang thu"]),
    ("noon", &["trua nay", "trua mai", "buoi trua"]),
    ("afternoon", &["chieu nay", "chieu mai", "buoi chieu", "chieu thu"]),
    ("evening", &["toi nay", "toi mai", "buoi toi", "toi thu"]),
    ("night", &["toi nay", "dem nay", "toi mai", "buoi toi"]),
    ("this", &["tuan nay", "thang nay", "nam nay", "hai nay", "ba nay", "tu nay", "sau nay", "bay nay", "nhat nay"]),
    ("next", &["tuan sau", "tuan toi", "thang sau", "thang toi", "nam sau", "nam toi"]),
    ("after", &["sau khi", "sau tet"]),
    ("day", &["trong ngay"]),
    ("days", &["vai ngay", "1 ngay", "2 ngay", "3 ngay", "4 ngay", "5 ngay", "mot ngay", "hai ngay", "ba ngay", "bon ngay", "nam ngay"]),
    ("week", &["tuan nay", "tuan sau", "tuan toi", "cuoi tuan", "dau tuan", "giua tuan", "trong tuan"]),
    ("weeks", &["1 tuan", "2 tuan", "3 tuan", "4 tuan", "mot tuan", "hai tuan", "ba tuan", "bon tuan", "vai tuan"]),
    ("weekend", &["cuoi tuan"]),
    ("month", &["thang nay", "thang sau", "thang toi", "cuoi thang", "dau thang", "giua thang", "trong thang"]),
    ("months", &["1 thang", "2 thang", "3 thang", "mot thang", "hai thang", "ba thang", "vai thang"]),
    ("year", &["nam nay", "nam sau", "nam toi", "cuoi nam", "dau nam"]),
    ("end", &["cuoi tuan", "cuoi thang", "cuoi nam"]),
    ("early", &["dau tuan", "dau thang", "dau nam"]),
    ("beginning", &["dau tuan", "dau thang", "dau nam"]),
    ("start", &["dau tuan", "dau thang", "dau nam"]),
    ("mid", &["giua tuan", "giua thang", "giua nam"]),
    ("middle", &["giua tuan", "giua thang", "giua nam"]),
    ("break", &["nghi tet", "ky nghi", "nghi le"]),
    ("holiday", &["nghi tet", "ky nghi", "nghi le"]),
    ("lunar", &["tet"]),
    ("new", &["tet"]),
    ("christmas", &["giang sinh", "noel"]),
    ("monday", &["thu hai", "thu 2"]),
    ("tuesday", &["thu ba", "thu 3"]),
    ("wednesday", &["thu tu", "thu 4"]),
    ("thursday", &["thu nam", "thu 5"]),
    ("friday", &["thu sau", "thu 6"]),
    ("saturday", &["thu bay", "thu 7"]),
    ("sunday", &["chu nhat"]),
    ("one", &["1", "mot tuan", "mot ngay", "mot thang"]),
    ("two", &["2", "hai tuan", "hai ngay", "hai thang"]),
    ("three", &["3", "ba tuan", "ba ngay", "ba thang"]),
    ("four", &["4", "bon tuan", "bon ngay", "bon thang"]),
    ("five", &["5", "nam ngay"]),
    ("six", &["6"]),
    ("seven", &["7"]),
    ("eight", &["8"]),
    ("nine", &["9"]),
    ("ten", &["10"]),
];

/// Whether a deadline's word was said in `around` (folded words, space-padded): as is, as a number
/// ("31st" is 31), a month when "tháng" was said, or as Vietnamese says it.
fn said(word: &str, around: &str) -> bool {
    let has = |w: &str| around.contains(&format!(" {w} "));
    let number = word.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    has(word)
        || (!number.is_empty() && number.chars().all(|c| c.is_ascii_digit()) && has(number))
        || (MONTHS.contains(&word) && has("thang"))
        || SAID_IN_VIETNAMESE.iter().any(|(en, vi)| *en == word && vi.iter().any(|v| has(v)))
}

/// The checks on one answer: a kind, a task, the words in the cited line (or the one next to it,
/// or — when the model miscounted — the one line of the window that holds them), and a
/// deadline only when its words are in that line or the lines next to it, as said or as Vietnamese says them.
fn check(f: &Found, window: &[Line]) -> std::result::Result<Item, &'static str> {
    if people::fold(&f.kind) == "talk" {
        return Err("only talked about");
    }
    let kind = kind_of(&f.kind).ok_or("not a kind")?;
    if f.what.trim().is_empty() {
        return Err("nothing to do");
    }
    let quote = words(&f.quote);
    if quote.len() < 2 {
        return Err("no quote");
    }
    let text: Vec<Vec<String>> = window.iter().map(|l| words(&l.text)).collect();
    let cited = f.line.and_then(|n| window.iter().position(|l| l.n == n));
    // In line `i`, or running on from it into the next (a sentence cut across two lines).
    let near = |i: usize| {
        if holds(&text[i], &quote) {
            return true;
        }
        let Some(next) = text.get(i + 1) else {
            return false;
        };
        let mut both = text[i].clone();
        both.extend(next.iter().cloned());
        quote.len() >= 4 && holds(&both, &quote) && !holds(next, &quote)
    };
    let at = cited
        .into_iter()
        .flat_map(|i| [Some(i), i.checked_sub(1), Some(i + 1)])
        .flatten()
        .filter(|&i| i < window.len())
        .find(|&i| near(i))
        .or_else(|| {
            let all: Vec<usize> = (0..window.len()).filter(|&i| near(i)).collect();
            (all.len() == 1).then(|| all[0])
        })
        .ok_or("quote not in the lines")?;
    let due = if f.when.trim().is_empty() {
        "Not set".to_owned()
    } else {
        let around = format!(" {} ", (at.saturating_sub(1)..(at + 2).min(window.len())).map(|i| text[i].join(" ")).collect::<Vec<_>>().join(" "));
        let needed: Vec<String> = words(&f.when).into_iter().filter(|w| !FILLER.contains(&w.as_str())).collect();
        if !needed.is_empty() && needed.iter().all(|w| said(w, &around)) {
            f.when.trim().to_owned()
        } else {
            "Not set".to_owned()
        }
    };
    Ok(Item {
        kind,
        lines: vec![window[at].n],
        quote: f.quote.trim().to_owned(),
        who: f.who.trim().to_owned(),
        pic: String::new(),
        what: if matches!(kind, Kind::Task | Kind::Waiting) { to_do(&f.what, &f.who) } else { sentence(&f.what) },
        due,
    })
}

/// A to-do as the list shows it, beside its owner: "Hannah Lee will send the form" is "Send the form"
/// when Hannah Lee is who does it (or "I" / "We"). "Confirm Mai will attend" stays as it is.
pub(crate) fn to_do(what: &str, who: &str) -> String {
    let what = what.trim();
    if let Some((before, rest)) = what.split_once(" will ") {
        let doer: HashSet<String> = words(who).into_iter().collect();
        let named: Vec<String> = words(before).into_iter().filter(|w| w != "and").collect();
        let theirs = !named.is_empty() && named.iter().all(|w| doer.contains(w));
        if (theirs || matches!(before, "I" | "We")) && !rest.trim().is_empty() {
            return sentence(rest);
        }
    }
    sentence(what)
}

fn sentence(text: &str) -> String {
    let text = text.trim().trim_end_matches('.').trim();
    let mut chars = text.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

// ---- who does it ----

/// The names a meeting can give a task to: the people memory (with their other spellings), the
/// owner, and the voices that speak in it.
struct Roster {
    names: Vec<(String, Vec<String>)>,
}

impl Roster {
    fn new(people: &[Person], lines: &[Line], owner: Option<&str>) -> Self {
        let mut names: Vec<(String, Vec<String>)> = people
            .iter()
            .map(|p| {
                let mut spellings = vec![p.name.clone()];
                spellings.extend(p.aliases.iter().cloned());
                (p.name.clone(), spellings)
            })
            .collect();
        let speakers = lines.iter().map(|l| l.who.as_str()).filter(|w| !w.is_empty() && *w != "Call");
        for name in owner.into_iter().chain(speakers) {
            if !names.iter().any(|(n, _)| people::fold(n) == people::fold(name)) {
                names.push((name.to_owned(), vec![name.to_owned()]));
            }
        }
        Roster { names }
    }

    /// The name `said` refers to, as the memory spells it.
    fn canonical(&self, said: &str) -> Option<String> {
        let folded = people::fold(said);
        self.names
            .iter()
            .find(|(_, spellings)| spellings.iter().any(|s| people::fold(s) == folded))
            .or_else(|| self.names.iter().find(|(_, spellings)| spellings.iter().any(|s| same_person(s, said))))
            .map(|(name, _)| name.clone())
    }

    /// The names the `text` mentions (by any spelling).
    fn mentioned(&self, text: &str) -> Vec<String> {
        let heard: HashSet<String> = words(text).into_iter().collect();
        self.names
            .iter()
            .filter(|(_, spellings)| {
                spellings.iter().any(|s| {
                    let w = super::summarise::name_words(s);
                    !w.is_empty() && w.iter().all(|x| heard.contains(x))
                })
            })
            .map(|(name, _)| name.clone())
            .collect()
    }
}

/// "I" and "we": the line's speaker (their side, for "we").
const SELF_WORDS: [&str; 10] = ["i", "me", "myself", "toi", "i will", "we", "us", "our team", "chung toi", "chung ta"];
const UNSURE_WORDS: [&str; 7] = ["you", "everyone", "all", "they", "someone", "the team", "team"];
/// Words of the speaker taking something on themselves ("I'll" reads as "i ll"); "we" and
/// "let's" are the room, not the speaker (measured: "we need the team to…").
const FIRST_PERSON: [&str; 4] = [" i ", " me ", " my ", " toi "];
/// Words of a request: the one asked does it, never the speaker.
const ASKING: [&str; 7] = [" can you ", " could you ", " would you ", " please ", " you will ", " you ll ", " you need "];

/// The quote's words between spaces, for whole-word phrases.
fn spaced(quote: &str) -> String {
    format!(" {} ", words(quote).join(" "))
}

fn asks(quote: &str) -> bool {
    let q = spaced(quote);
    ASKING.iter().any(|a| q.contains(a))
}

/// The person in charge by rule, when the rules can tell: "I" and "we" are the line's speaker, a
/// name is someone the memory knows or a name said in these lines. Someone waited for is never the
/// speaker. None: ask.
fn by_rule(item: &Item, window: &[Line], roster: &Roster) -> Option<String> {
    let speaker = speaker_of(item, window);
    let waiting = item.kind == Kind::Waiting;
    // Asked of someone: never the speaker. Their own name stands only when their words take it on
    // ("I'll", "we"): small models copy the name before the line for anything said in it, and
    // leave "who" out for "I'm going to check".
    let asked = asks(&item.quote);
    let theirs = !asked && FIRST_PERSON.iter().any(|w| spaced(&item.quote).contains(w));
    // "Hoa will check": the words name who does it, whatever the model put.
    if let Some(named) = named_doer(&item.quote, speaker.as_deref(), window, roster) {
        return Some(named).filter(|n| !(waiting && speaker.as_deref() == Some(n.as_str())));
    }
    let who = people::fold(&item.who);
    if who.is_empty() || UNSURE_WORDS.contains(&who.as_str()) {
        return speaker.filter(|_| theirs && !waiting);
    }
    let said: String = window.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join(" ");
    let heard: HashSet<String> = words(&said).into_iter().collect();
    let names: Option<Vec<String>> = item
        .who
        .split([',', '&', '/'])
        .flat_map(|p| p.split(" and "))
        .flat_map(|p| p.split(" và "))
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| {
            // "you and I and Peter": the ones it can tell.
            if UNSURE_WORDS.contains(&people::fold(p).as_str()) {
                return Some(String::new());
            }
            if SELF_WORDS.contains(&people::fold(p).as_str()) {
                return speaker.clone().filter(|_| !waiting && !asked);
            }
            roster
                .canonical(p)
                .or_else(|| plausible_name(p, &heard).then(|| p.to_string()))
                .filter(|n| !((waiting || !theirs) && speaker.as_deref() == Some(n.as_str())))
        })
        .collect();
    let names: Vec<String> = names?.into_iter().filter(|n| !n.is_empty()).collect();
    (!names.is_empty()).then(|| names.join(" and "))
}

/// Not names, at the start of a sentence: "So Hoa will" is Hoa.
const NOT_NAMES: [&str; 32] = [
    "i", "we", "you", "they", "it", "this", "that", "he", "she", "everyone", "someone", "okay", "ok", "so", "and", "but",
    "then", "yes", "please", "also", "now", "maybe", "if", "because", "the", "our", "my", "your", "who", "there", "all", "team",
];

/// Words a small model puts in "who" that are no name ("Your team", "Yeah. Really").
const FILLERS: [&str; 12] = ["yeah", "really", "um", "uh", "well", "right", "sorry", "thanks", "thank", "no", "hello", "hi"];

/// A name the memory doesn't know stands only when it looks like one: no word of it is a pronoun,
/// a filler or a common word, and it is said in these lines.
fn plausible_name(name: &str, heard: &HashSet<String>) -> bool {
    let w = words(name);
    !w.is_empty()
        && w.iter().all(|x| heard.contains(x) && !NOT_NAMES.contains(&x.as_str()) && !FILLERS.contains(&x.as_str()))
        && name.split_whitespace().last().and_then(|x| x.chars().next()).is_some_and(char::is_uppercase)
}

/// The doer the words name before "will", "needs to", "sẽ"…: "Hoa will check", "Brian and I will
/// draft". A name the memory knows, or one said in these lines; "I" is the speaker.
fn named_doer(quote: &str, speaker: Option<&str>, window: &[Line], roster: &Roster) -> Option<String> {
    static DOER: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        let name = r"(?:(?i:mr|ms|mrs|dr|anh|chị|em)\.?\s+)?\p{Lu}[\p{L}'.-]*(?:\s+\p{Lu}[\p{L}'.-]*){0,2}";
        regex::Regex::new(&format!(
            r"({name}(?:\s+(?:and|và)\s+(?:I|{name}))?)\s+(?:will|'ll|is going to|are going to|needs? to|has to|have to|should|must|sẽ|cần|phải)\b"
        ))
        .expect("the doer pattern")
    });
    let said: String = window.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join(" ");
    let heard: HashSet<String> = words(&said).into_iter().collect();
    let found = DOER.captures(quote)?.get(1)?.as_str().to_owned();
    let mut names = Vec::new();
    for part in found.split(" and ").flat_map(|p| p.split(" và ")) {
        let mut w: Vec<&str> = part.split_whitespace().collect();
        while w.first().is_some_and(|x| NOT_NAMES.contains(&people::fold(x).trim_end_matches('.'))) {
            if people::fold(w[0]) == "i" {
                names.push(speaker?.to_owned());
            }
            w.remove(0);
        }
        let part = w.join(" ");
        if part.is_empty() {
            continue;
        }
        let name = roster.canonical(&part).or_else(|| plausible_name(&part, &heard).then(|| part.clone()))?;
        names.push(name);
    }
    (!names.is_empty()).then(|| names.join(" and "))
}

/// Who said the item's first line, when the transcript knows.
fn speaker_of(item: &Item, window: &[Line]) -> Option<String> {
    window
        .iter()
        .find(|l| l.n == item.lines[0])
        .map(|l| l.who.clone())
        .filter(|w| !w.is_empty() && w != "Call")
}

const WHO_PROMPT: &str = "Each item below is a task from a meeting, or something the team is waiting for, with the lines around it. For each item, pick who does it from its options, using only what the lines say. \"I\" means the person who spoke that line; \"you\" is the person spoken to; for something waited for, pick who the team is waiting for. If the lines do not say who, pick the option \"Not said\". Never guess.

Answer with only JSON, no other text: {\"answers\": [{\"item\": 1, \"option\": \"B\"}]}";

/// Who does each item: by rule, else one multiple-choice question for the window's open ones.
#[allow(clippy::too_many_arguments)]
async fn resolve(
    session: &TextSession<'_>,
    items: &mut [Item],
    window: &[Line],
    roster: &Roster,
    knobs: &Knobs,
    cancel: &AtomicBool,
    progress: &(dyn Fn(u32) + Send + Sync),
    calls: &mut u32,
) -> Result<()> {
    let mut questions = Vec::new();
    for (k, item) in items.iter_mut().enumerate() {
        if !matches!(item.kind, Kind::Task | Kind::Waiting) {
            item.pic = by_rule(item, window, roster).unwrap_or_default();
            continue;
        }
        if let Some(pic) = by_rule(item, window, roster) {
            item.pic = pic;
            continue;
        }
        item.pic = "Unassigned".to_owned();
        let at = window.iter().position(|l| l.n == item.lines[0]).unwrap_or(0);
        let around = &window[at.saturating_sub(2)..(at + 2).min(window.len())];
        let mut options: Vec<String> = Vec::new();
        let context: String = around.iter().map(render).collect::<Vec<_>>().join("\n");
        // Only people the words name: offered every nearby voice, the model picks a speaker.
        let words_only: String = around.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join(" ");
        let not = if item.kind == Kind::Waiting || asks(&item.quote) { speaker_of(item, window) } else { None };
        for name in roster.mentioned(&words_only) {
            if not.as_deref() != Some(name.as_str()) && !options.iter().any(|o| people::fold(o) == people::fold(&name)) {
                options.push(name);
            }
        }
        options.truncate(5);
        if options.is_empty() {
            continue;
        }
        questions.push((k, context, options));
    }
    if questions.is_empty() {
        return Ok(());
    }
    let letters = ['A', 'B', 'C', 'D', 'E', 'F'];
    let text = questions
        .iter()
        .enumerate()
        .map(|(q, (k, context, options))| {
            let mut opts: Vec<String> = options.iter().enumerate().map(|(i, o)| format!("{}) {o}", letters[i])).collect();
            opts.push(format!("{}) Not said", letters[options.len()]));
            format!("Item {}: {}\nLines:\n{}\nOptions: {}", q + 1, items[*k].what, context, opts.join("  "))
        })
        .collect::<Vec<_>>()
        .join("\n\n")
        .replace('<', "‹")
        .replace('>', "›");
    *calls += 1;
    let answer = match ask(session, WHO_PROMPT, &text, knobs.think, 600, cancel, progress).await {
        Err(err) if truncated(&err) => return Ok(()), // they stay Unassigned
        answer => answer?,
    };
    let Some(value) = json_of(&answer) else {
        return Ok(());
    };
    let answers = value.get("answers").and_then(Value::as_array).cloned().unwrap_or_default();
    for a in answers {
        let Some(q) = line_number(a.get("item")).and_then(|n| (n as usize).checked_sub(1)) else {
            continue;
        };
        let Some((k, _, options)) = questions.get(q) else {
            continue;
        };
        let letter = field(&a, "option").chars().next().map(|c| c.to_ascii_uppercase());
        if let Some(i) = letter.and_then(|c| letters.iter().position(|&l| l == c)) {
            if let Some(name) = options.get(i) {
                items[*k].pic = name.clone();
            }
        }
    }
    Ok(())
}

// ---- one list ----

/// Words that don't tell two tasks apart.
const COMMON: [&str; 16] = [
    "the", "and", "for", "with", "from", "about", "into", "this", "that", "their", "them", "will", "need", "regarding", "the", "all",
];

fn content(text: &str) -> HashSet<String> {
    words(text).into_iter().filter(|w| w.chars().count() >= 3 && !COMMON.contains(&w.as_str())).collect()
}

fn alike(a: &str, b: &str) -> bool {
    let (a, b) = (content(a), content(b));
    let both = a.intersection(&b).count();
    let either = a.union(&b).count();
    either > 0 && both * 2 >= either
}

fn same_doer(a: &str, b: &str) -> bool {
    a == "Unassigned" || b == "Unassigned" || people::fold(a) == people::fold(b) || same_person(a, b)
}

/// The same item said twice (the windows' overlap, a task repeated) is one; a task the meeting
/// says is done goes.
fn merge(items: Vec<Item>) -> Vec<Item> {
    let mut out: Vec<Item> = Vec::new();
    for item in items {
        let twin = out.iter_mut().find(|o| {
            let group = |k: Kind| match k {
                Kind::Task | Kind::Waiting => 0,
                Kind::Done => 1,
                Kind::Decision => 2,
                Kind::Question => 3,
            };
            group(o.kind) == group(item.kind)
                && (o.lines == item.lines && alike(&o.what, &item.what)
                    || alike(&o.what, &item.what) && same_doer(&o.pic, &item.pic))
        });
        match twin {
            Some(o) => {
                for n in &item.lines {
                    if !o.lines.contains(n) {
                        o.lines.push(*n);
                    }
                }
                if o.pic == "Unassigned" && item.pic != "Unassigned" && !item.pic.is_empty() {
                    o.pic = item.pic;
                }
                if o.due == "Not set" && item.due != "Not set" {
                    o.due = item.due;
                }
            }
            None => out.push(item),
        }
    }
    let done: Vec<String> = out.iter().filter(|i| i.kind == Kind::Done).map(|i| i.what.clone()).collect();
    out.retain(|i| !(i.kind == Kind::Task && done.iter().any(|d| alike(d, &i.what))));
    out
}

// ---- the points and the summary ----

const POINTS_PROMPT: &str = "You read part of a meeting transcript. For a manager who was not there, write:
- \"points\": the 2 to 4 most important points of these lines: what was discussed, the figures, names and outcomes;
- \"agreed\": what the people in these lines clearly agreed or decided, 0 to 3 (an outcome, such as \"The office opens at 8 am from next month\"), not a task someone will do;
- \"open\": questions raised in these lines and left without an answer, 0 to 2.

Rules:
- One short plain English sentence each, even when the lines are in Vietnamese.
- Only facts said in these lines. Never add a name, number or date that is not in the lines.
- After each one, give the numbers of the lines it comes from.
- Small talk and talk about the meeting software are none of these. When nothing was agreed or left open, give an empty list.

Answer with only JSON, no other text: {\"points\": [{\"text\": \"…\", \"lines\": [12, 14]}], \"agreed\": [{\"text\": \"…\", \"lines\": [13]}], \"open\": []}";

/// The answer's `key` list ("points", "agreed", "open"); a bare list is the points.
fn read_points(answer: &str, key: &str) -> Vec<Point> {
    let Some(value) = json_of(answer) else {
        return Vec::new();
    };
    let list = match &value {
        Value::Array(list) if key == "points" => list.clone(),
        Value::Array(_) => Vec::new(),
        v => v.get(key).and_then(Value::as_array).cloned().unwrap_or_default(),
    };
    list.iter()
        .filter_map(|p| {
            let text = match p {
                Value::String(s) => s.trim().to_owned(),
                v => field(v, "text"),
            };
            let lines = match p.get("lines") {
                Some(Value::Array(l)) => l.iter().filter_map(|n| line_number(Some(n))).collect(),
                other => line_number(other).into_iter().collect(),
            };
            (!text.is_empty()).then_some(Point { text, lines })
        })
        .collect()
}

/// Figures in `text` (digit runs).
fn figures(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_ascii_digit()).filter(|d| !d.is_empty()).map(str::to_owned).collect()
}

/// Capitalised words past each sentence's first: the names a text uses ("Sarah's" is Sarah, "SOPs" is SOP).
fn names_in(text: &str) -> Vec<String> {
    text.split(['.', '!', '?', ':', ';', '\n'])
        .flat_map(|sentence| {
            sentence
                .split(|c: char| !(c.is_alphanumeric() || c == '\''))
                .filter(|w| !w.is_empty())
                .skip(1)
                .filter(|w| w.chars().next().is_some_and(char::is_uppercase) && w.chars().count() >= 3)
                .map(|w| {
                    let w = w.strip_suffix("'s").unwrap_or(w);
                    let acronym = |a: &&str| a.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
                    let w = w.strip_suffix('s').filter(acronym).unwrap_or(w);
                    people::fold(w)
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Whether every figure and name in `text` is in `heard` (folded source text).
fn grounded(text: &str, heard: &str) -> bool {
    let heard_words: HashSet<&str> = heard.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let digits: String = heard.chars().map(|c| if c.is_ascii_digit() { c } else { ' ' }).collect();
    let heard_figures: HashSet<&str> = digits.split_whitespace().collect();
    figures(text).iter().all(|f| heard_figures.contains(f.as_str()))
        && names_in(text).iter().all(|n| {
            heard_words.contains(n.as_str())
                || COMMON_CAPS.contains(&n.as_str())
                || (MONTHS.contains(&n.as_str()) && heard_words.contains("thang"))
        })
}

/// Capitalised words that aren't names. A Vietnamese meeting says "đô" where the summary writes USD.
// ponytail: the currency itself goes unchecked ("300 triệu" written as "300 million USD" passes); folded, "đô" is
// "do" like "đó" and English "do", so the heard words can't tell. Map units to their Vietnamese words if it bites.
const COMMON_CAPS: &[&str] = &[
    "the", "this", "they", "there", "these", "both", "all", "and", "but", "also", "meeting", "monday", "tuesday",
    "wednesday", "thursday", "friday", "saturday", "sunday", "level", "phase", "team", "vietnam", "vietnamese", "english",
    "usd", "vnd",
];

/// Months a summary may name when the meeting says them in Vietnamese ("tháng Mười Một" is November).
// ponytail: any month passes then, a wrong one too; map "tháng 11" / "tháng Mười Một" to November if that matters.
const MONTHS: &[&str] = &[
    "january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november",
    "december", "jan", "feb", "mar", "apr", "jun", "jul", "aug", "sep", "sept", "oct", "nov", "dec",
];

/// A point stands when its lines are in the window and its figures and names are in them.
fn check_point(mut p: Point, window: &[Line], roster: &Roster) -> std::result::Result<Point, String> {
    let (first, last) = (window[0].n, window[window.len() - 1].n);
    p.lines.retain(|n| (first..=last).contains(n));
    let said: String = window
        .iter()
        .filter(|l| p.lines.is_empty() || p.lines.iter().any(|n| n.abs_diff(l.n) <= 2))
        .map(|l| format!("{} {}", l.who, l.text))
        .collect::<Vec<_>>()
        .join(" ");
    let known: String = roster.names.iter().flat_map(|(_, s)| s.iter().cloned()).collect::<Vec<_>>().join(" ");
    if p.lines.is_empty() || !grounded(&p.text, &people::fold(&format!("{said} {known}"))) {
        return Err(p.text);
    }
    Ok(p)
}

fn compose_source(points: &[Point], items: &[Item], notes: &str) -> String {
    let mut out = String::from("Notes:\n");
    for p in points {
        out.push_str(&format!("- {}\n", p.text));
    }
    let decisions: Vec<&Item> = items.iter().filter(|i| i.kind == Kind::Decision).collect();
    if !decisions.is_empty() {
        out.push_str("\nDecisions:\n");
        for d in decisions {
            out.push_str(&format!("- {}\n", d.what));
        }
    }
    let tasks: Vec<&Item> = items.iter().filter(|i| matches!(i.kind, Kind::Task | Kind::Waiting)).collect();
    if !tasks.is_empty() {
        out.push_str("\nTasks:\n");
        for t in tasks {
            let waits = if t.kind == Kind::Waiting { "waiting on " } else { "" };
            out.push_str(&format!("- {waits}{}: {} ({})\n", t.pic, t.what, t.due));
        }
    }
    if !notes.trim().is_empty() {
        out.push_str(&format!("\nThe meeting owner's own notes (reliable):\n{}\n", notes.trim()));
    }
    out.replace('<', "‹").replace('>', "›")
}

/// The written sections, checked.
#[derive(Default)]
struct Composed {
    overview: String,
    topics: Vec<Topic>,
    /// The template's own sections, in its order (Markdown).
    custom: Vec<String>,
    /// The checked points that stand in for a discussion whose answer was cut off.
    fallback: Vec<String>,
}

fn sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for c in text.chars() {
        current.push(c);
        if matches!(c, '.' | '!' | '?') {
            out.push(current.trim().to_owned());
            current.clear();
        }
    }
    if !current.trim().is_empty() {
        out.push(current.trim().to_owned());
    }
    out
}

/// One compose answer into `into`: the overview and topics (`caps`, when asked) and the custom
/// sections `customs`, the first of them at `first`; every sentence grounded or dropped.
fn read_composed(answer: &str, heard: &str, dropped: &mut Vec<String>, caps: (Option<u8>, Option<u8>), customs: &[&TemplateSection], first: usize, into: &mut Composed) {
    let Some(value) = json_of(answer) else {
        return;
    };
    let mut keep = |text: &str| {
        let ok = grounded(text, heard);
        if !ok {
            dropped.push(text.to_owned());
        }
        ok
    };
    let list = |v: Option<&Value>| -> Vec<String> {
        match v {
            Some(Value::Array(l)) => l.iter().filter_map(|x| x.as_str().map(|s| s.trim().to_owned())).filter(|s| !s.is_empty()).collect(),
            // A list given as one string: its sentences.
            Some(Value::String(text)) => sentences(text),
            _ => Vec::new(),
        }
    };
    if let Some(n) = caps.0 {
        into.overview = sentences(&field(&value, "overview")).into_iter().filter(|s| keep(s)).take(cap(n)).collect::<Vec<_>>().join(" ");
    }
    if let Some(n) = caps.1 {
        into.topics = value
            .get("topics")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|t| Topic {
                topic: field(t, "topic"),
                points: list(t.get("points")).into_iter().filter(|s| keep(s)).take(POINTS_PER_TOPIC).collect(),
            })
            .filter(|t| !t.topic.is_empty() && !t.points.is_empty())
            .take(cap(n).min(8))
            .collect();
    }
    for (k, section) in customs.iter().enumerate() {
        let answer = value.get(format!("c{}", k + 1).as_str());
        let kept: Vec<String> = if section.list {
            list(answer)
        } else {
            match answer {
                Some(Value::Array(_)) => list(answer).iter().flat_map(|t| sentences(t)).collect(),
                _ => sentences(answer.and_then(Value::as_str).unwrap_or_default()),
            }
        }
        .into_iter()
        .filter(|s| keep(s))
        .take(cap(section.max))
        .collect();
        if let Some(slot) = into.custom.get_mut(first + k) {
            *slot = if section.list { kept.iter().map(|s| format!("- {s}")).collect::<Vec<_>>().join("\n") } else { kept.join(" ") };
        }
    }
}

/// The checked items and the written sections as the summary the app keeps (`SummaryDoc`), in
/// the template's sections and order, so the email, the minutes and Tasks read it as before. The
/// lists keep everything a section of the template doesn't cut.
fn build(items: &[Item], composed: Composed, lines: &[Line], template: &Template) -> SummaryDoc {
    let at = |i: &Item| lines.get(i.lines[0] as usize - 1).map(|l| l.at.clone()).unwrap_or_default();
    let limit = |kind| cap(template.sections.iter().find(|s| s.kind == kind).map_or(0, |s| s.max));
    let action_items: Vec<ActionItem> = items
        .iter()
        .filter(|i| matches!(i.kind, Kind::Task | Kind::Waiting))
        .take(limit(SectionKind::ActionItems))
        .map(|i| ActionItem {
            owner: if i.pic.is_empty() { "Unassigned".to_owned() } else { i.pic.clone() },
            item: i.what.clone(),
            due: i.due.clone(),
            done: false,
            task_id: None,
            waiting: i.kind == Kind::Waiting,
            at: at(i),
        })
        .collect();
    let decisions: Vec<Decision> = items
        .iter()
        .filter(|i| i.kind == Kind::Decision)
        .take(limit(SectionKind::Decisions))
        .map(|i| Decision { text: i.what.clone(), decided_by: String::new(), condition: String::new(), at: at(i) })
        .collect();
    let open_issues: Vec<OpenIssue> = items
        .iter()
        .filter(|i| i.kind == Kind::Question)
        .take(limit(SectionKind::OpenQuestions))
        .map(|i| OpenIssue { issue: i.what.clone(), who: String::new(), by: "Not set".to_owned(), at: at(i) })
        .collect();
    let done: Vec<String> = items.iter().filter(|i| i.kind == Kind::Done).take(limit(SectionKind::Done)).map(|i| i.what.clone()).collect();
    let language = SUMMARY_LANGUAGE;
    let bullets = |list: Vec<String>| list.into_iter().map(|s| format!("- {s}")).collect::<Vec<_>>().join("\n");
    let discussion = if composed.topics.is_empty() {
        bullets(composed.fallback.clone())
    } else {
        composed
            .topics
            .iter()
            .map(|t| std::iter::once(format!("- **{}**", t.topic)).chain(t.points.iter().map(|p| format!("  - {p}"))).collect::<Vec<_>>().join("\n"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let mut custom = composed.custom.into_iter();
    let sections = template
        .sections
        .iter()
        .map(|spec| {
            let markdown = match spec.kind {
                SectionKind::Overview => composed.overview.clone(),
                SectionKind::Discussion => discussion.clone(),
                SectionKind::Decisions => bullets(decisions.iter().map(|d| d.text.clone()).collect()),
                SectionKind::ActionItems => action_items_markdown(&action_items),
                SectionKind::Done => bullets(done.clone()),
                SectionKind::OpenQuestions => bullets(open_issues.iter().map(|q| q.issue.clone()).collect()),
                SectionKind::Custom => custom.next().unwrap_or_default(),
                _ => String::new(),
            };
            Section {
                kind: spec.kind,
                title: spec.title.clone(),
                title_vi: spec.title_vi.clone(),
                markdown: if markdown.trim().is_empty() { not_discussed(language).to_owned() } else { markdown },
                edited: false,
            }
        })
        .collect();
    // Who spoke, by name; the people given a task are involved (the owner ticks who attended).
    let mut attendees: Vec<Attendee> = Vec::new();
    let mut add = |name: &str, attending: bool| {
        let name = name.trim();
        if name.is_empty() || name == "Unassigned" || name == "Call" || name.starts_with("Speaker ") {
            return;
        }
        if attendees.iter().any(|a| same_person(&a.name, name)) {
            return;
        }
        attendees.push(Attendee { name: name.to_owned(), attendance: "Present".to_owned(), attending, ..Attendee::default() });
    };
    for l in lines {
        add(&l.who, true);
    }
    for i in items.iter().filter(|i| matches!(i.kind, Kind::Task | Kind::Waiting)) {
        for name in i.pic.split(" and ") {
            add(name, false);
        }
    }
    SummaryDoc {
        sections,
        attendees,
        discussion: composed.topics,
        decisions,
        action_items,
        open_issues,
        next_focus: String::new(),
        highlights: Vec::new(),
        generated_at: String::new(),
        template: super::templates::name_of(&template.base),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(n: u32, who: &str, text: &str) -> Line {
        Line { n, at: format!("00:{n:02}"), who: who.into(), text: text.into() }
    }

    /// A template's sections come out in its order and titles, its caps hold, and its own sections
    /// are read from "c1", "c2"… whichever shape the model gave them, names checked (0.13.4).
    #[test]
    fn the_summary_follows_its_template() {
        use super::super::templates::builtins;
        let lines = vec![line(1, "Lan", "We start the pilot in January."), line(2, "Minh", "I will send the plan.")];
        let item = |kind, what: &str| Item { kind, lines: vec![1], quote: String::new(), who: "Lan".into(), pic: "Minh".into(), what: what.into(), due: String::new() };
        let items: Vec<Item> = (0..7).map(|k| item(Kind::Question, &format!("Question {k}?"))).chain([item(Kind::Task, "Send the plan"), item(Kind::Decision, "Start in January")]).collect();
        for b in builtins() {
            let customs = b.template.sections.iter().filter(|s| s.kind == SectionKind::Custom).count();
            let composed = Composed { custom: vec!["- A line".into(); customs], ..Composed::default() };
            let doc = build(&items, composed, &lines, &b.template);
            let got: Vec<(SectionKind, &str, &str)> = doc.sections.iter().map(|s| (s.kind, s.title.as_str(), s.title_vi.as_str())).collect();
            let want: Vec<(SectionKind, &str, &str)> = b.template.sections.iter().map(|s| (s.kind, s.title.as_str(), s.title_vi.as_str())).collect();
            assert_eq!(got, want, "{}", b.id);
            assert_eq!(doc.template, b.name, "{}", b.id);
            // Standard and Formal cap the open questions; the tasks are never cut.
            if let Some(q) = b.template.sections.iter().find(|s| s.kind == SectionKind::OpenQuestions) {
                assert_eq!(doc.open_issues.len(), cap(q.max).min(7), "{}", b.id);
            }
            assert_eq!(doc.action_items.len(), 1, "{}", b.id);
        }

        let section = |list: bool| TemplateSection { kind: SectionKind::Custom, title: "Risks".into(), title_vi: String::new(), max: 2, instruction: "What could go wrong".into(), list };
        let (as_list, as_text) = (section(true), section(false));
        let heard = people::fold("Lan Minh pilot January plan");
        let mut into = Composed { custom: vec![String::new(); 3], ..Composed::default() };
        let mut dropped = Vec::new();
        let answer = r#"{"overview": "Lan starts the pilot. It goes to Bob. It runs in January.", "c1": "The pilot may slip. The plan may be late. A third risk.", "c2": ["Minh sends the plan.", "It goes to Zed."]}"#;
        read_composed(answer, &heard, &mut dropped, (Some(3), None), &[&as_list, &as_text], 1, &mut into);
        assert_eq!(into.overview, "Lan starts the pilot. It runs in January.");
        assert_eq!(into.custom, ["", "- The pilot may slip.\n- The plan may be late.", "Minh sends the plan."]);
        assert_eq!(dropped, ["It goes to Bob.", "It goes to Zed."]);
        // A name's possessive is the name; a later sentence's first word isn't a name.
        assert!(grounded("The plan is Minh's. Whether Lan starts in January is open.", &heard));
        assert!(!grounded("The plan is Bob's.", &heard));
        // A month said in Vietnamese, a currency and an acronym's plural aren't names; figures are still checked.
        let vi = people::fold("Hóa đơn tháng Mười Một hơn 300 triệu, 2 SOP, Lan gửi lại");
        assert!(grounded("The November invoice (over 300 million) waits. Lan resends the 2 SOPs in USD.", &vi));
        assert!(!grounded("The November invoice (over 300 million) waits. Lan resends it by 30 Nov.", &vi));
        // An English meeting keeps its months checked.
        assert!(!grounded("The invoice is due in December.", &people::fold("the invoice is due in November")));
        assert!(compose_prompt(Some(3), Some(5), &[&as_list], true).contains("\"c1\": Risks: What could go wrong. A list of at most 2"));
    }

    fn found(kind: &str, line: u32, quote: &str, who: &str, what: &str, when: &str) -> Found {
        Found { kind: kind.into(), line: Some(line), quote: quote.into(), who: who.into(), what: what.into(), when: when.into() }
    }

    fn window() -> Vec<Line> {
        vec![
            line(10, "Minh", "The landlord sent the draft lease yesterday. I'll review it and send comments by Friday."),
            line(11, "Speaker 2", "Good. Can Lan ask the bank for the guarantee letter?"),
            line(12, "Lan", "Yes, I'll do it. We are still waiting for the tax code from Mr. Hai."),
            line(13, "Minh", "Tôi sẽ gửi hợp đồng cho anh Tuấn trước thứ Sáu."),
        ]
    }

    #[test]
    fn only_words_in_the_lines_stand() {
        let w = window();
        let ok = check(&found("task", 10, "I'll review it and send comments by Friday", "I", "review the lease", "by Friday"), &w).unwrap();
        assert_eq!((ok.lines[0], ok.due.as_str(), ok.what.as_str()), (10, "by Friday", "Review the lease"));
        // Miscounted line: the one line that holds the words.
        assert_eq!(check(&found("task", 99, "ask the bank for the guarantee letter", "Lan", "x", ""), &w).unwrap().lines, vec![11]);
        // Words nobody said.
        assert_eq!(check(&found("task", 10, "we will sign the contract tomorrow morning", "we", "sign", ""), &w).unwrap_err(), "quote not in the lines");
        // A deadline that isn't in the words becomes Not set.
        assert_eq!(check(&found("task", 12, "Yes, I'll do it", "I", "ask the bank", "next Monday"), &w).unwrap().due, "Not set");
        // "Name will …" is the task alone; a decision keeps its subject.
        assert_eq!(check(&found("task", 10, "I'll review it and send comments by Friday", "Minh Do", "Minh Do will review the lease.", ""), &w).unwrap().what, "Review the lease");
        assert_eq!(check(&found("waiting", 12, "still waiting for the tax code from Mr. Hai", "Mr. Hai", "Mr. Hai will send the tax code", ""), &w).unwrap().what, "Send the tax code");
        assert_eq!(check(&found("task", 11, "Can Lan ask the bank for the guarantee letter", "Lan", "the bank will send the letter", ""), &w).unwrap().what, "The bank will send the letter");
        assert_eq!(check(&found("decision", 10, "I'll review it and send comments by Friday", "", "Minh will review the lease", ""), &w).unwrap().what, "Minh will review the lease");
        // Only its own doer goes: a verb or another name before "will" stays.
        assert_eq!(check(&found("task", 10, "I'll review it and send comments by Friday", "I", "Confirm Mai will attend the workshop", ""), &w).unwrap().what, "Confirm Mai will attend the workshop");
        assert_eq!(check(&found("task", 10, "I'll review it and send comments by Friday", "", "Everyone will review the lease", ""), &w).unwrap().what, "Everyone will review the lease");
        assert_eq!(check(&found("task", 10, "I'll review it and send comments by Friday", "Minh", "I will review the lease", ""), &w).unwrap().what, "Review the lease");
        // Vietnamese, folded.
        let vi = check(&found("task", 13, "Tôi sẽ gửi hợp đồng cho anh Tuấn", "tôi", "send the contract to Tuan", "trước thứ Sáu"), &w).unwrap();
        assert_eq!(vi.due, "trước thứ Sáu");
        assert!(check(&found("plan", 10, "I'll review it", "I", "x", ""), &w).is_err());
    }

    #[test]
    fn a_vietnamese_deadline_stands_in_english() {
        let w = vec![
            line(1, "Mai", "Dạ, em xuất lại invoice có số PO, chiều mai em gửi anh Tuấn."),
            line(5, "Tuan", "Em gửi bản kế hoạch ca cuối tháng này nha."),
            line(9, "Minh", "Em ước tính xong trước ngày 31 được ạ."),
            line(13, "Lan", "Em gửi lời mời trước thứ Năm."),
        ];
        let due = |n: u32, quote: &str, when: &str| check(&found("task", n, quote, "em", "send it", when), &w).unwrap().due;
        assert_eq!(due(1, "em xuất lại invoice có số PO", "tomorrow afternoon"), "tomorrow afternoon");
        assert_eq!(due(5, "Em gửi bản kế hoạch ca", "end of this month"), "end of this month");
        assert_eq!(due(9, "Em ước tính xong trước ngày 31", "before the 31st"), "before the 31st");
        assert_eq!(due(13, "Em gửi lời mời trước thứ Năm", "before Thursday"), "before Thursday");
        // A deadline nobody said still goes.
        assert_eq!(due(13, "Em gửi lời mời trước thứ Năm", "before Friday"), "Not set");
        assert_eq!(due(1, "em xuất lại invoice có số PO", "tomorrow morning"), "Not set");
        // "này", "tôi", Mai, Tuấn and Hai fold like deadline words but aren't.
        let w = vec![line(1, "Tuan", "Tôi gửi bản kế hoạch cuối tháng này."), line(3, "Mai", "Mai gửi anh Tuấn với anh Hai trước thứ Sáu.")];
        let due = |n: u32, quote: &str, when: &str| check(&found("task", n, quote, "em", "send it", when), &w).unwrap().due;
        assert_eq!(due(1, "Tôi gửi bản kế hoạch cuối tháng này", "end of this month"), "end of this month");
        for wrong in ["today", "next month", "this evening"] {
            assert_eq!(due(1, "Tôi gửi bản kế hoạch cuối tháng này", wrong), "Not set", "{wrong}");
        }
        assert_eq!(due(3, "Mai gửi anh Tuấn với anh Hai", "before Friday"), "before Friday");
        for wrong in ["tomorrow", "next week", "within two weeks"] {
            assert_eq!(due(3, "Mai gửi anh Tuấn với anh Hai", wrong), "Not set", "{wrong}");
        }
    }

    #[test]
    fn who_by_rule_never_invents() {
        let w = window();
        let roster = Roster::new(
            &[Person { id: "1".into(), name: "Mr. Hai Tran".into(), title: String::new(), organisation: String::new(), aliases: vec!["Hai".into()], updated_at: String::new() }],
            &w,
            Some("Thao Vu"),
        );
        let item = |who: &str, line: u32| Item { kind: Kind::Task, lines: vec![line], quote: String::new(), who: who.into(), pic: String::new(), what: "x".into(), due: String::new() };
        assert_eq!(by_rule(&item("I", 12), &w, &roster).as_deref(), Some("Lan"));
        assert_eq!(by_rule(&item("tôi", 13), &w, &roster).as_deref(), Some("Minh"));
        assert_eq!(by_rule(&item("Mr. Hai", 12), &w, &roster).as_deref(), Some("Mr. Hai Tran"));
        assert_eq!(by_rule(&item("Lan and Minh", 11), &w, &roster).as_deref(), Some("Lan and Minh"));
        // A name nobody says in these lines.
        assert_eq!(by_rule(&item("Brian", 11), &w, &roster), None);
        assert_eq!(by_rule(&item("we", 12), &w, &roster).as_deref(), Some("Lan"));
        assert_eq!(by_rule(&item("you", 12), &w, &roster), None);
        // The speaker's own name stands only for their own words; a request is the listener's.
        let said = |who: &str, line: u32, quote: &str| Item { quote: quote.into(), ..item(who, line) };
        assert_eq!(by_rule(&said("Lan", 12, "Yes, I'll do it"), &w, &roster).as_deref(), Some("Lan"));
        assert_eq!(by_rule(&said("Lan", 12, "still waiting for the tax code from Mr. Hai"), &w, &roster), None);
        assert_eq!(by_rule(&said("I", 11, "Could you ask the bank for the guarantee letter"), &w, &roster), None);
        assert_eq!(by_rule(&said("Lan", 11, "Can Lan ask the bank for the guarantee letter"), &w, &roster).as_deref(), Some("Lan"));
        assert_eq!(by_rule(&said("", 12, "Yes, I'll do it"), &w, &roster).as_deref(), Some("Lan"));
        assert_eq!(by_rule(&said("you and I and Mr. Hai", 12, "x"), &w, &roster).as_deref(), Some("Lan and Mr. Hai Tran"));
        assert!(named_in_task("Mr. Lam", "Call Mr. Lam about the paper"));
        assert!(asked_in_meeting("Ask when the staff will be available"));
        assert!(asked_in_meeting("Ask for clarification on the layout date"));
        assert!(!asked_in_meeting("Ask the bank for the guarantee letter"));
        // Not names.
        let heard: HashSet<String> = words("your team yeah really Hoa from IT").into_iter().collect();
        assert!(!plausible_name("Your team", &heard) && !plausible_name("Yeah. Really", &heard));
        assert!(plausible_name("Hoa", &heard) && !plausible_name("Quang", &heard));
        assert!(!named_in_task("Kevin", "Send the document to Orion"));
        assert!(!named_in_task("Unassigned", "Send it"));
        // The words name the doer, whatever the model put.
        let w2 = vec![line(20, "Kevin", "Mr. Hale will make the agenda for tomorrow, and Brian will have a review of it. Hoa sẽ gửi.")];
        let named = |quote: &str| named_doer(quote, Some("Kevin"), &w2, &roster);
        assert_eq!(named("Mr. Hale will make the agenda for tomorrow").as_deref(), Some("Mr. Hale"));
        assert_eq!(named("and Brian will have a review of it").as_deref(), Some("Brian"));
        assert_eq!(named("So Brian and I will draft it").as_deref(), Some("Brian and Kevin"));
        assert_eq!(named("Hoa sẽ gửi").as_deref(), Some("Hoa"));
        assert_eq!(named("We will check it").as_deref(), None);
        assert_eq!(named("It will be signed").as_deref(), None);
        assert_eq!(named("Quang will call").as_deref(), None, "nobody knows a Quang, and nobody said it here");
        let doer = Item { quote: "Mr. Hale will make the agenda for tomorrow".into(), ..item("Kevin", 12) };
        assert_eq!(by_rule(&doer, &w2, &roster).as_deref(), Some("Mr. Hale"));
        // Someone waited for is never the speaker.
        let waited = |who: &str, line: u32| Item { kind: Kind::Waiting, ..item(who, line) };
        assert_eq!(by_rule(&waited("Lan", 12), &w, &roster), None);
        assert_eq!(by_rule(&waited("Mr. Hai", 12), &w, &roster).as_deref(), Some("Mr. Hai Tran"));
        assert_eq!(by_rule(&item("", 12), &w, &roster), None);
    }

    #[test]
    fn one_item_per_task_and_done_ones_go() {
        let item = |kind, line, pic: &str, what: &str| Item { kind, lines: vec![line], quote: String::new(), who: String::new(), pic: pic.into(), what: what.into(), due: "Not set".into() };
        let merged = merge(vec![
            item(Kind::Task, 10, "Lan", "Draft the letter to Borealis about missing documents"),
            item(Kind::Task, 40, "Unassigned", "Draft letter to Borealis about the missing documents"),
            item(Kind::Task, 20, "Minh", "Send feedback to the bank"),
            item(Kind::Done, 22, "", "Send the feedback to the bank"),
            item(Kind::Task, 30, "Minh", "Book the meeting room"),
        ]);
        let tasks: Vec<&str> = merged.iter().filter(|i| i.kind == Kind::Task).map(|i| i.what.as_str()).collect();
        assert_eq!(tasks, ["Draft the letter to Borealis about missing documents", "Book the meeting room"]);
        assert_eq!(merged[0].lines, vec![10, 40]);
    }

    #[test]
    fn figures_and_names_must_be_heard() {
        let heard = people::fold("Kevin said the rent is 25 dollars per square metre from Borealis");
        assert!(grounded("The rent is 25 dollars, said Kevin.", &heard));
        assert!(!grounded("The rent is 30 dollars.", &heard));
        assert!(!grounded("The rent was agreed with Halcyon.", &heard));
        assert!(grounded("On Monday the team meets again.", &heard));
    }

    #[test]
    fn reads_the_answers_small_models_give() {
        let found = read_found("Sure! ```json\n{\"items\": [{\"kind\": \"task\", \"line\": \"L012\", \"quote\": \"q q\", \"who\": \"I\", \"what\": \"w\", \"when\": \"\"},]}\n```");
        assert_eq!((found.len(), found[0].line), (1, Some(12)));
        assert_eq!(read_found("[{\"kind\":\"task\",\"line\":3,\"quote\":\"a b\",\"what\":\"w\"}]").len(), 1);
        assert!(read_found("nothing here").is_empty());
        let answer = "{\"points\": [{\"text\": \"A point.\", \"lines\": [\"L4\", 5]}], \"agreed\": [{\"text\": \"Blue.\", \"lines\": [6]}]}";
        assert_eq!(read_points(answer, "points")[0].lines, vec![4, 5]);
        assert_eq!(read_points(answer, "agreed")[0].text, "Blue.");
        assert!(read_points(answer, "open").is_empty());
        assert!(read_points("[{\"text\": \"x\", \"lines\": [1]}]", "agreed").is_empty());
    }

    #[test]
    fn windows_overlap_and_cover_everything() {
        let lines: Vec<Line> = (1..=50).map(|n| line(n, "A", &"word ".repeat(30))).collect();
        let spans = windows(&lines, 600, 3);
        assert_eq!(spans.first().unwrap().start, 0);
        assert_eq!(spans.last().unwrap().end, 50);
        assert!(spans.windows(2).all(|w| w[1].start + 3 == w[0].end));
    }
}

#[cfg(test)]
mod eval_tests {
    use std::path::PathBuf;
    use std::sync::atomic::AtomicBool;

    use super::*;
    use crate::kernel::ai::ollama;
    use crate::kernel::ai::queue::{AiQueue, Lane, Task};
    use crate::modules::people;

    /// Made-up meetings, for a provider whose free tier may learn from what it reads (D-107):
    /// `NEWDAWN_EVAL_SEED=<a folder with people.json and m/<8 hex>/script.json> NEWDAWN_EVAL_ROOT=<a
    /// new folder> cargo test eval_seed -- --ignored --nocapture` makes a library of them with
    /// their speakers named, for `eval_export` and `eval_pipeline`. people.json: `{"owner":
    /// {"name"}, "people": [{"name", "title", "organisation", "aliases"}]}`; a script: `{"held_on":
    /// "YYYY-MM-DD", "start": "HH:MM" (Vietnam time), "title", "language": "auto|vi|en", "lines":
    /// [{"at": "mm:ss", "who": <the owner, a person or "Speaker N">, "lang": "vi|en", "text"}]}`.
    #[test]
    #[ignore]
    fn eval_seed() {
        use crate::kernel::ai::whisper::{Language, Segment};
        use super::super::{MeetingStatus, NewMeeting, Speaker};
        let seed = PathBuf::from(std::env::var("NEWDAWN_EVAL_SEED").expect("set NEWDAWN_EVAL_SEED"));
        let root = PathBuf::from(std::env::var("NEWDAWN_EVAL_ROOT").expect("set NEWDAWN_EVAL_ROOT"));
        assert!(!root.exists(), "a new folder");
        let read = |path: PathBuf| -> serde_json::Value { serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap() };
        let text = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_owned();
        let cast = read(seed.join("people.json"));
        let owner = text(&cast["owner"]["name"]);
        tauri::async_runtime::block_on(async {
            let hub = crate::kernel::hub::Hub::open(root).await.unwrap();
            hub.registry().set_setting("owner_name", &owner).await.unwrap();
            assert!(hub.open_library().await.unwrap());
            let pool = hub.pool().unwrap();
            let mut ids = std::collections::HashMap::new();
            for p in cast["people"].as_array().unwrap() {
                let aliases = p["aliases"].as_array().map(|a| a.iter().map(text).collect()).unwrap_or_default();
                let input = people::PersonInput { id: None, name: text(&p["name"]), title: text(&p["title"]), organisation: text(&p["organisation"]), aliases };
                ids.insert(text(&p["name"]), people::save(&pool, input).await.unwrap().id);
            }
            let mut dirs: Vec<PathBuf> = std::fs::read_dir(seed.join("m")).unwrap().flatten().map(|e| e.path()).filter(|d| d.join("script.json").exists()).collect();
            dirs.sort();
            for dir in dirs {
                let script = read(dir.join("script.json"));
                let id = format!("{}-0000-7000-8000-000000000000", dir.file_name().unwrap().to_str().unwrap());
                let held = format!("{} {}", text(&script["held_on"]), script["start"].as_str().unwrap_or("09:00"));
                let held = chrono::NaiveDateTime::parse_from_str(&held, "%Y-%m-%d %H:%M").unwrap().and_utc().timestamp() - 7 * 3600;
                let lang = |v: &serde_json::Value| serde_json::from_value::<Language>(v.clone()).ok();
                let title = text(&script["title"]);
                let new = NewMeeting { id: &id, meeting_type_id: None, title: &title, held_at_unix: held, language: lang(&script["language"]).unwrap_or_default(), audio_path: "", status: MeetingStatus::Recorded };
                super::super::create(&pool, new).await.unwrap();
                let lines = script["lines"].as_array().unwrap();
                let start = |l: &serde_json::Value| {
                    let (m, s) = l["at"].as_str().unwrap().split_once(':').unwrap();
                    (m.parse::<u32>().unwrap() * 60 + s.parse::<u32>().unwrap()) * 1000
                };
                let segments: Vec<Segment> = lines
                    .iter()
                    .enumerate()
                    .map(|(k, l)| {
                        let next = lines.get(k + 1).map_or(start(l) + 4000, start);
                        Segment { start_ms: start(l), end_ms: next.min(start(l) + 15_000), text: text(&l["text"]), lang: lang(&l["lang"]) }
                    })
                    .collect();
                let who: Vec<String> = lines.iter().map(|l| text(&l["who"])).collect();
                let speakers: Vec<Option<Speaker>> = who.iter().map(|w| (*w == owner).then_some(Speaker::You)).collect();
                let duration = segments.last().map_or(0, |s| s.end_ms);
                super::super::save_lines(&pool, &id, &segments, &[], &speakers, duration).await.unwrap();
                // Everyone else is a voice of the meeting: named when they're a person, "Speaker N"
                // keeps its N.
                let mut voices: std::collections::HashMap<&String, u32> = std::collections::HashMap::new();
                for (seq, w) in who.iter().enumerate().filter(|(_, w)| **w != owner) {
                    if !voices.contains_key(w) {
                        let unnamed = w.strip_prefix("Speaker ").and_then(|n| n.parse::<u32>().ok());
                        let n = unnamed.unwrap_or_else(|| (1..).find(|n| !voices.values().any(|v| v == n) && !who.contains(&format!("Speaker {n}"))).unwrap());
                        voices.insert(w, n);
                        let person = ids.get(w);
                        sqlx::query(
                            "INSERT INTO meeting_speaker (id, meeting_id, n, person_id, owner, state, print, model) VALUES (?, ?, ?, ?, 0, ?, x'', 'seed')",
                        )
                        .bind(format!("{id}-{n}"))
                        .bind(&id)
                        .bind(n)
                        .bind(person)
                        .bind(if person.is_some() { "named" } else { "unknown" })
                        .execute(&pool)
                        .await
                        .unwrap();
                    }
                    let n = voices[w];
                    sqlx::query("UPDATE transcript_segment SET speaker_id = ? WHERE meeting_id = ? AND seq = ?")
                        .bind(format!("{id}-{n}"))
                        .bind(&id)
                        .bind(seq as u32)
                        .execute(&pool)
                        .await
                        .unwrap();
                }
                eprintln!("{}: {} lines, {} voices", &id[..8], segments.len(), voices.len());
            }
            hub.close_all().await;
        });
    }

    /// The one-model comparison's inputs (D-105): `NEWDAWN_EVAL_ROOT=<a copy of a data folder>
    /// NEWDAWN_EVAL_OUT=<a folder> cargo test eval_export -- --ignored --nocapture` writes, for each
    /// transcribed meeting of the copy, `<out>/<first 8 of its id>/` with `transcript.txt` (the
    /// numbered lines), `meta.json` (title, date, length, the owner, the people memory) and
    /// `summary-stored.json` (the summary the library holds, if any). Meeting content: keep `out`
    /// outside the repo.
    #[test]
    #[ignore]
    fn eval_export() {
        let root = PathBuf::from(std::env::var("NEWDAWN_EVAL_ROOT").expect("set NEWDAWN_EVAL_ROOT"));
        assert!(!root.ends_with("co.majorisdigital.newdawn"), "a copy, never the app's own data");
        let out = PathBuf::from(std::env::var("NEWDAWN_EVAL_OUT").expect("set NEWDAWN_EVAL_OUT"));
        tauri::async_runtime::block_on(async {
            let hub = crate::kernel::hub::Hub::open(root).await.unwrap();
            assert!(hub.open_library().await.unwrap());
            let pool = hub.pool().unwrap();
            let owner = hub.registry().setting("owner_name").await.unwrap();
            let people = people::list(&pool).await.unwrap();
            let ids: Vec<(String,)> = sqlx::query_as(
                "SELECT id FROM meeting m WHERE EXISTS (SELECT 1 FROM transcript_segment t WHERE t.meeting_id = m.id) ORDER BY id",
            )
            .fetch_all(&pool)
            .await
            .unwrap();
            for (id,) in ids {
                let meeting = super::super::get(&pool, &id).await.unwrap();
                let segments = super::super::transcript(&pool, &id).await.unwrap();
                let dir = out.join(&id[..8]);
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(dir.join("transcript.txt"), numbered(&segments, owner.as_deref())).unwrap();
                let minutes = segments.last().map_or(0, |s| s.end_ms / 60_000);
                let meta = serde_json::json!({
                    "id": id,
                    "title": meeting.title,
                    "held_on": meeting.held_on,
                    "minutes": minutes,
                    "lines": segments.len(),
                    "owner": owner,
                    "people": people::prompt_block(&people),
                });
                std::fs::write(dir.join("meta.json"), serde_json::to_string_pretty(&meta).unwrap()).unwrap();
                let stored: Option<(String, Option<String>)> =
                    sqlx::query_as("SELECT sections_json, model FROM summary WHERE meeting_id = ?")
                        .bind(&id)
                        .fetch_optional(&pool)
                        .await
                        .unwrap();
                if let Some((json, model)) = stored {
                    let doc: serde_json::Value = serde_json::from_str(&json).unwrap();
                    let saved = serde_json::json!({ "model": model, "summary": doc });
                    std::fs::write(dir.join("summary-stored.json"), serde_json::to_string_pretty(&saved).unwrap()).unwrap();
                }
                eprintln!("{}: {} lines, {minutes} min", &id[..8], segments.len());
            }
        });
    }

    fn knob<T: std::str::FromStr>(key: &str, default: T) -> T {
        std::env::var(key).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
    }

    /// The comparison's runs (D-105): `NEWDAWN_EVAL_ROOT=<the copy> NEWDAWN_EVAL_OUT=<the folder
    /// eval_export wrote> NEWDAWN_EVAL_MODEL=qwen3.5:4b NEWDAWN_EVAL_VARIANT=<name> [NEWDAWN_EVAL_MEETINGS=
    /// <id prefix>,…] cargo test eval_pipeline -- --ignored --nocapture --test-threads 1`. Each meeting
    /// gets `run-<variant>.json`: the items with their lines, the points, what the checks dropped,
    /// the summary, the time and the calls. Knobs: NEWDAWN_EVAL_WINDOW, _OVERLAP, _THINK (0/1), _TEMP, _EXAMPLE (0/1).
    /// NEWDAWN_EVAL_TEMPLATE=<built-in id> writes in that template (Standard by default); the
    /// windows read are kept in `parts.json` and reused, as a re-run does (0.13.4), unless
    /// NEWDAWN_EVAL_REREAD=1. On a cloud model (D-107): NEWDAWN_EVAL_CLOUD=<claude-opus-5-5 |
    /// claude-sonnet-5-5 | claude-haiku-5-5 | gemini-3.8-flash>, NEWDAWN_EVAL_KEYS=<the dev app's
    /// cloud-keys.json> (the key stays in that file), NEWDAWN_EVAL_EFFORT=<low | medium | high> for a
    /// one read; its tokens are recorded.
    #[test]
    #[ignore]
    fn eval_pipeline() {
        let root = PathBuf::from(std::env::var("NEWDAWN_EVAL_ROOT").expect("set NEWDAWN_EVAL_ROOT"));
        assert!(!root.ends_with("co.majorisdigital.newdawn"), "a copy, never the app's own data");
        let out = PathBuf::from(std::env::var("NEWDAWN_EVAL_OUT").expect("set NEWDAWN_EVAL_OUT"));
        let variant = std::env::var("NEWDAWN_EVAL_VARIANT").expect("set NEWDAWN_EVAL_VARIANT");
        let only: Vec<String> = std::env::var("NEWDAWN_EVAL_MEETINGS")
            .map(|v| v.split(',').map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect())
            .unwrap_or_default();
        let defaults = Knobs::default();
        let knobs = Knobs {
            window: knob("NEWDAWN_EVAL_WINDOW", defaults.window),
            overlap: knob("NEWDAWN_EVAL_OVERLAP", defaults.overlap),
            think: knob("NEWDAWN_EVAL_THINK", u8::from(defaults.think)) == 1,
            temperature: knob("NEWDAWN_EVAL_TEMP", defaults.temperature),
            example: knob("NEWDAWN_EVAL_EXAMPLE", u8::from(defaults.example)) == 1,
        };
        let cloud = std::env::var("NEWDAWN_EVAL_CLOUD").ok().filter(|m| !m.is_empty());
        let keys = std::env::var("NEWDAWN_EVAL_KEYS").ok().map(PathBuf::from);
        let effort: &'static str = match std::env::var("NEWDAWN_EVAL_EFFORT").as_deref() {
            Ok("low") => "low",
            Ok("high") => "high",
            _ => "medium",
        };
        let model = match &cloud {
            Some(m) => m.clone(),
            None => super::super::eval::use_model(),
        };
        let knobs = if cloud.is_some() && std::env::var("NEWDAWN_EVAL_WINDOW").is_err() { Knobs { window: 8000, ..knobs } } else { knobs };
        let template_id = std::env::var("NEWDAWN_EVAL_TEMPLATE").unwrap_or_else(|_| "standard".to_owned());
        let template = super::super::templates::builtins().into_iter().find(|b| b.id == template_id).expect("a built-in template").template;
        let reread = knob("NEWDAWN_EVAL_REREAD", 0u8) == 1;
        tauri::async_runtime::block_on(async {
            let hub = crate::kernel::hub::Hub::open(root).await.unwrap();
            assert!(hub.open_library().await.unwrap());
            let pool = hub.pool().unwrap();
            let owner_name = hub.registry().setting("owner_name").await.unwrap();
            let people = people::list(&pool).await.unwrap();
            let ids: Vec<(String,)> = sqlx::query_as(
                "SELECT id FROM meeting m WHERE EXISTS (SELECT 1 FROM transcript_segment t WHERE t.meeting_id = m.id) ORDER BY id",
            )
            .fetch_all(&pool)
            .await
            .unwrap();
            let queue = AiQueue::default();
            for (id,) in ids {
                if !only.is_empty() && !only.iter().any(|o| id.starts_with(o.as_str())) {
                    continue;
                }
                let segments = super::super::transcript(&pool, &id).await.unwrap();
                let meeting = super::super::get(&pool, &id).await.unwrap();
                let mut session = ollama::TextSession::for_test(queue.acquire(Lane::Foreground, Task::new("eval")).await, pool.clone());
                if let Some(m) = &cloud {
                    let target = crate::kernel::ai::cloud::Target::for_eval(m, keys.as_deref().expect("set NEWDAWN_EVAL_KEYS")).unwrap();
                    session = session.on_cloud(target);
                }
                session.patient();
                let since = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
                let cancel = AtomicBool::new(false);
                let started = std::time::Instant::now();
                let notes = meeting.notes_md.clone().unwrap_or_default();
                let guide = crate::modules::agents::Agent::Summary.default_guide();
                let dir = out.join(&id[..8]);
                let kept = dir.join("parts.json");
                let mut done: Vec<Part> = if reread { Vec::new() } else { std::fs::read(&kept).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() };
                let (report, mut saved) = (&|_, _, _, _| {}, |parts: &[Part]| {
                    std::fs::write(&kept, serde_json::to_vec(parts).unwrap()).unwrap();
                });
                let result = if session.reads_whole() {
                    session.set_effort(Some(effort));
                    // The follow-ups' part too, with the bundled guides (D-108).
                    let asks = oneread::Asks {
                        naming: crate::modules::agents::Agent::Naming.default_guide().to_owned(),
                        email: crate::modules::agents::Agent::Email.default_guide().to_owned(),
                        tasks: crate::modules::agents::Agent::Tasks.default_guide().to_owned(),
                    };
                    oneread::summarise(&session, guide, &segments, owner_name.as_deref(), &people, notes.trim(), &template, Some(&asks), &cancel, report).await
                } else {
                    summarise(&mut session, guide, &segments, owner_name.as_deref(), &people, notes.trim(), &template, &knobs, &cancel, report, &mut done, &mut saved).await
                };
                let seconds = started.elapsed().as_secs_f64();
                let tokens: (Option<i64>, Option<i64>) = sqlx::query_as("SELECT SUM(prompt_tokens), SUM(output_tokens) FROM ai_log WHERE created_at >= ?")
                    .bind(&since)
                    .fetch_one(&pool)
                    .await
                    .unwrap_or((None, None));
                let record = match result {
                    Ok(x) => serde_json::json!({
                        "variant": variant, "template": template_id, "model": model, "knobs": knobs, "seconds": seconds, "calls": x.calls,
                        "effort": session.reads_whole().then_some(effort), "tokens_in": tokens.0, "tokens_out": tokens.1,
                        "items": x.items, "points": x.points, "dropped": x.dropped, "dropped_points": x.dropped_points,
                        "dropped_sentences": x.dropped_sentences, "summary": x.doc, "follow": x.follow,
                    }),
                    Err(err) => serde_json::json!({ "variant": variant, "model": model, "seconds": seconds, "error": format!("{err:#}") }),
                };
                std::fs::write(dir.join(format!("run-{variant}.json")), serde_json::to_string_pretty(&record).unwrap()).unwrap();
                eprintln!("{} {variant}: {seconds:.0} s", &id[..8]);
            }
        });
    }
}
