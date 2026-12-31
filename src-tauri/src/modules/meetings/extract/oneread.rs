//! One read (D-107): a strong cloud model — Claude Opus or Sonnet, Gemini Flash — reads the whole
//! meeting in one call and answers in one JSON shape the API enforces: every item with its line and
//! exact words, who and when as said, and the template's written sections. The code then checks it
//! as it checks the Mac's model (the words in their line, a deadline only if said, names and figures
//! heard) and builds the same summary. Nothing is kept between runs: a re-run reads again.
//! The same read answers the follow-up agents too (D-108): which to-dos are the owner's own, the
//! names to confirm and the cover email — one call per meeting, the free tier's 20 a day in mind.

use std::collections::HashSet;
use std::sync::atomic::AtomicBool;

use anyhow::Result;
use serde::Serialize;
use serde_json::{Value, json};

use super::{
    Composed, Extracted, Found, Item, Kind, Line, NOW, Report, Roster, asked_in_meeting, block, build, by_rule, check, field,
    grounded, json_of, line_number, lines, merge, plausible_name, read_composed, to_do, words,
};
use crate::kernel::ai::ollama::{Message, Request, TextSession};
use crate::modules::meetings::TranscriptSegment;
use crate::modules::meetings::naming::AiSuspect;
use crate::modules::meetings::summarise::{SectionKind, SummaryStage};
use crate::modules::meetings::templates::{Template, TemplateSection};
use crate::modules::people::{self, Person};

/// Room for the answer, thinking included.
const ROOM: u32 = 64_000;

const READ: &str = "You read the whole transcript of one meeting and write its summary for a manager who was not there.

