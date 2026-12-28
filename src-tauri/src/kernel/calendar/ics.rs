//! Reading a calendar feed (RFC 5545, as Google's secret iCal address and Outlook's published ICS
//! link write it) into the occurrences New Dawn lists as upcoming meetings (D-104): each event's
//! repeats in the window asked for, its times in its own zone, and its meeting link. An event without a
//! Meet, Teams or Zoom link is kept only when someone else is invited (a meeting in person); cancelled
//! ones and the ones the owner declined are left out.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, NaiveDateTime, TimeZone, Utc, Weekday};

/// One occurrence of a meeting: with a link, or in person.
#[derive(Debug, Clone, PartialEq)]
pub struct Occurrence {
    pub uid: String,
    pub title: String,
    pub start: DateTime<Utc>,
    pub end: DateTime<Utc>,
    /// Empty for a meeting in person.
    pub link: String,
    /// "meet", "teams", "zoom" or "in_person".
    pub platform: &'static str,
    /// Part of a repeating series (listed for the next days only).
    pub repeats: bool,
}

impl Occurrence {
    /// The occurrence's key, kept on a meeting recorded from it: "<uid>@<start unix seconds>".
    pub fn key(&self) -> String {
        format!("{}@{}", self.uid, self.start.timestamp())
    }
}

/// What a feed holds for the window asked for.
#[derive(Debug, Default)]
pub struct Read {
    /// The feed shows only when the owner is busy (Outlook's "Can view when I'm busy"): no titles,
    /// no links, nothing to list.
    pub busy_only: bool,
    /// Occurrences that end after `now`: every one-off, and repeats starting in the next `days`.
    pub occurrences: Vec<Occurrence>,
}

/// The feed's occurrences with a meeting link, ending after `now`; a repeating event's only when
/// they start within `days` of `now`. `owner` is the account's address: an event they declined is
/// left out (Google's feed names them as an attendee).
pub fn read(text: &str, owner: &str, now: DateTime<Utc>, days: i64) -> Read {
    let roots = components(text);
    let calendar = roots.iter().find(|c| c.kind == "VCALENDAR");
    let children: &[Component] = calendar.map_or(&roots, |c| &c.children);
    let zones: HashMap<String, Zone> = children
        .iter()
        .filter(|c| c.kind == "VTIMEZONE")
        .filter_map(Zone::of)
        .collect();
    let feed = Feed { zones };
    let events: Vec<&Component> = children.iter().filter(|c| c.kind == "VEVENT").collect();
    let busy_only = !events.is_empty()
        && events.iter().all(|e| {
            e.text("DESCRIPTION").is_none_or(|d| d.trim().is_empty())
                && e.text("LOCATION").is_none_or(|l| l.trim().is_empty())
                && e.text("SUMMARY").is_none_or(|s| BUSY_TITLES.contains(&s.trim().to_lowercase().as_str()))
        });

    let horizon = now + Duration::days(days);
    let owner = owner.trim().to_lowercase();
    // Occurrences a repeating event no longer has as it is: moved or cancelled one by one.
    let mut replaced: HashMap<&str, HashSet<i64>> = HashMap::new();
    for e in &events {
        if let (Some(uid), Some(at)) = (e.value("UID"), e.prop("RECURRENCE-ID").and_then(|p| feed.instant(p))) {
            replaced.entry(uid).or_default().insert(at.timestamp());
        }
    }

    let mut occurrences = Vec::new();
    for e in &events {
        let Some(uid) = e.value("UID") else { continue };
        let Some(start_prop) = e.prop("DTSTART") else { continue };
        // All-day events aren't meetings to join.
        if start_prop.param("VALUE") == Some("DATE") || start_prop.value.len() == 8 {
            continue;
        }
        if cancelled(e) || declined(e, &owner) {
            continue;
        }
        let Some((link, platform)) = meeting_link(e).or_else(|| in_person(e, &owner).then(|| (String::new(), "in_person"))) else {
            continue;
        };
        let Some(start) = feed.instant(start_prop) else { continue };
        let length = e
            .prop("DTEND")
            .and_then(|p| feed.instant(p))
            .map(|end| end - start)
            .or_else(|| e.value("DURATION").and_then(duration))
            .unwrap_or_default()
            .max(Duration::zero());
        let title = e.text("SUMMARY").map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).unwrap_or_else(|| "Meeting".into());
        let one = |start: DateTime<Utc>, repeats: bool| Occurrence {
            uid: uid.to_owned(),
            title: title.clone(),
            start,
            end: start + length,
            link: link.clone(),
            platform,
            repeats,
        };
        let in_window = |o: &Occurrence| o.end > now && (!o.repeats || o.start < horizon);

        if e.prop("RECURRENCE-ID").is_some() {
            // One occurrence of a series, moved or changed.
            let o = one(start, true);
            if in_window(&o) {
                occurrences.push(o);
            }
        } else if let Some(rule) = e.value("RRULE") {
            let mut skipped: HashSet<i64> = e
                .props("EXDATE")
                .flat_map(|p| p.value.split(',').filter_map(|v| feed.instant(&Prop { value: v.to_owned(), ..p.clone() })).collect::<Vec<_>>())
                .map(|at| at.timestamp())
                .collect();
            skipped.extend(replaced.get(uid).into_iter().flatten());
            for at in feed.repeats(start_prop, rule, now - length - Duration::days(1), horizon + Duration::days(1)) {
                let o = one(at, true);
                if !skipped.contains(&at.timestamp()) && in_window(&o) {
                    occurrences.push(o);
                }
            }
        } else {
            let o = one(start, false);
            if in_window(&o) {
                occurrences.push(o);
            }
        }
    }
    occurrences.sort_by(|a, b| a.start.cmp(&b.start).then_with(|| a.title.cmp(&b.title)));
    occurrences.dedup_by(|a, b| a.uid == b.uid && a.start == b.start);
    Read { busy_only, occurrences }
}

/// What a busy-only feed calls its events.
const BUSY_TITLES: &[&str] = &["busy", "tentative", "free", "away", "working elsewhere", "out of office"];

/// Cancelled: as the feed says, or as Outlook titles a cancelled meeting it still lists.
fn cancelled(e: &Component) -> bool {
    let title = e.text("SUMMARY").unwrap_or_default().trim_start().to_lowercase();
    e.value("STATUS").is_some_and(|s| s.eq_ignore_ascii_case("CANCELLED"))
        || title.starts_with("canceled:")
        || title.starts_with("cancelled:")
}

/// The owner is an attendee who said no.
fn declined(e: &Component, owner: &str) -> bool {
    !owner.is_empty()
        && e.props("ATTENDEE").any(|a| {
            a.param("PARTSTAT").is_some_and(|s| s.eq_ignore_ascii_case("DECLINED"))
                && a.value.trim().to_lowercase().trim_start_matches("mailto:") == owner
        })
}

/// Someone besides the owner is invited, or organises it: a meeting, even with no link. An
/// organiser counts only when the owner's address is known (else every event of their own would).
fn in_person(e: &Component, owner: &str) -> bool {
    let other = |p: &Prop| {
        let who = p.value.trim().to_lowercase();
        let who = who.trim_start_matches("mailto:");
        !who.is_empty() && who != owner
    };
    e.props("ATTENDEE").any(other) || (!owner.is_empty() && e.props("ORGANIZER").any(other))
}

/// The event's join link, from the fields the providers put it in, in that order.
fn meeting_link(e: &Component) -> Option<(String, &'static str)> {
    const FIELDS: &[&str] = &["X-GOOGLE-CONFERENCE", "X-MICROSOFT-SKYPETEAMSMEETINGURL", "URL", "LOCATION", "DESCRIPTION"];
    FIELDS.iter().filter_map(|f| e.text(f)).find_map(|text| join_link(&text))
}

/// The first Meet, Teams or Zoom join link in `text` (a Teams page's "Meeting options" link isn't
/// one).
pub fn join_link(text: &str) -> Option<(String, &'static str)> {
    text.match_indices("https://").find_map(|(at, _)| {
        let rest = &text[at..];
        let end = rest
            .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\'' | ')' | ']' | '|' | '\\'))
            .unwrap_or(rest.len());
        let url = rest[..end].trim_end_matches(['.', ',', ';', ':']);
        platform(url).map(|p| (url.to_owned(), p))
    })
}