Each line of the transcript looks like `L041 [04:47] Kevin: text`: the line number, the time, who spoke (from voice recognition: it may be missing, wrong, or \"Speaker 2\"), then what was said. It comes from automatic transcription, so words and names can be misheard: the people list gives the right spellings. Lines may be in English or Vietnamese; always write plain English.

1. \"items\": every
- task: someone promises to do something after the meeting, or is clearly asked to;
- waiting: the owner's side waits for something from someone else;
- done: something said to be done already, or dropped, in the meeting;
- decision: something the people clearly agreed or decided (an outcome, not a task);
- question: a question raised and left without an answer.
Ideas, options, wishes, how things usually work, and steps of a plan nobody takes on are not tasks. Small talk and talk about the meeting software are none of these. The same task said twice is one item.
For each item:
- \"line\": the number of the line it rests on;
- \"quote\": 5 to 15 words copied exactly from that line;
- \"who\": for a task, who will do it; for waiting, who the team waits for — a name as the people list spells it, else as said in the transcript. Work out \"I\", \"we\" and \"you\" from who spoke and to whom. \"\" when the meeting doesn't say, and for the other kinds;
- \"what\": one short plain English sentence (for waiting, what the other side must do);
- \"when\": the deadline as said, in English (\"next week\", \"by Friday\"; \"chiều mai\" is \"tomorrow afternoon\"), \"\" when none was said. Never work out a date.";

const RULES: &str = "Rules: use only what was said in the meeting and the owner's notes. Never add a name, number or date that is not in them. Short sentences, no filler.";

/// The follow-up agents' part of the read (D-108): their guides as the owner keeps them.
pub struct Asks {
    pub naming: String,
    pub email: String,
    pub tasks: String,
}

/// Their answers: the names to confirm (None when the answer had no list), the email's key points
/// that pass the checks (the code writes the rest of the email from the checked summary) and the
/// to-dos the owner must do themselves, by `fold`ed text.
#[derive(Debug, Default, Serialize)]
pub struct Follow {
    pub names: Option<Vec<AiSuspect>>,
    pub email_points: Vec<String>,
    pub mine: HashSet<String>,
}

/// The follow-ups' answers in a read; `heard`: what the meeting and the notes say, which every key
/// point's names and figures must be in (those that aren't go to `dropped`).
fn follow_of(value: &Value, heard: &str, dropped: &mut Vec<String>) -> Follow {
    Follow {
        names: serde_json::from_value(value["names"].clone()).ok(),
        email_points: value["email_points"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .filter(|p| grounded(p, heard) || {
                dropped.push((*p).to_owned());
                false
            })
            .map(str::to_owned)
            .collect(),
        mine: value["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|i| i["kind"] == "task" && i["mine"] == true)
            .filter_map(|i| Some((i["what"].as_str()?, i["who"].as_str().unwrap_or_default())))
            // As the checks write it, so it finds its action item.
            .map(|(what, who)| people::fold(&to_do(what, who)))
            .collect(),
    }
}

/// A guide without its "# Naming agent" title.
fn guide_body(guide: &str) -> &str {
    let guide = guide.trim();
    match guide.split_once('\n') {
        Some((first, rest)) if first.starts_with('#') => rest.trim(),
        _ => guide,
    }
}

/// The written sections, as the template caps them: the overview, the discussion's topics, and each
/// section of its own as "c1", "c2"… — with their part of the schema.
fn sections(template: &Template) -> (Vec<String>, serde_json::Map<String, Value>) {
    let (mut write, mut shape) = (Vec::new(), serde_json::Map::new());
    let listed = template.sections.iter().any(|s| matches!(s.kind, SectionKind::Decisions | SectionKind::ActionItems | SectionKind::OpenQuestions));
    let string = || json!({ "type": "string" });
    let strings = || json!({ "type": "array", "items": { "type": "string" } });
    if let Some(s) = template.sections.iter().find(|s| s.kind == SectionKind::Overview) {
        let n = if s.max == 0 { 3 } else { s.max };
        write.push(format!(
            "- \"overview\": at most {n} short sentence{}: what the meeting was about and where it ended.{}",
            if n == 1 { "" } else { "s" },
            if listed { " Don't list the decisions, tasks or questions one by one: they are listed on their own." } else { " The main outcomes and what is still open." }
        ));
        shape.insert("overview".into(), string());
    }
    if let Some(s) = template.sections.iter().find(|s| s.kind == SectionKind::Discussion) {
        let n = if s.max == 0 { 8 } else { s.max };
        write.push(format!("- \"topics\": the main subjects discussed, at most {n}, each a 2 to 5 word title with 1 or 2 short points. Not the decisions or tasks."));
        shape.insert(
            "topics".into(),
            json!({ "type": "array", "items": { "type": "object", "properties": { "topic": string(), "points": strings() }, "required": ["topic", "points"], "additionalProperties": false } }),
        );
    }
    for (k, s) in customs(template).iter().enumerate() {
        let key = format!("c{}", k + 1);
        let what = format!("{}: {}.", s.title.trim(), s.instruction.trim().trim_end_matches('.'));
        if s.list {
            let n = if s.max == 0 { 8 } else { s.max };
            write.push(format!("- \"{key}\": {what} A list of at most {n} short sentences; an empty list when the meeting doesn't say."));
            shape.insert(key, strings());
        } else {
            let n = if s.max == 0 { 3 } else { s.max };
            write.push(format!("- \"{key}\": {what} At most {n} sentences; \"\" when the meeting doesn't say."));
            shape.insert(key, string());
        }
    }
    (write, shape)
}

fn customs(template: &Template) -> Vec<&TemplateSection> {
    template.sections.iter().filter(|s| s.kind == SectionKind::Custom).collect()
}

/// The prompt (the agent's guide, the steps, the template's sections, the follow-ups when asked)
/// and the answer's schema.
pub fn prompt(guide: &str, template: &Template, asks: Option<&Asks>) -> (String, Value) {
    let (write, mut properties) = sections(template);
    let mut item = json!({
        "type": "object",
        "properties": {
            "kind": { "type": "string", "enum": ["task", "waiting", "done", "decision", "question"] },
            "line": { "type": "integer" },
            "quote": { "type": "string" },
            "who": { "type": "string" },
            "what": { "type": "string" },
            "when": { "type": "string" }
        },
        "required": ["kind", "line", "quote", "who", "what", "when"],
        "additionalProperties": false
    });
    let mut steps = vec![READ.to_owned()];
    if !write.is_empty() {
        steps.push(format!("The written sections:\n{}", write.join("\n")));
    }
    if let Some(asks) = asks {
        item["properties"]["mine"] = json!({ "type": "boolean" });
        item["required"].as_array_mut().expect("an array").push(json!("mine"));
        steps[0].push_str("\n- \"mine\": true only for a task the owner must do themselves, as the tasks guide below says; false for everything else.");
        let string = || json!({ "type": "string" });
        properties.insert(
            "names".into(),
            json!({ "type": "array", "items": { "type": "object", "properties": { "name": string(), "suggestion": string(), "reason": string() }, "required": ["name", "suggestion", "reason"], "additionalProperties": false } }),
        );
        properties.insert("email_points".into(), json!({ "type": "array", "items": string() }));
        steps.push("\"names\": the people's names you wrote that the owner should confirm, as the naming guide below says. For each: \"name\" exactly as you wrote it, \"suggestion\" the spelling to use (the listed person's when it is them), \"reason\" one short sentence. An empty list is a fine answer.".to_owned());
        steps.push("\"email_points\": the key points of the email that sends the minutes, as the email guide below says — only its key points, each one or two sentences: the facts, figures, conditions and open points behind the decisions. Never who will do what by when: the app adds the greeting, the decisions, the action items and the sign-off.".to_owned());
        steps.push(format!("The tasks guide:\n{}\n\nThe naming guide:\n{}\n\nThe email guide:\n{}", guide_body(&asks.tasks), guide_body(&asks.naming), guide_body(&asks.email)));
    }
    properties.insert("items".into(), json!({ "type": "array", "items": item }));
    let required: Vec<String> = properties.keys().cloned().collect();
    let schema = json!({ "type": "object", "properties": properties, "required": required, "additionalProperties": false });
    // Numbered from the read; the guides at the end aren't a step.
    let last = steps.len() - usize::from(asks.is_some());
    let steps = steps
        .iter()
        .enumerate()
        .map(|(k, step)| if k == 0 || k >= last { step.clone() } else { format!("{}. {step}", k + 1) })
        .collect::<Vec<_>>()
        .join("\n\n");
    let steps = format!("{steps}\n\n{RULES}");
    let system = if guide.trim().is_empty() { steps } else { format!("{}\n\n{steps}", guide.trim()) };
    (system, schema)
}

/// What the model reads: the people, the owner, the owner's notes, the numbered transcript.
fn source(all: &[Line], people: &[Person], owner: Option<&str>, notes: &str) -> String {
    let mut out = String::new();
    if !people.is_empty() {
        out.push_str("People (the right spellings; other spellings after “also”):\n");
        for p in people {
            let role = [p.title.trim(), p.organisation.trim()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
            let also = if p.aliases.is_empty() { String::new() } else { format!(" (also: {})", p.aliases.join(", ")) };
            let role = if role.is_empty() { String::new() } else { format!(" — {role}") };
            out.push_str(&format!("- {}{also}{role}\n", p.name));
        }
        out.push('\n');
    }
    if let Some(owner) = owner {
        out.push_str(&format!("The meeting's owner, who recorded it: {owner}\n\n"));
    }
    if !notes.trim().is_empty() {
        out.push_str(&format!("The owner's own notes (reliable):\n{}\n\n", notes.trim().replace('<', "‹").replace('>', "›")));
    }
    out.push_str(&block(all));
    out
}

/// Who does an item: the model's names when each is someone the meeting knows or heard, else the
/// rules the Mac's model uses, else Unassigned.
fn pic(item: &Item, all: &[Line], roster: &Roster, heard: &HashSet<String>) -> String {
    let names: Option<Vec<String>> = item
        .who
        .split([',', '&', '/'])
        .flat_map(|p| p.split(" and "))
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| roster.canonical(p).or_else(|| plausible_name(p, heard).then(|| p.to_owned())))
        .collect();
    match names.filter(|n| !n.is_empty()) {
        Some(names) => names.join(" and "),
        None => by_rule(item, all, roster).unwrap_or_else(|| "Unassigned".to_owned()),
    }
}

/// The answer's items, checked against the whole transcript.
fn read_items(answer: &Value, all: &[Line], roster: &Roster, out: &mut Extracted) -> Vec<Item> {
    let heard: HashSet<String> = words(&all.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join(" ")).into_iter().collect();
    let mut items = Vec::new();
    for i in answer["items"].as_array().into_iter().flatten() {
        let f = Found { kind: field(i, "kind"), line: line_number(i.get("line")), quote: field(i, "quote"), who: field(i, "who"), what: field(i, "what"), when: field(i, "when") };
        match check(&f, all) {
            Ok(mut item) => {
                if matches!(item.kind, Kind::Task | Kind::Waiting) {
                    item.pic = pic(&item, all, roster, &heard);
                }
                items.push(item);
            }
            Err(why) => out.dropped.push((f, why)),
        }
    }
    // "Call him right now" was done in the meeting; "Ask when…" was a question in it.
    items.retain(|i| !(i.kind == Kind::Task && (NOW.contains(&people::fold(&i.due).as_str()) || asked_in_meeting(&i.what))));
    items.sort_by_key(|i| i.lines[0]);
    merge(items)
}

/// The whole meeting in one call, checked and built into the summary.
#[allow(clippy::too_many_arguments)]
pub async fn summarise(
    session: &TextSession<'_>,
    guide: &str,
    segments: &[TranscriptSegment],
    owner: Option<&str>,
    people: &[Person],
    notes: &str,
    template: &Template,
    asks: Option<&Asks>,
    cancel: &AtomicBool,
    report: Report<'_>,
) -> Result<Extracted> {
    let all = lines(segments, owner);
    let roster = Roster::new(people, &all, owner);
    let (system, schema) = prompt(guide, template, asks);
    let user = source(&all, people, owner, notes);
    // A long meeting read back without a single item is a slip, not the meeting: asked once more.
    let mut calls = 0;
    let value = loop {
        calls += 1;
        let request = Request {
            messages: vec![Message { role: "system", content: system.clone() }, Message { role: "user", content: user.clone() }],
            think: true,
            max_tokens: ROOM,
        };
        report(SummaryStage::Writing, 1, 1, 0);
        let answer = session.complete_as(request, Some(&schema), cancel, |n| report(SummaryStage::Writing, 1, 1, n)).await?;
        let Some(value) = json_of(&answer.content) else {
            anyhow::bail!(crate::error::AppError::new("cloud_error", "The answer wasn't the summary's JSON — try again"));
        };
        if calls < 2 && all.len() >= 40 && value["items"].as_array().is_none_or(Vec::is_empty) {
            tracing::info!("the one read found no items in {} lines; reading again", all.len());
            continue;
        }
        break value;
    };
    let mut out = Extracted { calls, ..Extracted::default() };
    out.items = read_items(&value, &all, &roster, &mut out);
    // The written sections: every sentence's names and figures heard in the meeting or the notes,
    // or in the people list it read (their organisations too).
    let known: String = roster.names.iter().flat_map(|(_, s)| s.iter().cloned()).chain(people.iter().map(|p| p.organisation.clone())).collect::<Vec<_>>().join(" ");
    let heard = people::fold(&format!("{notes}\n{known}\n{}", all.iter().map(|l| format!("{} {}", l.who, l.text)).collect::<Vec<_>>().join("\n")));
    let caps = |kind| template.sections.iter().find(|s| s.kind == kind).map(|s| s.max);
    let customs = customs(template);
    let mut composed = Composed { custom: vec![String::new(); customs.len()], ..Composed::default() };
    read_composed(&value.to_string(), &heard, &mut out.dropped_sentences, (caps(SectionKind::Overview), caps(SectionKind::Discussion)), &customs, 0, &mut composed);
    out.follow = asks.map(|_| follow_of(&value, &heard, &mut out.dropped_sentences));
    out.doc = build(&out.items, composed, &all, template);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::meetings::templates;

    fn line(n: u32, who: &str, text: &str) -> Line {
        Line { n, at: format!("00:{n:02}"), who: who.into(), text: text.into() }
    }

    #[test]
    fn the_schema_follows_the_template() {
        let template = templates::standard();
        let (system, schema) = prompt("Write for the board.", &template, None);
        assert!(system.starts_with("Write for the board."));
        let props = schema["properties"].as_object().unwrap();
        assert!(props.contains_key("items"));
        assert_eq!(schema["additionalProperties"], false);
        let required: Vec<&str> = schema["required"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
        assert_eq!(required.len(), props.len());
    }

    #[test]
    fn the_follow_ups_ride_in_the_same_read() {
        let asks = Asks { naming: "# Naming agent\n\nFlag misheard names.".into(), email: "# Email agent\n\nShort.".into(), tasks: "# Tasks agent\n\nYours only.".into() };
        let (system, schema) = prompt("", &templates::standard(), Some(&asks));
        assert!(system.contains("3. \"names\"") && system.contains("4. \"email_points\""));
        assert!(system.contains("The naming guide:\nFlag misheard names.") && !system.contains("# Naming agent"));
        let item = &schema["properties"]["items"]["items"];
        assert!(item["required"].as_array().unwrap().contains(&json!("mine")));
        assert!(schema["required"].as_array().unwrap().contains(&json!("email_points")));
        // Without the asks, the read is as before.
        let (system, schema) = prompt("", &templates::standard(), None);
        assert!(!system.contains("\"mine\"") && schema["properties"].get("names").is_none());
        let mut dropped = Vec::new();
        let heard = people::fold("Dean will send the budget of 40 million to Owen");
        let follow = follow_of(&json!({
            "items": [
                { "kind": "task", "what": "send the  Budget.", "mine": true },
                { "kind": "task", "who": "Dean", "what": "Dean will call the bank", "mine": true },
                { "kind": "task", "what": "Check the lease", "mine": false },
                { "kind": "decision", "what": "Go ahead", "mine": true }
            ],
            "names": [{ "name": "Dien", "suggestion": "Dean", "reason": "Heard once." }],
            "email_points": ["Dean sends the budget of 40 million to Owen.", "Henry signs for 55 million.", " "]
        }), &heard, &mut dropped);
        // As `check()` writes them: "Dean will call the bank" is "Call the bank".
        assert_eq!(follow.mine, HashSet::from([people::fold("Send the budget"), people::fold("Call the bank")]));
        assert_eq!(follow.names.as_ref().unwrap()[0].suggestion, "Dean");
        // A point with a name or a figure the meeting never said goes; the rest of the email is the code's.
        assert_eq!(follow.email_points, vec!["Dean sends the budget of 40 million to Owen."]);
        assert_eq!(dropped, vec!["Henry signs for 55 million."]);
        assert!(follow_of(&json!({ "names": "none" }), &heard, &mut dropped).names.is_none());
    }

    #[test]
    fn items_are_checked_against_the_whole_meeting() {
        let all = vec![
            line(1, "Mai", "Thanks everyone for joining."),
            line(2, "Owen", "I'll send the revised budget to the bank by Friday."),
            line(3, "Mai", "Good. Dean will check the lease with the landlord."),
            line(4, "Owen", "We already signed the cleaning contract last week."),
        ];
        let roster = Roster::new(&[], &all, Some("Owen"));
        let answer = json!({ "items": [
            { "kind": "task", "line": 2, "quote": "I'll send the revised budget to the bank by Friday", "who": "Owen", "what": "Send the revised budget to the bank", "when": "by Friday" },
            { "kind": "task", "line": 3, "quote": "Dean will check the lease with the landlord", "who": "Dean", "what": "Check the lease with the landlord", "when": "next month" },
            { "kind": "task", "line": 1, "quote": "We will hire a new auditor this year", "who": "Mai", "what": "Hire an auditor", "when": "" },
            { "kind": "done", "line": 4, "quote": "We already signed the cleaning contract last week", "who": "", "what": "Sign the cleaning contract", "when": "" }
        ] });
        let mut out = Extracted::default();
        let items = read_items(&answer, &all, &roster, &mut out);
        // The made-up quote goes; a deadline nobody said goes; the names stand.
        assert_eq!(out.dropped.len(), 1);
        let tasks: Vec<&Item> = items.iter().filter(|i| i.kind == Kind::Task).collect();
        assert_eq!(tasks.len(), 2);
        assert_eq!((tasks[0].pic.as_str(), tasks[0].due.as_str()), ("Owen", "by Friday"));
        assert_eq!((tasks[1].pic.as_str(), tasks[1].due.as_str()), ("Dean", "Not set"));
    }

    #[test]
    fn a_name_nobody_said_is_unassigned() {
        let all = vec![line(1, "Speaker 2", "Someone has to call the bank about the guarantee.")];
        let roster = Roster::new(&[], &all, None);
        let answer = json!({ "items": [{ "kind": "task", "line": 1, "quote": "Someone has to call the bank about the guarantee", "who": "Henry", "what": "Call the bank about the guarantee", "when": "" }] });
        let items = read_items(&answer, &all, &roster, &mut Extracted::default());
        assert_eq!(items[0].pic, "Unassigned");
    }
}