fn platform(url: &str) -> Option<&'static str> {
    let bare = url.strip_prefix("https://")?;
    let (host, path) = bare.split_once('/').unwrap_or((bare, ""));
    let host = host.to_ascii_lowercase();
    let first = path.split(['/', '?', '#']).next().unwrap_or("");
    match host.as_str() {
        "meet.google.com" => {
            let parts: Vec<&str> = first.split('-').collect();
            let code = parts.iter().map(|p| p.len()).eq([3, 4, 3]) && parts.iter().all(|p| p.bytes().all(|b| b.is_ascii_lowercase()));
            code.then_some("meet")
        }
        "teams.microsoft.com" | "teams.live.com" | "teams.cloud.microsoft" => {
            (path.starts_with("l/meetup-join/") || path.starts_with("meet/")).then_some("teams")
        }
        h if h == "zoom.us" || h.ends_with(".zoom.us") => matches!(first, "j" | "my" | "w").then_some("zoom"),
        _ => None,
    }
}

/// "PT1H30M", "P1D", "PT45M": an event's length when it has no end.
fn duration(text: &str) -> Option<Duration> {
    let mut total = Duration::zero();
    let mut number = String::new();
    let mut in_time = false;
    for c in text.trim().trim_start_matches('+').strip_prefix('P')?.chars() {
        match c {
            'T' => in_time = true,
            '0'..='9' => number.push(c),
            unit => {
                let n: i64 = std::mem::take(&mut number).parse().ok()?;
                total += match (unit, in_time) {
                    ('W', _) => Duration::weeks(n),
                    ('D', _) => Duration::days(n),
                    ('H', true) => Duration::hours(n),
                    ('M', true) => Duration::minutes(n),
                    ('S', true) => Duration::seconds(n),
                    _ => return None,
                };
            }
        }
    }
    Some(total)
}

// ---- the feed's lines and components ----

#[derive(Debug, Clone, Default)]
struct Prop {
    name: String,
    params: Vec<(String, String)>,
    value: String,
}

impl Prop {
    fn param(&self, key: &str) -> Option<&str> {
        self.params.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v.as_str())
    }
}

#[derive(Debug, Default)]
struct Component {
    kind: String,
    props: Vec<Prop>,
    children: Vec<Component>,
}

impl Component {
    fn props<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Prop> + 'a {
        self.props.iter().filter(move |p| p.name == name)
    }
    fn prop(&self, name: &str) -> Option<&Prop> {
        self.props.iter().find(|p| p.name == name)
    }
    fn value(&self, name: &str) -> Option<&str> {
        self.prop(name).map(|p| p.value.as_str())
    }
    /// A text value with its escapes undone.
    fn text(&self, name: &str) -> Option<String> {
        self.value(name).map(unescape)
    }
}

fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n' | 'N') => out.push('\n'),
                Some(other) => out.push(other),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// The feed's components, nested as written; long lines unfolded first.
fn components(text: &str) -> Vec<Component> {
    let mut lines: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        match (raw.strip_prefix([' ', '\t']), lines.last_mut()) {
            (Some(more), Some(last)) => last.push_str(more),
            _ => lines.push(raw.to_owned()),
        }
    }
    let mut roots = Vec::new();
    let mut open: Vec<Component> = Vec::new();
    for line in &lines {
        let Some(prop) = parse_line(line) else { continue };
        match prop.name.as_str() {
            "BEGIN" => open.push(Component { kind: prop.value.trim().to_uppercase(), ..Default::default() }),
            "END" => {
                if let Some(done) = open.pop() {
                    match open.last_mut() {
                        Some(parent) => parent.children.push(done),
                        None => roots.push(done),
                    }
                }
            }
            _ => {
                if let Some(current) = open.last_mut() {
                    current.props.push(prop);
                }
            }
        }
    }
    roots
}

/// `NAME;KEY=VALUE;KEY="VA:LUE":value`.
fn parse_line(line: &str) -> Option<Prop> {
    let mut quoted = false;
    let colon = line.char_indices().find_map(|(i, c)| {
        if c == '"' {
            quoted = !quoted;
        }
        (c == ':' && !quoted).then_some(i)
    })?;
    let (head, value) = (&line[..colon], &line[colon + 1..]);
    let mut parts = Vec::new();
    let (mut start, mut quoted) = (0, false);
    for (i, c) in head.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ';' if !quoted => {
                parts.push(&head[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&head[start..]);
    let name = parts.first()?.trim().to_uppercase();
    if name.is_empty() {
        return None;
    }
    let params = parts[1..]
        .iter()
        .filter_map(|p| p.split_once('='))
        .map(|(k, v)| (k.trim().to_uppercase(), v.trim().trim_matches('"').to_owned()))
        .collect();
    Some(Prop { name, params, value: value.to_owned() })
}

// ---- time ----

struct Feed {
    zones: HashMap<String, Zone>,
}

impl Feed {
    /// A DTSTART/DTEND/EXDATE/RECURRENCE-ID value as an instant: UTC ("…Z"), in its TZID (an IANA
    /// name, else the feed's own VTIMEZONE — Outlook writes Windows names), else this Mac's zone.
    fn instant(&self, prop: &Prop) -> Option<DateTime<Utc>> {
        let value = prop.value.trim();
        if let Some(utc) = value.strip_suffix('Z') {
            return NaiveDateTime::parse_from_str(utc, "%Y%m%dT%H%M%S").ok().map(|t| t.and_utc());
        }
        let wall = match NaiveDateTime::parse_from_str(value, "%Y%m%dT%H%M%S") {
            Ok(t) => t,
            Err(_) => NaiveDate::parse_from_str(value, "%Y%m%d").ok()?.and_hms_opt(0, 0, 0)?,
        };
        Some(self.to_utc(wall, prop.param("TZID")))
    }

    fn to_utc(&self, wall: NaiveDateTime, tzid: Option<&str>) -> DateTime<Utc> {
        let Some(tzid) = tzid.map(str::trim).filter(|t| !t.is_empty()) else {
            return local(wall);
        };
        if let Ok(tz) = tzid.parse::<chrono_tz::Tz>() {
            // In a spring-forward gap the hour doesn't exist: an hour later does.
            return tz
                .from_local_datetime(&wall)
                .earliest()
                .or_else(|| tz.from_local_datetime(&(wall + Duration::hours(1))).earliest())
                .map_or_else(|| wall.and_utc(), |t| t.with_timezone(&Utc));
        }
        match self.zones.get(tzid) {
            Some(zone) => (wall - Duration::seconds(zone.offset_at(wall).into())).and_utc(),
            None => local(wall),
        }
    }

    /// The wall time of an instant in a TZID (for a rule's UNTIL).
    fn to_wall(&self, at: DateTime<Utc>, tzid: Option<&str>) -> NaiveDateTime {
        match tzid.map(str::trim).filter(|t| !t.is_empty()) {
            Some(tzid) => match tzid.parse::<chrono_tz::Tz>() {
                Ok(tz) => at.with_timezone(&tz).naive_local(),
                Err(_) => match self.zones.get(tzid) {
                    Some(zone) => at.naive_utc() + Duration::seconds(zone.offset_at(at.naive_utc()).into()),
                    None => at.with_timezone(&Local).naive_local(),
                },
            },
            None => at.with_timezone(&Local).naive_local(),
        }
    }

    /// A repeating event's starts between `from` and `to`. The rule runs on the event's wall clock
    /// (as RFC 5545 says: 13:30 every Tuesday stays 13:30 across a DST change), each start then put
    /// in its zone. A rule the reader refuses gives the first occurrence only.
    fn repeats(&self, start: &Prop, rule: &str, from: DateTime<Utc>, to: DateTime<Utc>) -> Vec<DateTime<Utc>> {
        let tzid = start.param("TZID");
        let Some(first) = self.instant(start) else { return Vec::new() };
        let wall = if start.value.trim().ends_with('Z') { first.naive_utc() } else { self.to_wall(first, tzid) };
        let zone = if start.value.trim().ends_with('Z') { Some("UTC") } else { tzid };
        // UNTIL is an instant: on the wall clock too.
        let rule: String = rule
            .split(';')
            .map(|part| match part.split_once('=') {
                Some((key, until)) if key.eq_ignore_ascii_case("UNTIL") => {
                    let at = match until.strip_suffix('Z') {
                        Some(utc) => NaiveDateTime::parse_from_str(utc, "%Y%m%dT%H%M%S").ok().map(|t| self.to_wall(t.and_utc(), zone)),
                        None => NaiveDateTime::parse_from_str(until, "%Y%m%dT%H%M%S")
                            .ok()
                            .or_else(|| NaiveDate::parse_from_str(until, "%Y%m%d").ok().and_then(|d| d.and_hms_opt(23, 59, 59))),
                    };
                    at.map_or_else(|| part.to_owned(), |t| format!("UNTIL={}Z", t.format("%Y%m%dT%H%M%S")))
                }
                _ => part.to_owned(),
            })
            .collect::<Vec<_>>()
            .join(";");
        let text = format!("DTSTART:{}Z\nRRULE:{rule}", wall.format("%Y%m%dT%H%M%S"));
        let Ok(set) = text.parse::<rrule::RRuleSet>() else {
            tracing::warn!("a calendar repeat rule wasn't understood: {rule}");
            return vec![first];
        };
        // The window on the wall clock, a day wider each side for any zone's offset.
        let edge = |at: DateTime<Utc>| rrule::Tz::UTC.from_utc_datetime(&at.naive_utc());
        set.after(edge(from - Duration::days(1)))
            .before(edge(to + Duration::days(1)))
            .all(1000)
            .dates
            .into_iter()
            .map(|d| self.to_utc(d.naive_utc(), zone))
            .collect()
    }
}

fn local(wall: NaiveDateTime) -> DateTime<Utc> {
    Local.from_local_datetime(&wall).earliest().map_or_else(|| wall.and_utc(), |t| t.with_timezone(&Utc))
}

/// A VTIMEZONE: its standard and daylight offsets and when each starts.
#[derive(Debug)]
struct Zone {
    rules: Vec<ZoneRule>,
}

#[derive(Debug)]
struct ZoneRule {
    start: NaiveDateTime,
    /// Seconds east of UTC.
    offset: i32,
    /// Yearly: month, the nth weekday (negative from the end).
    yearly: Option<(u32, i32, Weekday)>,
}

impl Zone {
    fn of(c: &Component) -> Option<(String, Zone)> {
        let tzid = c.value("TZID")?.trim().to_owned();
        let rules: Vec<ZoneRule> = c
            .children
            .iter()
            .filter(|r| r.kind == "STANDARD" || r.kind == "DAYLIGHT")
            .filter_map(|r| {
                let start = NaiveDateTime::parse_from_str(r.value("DTSTART")?.trim(), "%Y%m%dT%H%M%S").ok()?;
                let offset = offset(r.value("TZOFFSETTO")?)?;
                let yearly = r.value("RRULE").and_then(|rule| {
                    let field = |key: &str| rule.split(';').find_map(|p| p.split_once('=').filter(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v));
                    let month: u32 = field("BYMONTH")?.parse().ok()?;
                    let day = field("BYDAY")?;
                    let (nth, name) = day.split_at(day.len().checked_sub(2)?);
                    let nth: i32 = if nth.is_empty() { 1 } else { nth.parse().ok()? };
                    Some((month, nth, weekday(name)?))
                });
                Some(ZoneRule { start, offset, yearly })
            })
            .collect();
        (!rules.is_empty()).then_some((tzid, Zone { rules }))
    }

    /// The offset in force at a wall time: the rule whose latest onset is at or before it.
    fn offset_at(&self, wall: NaiveDateTime) -> i32 {
        let year = wall.year();
        self.rules
            .iter()
            .flat_map(|r| [year - 1, year].map(|y| (r.onset(y), r.offset)))
            .filter_map(|(onset, offset)| onset.filter(|t| *t <= wall).map(|t| (t, offset)))
            .max_by_key(|(t, _)| *t)
            .map_or_else(|| self.rules[0].offset, |(_, offset)| offset)
    }
}

impl ZoneRule {
    fn onset(&self, year: i32) -> Option<NaiveDateTime> {
        let Some((month, nth, day)) = self.yearly else {
            return (self.start.year() <= year).then_some(self.start);
        };
        if year < self.start.year() {
            return None;
        }
        let date = if nth > 0 {
            NaiveDate::from_weekday_of_month_opt(year, month, day, u8::try_from(nth).ok()?)?
        } else {
            let next = if month == 12 { NaiveDate::from_ymd_opt(year + 1, 1, 1)? } else { NaiveDate::from_ymd_opt(year, month + 1, 1)? };
            let last = next.pred_opt()?;
            let back = (last.weekday().num_days_from_monday() + 7 - day.num_days_from_monday()) % 7;
            last - Duration::days(i64::from(back)) - Duration::weeks(i64::from(-nth - 1))
        };
        Some(date.and_time(self.start.time()))
    }
}

fn weekday(name: &str) -> Option<Weekday> {
    Some(match name.to_ascii_uppercase().as_str() {
        "MO" => Weekday::Mon,
        "TU" => Weekday::Tue,
        "WE" => Weekday::Wed,
        "TH" => Weekday::Thu,
        "FR" => Weekday::Fri,
        "SA" => Weekday::Sat,
        "SU" => Weekday::Sun,
        _ => return None,
    })
}

/// "+0700", "-0330", "+053000" → seconds east of UTC.
fn offset(text: &str) -> Option<i32> {
    let text = text.trim();
    let (sign, digits) = match text.as_bytes().first()? {
        b'-' => (-1, &text[1..]),
        b'+' => (1, &text[1..]),
        _ => (1, text),
    };
    if digits.len() < 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let part = |range: std::ops::Range<usize>| digits.get(range).map_or(Some(0), |d| d.parse::<i32>().ok());
    Some(sign * (part(0..2)? * 3600 + part(2..4)? * 60 + part(4..6)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shaped like Outlook's published calendar: Windows zone names with their VTIMEZONE, a weekly
    /// meeting with one occurrence moved, a cancelled one, a Teams link with its Meeting options link
    /// first in the text, and an event with no link.
    const OUTLOOK: &str = "BEGIN:VCALENDAR\r\nMETHOD:PUBLISH\r\nPRODID:Microsoft Exchange Server 2010\r\nVERSION:2.0\r\n\
BEGIN:VTIMEZONE\r\nTZID:SE Asia Standard Time\r\nBEGIN:STANDARD\r\nDTSTART:16010101T000000\r\nTZOFFSETFROM:+0700\r\nTZOFFSETTO:+0700\r\nEND:STANDARD\r\n\
BEGIN:DAYLIGHT\r\nDTSTART:16010101T000000\r\nTZOFFSETFROM:+0700\r\nTZOFFSETTO:+0700\r\nEND:DAYLIGHT\r\nEND:VTIMEZONE\r\n\
BEGIN:VTIMEZONE\r\nTZID:GMT Standard Time\r\nBEGIN:STANDARD\r\nDTSTART:16010101T020000\r\nTZOFFSETFROM:+0100\r\nTZOFFSETTO:+0000\r\nRRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=-1SU;BYMONTH=10\r\nEND:STANDARD\r\n\
BEGIN:DAYLIGHT\r\nDTSTART:16010101T010000\r\nTZOFFSETFROM:+0000\r\nTZOFFSETTO:+0100\r\nRRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=-1SU;BYMONTH=3\r\nEND:DAYLIGHT\r\nEND:VTIMEZONE\r\n\
BEGIN:VEVENT\r\nUID:weekly-1\r\nSUMMARY:Weekly sync\r\nDTSTART;TZID=SE Asia Standard Time:20261204T110000\r\nDTEND;TZID=SE Asia Standard Time:20261204T120000\r\n\
RRULE:FREQ=WEEKLY;UNTIL=20270910T040000Z;INTERVAL=1;BYDAY=FR;WKST=MO\r\nEXDATE;TZID=SE Asia Standard Time:20270108T110000\r\nSTATUS:CONFIRMED\r\n\
DESCRIPTION:Meeting options: <https://teams.microsoft.com/meetingOptions/?organizerId=1> \\nJoin: <https://teams.mic\r\n rosoft.com/l/meetup-join/19%3ameeting_abc%40thread.v2/0?context=%7b%7d>\\, then wait\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:weekly-1\r\nRECURRENCE-ID;TZID=SE Asia Standard Time:20270101T110000\r\nSUMMARY:Weekly sync (moved)\r\nDTSTART;TZID=SE Asia Standard Time:20261231T150000\r\nDTEND;TZID=SE Asia Standard Time:20261231T160000\r\n\
DESCRIPTION:Join: https://teams.microsoft.com/meet/3321?p=abc\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:london\r\nSUMMARY:London call\r\nDTSTART;TZID=GMT Standard Time:20270701T090000\r\nDTEND;TZID=GMT Standard Time:20270701T093000\r\nLOCATION:Microsoft Teams Meeting\r\n\
DESCRIPTION:https://teams.microsoft.com/l/meetup-join/19%3ameeting_x\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:gone\r\nSUMMARY:Canceled: Vendor review\r\nDTSTART;TZID=SE Asia Standard Time:20261229T090000\r\nDTEND;TZID=SE Asia Standard Time:20261229T100000\r\nSTATUS:CONFIRMED\r\n\
DESCRIPTION:https://teams.microsoft.com/l/meetup-join/19%3ameeting_y\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:room\r\nSUMMARY:Lunch\r\nDTSTART;TZID=SE Asia Standard Time:20261229T120000\r\nDTEND;TZID=SE Asia Standard Time:20261229T130000\r\nLOCATION:Phòng họp số 2\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:visit\r\nSUMMARY:Site visit\r\nDTSTART;TZID=SE Asia Standard Time:20261229T140000\r\nDTEND;TZID=SE Asia Standard Time:20261229T150000\r\nLOCATION:Phòng họp số 2\r\n\
ORGANIZER;CN=Me:mailto:me@example.com\r\nATTENDEE;CN=Lan:mailto:lan@example.com\r\nEND:VEVENT\r\n\
END:VCALENDAR\r\n";

    /// Shaped like Google's secret iCal address: an IANA zone, UTC times, Meet in its own field, a
    /// declined invitation, an all-day event and a Zoom one-off far ahead.
    const GOOGLE: &str = "BEGIN:VCALENDAR\nPRODID:-//Google Inc//Google Calendar 70.9054//EN\nVERSION:2.0\nX-WR-TIMEZONE:Asia/Ho_Chi_Minh\n\
BEGIN:VTIMEZONE\nTZID:Asia/Ho_Chi_Minh\nX-LIC-LOCATION:Asia/Ho_Chi_Minh\nBEGIN:STANDARD\nTZOFFSETFROM:+0700\nTZOFFSETTO:+0700\nTZNAME:GMT+07:00\nDTSTART:19700101T000000\nEND:STANDARD\nEND:VTIMEZONE\n\
BEGIN:VEVENT\nDTSTART;TZID=Asia/Ho_Chi_Minh:20261228T093000\nDTEND;TZID=Asia/Ho_Chi_Minh:20261228T100000\nRRULE:FREQ=DAILY;COUNT=30\nUID:standup@google.com\nSUMMARY:Standup\n\
X-GOOGLE-CONFERENCE:https://meet.google.com/abc-defg-hij\nDESCRIPTION:-::~:~::~:~::-\\nJoin with Google Meet: https://meet.google.com/abc-defg-hij\\n\nEND:VEVENT\n\
BEGIN:VEVENT\nDTSTART:20261229T070000Z\nDTEND:20261229T080000Z\nUID:declined@google.com\nSUMMARY:Pitch\n\
ATTENDEE;CUTYPE=INDIVIDUAL;ROLE=REQ-PARTICIPANT;PARTSTAT=DECLINED;CN=Me;X-NUM-GUESTS=0:mailto:Me@Example.com\nLOCATION:https://meet.google.com/xyz-abcd-efg\nEND:VEVENT\n\
BEGIN:VEVENT\nDTSTART;VALUE=DATE:20261230\nDTEND;VALUE=DATE:20261231\nUID:holiday@google.com\nSUMMARY:Offsite\nLOCATION:https://meet.google.com/aaa-bbbb-ccc\nEND:VEVENT\n\
BEGIN:VEVENT\nDTSTART:20270315T020000Z\nDURATION:PT45M\nUID:zoom@google.com\nSUMMARY:Board\nLOCATION:https://us02web.zoom.us/j/123456789?pwd=x\nEND:VEVENT\n\
END:VCALENDAR\n";

    fn at(text: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(text).unwrap().with_timezone(&Utc)
    }

    #[test]
    fn outlook_feed() {
        // Sunday 27 Dec 2026, 10:00 in Saigon.
        let now = at("2026-12-27T03:00:00Z");
        let found = read(OUTLOOK, "me@example.com", now, 7);
        assert!(!found.busy_only);
        let got: Vec<(&str, String, &str)> = found.occurrences.iter().map(|o| (o.title.as_str(), o.start.to_rfc3339(), o.platform)).collect();
        assert_eq!(
            got,
            vec![
                // In person: no link, but Lan is invited.
                ("Site visit", "2026-12-29T07:00:00+00:00".to_owned(), "in_person"),
                // Fri 1 Jan moved to Thu 31 Dec 15:00; the next Friday is a week out (past the 7 days).
                ("Weekly sync (moved)", "2026-12-31T08:00:00+00:00".to_owned(), "teams"),
                // A one-off far ahead, 09:00 in London summer time (UTC+1).
                ("London call", "2027-07-01T08:00:00+00:00".to_owned(), "teams"),
            ],
            "the cancelled meeting and the lunch (no link, no one invited) are left out"
        );
        let weekly = read(OUTLOOK, "", at("2027-01-02T00:00:00Z"), 14);
        let fridays: Vec<String> = weekly.occurrences.iter().filter(|o| o.uid == "weekly-1").map(|o| o.start.to_rfc3339()).collect();
        assert_eq!(fridays, ["2027-01-15T04:00:00+00:00"], "8 Jan skipped (EXDATE); 15 Jan at 11:00 Saigon");
        let first = read(OUTLOOK, "", at("2026-12-01T00:00:00Z"), 7).occurrences;
        assert_eq!(first[0].link, "https://teams.microsoft.com/l/meetup-join/19%3ameeting_abc%40thread.v2/0?context=%7b%7d", "the join link, unfolded and unescaped, not Meeting options");
        assert_eq!(first[0].key(), format!("weekly-1@{}", at("2026-12-04T04:00:00Z").timestamp()));
    }

    #[test]
    fn google_feed() {
        let now = at("2026-12-28T05:00:00Z"); // Mon 12:00 in Saigon
        let found = read(GOOGLE, "me@example.com", now, 7);
        let got: Vec<(&str, String, &str)> = found.occurrences.iter().map(|o| (o.title.as_str(), o.start.to_rfc3339(), o.platform)).collect();
        assert_eq!(got.len(), 8, "standup Tue–Sun and next Mon morning (not today's, over), and the Board: {got:?}");
        assert_eq!(got[0], ("Standup", "2026-12-29T02:30:00+00:00".to_owned(), "meet"));
        assert!(got.iter().all(|(t, _, _)| *t == "Standup" || *t == "Board"));
        let board = found.occurrences.last().unwrap();
        assert_eq!((board.title.as_str(), board.platform, board.end - board.start), ("Board", "zoom", Duration::minutes(45)));
        assert!(!board.repeats);
        assert!(found.occurrences.iter().all(|o| o.title != "Pitch"), "declined by the owner (any case)");
        assert!(found.occurrences.iter().all(|o| o.title != "Offsite"), "all-day");
        let someone_else = read(GOOGLE, "other@example.com", now, 7);
        assert!(someone_else.occurrences.iter().any(|o| o.title == "Pitch"), "declined by someone else: still listed");
    }

    /// A real feed, by hand: `NEWDAWN_ICS=<file> cargo test --lib read_a_real_feed -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn read_a_real_feed() {
        let text = std::fs::read_to_string(std::env::var("NEWDAWN_ICS").unwrap()).unwrap();
        let found = read(&text, "", Utc::now(), 7);
        println!("busy only: {}", found.busy_only);
        for o in &found.occurrences {
            println!("{} → {} · {} · {}{} · {}", o.start.with_timezone(&Local), o.end.with_timezone(&Local).format("%H:%M"), o.platform, o.title, if o.repeats { " ↻" } else { "" }, &o.link[..o.link.len().min(48)]);
        }
    }

    #[test]
    fn busy_only_and_links() {
        let busy = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:1\nSUMMARY:Busy\nDTSTART:20261229T070000Z\nDTEND:20261229T080000Z\nEND:VEVENT\nEND:VCALENDAR\n";
        let found = read(busy, "", at("2026-12-28T00:00:00Z"), 7);
        assert!(found.busy_only && found.occurrences.is_empty());
        assert_eq!(join_link("see https://meet.google.com/lookup/abc and https://meet.google.com/abc-defg-hij."), Some(("https://meet.google.com/abc-defg-hij".into(), "meet")));
        assert_eq!(join_link("https://teams.live.com/meet/9345?p=x"), Some(("https://teams.live.com/meet/9345?p=x".into(), "teams")));
        assert_eq!(join_link("https://zoom.us/my/room"), Some(("https://zoom.us/my/room".into(), "zoom")));
        assert_eq!(join_link("https://example.com/meet.google.com/abc-defg-hij"), None);
        assert_eq!(duration("PT1H30M"), Some(Duration::minutes(90)));
        assert_eq!(offset("-0330"), Some(-(3 * 3600 + 30 * 60)));
    }
}
