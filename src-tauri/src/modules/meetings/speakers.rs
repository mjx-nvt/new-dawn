//! Who spoke in a meeting (D-093). The gateway (`kernel/ai/speakers.rs`) finds the voices of a
//! recording; here they become Speaker 1, 2… (`meeting_speaker`), each transcript line gets the
//! voice that spoke longest during it, and every voice is compared with the voices the library
//! remembers (`voice_print`): one that sounds like a person is recognised, one close to a person
//! is asked about, the rest wait for the owner to name them. Naming a voice remembers it.
//! Since 0.12.8 (D-094): voices during a live session (`LiveVoices`), and older meetings found in
//! the background (`rescan`), names carried over when a meeting's voices are found again.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use specta::Type;
use sqlx::SqlitePool;
use tauri::{AppHandle, Manager};

use super::{MeetingFormat, Speaker, TranscriptSegment};
use crate::error::AppError;
use crate::kernel::ai::speakers::{self as gateway, LivePrints, MODEL, Voice};
use crate::kernel::bot::session::{Report, Spoken};
use crate::kernel::hub::Hub;
use crate::events::VoicesFound;
use crate::kernel::ai::resources;
use tauri_specta::Event;
use crate::modules::feedback::{self, Feedback, Kind, Source};
use crate::modules::owner_voice;
use crate::modules::people::{self, PersonInput};

/// Recognised by voice: at least this alike to one of a person's prints (community-1: the same
/// person 0.87–0.91 across meetings, different people ≤ 0.41 — but two voices of one meeting up
/// to 0.70, hence one voice per person and a margin over the next, D-093, D-094).
const AUTO: f32 = 0.70;
/// Asked about ("Speaker 2 — Owen?"): at least this alike.
const PROPOSE: f32 = 0.50;
/// A recognised voice must sound this much more like its person than like anyone else.
const MARGIN: f32 = 0.05;
/// Prints remembered per person: the newest.
const PRINTS_KEPT: i64 = 5;
/// Prints this alike are one voice (as the gateway joins clusters).
const SAME_VOICE: f32 = 0.8;
/// The sample a voice plays: its longest turn, at most this long.
const SAMPLE_MS: u32 = 8_000;

/// Meetings whose voices are being found (by `find`, or by their transcription).
static RUNNING: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type, sqlx::Type)]
#[sqlx(type_name = "TEXT", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum VoiceState {
    Unknown,
    Proposed,
    Auto,
    Named,
    Ignored,
}

/// One voice of a meeting, as the Speakers list shows it.
#[derive(Debug, Clone, Serialize, Type)]
pub struct MeetingSpeaker {
    pub id: String,
    /// Speaker n, in order of first word.
    pub n: u32,
    pub person_id: Option<String>,
    pub person_name: Option<String>,
    /// The owner (recognised, or named "Me").
    pub owner: bool,
    pub state: VoiceState,
    pub score: Option<f64>,
    pub talk_ms: u32,
    pub lines: u32,
    /// What ▶ plays: the voice's longest turn (at most 8 s).
    pub sample_start_ms: u32,
    pub sample_end_ms: u32,
}

/// A meeting's voices, and whether they are being found now.
#[derive(Debug, Clone, Serialize, Type)]
pub struct MeetingSpeakers {
    pub voices: Vec<MeetingSpeaker>,
    pub running: bool,
}

/// Who a voice is, as the owner says.
#[derive(Debug, Clone, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Who {
    Person { id: String },
    /// A person not in People yet: added with this name.
    New { name: String },
    Owner,
    /// Not a person, or not worth naming: no label, not asked again.
    Ignore,
    /// "Someone else": not the person proposed; asked again as Speaker n.
    Unknown,
}

#[derive(sqlx::FromRow)]
struct Row {
    id: String,
    n: u32,
    person_id: Option<String>,
    person_name: Option<String>,
    owner: bool,
    state: VoiceState,
    score: Option<f64>,
    talk_ms: u32,
    turns_json: String,
    lines: u32,
}

fn turns_of(json: &str) -> Vec<(u32, u32)> {
    serde_json::from_str(json).unwrap_or_default()
}

pub fn running(meeting_id: &str) -> bool {
    RUNNING
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .contains(meeting_id)
}

/// Marks a meeting as being worked on until the guard drops; None when it already is.
pub struct Busy(String);

/// The meeting's voices for a change by the owner, or why not now.
fn busy(meeting_id: &str) -> Result<Busy> {
    Ok(Busy::take(meeting_id).ok_or_else(|| AppError::invalid("Finding who spoke in this meeting: try again when it's done"))?)
}

impl Busy {
    fn take(meeting_id: &str) -> Option<Self> {
        RUNNING
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(meeting_id.to_owned())
            .then(|| Self(meeting_id.to_owned()))
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        RUNNING
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.0);
    }
}

pub async fn list(pool: &SqlitePool, meeting_id: &str) -> Result<MeetingSpeakers> {
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT v.id, v.n, v.person_id, p.name AS person_name, v.owner, v.state, v.score, v.talk_ms, v.turns_json, \
         (SELECT count(*) FROM transcript_segment t WHERE t.speaker_id = v.id) AS lines \
         FROM meeting_speaker v LEFT JOIN person p ON p.id = v.person_id AND p.deleted_at IS NULL \
         WHERE v.meeting_id = ? ORDER BY v.n",
    )
    .bind(meeting_id)
    .fetch_all(pool)
    .await?;
    let voices = rows
        .into_iter()
        .map(|r| {
            let (start, end) = turns_of(&r.turns_json)
                .into_iter()
                .max_by_key(|(s, e)| e - s)
                .unwrap_or_default();
            MeetingSpeaker {
                id: r.id,
                n: r.n,
                person_id: r.person_id,
                person_name: r.person_name,
                owner: r.owner,
                state: r.state,
                score: r.score,
                talk_ms: r.talk_ms,
                lines: r.lines,
                sample_start_ms: start,
                sample_end_ms: end.min(start + SAMPLE_MS),
            }
        })
        .collect();
    Ok(MeetingSpeakers {
        voices,
        running: running(meeting_id),
    })
}

/// What a meeting's voices are found in: the call alone when the microphone and the call were
/// transcribed apart (the microphone is the owner), else the whole recording.
pub struct VoiceSource {
    pub path: PathBuf,
    pub call: bool,
}

/// The call's file when this discussion was transcribed apart and was a call (some lines are
/// the call's), else the recording.
pub fn source(
    audio_path: &Path,
    format: MeetingFormat,
    lines: Option<&[TranscriptSegment]>,
) -> VoiceSource {
    let folder = audio_path.parent().unwrap_or(Path::new(""));
    let a_call = lines.is_none_or(|l| l.iter().any(|s| s.speaker == Some(Speaker::Them)));
    match super::channel_file(folder, "call") {
        Some(call)
            if format == MeetingFormat::Discussion
                && super::channel_file(folder, "mic").is_some()
                && a_call =>
        {
            VoiceSource { path: call, call: true }
        }
        _ => VoiceSource {
            path: audio_path.to_path_buf(),
            call: false,
        },
    }
}

/// "Find who spoke" on a meeting that has a transcript (older meetings, a live session): finds
/// the voices, recognises them, labels the lines. Replaces the meeting's voices; the names the
/// owner gave carry over to the new voices that spoke in their turns.
/// `speakers`: how many people spoke, when the owner says so (else found by ear).
pub async fn find(app: &AppHandle, meeting_id: &str, speakers: Option<u32>) -> Result<MeetingSpeakers> {
    let pool = app.state::<Hub>().pool()?;
    let _busy = Busy::take(meeting_id)
        .ok_or_else(|| AppError::invalid("Already finding who spoke in this meeting"))?;
    find_now(app, &pool, meeting_id, speakers).await?;
    list(&pool, meeting_id).await
}

/// `find`'s work; the caller holds the meeting's `Busy`.
async fn find_now(app: &AppHandle, pool: &SqlitePool, meeting_id: &str, speakers: Option<u32>) -> Result<()> {
    let meeting = super::get(pool, meeting_id).await?;
    let audio_path = PathBuf::from(meeting.audio_path.clone().ok_or_else(|| {
        AppError::invalid("This meeting has no recording left to listen to")
    })?);
    let lines = super::transcript(pool, meeting_id).await?;
    if lines.is_empty() {
        bail!(AppError::invalid("Transcribe the meeting first"));
    }
    let from = source(&audio_path, meeting.format, Some(&lines));
    let known = remembered(app, pool, !from.call).await?;
    let voices = gateway::diarize_counted(app, pool, meeting_id, &from.path, &prints_of(&known), speakers).await?;
    // Deleted meanwhile (Delete waits for this, but a quit-and-reopen doesn't): nothing to save.
    super::get(pool, meeting_id).await?;
    settle(app, pool, meeting_id, &from, voices, &known).await?;
    if from.call {
        learn_owner(app, pool, meeting_id, &audio_path).await;
    }
    Ok(())
}

/// The transcription's part (D-093): voices found alongside Whisper are saved and recognised
/// once the lines are; a meeting that already has voices keeps them (and their names) and only
/// its new lines are labelled. The caller holds the meeting's `Busy` throughout. Never fails the
/// transcript: a problem is logged.
pub async fn after_transcript(
    app: &AppHandle,
    pool: &SqlitePool,
    meeting_id: &str,
    audio_path: &Path,
    found: Option<(VoiceSource, Result<Vec<Voice>>)>,
) {
    let outcome: Result<()> = async {
        let lines = super::transcript(pool, meeting_id).await?;
        let Some((from, voices)) = found else {
            return assign(pool, meeting_id).await;
        };
        let format = super::get(pool, meeting_id).await?.format;
        let room = source(audio_path, format, Some(&lines));
        let (voices, from) = if from.call && !room.call {
            // A meeting in a room after all (next to no call speech): the whole recording it is.
            let keep = prints_of(&remembered(app, pool, true).await?);
            let found = gateway::diarize(app, pool, meeting_id, &room.path, &keep).await?;
            (found, room)
        } else {
            (voices?, from)
        };
        let known = remembered(app, pool, !from.call).await?;
        let call = from.call;
        settle(app, pool, meeting_id, &from, voices, &known).await?;
        if call {
            learn_owner(app, pool, meeting_id, audio_path).await;
        }
        Ok(())
    }
    .await;
    if let Err(err) = outcome {
        tracing::warn!("who spoke in {meeting_id}: {err:#}");
    }
}

/// Whether this meeting's voices should be found along with its transcript: it has none of this
/// model yet (a re-transcription keeps the voices it has, and their names).
pub async fn wanted(pool: &SqlitePool, meeting_id: &str) -> bool {
    if running(meeting_id) {
        return false;
    }
    let (has,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM meeting_speaker WHERE meeting_id = ? AND model = ?)",
    )
    .bind(meeting_id)
    .bind(MODEL)
    .fetch_one(pool)
    .await
    .unwrap_or((true,));
    !has
}

/// Voices being found beside Whisper: dropped (a stopped or failed transcription), the work and
/// its helper stop.
pub struct VoicesJob(pub tauri::async_runtime::JoinHandle<Result<Vec<Voice>>>);

impl Drop for VoicesJob {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Starts finding the voices of `from` while Whisper works; the result is collected after.
/// None when the meeting's voices are being found already. The caller keeps the `Busy` until
/// `after_transcript` is done.
pub fn start_alongside(
    app: &AppHandle,
    pool: &SqlitePool,
    meeting_id: &str,
    from: &VoiceSource,
) -> Option<(Busy, VoicesJob)> {
    let busy = Busy::take(meeting_id)?;
    let (app, pool, id) = (app.clone(), pool.clone(), meeting_id.to_owned());
    let (path, call) = (from.path.clone(), from.call);
    let job = tauri::async_runtime::spawn(async move {
        let known = remembered(&app, &pool, !call).await?;
        gateway::diarize(&app, &pool, &id, &path, &prints_of(&known)).await
    });
    Some((busy, VoicesJob(job)))
}

/// The voices become the meeting's Speaker 1, 2…, each recognised when it can be, then every
/// line gets its voice. `call`: the voices are the call's (the owner is on the microphone).
/// Found again (another model, "Find who spoke again", the pass after a live session), a new voice
/// that spoke mostly in the turns of an old one keeps what the owner said of it (named, set aside)
/// — and its print is remembered anew — or, failing a recognition now, what was recognised then.
async fn save(
    pool: &SqlitePool,
    meeting_id: &str,
    voices: &[Voice],
    known: &[(Option<String>, Vec<f32>)],
    owner: Option<(usize, f32)>,
    platform: &[Option<String>],
) -> Result<()> {
    if voices.is_empty() {
        // Nothing heard (a silent call channel): what the meeting had stays, names and all.
        return Ok(());
    }
    let old: Vec<OldVoice> = sqlx::query_as(
        "SELECT turns_json, person_id, owner, state, score FROM meeting_speaker \
         WHERE meeting_id = ? AND state IN ('named', 'ignored', 'auto')",
    )
    .bind(meeting_id)
    .fetch_all(pool)
    .await?;
    let old_turns: Vec<Vec<(u32, u32)>> = old.iter().map(|o| turns_of(&o.0)).collect();
    let carried: Vec<Option<&OldVoice>> = carry(voices, &old_turns)
        .into_iter()
        .map(|k| k.map(|k| &old[k]))
        .collect();
    let said = |c: &Option<&OldVoice>| {
        c.is_some_and(|o| matches!(o.3, VoiceState::Named | VoiceState::Ignored))
    };
    // Who the owner named is no one else's here.
    let named: Vec<Option<String>> = carried
        .iter()
        .flatten()
        .filter(|o| o.3 == VoiceState::Named)
        .map(|o| if o.2 { None } else { o.1.clone() })
        .collect();
    // The owner's voice claimed from their turns (`claim`) is theirs and no other voice is —
    // unless the owner already said who it is, or named another voice theirs.
    let owner = owner.filter(|(k, _)| !said(&carried[*k]) && !named.contains(&None));
    // A voice the meeting's platform showed speaking under a name is that person — Some(None):
    // the owner, unless their voice was claimed already (D-096).
    let shown = |k: usize| -> Option<Option<String>> {
        let person = platform.get(k).cloned().flatten()?;
        let who = (person != OWNER).then_some(person);
        (!said(&carried[k])
            && owner.is_none_or(|(o, _)| o != k)
            && !(who.is_none() && owner.is_some())
            && !named.contains(&who))
        .then_some(who)
    };
    let shown_people: Vec<Option<String>> = (0..voices.len()).filter_map(shown).collect();
    let known: Vec<(Option<String>, Vec<f32>)> = known
        .iter()
        .filter(|(p, _)| {
            !named.contains(p) && !shown_people.contains(p) && !(owner.is_some() && p.is_none())
        })
        .cloned()
        .collect();
    let open: Vec<usize> = (0..voices.len())
        .filter(|k| !said(&carried[*k]) && owner.is_none_or(|(o, _)| o != *k) && shown(*k).is_none())
        .collect();
    let prints: Vec<&[f32]> = open.iter().map(|k| voices[*k].print.as_slice()).collect();
    let mut who = vec![None; voices.len()];
    for (k, w) in open.iter().zip(recognise(&prints, &known)) {
        who[*k] = w;
    }
    if let Some((k, score)) = owner {
        who[k] = Some((None, score, true));
    }
    // Who is someone's here already: what was recognised then can't give them a second voice.
    let mut taken: Vec<Option<String>> = named.clone();
    for w in who.iter().flatten() {
        taken.push(w.0.clone());
    }
    taken.extend(shown_people);
    // Lines the owner gave a voice by hand follow it to the new voice that took over its turns.
    let before: Vec<(String, String)> =
        sqlx::query_as("SELECT id, turns_json FROM meeting_speaker WHERE meeting_id = ?")
            .bind(meeting_id)
            .fetch_all(pool)
            .await?;
    let followed = carry(voices, &before.iter().map(|(_, t)| turns_of(t)).collect::<Vec<_>>());
    let fixed: Vec<(u32, Option<String>)> = sqlx::query_as(
        "SELECT seq, speaker_id FROM transcript_segment WHERE meeting_id = ? AND speaker_fixed = 1",
    )
    .bind(meeting_id)
    .fetch_all(pool)
    .await?;
    let ids: Vec<String> = voices.iter().map(|_| super::new_id()).collect();
    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM meeting_speaker WHERE meeting_id = ?")
        .bind(meeting_id)
        .execute(&mut *tx)
        .await?;
    for (k, (voice, who)) in voices.iter().zip(who).enumerate() {
        let then = carried[k].filter(|o| {
            o.3 != VoiceState::Auto || !taken.contains(&if o.2 { None } else { o.1.clone() })
        });
        let (person, owner, state, score) = match (who, then) {
            (_, Some(o)) if said(&carried[k]) => (o.1.clone(), o.2, o.3, None),
            // Named by the platform: recognised, with no voice score.
            _ if shown(k).is_some() => {
                let who = shown(k).flatten();
                let owner = who.is_none();
                (who, owner, VoiceState::Auto, None)
            }
            (Some((Some(person), score, auto)), _) => (
                Some(person),
                false,
                if auto { VoiceState::Auto } else { VoiceState::Proposed },
                Some(score),
            ),
            // The owner only when sure: a guess at the owner would make others' words theirs.
            (Some((None, score, true)), _) => (None, true, VoiceState::Auto, Some(score)),
            (_, Some(o)) => (o.1.clone(), o.2, VoiceState::Auto, o.4.map(|s| s as f32)),
            _ => (None, false, VoiceState::Unknown, None),
        };
        sqlx::query(
            "INSERT INTO meeting_speaker (id, meeting_id, n, person_id, owner, state, score, print, model, turns_json, talk_ms) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&ids[k])
        .bind(meeting_id)
        .bind(k as u32 + 1)
        .bind(&person)
        .bind(owner)
        .bind(state)
        .bind(score)
        .bind(gateway::to_blob(&voice.print))
        .bind(MODEL)
        .bind(serde_json::to_string(&voice.turns)?)
        .bind(voice.talk_ms)
        .execute(&mut *tx)
        .await?;
        if state == VoiceState::Named && (owner || person.is_some()) {
            remember(&mut tx, person.as_deref(), meeting_id, &voice.print, voice.talk_ms).await?;
        }
    }
    for (seq, old) in fixed {
        let new = old
            .as_ref()
            .and_then(|o| before.iter().position(|(id, _)| id == o))
            .and_then(|j| followed.iter().position(|k| *k == Some(j)))
            .map(|k| ids[k].as_str());
        // "No one known" stays so; a voice not found again lets the line be labelled like the rest.
        sqlx::query("UPDATE transcript_segment SET speaker_id = ?, speaker_fixed = ? WHERE meeting_id = ? AND seq = ?")
            .bind(new)
            .bind(old.is_none() || new.is_some())
            .bind(meeting_id)
            .bind(seq)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    assign(pool, meeting_id).await
}

/// A voice as it was before its meeting's voices were found again: turns, person, owner, state,
/// score.
type OldVoice = (String, Option<String>, bool, VoiceState, Option<f64>);

/// For each voice, the old voice its turns mostly fall in (at least half its talk): the largest
/// shares first, each old voice to one new voice (one name, one voice).
fn carry(voices: &[Voice], old: &[Vec<(u32, u32)>]) -> Vec<Option<usize>> {
    let mut pairs: Vec<(usize, usize, u32)> = voices
        .iter()
        .enumerate()
        .flat_map(|(k, v)| {
            old.iter().enumerate().filter_map(move |(j, o)| {
                let ms = overlap(&v.turns, o);
                (ms > 0 && u64::from(ms) * 2 >= u64::from(v.talk_ms)).then_some((k, j, ms))
            })
        })
        .collect();
    pairs.sort_by_key(|p| std::cmp::Reverse(p.2));
    let mut out = vec![None; voices.len()];
    let mut given = vec![false; old.len()];
    for (k, j, _) in pairs {
        if out[k].is_none() && !given[j] {
            out[k] = Some(j);
            given[j] = true;
        }
    }
    out
}

fn overlap(a: &[(u32, u32)], b: &[(u32, u32)]) -> u32 {
    a.iter()
        .flat_map(|&(s, e)| b.iter().map(move |&(t, u)| e.min(u).saturating_sub(s.max(t))))
        .sum()
}

/// Every remembered voice: (person, print); person None = the owner — their recorded voice
/// (D-095) and what meetings taught — left out when `owner` is false (the owner can't be on the
/// call).
async fn remembered(
    app: &AppHandle,
    pool: &SqlitePool,
    owner: bool,
) -> Result<Vec<(Option<String>, Vec<f32>)>> {
    let mut known = remembered_in(pool, owner).await?;
    if owner {
        known.extend(owner_voice::prints(app).await.into_iter().map(|p| (None, p)));
    }
    Ok(known)
}

/// `remembered` without the owner's recorded voice (it lives with the app, not the library).
async fn remembered_in(pool: &SqlitePool, owner: bool) -> Result<Vec<(Option<String>, Vec<f32>)>> {
    let rows: Vec<(Option<String>, Vec<u8>)> = sqlx::query_as(
        "SELECT person_id, print FROM voice_print \
         WHERE model = ? AND (person_id IS NULL AND ? OR person_id IN (SELECT id FROM person WHERE deleted_at IS NULL))",
    )
    .bind(MODEL)
    .bind(owner)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|(p, b)| (p, gateway::from_blob(&b))).collect())
}

fn prints_of(known: &[(Option<String>, Vec<f32>)]) -> Vec<Vec<f32>> {
    known.iter().map(|(_, p)| p.clone()).collect()
}

/// Saves the voices found in `from` — in a room, after the owner's turns are claimed (D-095).
async fn settle(
    app: &AppHandle,
    pool: &SqlitePool,
    meeting_id: &str,
    from: &VoiceSource,
    voices: Vec<Voice>,
    known: &[(Option<String>, Vec<f32>)],
) -> Result<()> {
    let owner: Vec<&[f32]> = known
        .iter()
        .filter(|(p, _)| p.is_none())
        .map(|(_, v)| v.as_slice())
        .collect();
    let (voices, claimed) = if from.call || owner.is_empty() || voices.is_empty() {
        (voices, None)
    } else {
        let turns: Vec<(usize, (u32, u32))> = voices
            .iter()
            .enumerate()
            .flat_map(|(k, v)| {
                v.turns
                    .iter()
                    .filter(|(s, e)| e.saturating_sub(*s) >= TURN_MIN_MS)
                    .map(move |t| (k, *t))
            })
            .collect();
        let spans: Vec<(u32, u32)> = turns
            .iter()
            .map(|(_, (s, e))| (*s, (*e).min(s + TURN_PIECE_MS)))
            .collect();
        let others: Vec<&[f32]> = known
            .iter()
            .filter(|(p, _)| p.is_some())
            .map(|(_, v)| v.as_slice())
            .collect();
        match gateway::prints(app, pool, meeting_id, &from.path, &spans).await {
            Ok(prints) => claim(voices, &turns, &prints, &owner, &others),
            Err(err) => {
                // The voices as found are still worth saving.
                tracing::warn!("couldn't look for the owner's turns in {meeting_id}: {err:#}");
                (voices, None)
            }
        }
    };
    let platform = match from.path.parent().and_then(Report::read) {
        Some(report) if !report.spoken.is_empty() => {
            shown_people(app, pool, &voices, &report, claimed.map(|(k, _)| k)).await
        }
        _ => Vec::new(),
    };
    save(pool, meeting_id, &voices, known, claimed, &platform).await
}

/// People's id for the owner (`people::with_owner`): a voice the platform showed as them.
const OWNER: &str = "owner";

/// Who the meeting's platform showed speaking in each voice's turns (D-096), as People: the owner
/// (`OWNER`) when it's their name, else each name found in People (name or alias), or added
/// there. The voice already claimed as the owner's (`theirs`) is left out.
async fn shown_people(
    app: &AppHandle,
    pool: &SqlitePool,
    voices: &[Voice],
    report: &Report,
    theirs: Option<usize>,
) -> Vec<Option<String>> {
    let owner = crate::kernel::profile::get(&app.state::<Hub>())
        .await
        .map(|p| p.name)
        .unwrap_or_default();
    let names = platform_names(voices, &report.spoken);
    let Ok(mut everyone) = people::list(pool).await else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(voices.len());
    let mut owner_given = false;
    for (k, name) in names.into_iter().enumerate() {
        let Some(name) = name.filter(|_| Some(k) != theirs) else {
            out.push(None);
            continue;
        };
        // The owner, as the meeting shows them (the notetaker hears them as one of the call).
        if same_name(&name, &owner) {
            // One voice is theirs (two spellings of their name are still them).
            out.push((!owner_given).then(|| OWNER.into()));
            owner_given = true;
            continue;
        }
        let found = people::find(&everyone, &name).or_else(|| {
            everyone
                .iter()
                .find(|p| same_name(&p.name, &name) || p.aliases.iter().any(|a| same_name(a, &name)))
        });
        let id = match found {
            Some(p) => Some(p.id.clone()),
            None => match people::save(
                pool,
                PersonInput {
                    id: None,
                    name: name.clone(),
                    title: String::new(),
                    organisation: String::new(),
                    aliases: Vec::new(),
                },
            )
            .await
            {
                Ok(person) => {
                    let id = person.id.clone();
                    everyone.push(person);
                    Some(id)
                }
                Err(err) => {
                    tracing::warn!("couldn't add {name} from the meeting to People: {err:#}");
                    None
                }
            },
        };
        out.push(id);
    }
    out
}

/// The same name however a meeting's app writes it — Teams shows Phạm Việt Khoa as
/// "Khoa, Pham Viet": the same words, in any order, accents and punctuation aside.
fn same_name(a: &str, b: &str) -> bool {
    let (mut a, mut b) = (people::words(a), people::words(b));
    a.sort_unstable();
    b.sort_unstable();
    !a.is_empty() && a == b
}

/// Each voice's name as the platform showed it speaking: the name whose turns cover most of the
/// voice's — at least a third of its talk, and half again the next name's — each name to one
/// voice, the largest shares first.
fn platform_names(voices: &[Voice], spoken: &[Spoken]) -> Vec<Option<String>> {
    let mut names: Vec<&str> = spoken.iter().map(|s| s.name.as_str()).collect();
    names.sort_unstable();
    names.dedup();
    let mut pairs: Vec<(usize, &str, u32)> = Vec::new();
    for (k, voice) in voices.iter().enumerate() {
        let mut shares: Vec<(&str, u32)> = names
            .iter()
            .map(|n| {
                // One stretch per moment: a caption and a speaking mark of the same words count once.
                let mut theirs: Vec<(u32, u32)> = spoken
                    .iter()
                    .filter(|s| s.name == *n)
                    .map(|s| (s.start_ms, s.end_ms))
                    .collect();
                theirs.sort_unstable();
                let mut merged: Vec<(u32, u32)> = Vec::new();
                for (s, e) in theirs {
                    match merged.last_mut() {
                        Some(last) if s <= last.1 => last.1 = last.1.max(e),
                        _ => merged.push((s, e)),
                    }
                }
                (*n, overlap(&voice.turns, &merged))
            })
            .filter(|(_, ms)| *ms > 0)
            .collect();
        shares.sort_by_key(|(_, ms)| std::cmp::Reverse(*ms));
        if let Some(&(name, ms)) = shares.first() {
            let next = shares.get(1).map_or(0, |s| s.1);
            if u64::from(ms) * 3 >= u64::from(voice.talk_ms) && u64::from(ms) * 2 >= u64::from(next) * 3 {
                pairs.push((k, name, ms));
            }
        }
    }
    pairs.sort_by_key(|p| std::cmp::Reverse(p.2));
    let mut out = vec![None; voices.len()];
    let mut given: Vec<&str> = Vec::new();
    for (k, name, _) in pairs {
        if out[k].is_none() && !given.contains(&name) {
            out[k] = Some(name.to_owned());
            given.push(name);
        }
    }
    out
}

/// A turn at least this alike to the owner's voice — and more like it than like its own voice —
/// is the owner's (D-095; measured: the owner's turns 0.58–0.83 to their recorded voice, 242
/// turns of others ≤ 0.31).
const OWNER_TURN: f32 = 0.5;
/// Turns shorter than this aren't printed: too little to tell.
const TURN_MIN_MS: u32 = 1_000;
/// A turn's print is of its first 10 s (what the voice model hears at once).
const TURN_PIECE_MS: u32 = 10_000;

/// The owner's turns, taken from the voices they were folded into (a clustering sweeps a voice
/// that says little into someone else's): each turn whose print (`prints`, in step with `turns`:
/// (voice, turn)) sounds like `owner` goes to the owner's voice — the voice recognised as theirs,
/// or a new one. Returns the voices (in order of first word) and the owner's voice with how alike
/// it is to their voice; None when no voice or turn is theirs.
fn claim(
    voices: Vec<Voice>,
    turns: &[(usize, (u32, u32))],
    prints: &[Vec<f32>],
    owner: &[&[f32]],
    others: &[&[f32]],
) -> (Vec<Voice>, Option<(usize, f32)>) {
    let best = |p: &[f32], of: &[&[f32]]| {
        of.iter()
            .map(|o| gateway::cosine(p, o))
            .fold(f32::MIN, f32::max)
    };
    let like = |p: &[f32]| best(p, owner);
    // Recognised as the owner's as `recognise` would: alike enough, and clear of everyone else.
    let theirs = voices
        .iter()
        .enumerate()
        .map(|(k, v)| (k, like(&v.print)))
        .filter(|(k, s)| *s >= AUTO && *s - best(&voices[*k].print, others) >= MARGIN)
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(k, _)| k);
    let claimed: Vec<(usize, (u32, u32), &[f32])> = turns
        .iter()
        .zip(prints)
        .filter(|((k, _), p)| Some(*k) != theirs && !p.is_empty())
        .filter(|((k, _), p)| {
            let o = like(p);
            o >= OWNER_TURN && o > gateway::cosine(p, &voices[*k].print)
        })
        .map(|((k, t), p)| (*k, *t, p.as_slice()))
        .collect();
    if claimed.is_empty() {
        let theirs = theirs.map(|k| (k, like(&voices[k].print)));
        return (voices, theirs);
    }
    let mut tagged: Vec<(bool, Voice)> = voices
        .into_iter()
        .enumerate()
        .map(|(k, v)| (Some(k) == theirs, v))
        .collect();
    for (k, turn, _) in &claimed {
        tagged[*k].1.turns.retain(|t| t != turn);
    }
    let moved: Vec<(u32, u32)> = claimed.iter().map(|c| c.1).collect();
    match tagged.iter_mut().find(|(owner, _)| *owner) {
        Some((_, voice)) => voice.turns.extend(moved),
        None => {
            let dim = claimed[0].2.len();
            let mut sum = vec![0f32; dim];
            for (_, (s, e), p) in claimed.iter().filter(|c| c.2.len() == dim) {
                sum.iter_mut().zip(*p).for_each(|(x, y)| *x += y * (e - s) as f32);
            }
            let norm = sum.iter().map(|x| x * x).sum::<f32>().sqrt().max(f32::MIN_POSITIVE);
            tagged.push((
                true,
                Voice {
                    turns: moved,
                    print: sum.iter().map(|x| x / norm).collect(),
                    talk_ms: 0,
                },
            ));
        }
    }
    let mut voices: Vec<(bool, Voice)> = tagged
        .into_iter()
        .filter(|(_, v)| !v.turns.is_empty())
        .map(|(owner, mut v)| {
            v.turns.sort_unstable();
            v.talk_ms = v.turns.iter().map(|(s, e)| e.saturating_sub(*s)).sum();
            (owner, v)
        })
        .collect();
    voices.sort_by_key(|(_, v)| v.turns.first().map_or(u32::MAX, |t| t.0));
    let k = voices.iter().position(|(owner, _)| *owner);
    let score = k.map(|k| like(&voices[k].1.print));
    let voices: Vec<Voice> = voices.into_iter().map(|(_, v)| v).collect();
    (voices, k.zip(score))
}

/// Who each voice is: (person — None for the owner —, score, recognised?) when someone is close
/// enough. Best pairs first, each person once a meeting (two alike voices can't both be Owen);
/// recognised only at `AUTO` and `MARGIN` clear of the voice's next-best person.
fn recognise(
    voices: &[&[f32]],
    known: &[(Option<String>, Vec<f32>)],
) -> Vec<Option<(Option<String>, f32, bool)>> {
    let mut people: Vec<&Option<String>> = Vec::new();
    for (p, _) in known {
        if !people.contains(&p) {
            people.push(p);
        }
    }
    // A person's score for a voice: their closest print.
    let score = |v: &[f32], p: &Option<String>| {
        known
            .iter()
            .filter(|(q, _)| q == p)
            .map(|(_, print)| gateway::cosine(v, print))
            .fold(f32::MIN, f32::max)
    };
    let table: Vec<Vec<f32>> = voices
        .iter()
        .map(|v| people.iter().map(|p| score(v, p)).collect())
        .collect();
    let mut pairs: Vec<(usize, usize, f32)> = table
        .iter()
        .enumerate()
        .flat_map(|(v, row)| row.iter().enumerate().map(move |(p, s)| (v, p, *s)))
        .filter(|(.., s)| *s >= PROPOSE)
        .collect();
    pairs.sort_by(|a, b| b.2.total_cmp(&a.2));
    let mut out = vec![None; voices.len()];
    let mut taken = vec![false; people.len()];
    for (v, p, s) in pairs {
        if out[v].is_some() || taken[p] {
            continue;
        }
        taken[p] = true;
        let next = table[v]
            .iter()
            .enumerate()
            .filter(|(q, _)| *q != p)
            .map(|(_, s)| *s)
            .fold(f32::MIN, f32::max);
        out[v] = Some((people[p].clone(), s, s >= AUTO && s - next >= MARGIN));
    }
    out
}

/// Each line's voice: the one that spoke longest during it. When the voices are the call's, the
/// owner's microphone lines keep no voice (they are the owner's already).
pub async fn assign(pool: &SqlitePool, meeting_id: &str) -> Result<()> {
    // The voices just saved name who was there (D-097).
    if let Err(err) = crate::modules::meeting_people::refresh(pool, meeting_id).await {
        tracing::warn!("couldn't note who is in meeting {meeting_id}: {err:#}");
    }
    let voices: Vec<(String, String)> =
        sqlx::query_as("SELECT id, turns_json FROM meeting_speaker WHERE meeting_id = ?")
            .bind(meeting_id)
            .fetch_all(pool)
            .await?;
    if voices.is_empty() {
        return Ok(());
    }
    let turns: Vec<Vec<(u32, u32)>> = voices.iter().map(|(_, t)| turns_of(t)).collect();
    let lines: Vec<(u32, u32, u32, Option<Speaker>)> = sqlx::query_as(
        "SELECT seq, start_ms, end_ms, speaker FROM transcript_segment WHERE meeting_id = ?",
    )
    .bind(meeting_id)
    .fetch_all(pool)
    .await?;
    let call = lines.iter().any(|l| l.3 == Some(Speaker::Them));
    // Lines the owner gave a voice by hand keep it.
    let fixed: Vec<(u32,)> =
        sqlx::query_as("SELECT seq FROM transcript_segment WHERE meeting_id = ? AND speaker_fixed = 1")
            .bind(meeting_id)
            .fetch_all(pool)
            .await?;
    let lines = lines.into_iter().filter(|l| !fixed.contains(&(l.0,)));
    let mut tx = pool.begin().await?;
    for (seq, start, end, speaker) in lines {
        let voice = if call && speaker == Some(Speaker::You) {
            None
        } else {
            voice_of(start, end, &turns).map(|k| voices[k].0.as_str())
        };
        sqlx::query("UPDATE transcript_segment SET speaker_id = ? WHERE meeting_id = ? AND seq = ?")
            .bind(voice)
            .bind(meeting_id)
            .bind(seq)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// The voice that spoke longest between `start` and `end` (ms); None when none spoke then.
fn voice_of(start: u32, end: u32, voices: &[Vec<(u32, u32)>]) -> Option<usize> {
    voices
        .iter()
        .map(|turns| {
            turns
                .iter()
                .map(|&(s, e)| e.min(end).saturating_sub(s.max(start)))
                .sum::<u32>()
        })
        .enumerate()
        .filter(|(_, overlap)| *overlap > 0)
        .max_by_key(|(_, overlap)| *overlap)
        .map(|(k, _)| k)
}

/// The owner's voice, learned from the microphone of a call (their lines there).
async fn learn_owner(app: &AppHandle, pool: &SqlitePool, meeting_id: &str, audio_path: &Path) {
    let outcome: Result<()> = async {
        let folder = audio_path.parent().unwrap_or(Path::new(""));
        let mic = super::channel_file(folder, "mic").context("no microphone file")?;
        // The microphone's own lines (the stored channel, not a voice read as the owner's).
        let ranges: Vec<(u32, u32)> = sqlx::query_as(
            "SELECT start_ms, end_ms FROM transcript_segment \
             WHERE meeting_id = ? AND speaker = 'you' AND end_ms > start_ms",
        )
        .bind(meeting_id)
        .fetch_all(pool)
        .await?;
        if ranges.is_empty() {
            return Ok(());
        }
        let talk: u32 = ranges.iter().map(|(s, e)| e - s).sum();
        if let Some(print) = gateway::print_of(app, pool, meeting_id, &mic, ranges).await? {
            let mut tx = pool.begin().await?;
            remember(&mut tx, None, meeting_id, &print, talk).await?;
            tx.commit().await?;
        }
        Ok(())
    }
    .await;
    if let Err(err) = outcome {
        tracing::warn!("could not learn the owner's voice from {meeting_id}: {err:#}");
    }
}

/// Prints of `person` (None = the owner) this meeting taught that sound like `print` — the same
/// voice, found again or renamed — go.
async fn forget_like(
    tx: &mut sqlx::SqliteConnection,
    person: Option<&str>,
    meeting_id: &str,
    print: &[f32],
) -> Result<()> {
    let rows: Vec<(String, Vec<u8>)> =
        sqlx::query_as("SELECT id, print FROM voice_print WHERE meeting_id = ? AND person_id IS ?")
            .bind(meeting_id)
            .bind(person)
            .fetch_all(&mut *tx)
            .await?;
    for (id, other) in rows {
        if gateway::cosine(print, &gateway::from_blob(&other)) >= SAME_VOICE {
            sqlx::query("DELETE FROM voice_print WHERE id = ?")
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
    }
    Ok(())
}

/// Keeps `print` as `person`'s (None = the owner) from this meeting — replacing an earlier one
/// of the same voice from it — and only their newest `PRINTS_KEPT`.
async fn remember(
    tx: &mut sqlx::SqliteConnection,
    person: Option<&str>,
    meeting_id: &str,
    print: &[f32],
    talk_ms: u32,
) -> Result<()> {
    forget_like(tx, person, meeting_id, print).await?;
    sqlx::query(
        "INSERT INTO voice_print (id, person_id, meeting_id, model, print, talk_ms) VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(super::new_id())
    .bind(person)
    .bind(meeting_id)
    .bind(MODEL)
    .bind(gateway::to_blob(print))
    .bind(talk_ms)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "DELETE FROM voice_print WHERE person_id IS ?1 AND model = ?2 AND id NOT IN \
         (SELECT id FROM voice_print WHERE person_id IS ?1 AND model = ?2 ORDER BY created_at DESC, id DESC LIMIT ?3)",
    )
    .bind(person)
    .bind(MODEL)
    .bind(PRINTS_KEPT)
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// A voice as it stands: n, person, owner, print, talk, the person's name, its state, when it got
/// its number.
type VoiceNow = (u32, Option<String>, bool, Vec<u8>, u32, Option<String>, VoiceState, String);

/// The owner says who a voice is. Naming (a person, a new person, "Me") or confirming remembers
/// the voice for the next meetings; "Someone else" and "Ignore" forget what this meeting taught.
pub async fn name(
    app: &AppHandle,
    meeting_id: &str,
    speaker_id: &str,
    who: Who,
) -> Result<MeetingSpeakers> {
    let pool = app.state::<Hub>().pool()?;
    let _busy = busy(meeting_id)?;
    let row: Option<VoiceNow> = sqlx::query_as(
        "SELECT v.n, v.person_id, v.owner, v.print, v.talk_ms, p.name, v.state, v.created_at FROM meeting_speaker v \
         LEFT JOIN person p ON p.id = v.person_id WHERE v.id = ? AND v.meeting_id = ?",
    )
    .bind(speaker_id)
    .bind(meeting_id)
    .fetch_optional(&pool)
    .await?;
    let Some((n, was_person, was_owner, print, talk_ms, was_name, was_state, since)) = row else {
        bail!(AppError::not_found("That voice is no longer in this meeting"));
    };
    let owner_name = crate::kernel::profile::owner(&app.state::<Hub>(), Some(meeting_id))
        .await?
        .map(|o| o.name);
    let (person, owner, state) = match who {
        Who::Person { id } => {
            let (there,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM person WHERE id = ? AND deleted_at IS NULL)",
            )
            .bind(&id)
            .fetch_one(&pool)
            .await?;
            if !there {
                bail!(AppError::not_found("That person is no longer in People"));
            }
            (Some(id), false, VoiceState::Named)
        }
        // Typing one's own name is "It's me".
        Who::New { name }
            if owner_name
                .as_deref()
                .is_some_and(|o| people::fold(o) == people::fold(&name)) =>
        {
            (None, true, VoiceState::Named)
        }
        Who::New { name } => {
            let name = name.trim();
            if name.is_empty() {
                bail!(AppError::invalid("Type a name"));
            }
            let id = match people::find(&people::list(&pool).await?, name) {
                Some(p) if p.id != "owner" => p.id.clone(),
                _ => {
                    people::save(
                        &pool,
                        PersonInput {
                            id: None,
                            name: name.to_owned(),
                            title: String::new(),
                            organisation: String::new(),
                            aliases: Vec::new(),
                        },
                    )
                    .await?
                    .id
                }
            };
            (Some(id), false, VoiceState::Named)
        }
        Who::Owner => (None, true, VoiceState::Named),
        Who::Ignore => (None, false, VoiceState::Ignored),
        Who::Unknown => (None, false, VoiceState::Unknown),
    };
    // What this meeting taught about the old name goes, whatever the new one is; all in one go.
    let print = gateway::from_blob(&print);
    let mut tx = pool.begin().await?;
    if was_owner || was_person.is_some() {
        let old = if was_owner { None } else { was_person.as_deref() };
        forget_like(&mut tx, old, meeting_id, &print).await?;
    }
    sqlx::query(
        "UPDATE meeting_speaker SET person_id = ?, owner = ?, state = ?, \
         updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?",
    )
    .bind(&person)
    .bind(owner)
    .bind(state)
    .bind(speaker_id)
    .execute(&mut *tx)
    .await?;
    if state == VoiceState::Named {
        remember(&mut tx, person.as_deref(), meeting_id, &print, talk_ms).await?;
    }
    tx.commit().await?;
    let label = |owner: bool, name: Option<String>| {
        if owner {
            owner_name.clone().unwrap_or_else(|| "Owner".into())
        } else {
            name.unwrap_or_else(|| format!("Speaker {n}"))
        }
    };
    let new_name = match &person {
        Some(id) => sqlx::query_as::<_, (String,)>("SELECT name FROM person WHERE id = ?")
            .bind(id)
            .fetch_optional(&pool)
            .await?
            .map(|(n,)| n),
        None => None,
    };
    feedback::record(
        &pool,
        Feedback {
            meeting_id: Some(meeting_id),
            source: Source::Transcript,
            kind: Kind::SpeakerNamed,
            before: &label(was_owner, was_name),
            after: &match state {
                VoiceState::Ignored => "(ignored)".to_owned(),
                VoiceState::Unknown => format!("Speaker {n}"),
                _ => label(owner, new_name.clone()),
            },
            context: serde_json::json!({ "speaker": n }),
        },
    )
    .await;
    // The summary wrote "Speaker n" for a voice no one knew: it says the name now (D-109).
    if matches!(was_state, VoiceState::Unknown | VoiceState::Proposed) && state == VoiceState::Named {
        let to = label(owner, new_name.clone());
        if let Err(err) = relabel(&pool, meeting_id, &format!("Speaker {n}"), &to, &since).await {
            tracing::warn!("couldn't put the new name in the summary of {meeting_id}: {err:#}");
        }
    }
    // Who is in the meeting follows the names of its voices (D-097).
    if let Err(err) = crate::modules::meeting_people::refresh(&pool, meeting_id).await {
        tracing::warn!("couldn't note who is in meeting {meeting_id}: {err:#}");
    }
    names_settled(app, meeting_id).await;
    list(&pool, meeting_id).await
}

/// One line said by another of the meeting's voices (None: by no one known). Kept when the voices
/// are found again (it follows its voice); a new transcription starts from new lines.
pub async fn set_line(
    pool: &SqlitePool,
    meeting_id: &str,
    seq: u32,
    speaker_id: Option<&str>,
) -> Result<()> {
    let _busy = busy(meeting_id)?;
    if let Some(id) = speaker_id {
        let (ok,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM meeting_speaker WHERE id = ? AND meeting_id = ?)",
        )
        .bind(id)
        .bind(meeting_id)
        .fetch_one(pool)
        .await?;
        if !ok {
            bail!(AppError::not_found("That voice is no longer in this meeting"));
        }
    }
    let done = sqlx::query(
        "UPDATE transcript_segment SET speaker_id = ?, speaker_fixed = 1 WHERE meeting_id = ? AND seq = ?",
    )
    .bind(speaker_id)
    .bind(meeting_id)
    .bind(seq)
    .execute(pool)
    .await?;
    if done.rows_affected() == 0 {
        bail!(AppError::not_found("That line is no longer in the transcript"));
    }
    Ok(())
}

/// A line said by someone the meeting has no voice for yet: a new voice, from this line alone.
pub async fn new_for_line(app: &AppHandle, meeting_id: &str, seq: u32) -> Result<MeetingSpeakers> {
    let pool = app.state::<Hub>().pool()?;
    let _busy = busy(meeting_id)?;
    let meeting = super::get(&pool, meeting_id).await?;
    let audio = PathBuf::from(
        meeting.audio_path.clone().ok_or_else(|| AppError::invalid("This meeting has no recording left to listen to"))?,
    );
    let lines = super::transcript(&pool, meeting_id).await?;
    let Some(line) = lines.iter().find(|l| l.seq == seq) else {
        bail!(AppError::not_found("That line is no longer in the transcript"));
    };
    let (start, end) = (line.start_ms, line.end_ms);
    // The voices of a call are the call's: the microphone's lines are the owner's.
    let from = source(&audio, meeting.format, Some(&lines));
    if from.call && line.speaker == Some(Speaker::You) {
        bail!(AppError::invalid("This line came from your microphone: it's yours"));
    }
    let print = gateway::print_of(app, &pool, meeting_id, &from.path, vec![(start, end)])
        .await?
        .ok_or_else(|| AppError::invalid("This line is too short to tell a voice by"))?;
    let (next,): (u32,) = sqlx::query_as("SELECT coalesce(max(n), 0) + 1 FROM meeting_speaker WHERE meeting_id = ?")
        .bind(meeting_id)
        .fetch_one(&pool)
        .await?;
    let id = super::new_id();
    let mut tx = pool.begin().await?;
    sqlx::query(
        "INSERT INTO meeting_speaker (id, meeting_id, n, state, print, model, turns_json, talk_ms) \
         VALUES (?, ?, ?, 'unknown', ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(meeting_id)
    .bind(next)
    .bind(gateway::to_blob(&print))
    .bind(MODEL)
    .bind(serde_json::to_string(&[(start, end)])?)
    .bind(end.saturating_sub(start))
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE transcript_segment SET speaker_id = ?, speaker_fixed = 1 WHERE meeting_id = ? AND seq = ?")
        .bind(&id)
        .bind(meeting_id)
        .bind(seq)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    list(&pool, meeting_id).await
}

/// A voice as a merge reads it: id, n, person, owner, print, turns, talk, state, when it got its
/// number.
type MergeRow = (String, u32, Option<String>, bool, Vec<u8>, String, u32, VoiceState, String);

/// Several voices are one person (Meetily's Merge): the others' lines, turns and talk join
/// `keep`'s and they go, with what this meeting taught about them. A summary that calls one of
/// them "Speaker n" then says `keep`'s name.
pub async fn merge(app: &AppHandle, meeting_id: &str, keep: &str, others: &[String]) -> Result<MeetingSpeakers> {
    let pool = app.state::<Hub>().pool()?;
    let others: BTreeSet<&String> = others.iter().collect();
    if others.is_empty() || others.iter().any(|o| o.as_str() == keep) {
        bail!(AppError::invalid("Choose two voices or more"));
    }
    let busy = busy(meeting_id)?;
    let rows: Vec<MergeRow> = sqlx::query_as(
        "SELECT id, n, person_id, owner, print, turns_json, talk_ms, state, created_at FROM meeting_speaker WHERE meeting_id = ?",
    )
    .bind(meeting_id)
    .fetch_all(&pool)
    .await?;
    let find = |id: &str| rows.iter().find(|r| r.0 == id).ok_or_else(|| AppError::not_found("That voice is no longer in this meeting"));
    let kept = find(keep)?;
    let mut turns = turns_of(&kept.5);
    let mut talk = kept.6;
    let mut relabels = Vec::new();
    let mut tx = pool.begin().await?;
    for other in others {
        let o = find(other)?;
        turns.extend(turns_of(&o.5));
        talk += o.6;
        match o.7 {
            // What this meeting taught about who it was goes with it.
            VoiceState::Named | VoiceState::Auto => {
                forget_like(&mut tx, if o.3 { None } else { o.2.as_deref() }, meeting_id, &gateway::from_blob(&o.4)).await?;
            }
            // The summary called it "Speaker n" (a guess too): it says the kept voice's name now.
            VoiceState::Unknown | VoiceState::Proposed => relabels.push((format!("Speaker {}", o.1), o.8.clone())),
            VoiceState::Ignored => {}
        }
        sqlx::query("UPDATE transcript_segment SET speaker_id = ? WHERE meeting_id = ? AND speaker_id = ?")
            .bind(keep)
            .bind(meeting_id)
            .bind(other)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM meeting_speaker WHERE id = ?").bind(other).execute(&mut *tx).await?;
    }
    turns.sort_unstable();
    sqlx::query(
        "UPDATE meeting_speaker SET turns_json = ?, talk_ms = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?",
    )
    .bind(serde_json::to_string(&turns)?)
    .bind(talk)
    .bind(keep)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    drop(busy);
    // Merged: what follows only tidies, so a problem is logged, not reported.
    let now = list(&pool, meeting_id).await?;
    let owner_name = match crate::kernel::profile::owner(&app.state::<Hub>(), Some(meeting_id)).await {
        Ok(owner) => owner.map(|o| o.name),
        Err(err) => {
            tracing::warn!("couldn't read the owner for meeting {meeting_id}: {err:#}");
            None
        }
    };
    let to = now
        .voices
        .iter()
        .find(|v| v.id == keep)
        .and_then(|v| label_of(v, owner_name.as_deref()))
        .unwrap_or_else(|| format!("Speaker {}", kept.1));
    for (from, since) in relabels {
        if let Err(err) = relabel(&pool, meeting_id, &from, &to, &since).await {
            tracing::warn!("couldn't put the merged name in the summary of {meeting_id}: {err:#}");
        }
    }
    if let Err(err) = crate::modules::meeting_people::refresh(&pool, meeting_id).await {
        tracing::warn!("couldn't note who is in meeting {meeting_id}: {err:#}");
    }
    names_settled(app, meeting_id).await;
    Ok(now)
}

/// A voice's name as the summary writes it (recognised or named): its person's, or the owner's;
/// None while it is still "Speaker n".
fn label_of(v: &MeetingSpeaker, owner_name: Option<&str>) -> Option<String> {
    if !matches!(v.state, VoiceState::Auto | VoiceState::Named) {
        return None;
    }
    if v.owner { owner_name.map(str::to_owned) } else { v.person_name.clone() }
}

/// "Speaker n" becomes `to` in the meeting's summary (its sections and email) and its tasks: the
/// label the summary was written with, now that the voice has a name (Meetily: "rename a speaker
/// once and it updates everywhere"). No AI call. `since`: when the voice got its number — Find
/// again numbers the voices anew, so only what was written after that says "Speaker n" of it.
/// A summary being written is left to `relabel_all`, which runs at its end.
pub async fn relabel(pool: &SqlitePool, meeting_id: &str, from: &str, to: &str, since: &str) -> Result<()> {
    if from == to || super::get(pool, meeting_id).await?.status == super::MeetingStatus::Summarising {
        return Ok(());
    }
    let mut tx = pool.begin().await?;
    // ponytail: updated_at also moves on an edit, so a summary edited after Find again passes;
    // a written_at column if that ever matters.
    let row: Option<(String, Option<String>)> =
        sqlx::query_as("SELECT sections_json, email_md FROM summary WHERE meeting_id = ? AND updated_at >= ?")
            .bind(meeting_id)
            .bind(since)
            .fetch_optional(&mut *tx)
            .await?;
    if let Some((sections, email_md)) = row {
        let mut doc: serde_json::Value = serde_json::from_str(&sections)?;
        let changed = swap_in(&mut doc, from, to);
        let email = email_md.as_deref().map(|e| swap(e, from, to));
        if changed || email != email_md {
            sqlx::query(
                "UPDATE summary SET sections_json = ?, email_md = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE meeting_id = ?",
            )
            .bind(serde_json::to_string(&doc)?)
            .bind(email)
            .bind(meeting_id)
            .execute(&mut *tx)
            .await?;
        }
    }
    let tasks: Vec<(String, Option<String>)> =
        sqlx::query_as("SELECT id, source_key FROM task WHERE meeting_id = ? AND owner = ? AND created_at >= ?")
            .bind(meeting_id)
            .bind(from)
            .bind(since)
            .fetch_all(&mut *tx)
            .await?;
    for (id, key) in tasks {
        // The key the task was made under follows the owner (a re-run finds it, not a twin).
        let key = key.map(|k| match k.split_once('|') {
            Some((_, item)) => format!("{}|{item}", people::fold(to)),
            None => k,
        });
        sqlx::query("UPDATE OR IGNORE task SET owner = ?, source_key = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?")
            .bind(to)
            .bind(key)
            .bind(&id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// A summary just written: every voice named by now says its name in it — names given while it
/// was being written (D-109).
pub async fn relabel_all(app: &AppHandle, meeting_id: &str) {
    let outcome: Result<()> = async {
        let pool = app.state::<Hub>().pool()?;
        let owner_name = crate::kernel::profile::owner(&app.state::<Hub>(), Some(meeting_id)).await?.map(|o| o.name);
        for v in list(&pool, meeting_id).await?.voices {
            if let Some(to) = label_of(&v, owner_name.as_deref()) {
                // The summary is newer than every voice: no numbering to check.
                relabel(&pool, meeting_id, &format!("Speaker {}", v.n), &to, "").await?;
            }
        }
        Ok(())
    }
    .await;
    if let Err(err) = outcome {
        tracing::warn!("couldn't put the names in the summary of {meeting_id}: {err:#}");
    }
}

/// Every string in `value` with `from` swapped for `to`; whether anything changed.
fn swap_in(value: &mut serde_json::Value, from: &str, to: &str) -> bool {
    match value {
        serde_json::Value::String(s) => {
            let swapped = swap(s, from, to);
            let changed = swapped != *s;
            *s = swapped;
            changed
        }
        serde_json::Value::Array(items) => items.iter_mut().fold(false, |c, v| swap_in(v, from, to) | c),
        serde_json::Value::Object(map) => map.values_mut().fold(false, |c, v| swap_in(v, from, to) | c),
        _ => false,
    }
}

/// `text` with every whole `from` ("Speaker 2", not "Speaker 21") swapped for `to`.
fn swap(text: &str, from: &str, to: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(from) {
        let after = &rest[at + from.len()..];
        let before_ok = rest[..at].chars().next_back().is_none_or(|c| !c.is_alphanumeric());
        let after_ok = after.chars().next().is_none_or(|c| !c.is_alphanumeric());
        out.push_str(&rest[..at]);
        out.push_str(if before_ok && after_ok { to } else { from });
        rest = after;
    }
    out.push_str(rest);
    out
}

/// How long a summary waits for its meeting's voices to be named (the owner's choice: 24 h, as
/// Meetily), then runs by itself.
const NAMES_WAIT_HOURS: i64 = 24;
/// Waits that ran out are looked for this often (and at launch).
const NAMES_LOOK: Duration = Duration::from_secs(600);

/// Voices still to name: (voices that aren't set aside, voices unknown or only guessed).
async fn to_name(pool: &SqlitePool, meeting_id: &str) -> Result<(u32, u32)> {
    Ok(sqlx::query_as(
        "SELECT coalesce(sum(state <> 'ignored'), 0), coalesce(sum(state IN ('unknown', 'proposed')), 0) \
         FROM meeting_speaker WHERE meeting_id = ?",
    )
    .bind(meeting_id)
    .fetch_one(pool)
    .await?)
}

/// After a transcript (D-109): the summary waits for names when two voices or more spoke and one
/// of them isn't known yet — true, and the owner is told — else it may start now (false).
pub async fn hold_for_names(app: &AppHandle, meeting_id: &str) -> bool {
    let held: Result<Option<u32>> = async {
        let pool = app.state::<Hub>().pool()?;
        let (voices, open) = to_name(&pool, meeting_id).await?;
        if voices < 2 || open == 0 {
            return Ok(None);
        }
        let until = (chrono::Utc::now() + chrono::Duration::hours(NAMES_WAIT_HOURS)).to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        // Only while a voice is still to name: one named meanwhile doesn't leave a 24 h wait.
        let held = sqlx::query(
            "UPDATE meeting SET names_wait_until = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ? \
             AND EXISTS (SELECT 1 FROM meeting_speaker WHERE meeting_id = ? AND state IN ('unknown', 'proposed'))",
        )
        .bind(until)
        .bind(meeting_id)
        .bind(meeting_id)
        .execute(&pool)
        .await?;
        if held.rows_affected() == 0 {
            return Ok(None);
        }
        let title = super::get(&pool, meeting_id).await?.title;
        crate::kernel::notify::show(
            app,
            "Name the speakers",
            &format!("{title} · {open} {} to name — the summary waits for their names", if open == 1 { "voice" } else { "voices" }),
        );
        Ok(Some(open))
    }
    .await;
    match held {
        Ok(held) => held.is_some(),
        Err(err) => {
            tracing::warn!("couldn't hold the summary of {meeting_id} for names: {err:#}");
            false
        }
    }
}

/// A waiting meeting whose voices are all named or set aside: its summary starts.
async fn names_settled(app: &AppHandle, meeting_id: &str) {
    let Ok(pool) = app.state::<Hub>().pool() else { return };
    let waiting = super::get(&pool, meeting_id).await.is_ok_and(|m| m.names_wait_until.is_some());
    if waiting && to_name(&pool, meeting_id).await.is_ok_and(|(_, open)| open == 0) {
        release(app, meeting_id).await;
    }
}

/// The wait ends: the summary starts (it clears the wait).
async fn release(app: &AppHandle, meeting_id: &str) {
    if let Err(err) = super::summarise::start(app, meeting_id, false, true, false).await {
        tracing::warn!("could not start the summary of {meeting_id} after its names: {err:#}");
        // Not tried again every 10 minutes: Write summary on the meeting is still there.
        if let Ok(pool) = app.state::<Hub>().pool() {
            let _ = sqlx::query("UPDATE meeting SET names_wait_until = NULL WHERE id = ?").bind(meeting_id).execute(&pool).await;
        }
    }
}

/// Waits that ran out start their summaries: at launch, then every 10 minutes.
pub fn spawn_names_timer(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(RESCAN_DELAY).await;
            let due: Vec<(String,)> = match app.state::<Hub>().pool() {
                Ok(pool) => sqlx::query_as("SELECT id FROM meeting WHERE names_wait_until IS NOT NULL AND names_wait_until <= ?")
                    .bind(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
                    .fetch_all(&pool)
                    .await
                    .unwrap_or_default(),
                Err(_) => Vec::new(),
            };
            for (id,) in due {
                release(&app, &id).await;
            }
            tokio::time::sleep(NAMES_LOOK.saturating_sub(RESCAN_DELAY)).await;
        }
    });
}

/// How many meetings each remembered voice was learned from (person None = the owner).
#[derive(Debug, Clone, Serialize, Type, sqlx::FromRow)]
pub struct VoiceMemory {
    pub person_id: Option<String>,
    pub prints: u32,
}

pub async fn memory(pool: &SqlitePool) -> Result<Vec<VoiceMemory>> {
    Ok(sqlx::query_as(
        "SELECT person_id, count(*) AS prints FROM voice_print WHERE model = ? GROUP BY person_id",
    )
    .bind(MODEL)
    .fetch_all(pool)
    .await?)
}

/// Forgets a person's voice (None = the owner's); meetings keep their names.
pub async fn forget(pool: &SqlitePool, person_id: Option<&str>) -> Result<()> {
    sqlx::query("DELETE FROM voice_print WHERE person_id IS ?")
        .bind(person_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// After a live session (D-094): the whole recording's voices replace the ones found line by
/// line, the names carrying over. Never fails the meeting: a problem is logged.
pub async fn after_live(app: &AppHandle, meeting_id: &str) {
    let Ok(pool) = app.state::<Hub>().pool() else {
        return;
    };
    // The background pass may be on it: its voices are found in seconds.
    let mut busy = Busy::take(meeting_id);
    for _ in 0..AFTER_LIVE_WAITS {
        if busy.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
        busy = Busy::take(meeting_id);
    }
    let Some(_busy) = busy else {
        tracing::warn!("who spoke after the live session of {meeting_id}: still busy");
        return;
    };
    if let Err(err) = find_now(app, &pool, meeting_id, None).await {
        tracing::warn!("who spoke after the live session of {meeting_id}: {err:#}");
    }
}

/// After a live session, how many seconds to wait for a meeting another pass holds.
const AFTER_LIVE_WAITS: u32 = 120;
/// The background pass starts this long after launch.
const RESCAN_DELAY: Duration = Duration::from_secs(20);
/// While catch-up work should wait (a recording, low battery, heat, the owner at work — D-050),
/// it looks again this often.
const RESCAN_WAIT: Duration = Duration::from_secs(30);

/// Meetings the background pass tried since launch: one that fails waits for the next launch.
static TRIED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// Finds who spoke, in the background, in every meeting that has a transcript and a recording but
/// no voices of this model: the meetings from before 0.12.7, and those an earlier model found
/// (their names carry over). Meetings with named voices first, oldest first (their prints teach
/// the rest, and the newest prints are the ones kept), then the newest; one at a time, under the
/// rules of catch-up work (D-050, D-094). Started once at launch.
pub fn spawn_rescan(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(RESCAN_DELAY).await;
        loop {
            while resources::background_blocker(&app).await.is_some() {
                tokio::time::sleep(RESCAN_WAIT).await;
            }
            let Some(meeting_id) = next_unscanned(&app).await else {
                break;
            };
            TRIED
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(meeting_id.clone());
            let (Ok(pool), Some(busy)) = (
                app.state::<Hub>().pool(),
                Busy::take(&meeting_id),
            ) else {
                continue;
            };
            match find_now(&app, &pool, &meeting_id, None).await {
                // The meeting's page, if open, shows its voices.
                Ok(()) => {
                    drop(busy);
                    let _ = VoicesFound {
                        meeting_id,
                    }
                    .emit(&app);
                }
                Err(err) => tracing::warn!("who spoke in {meeting_id} (background): {err:#}"),
            }
        }
    });
}

async fn next_unscanned(app: &AppHandle) -> Option<String> {
    let pool = app.state::<Hub>().pool().ok()?;
    let ids: Vec<(String, bool)> = sqlx::query_as(
        "SELECT m.id, EXISTS (SELECT 1 FROM meeting_speaker v WHERE v.meeting_id = m.id AND v.state = 'named') AS named \
         FROM meeting m \
         WHERE m.audio_path IS NOT NULL AND m.status IN ('transcribed', 'summarised') \
         AND EXISTS (SELECT 1 FROM transcript_segment t WHERE t.meeting_id = m.id) \
         AND NOT EXISTS (SELECT 1 FROM meeting_speaker v WHERE v.meeting_id = m.id AND v.model = ?) \
         ORDER BY named DESC, CASE WHEN named THEN m.held_on END, m.held_on DESC",
    )
    .bind(MODEL)
    .fetch_all(&pool)
    .await
    .unwrap_or_default();
    let tried = TRIED.lock().unwrap_or_else(PoisonError::into_inner);
    ids.into_iter().map(|(id, _)| id).find(|id| !tried.contains(id))
}

/// Live (D-094): a line joins the voice its print is at least this alike to (a print of a few
/// seconds is rough: the right voice's median 0.61–0.76, another voice's 0.36–0.43)…
const LIVE_JOIN: f32 = 0.5;
/// …else a line this long starts a new voice; a shorter one that sounds like no one has none.
const LIVE_NEW_MS: u32 = 4_000;
/// A line shorter than this isn't printed: too little to tell.
const LIVE_MIN_MS: u32 = 1_000;
/// A voice is compared with the people the library knows once it has said this much.
const LIVE_RECOGNISE_MS: u32 = 8_000;

/// A live session's voices: each line's print joins the voice it sounds like or starts a new one
/// (Speaker 1, 2…), and a voice that has said enough is recognised as the library's people are.
/// A saved session keeps them as the meeting's voices as it goes (`meeting_speaker`); after Stop
/// the whole recording's voices replace them (`after_live`). Measured on an 88-minute meeting:
/// the eight voices found whole, 98 % of the speech labelled, 97 % of it to the right voice.
pub struct LiveVoices {
    /// None once the helper failed: the rest of the session has no voices.
    prints: Option<LivePrints>,
    meeting_id: Option<String>,
    /// Every remembered voice (person None = the owner) and the people's names.
    known: Vec<(Option<String>, Vec<f32>)>,
    names: HashMap<String, String>,
    voices: Vec<LiveVoice>,
}

struct LiveVoice {
    id: String,
    /// The talk-weighted sum of its lines' prints.
    sum: Vec<f32>,
    talk_ms: u32,
    turns: Vec<(u32, u32)>,
    /// Recognised: Some(person), Some(None) the owner.
    who: Option<Option<String>>,
    score: Option<f32>,
    /// The owner's by their lines (it sounded like their recorded voice), not by recognition.
    owner: bool,
}

/// A line's voice: its id (the meeting's voice, or an id of the session's) and its label — None
/// for the owner ("You"). `relabelled`: other voices whose label changed with it.
pub struct Heard {
    pub id: String,
    pub label: Option<String>,
    pub relabelled: Vec<(String, Option<String>)>,
}

impl LiveVoices {
    /// None (logged) when the voice helper can't start: the session goes on without voices.
    pub async fn start(app: &AppHandle, pool: &SqlitePool, meeting_id: Option<&str>) -> Option<Self> {
        let known = remembered(app, pool, true).await.unwrap_or_default();
        match gateway::models(app) {
            Ok(models) => Self::start_with(&models, pool, meeting_id, known).await,
            Err(err) => {
                tracing::warn!("live session without voices: {err:#}");
                None
            }
        }
    }

    /// `start` with the models' folder and the voices known (the ignored live tests run without
    /// an app).
    pub async fn start_with(
        models: &Path,
        pool: &SqlitePool,
        meeting_id: Option<&str>,
        known: Vec<(Option<String>, Vec<f32>)>,
    ) -> Option<Self> {
        let prints = match LivePrints::start(models).await {
            Ok(prints) => prints,
            Err(err) => {
                tracing::warn!("live session without voices: {err:#}");
                return None;
            }
        };
        let names: Vec<(String, String)> =
            sqlx::query_as("SELECT id, name FROM person WHERE deleted_at IS NULL")
                .fetch_all(pool)
                .await
                .unwrap_or_default();
        Some(Self {
            prints: Some(prints),
            meeting_id: meeting_id.map(str::to_owned),
            known,
            names: names.into_iter().collect(),
            voices: Vec::new(),
        })
    }

    /// The voice of a line between `start_ms` and `end_ms`: from the room's mix (`room`: the owner
    /// may be any voice) or from the call. None when it can't tell.
    pub async fn hear(
        &mut self,
        pool: &SqlitePool,
        samples: &[f32],
        start_ms: u32,
        end_ms: u32,
        room: bool,
    ) -> Option<Heard> {
        let ms = end_ms.saturating_sub(start_ms);
        if ms < LIVE_MIN_MS {
            return None;
        }
        let print = match self.prints.as_mut()?.print(samples).await {
            Ok(print) => print,
            Err(err) => {
                tracing::warn!("live: voices stop for this session: {err:#}");
                self.prints = None;
                return None;
            }
        };
        let grouped = grouped(&print, self.voices.iter().map(|v| v.sum.as_slice()));
        // In a room, a line that sounds like the owner's voice more than like any voice here is
        // theirs at once — they may say little (D-095).
        let like_owner = if room { self.like_owner(&print) } else { f32::MIN };
        let like_group = grouped.map_or(f32::MIN, |k| gateway::cosine(&print, &self.voices[k].sum));
        let k = if like_owner >= OWNER_TURN && like_owner > like_group {
            let theirs = self.voices.iter().position(|v| v.owner || v.who == Some(None));
            match theirs {
                Some(k) => {
                    self.voices[k].owner = true;
                    k
                }
                None => self.new_voice(print.len(), true),
            }
        } else {
            match grouped {
                Some(k) => k,
                None if ms >= LIVE_NEW_MS => self.new_voice(print.len(), false),
                None => return None,
            }
        };
        let voice = &mut self.voices[k];
        voice.sum.iter_mut().zip(&print).for_each(|(s, x)| *s += x * ms as f32);
        voice.talk_ms += ms;
        voice.turns.push((start_ms, end_ms));
        let before: Vec<Option<Option<String>>> = self.voices.iter().map(|v| v.who.clone()).collect();
        self.recognise(room);
        // Recognised now (this voice too): their earlier lines take the name.
        let changed: Vec<usize> = (0..self.voices.len())
            .filter(|j| self.voices[*j].who != before[*j])
            .collect();
        if let Some(meeting_id) = self.meeting_id.clone() {
            let k_too = (!changed.contains(&k)).then_some(k);
            for j in changed.iter().copied().chain(k_too) {
                if let Err(err) = self.save(pool, &meeting_id, j).await {
                    tracing::warn!("live: could not keep a voice: {err:#}");
                    return None;
                }
            }
        }
        Some(Heard {
            id: self.voices[k].id.clone(),
            label: self.label(k),
            relabelled: changed
                .into_iter()
                .map(|j| (self.voices[j].id.clone(), self.label(j)))
                .collect(),
        })
    }

    /// The call has begun: the voices heard on the microphone before it were the owner's room — they
    /// go (their lines are the owner's, `label_owner_lines`), and the call's voices start afresh.
    pub async fn forget_room(&mut self, pool: &SqlitePool) {
        if let Some(meeting_id) = &self.meeting_id {
            for v in &self.voices {
                let gone = sqlx::query("DELETE FROM meeting_speaker WHERE id = ? AND meeting_id = ?")
                    .bind(&v.id)
                    .bind(meeting_id)
                    .execute(pool)
                    .await;
                if let Err(err) = gone {
                    tracing::warn!("live: could not drop a room voice: {err:#}");
                }
            }
        }
        self.voices.clear();
    }

    fn new_voice(&mut self, dim: usize, owner: bool) -> usize {
        self.voices.push(LiveVoice {
            id: super::new_id(),
            sum: vec![0.0; dim],
            talk_ms: 0,
            turns: Vec::new(),
            who: owner.then_some(None),
            score: None,
            owner,
        });
        self.voices.len() - 1
    }

    /// How much `print` sounds like the owner (their recorded voice, what meetings taught).
    fn like_owner(&self, print: &[f32]) -> f32 {
        self.known
            .iter()
            .filter(|(p, _)| p.is_none())
            .map(|(_, o)| gateway::cosine(print, o))
            .fold(f32::MIN, f32::max)
    }

    /// The voices that have said enough, recognised together (each person once); the owner only
    /// in a room, and not again once a voice is theirs by its lines.
    fn recognise(&mut self, room: bool) {
        let owned = self.voices.iter().any(|v| v.owner);
        let ready: Vec<usize> = (0..self.voices.len())
            .filter(|k| !self.voices[*k].owner && self.voices[*k].talk_ms >= LIVE_RECOGNISE_MS)
            .collect();
        let known: Vec<(Option<String>, Vec<f32>)> = self
            .known
            .iter()
            .filter(|(p, _)| p.is_some() || (room && !owned))
            .cloned()
            .collect();
        let prints: Vec<&[f32]> = ready.iter().map(|k| self.voices[*k].sum.as_slice()).collect();
        let found = recognise(&prints, &known);
        for (k, w) in ready.into_iter().zip(found) {
            let (who, score) = match w {
                Some((p, score, true)) => (Some(p), Some(score)),
                _ => (None, None),
            };
            self.voices[k].who = who;
            self.voices[k].score = score;
        }
    }

    fn label(&self, k: usize) -> Option<String> {
        match &self.voices[k].who {
            Some(None) => None,
            Some(Some(person)) => Some(self.names.get(person).cloned().unwrap_or_else(|| format!("Speaker {}", k + 1))),
            None => Some(format!("Speaker {}", k + 1)),
        }
    }

    /// Voice `k` as the meeting's Speaker k + 1 (recognised, or still unknown).
    async fn save(&self, pool: &SqlitePool, meeting_id: &str, k: usize) -> Result<()> {
        let v = &self.voices[k];
        let (person, owner) = match &v.who {
            Some(Some(p)) => (Some(p.as_str()), false),
            Some(None) => (None, true),
            None => (None, false),
        };
        let state = if v.who.is_some() { VoiceState::Auto } else { VoiceState::Unknown };
        let print: Vec<f32> = {
            let norm = v.sum.iter().map(|x| x * x).sum::<f32>().sqrt().max(f32::MIN_POSITIVE);
            v.sum.iter().map(|x| x / norm).collect()
        };
        sqlx::query(
            "INSERT INTO meeting_speaker (id, meeting_id, n, person_id, owner, state, score, print, model, turns_json, talk_ms) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
             ON CONFLICT (id) DO UPDATE SET person_id = excluded.person_id, owner = excluded.owner, \
             state = excluded.state, score = excluded.score, print = excluded.print, \
             turns_json = excluded.turns_json, talk_ms = excluded.talk_ms, \
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
        )
        .bind(&v.id)
        .bind(meeting_id)
        .bind(k as u32 + 1)
        .bind(person)
        .bind(owner)
        .bind(state)
        .bind(v.score)
        .bind(gateway::to_blob(&print))
        .bind(MODEL)
        .bind(serde_json::to_string(&v.turns)?)
        .bind(v.talk_ms)
        .execute(pool)
        .await?;
        Ok(())
    }
}

/// The voice a line's print joins: the one it sounds most like, when at least `LIVE_JOIN` alike
/// (`sums`: each voice's talk-weighted sum of prints).
fn grouped<'a>(print: &[f32], sums: impl Iterator<Item = &'a [f32]>) -> Option<usize> {
    sums.map(|sum| gateway::cosine(print, sum))
        .enumerate()
        .filter(|(_, c)| *c >= LIVE_JOIN)
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(k, _)| k)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_take_the_voice_that_spoke_longest() {
        let voices = vec![vec![(0, 5_000), (9_000, 10_000)], vec![(4_000, 12_000)]];
        assert_eq!(voice_of(0, 4_500, &voices), Some(0));
        assert_eq!(voice_of(4_000, 11_000, &voices), Some(1));
        assert_eq!(voice_of(20_000, 21_000, &voices), None);
    }

    #[test]
    fn recognise_gives_each_person_one_voice() {
        let owen = Some("owen".to_owned());
        let tom = Some("tom".to_owned());
        let known = vec![
            (owen.clone(), vec![1.0, 0.0, 0.0]),
            (owen.clone(), vec![0.9, 0.1, 0.0]),
            (tom.clone(), vec![0.0, 1.0, 0.0]),
            (None, vec![0.0, 0.0, 1.0]),
        ];
        // Owen (0.99); a voice like Owen but less (0.8): Owen is taken, so it's no one;
        // half Tom (≈ 0.6): proposed, not recognised; the owner (1.0).
        let a = [0.99f32, 0.14, 0.0];
        let b = [0.8f32, 0.0, 0.6];
        let c = [0.0f32, 0.6, 0.8];
        let d = [0.0f32, 0.0, 1.0];
        let out = recognise(&[&a, &b, &c, &d], &known);
        assert_eq!(out[0].as_ref().map(|w| (w.0.clone(), w.2)), Some((owen, true)));
        assert!(out[1].is_none());
        assert_eq!(out[2].as_ref().map(|w| (w.0.clone(), w.2)), Some((tom, false)));
        assert_eq!(out[3].as_ref().map(|w| (w.0.clone(), w.2)), Some((None, true)));
    }

    #[test]
    fn names_carry_to_the_voice_that_spoke_in_their_turns() {
        let v = |turns: &[(u32, u32)]| Voice {
            talk_ms: turns.iter().map(|(s, e)| e - s).sum(),
            turns: turns.to_vec(),
            print: Vec::new(),
        };
        let old = vec![vec![(0, 10_000), (30_000, 40_000)], vec![(10_000, 30_000)]];
        let voices = [
            // Mostly in the first old voice's turns.
            v(&[(2_000, 12_000), (31_000, 39_000)]),
            // A quarter in each: neither.
            v(&[(5_000, 25_000), (60_000, 80_000)]),
            // Spoke elsewhere.
            v(&[(50_000, 60_000)]),
            // All in the second old voice.
            v(&[(12_000, 28_000)]),
        ];
        assert_eq!(carry(&voices, &old), vec![Some(0), None, None, Some(1)]);
        // Two new voices in one old voice's turns: only the larger share takes it.
        let split = [v(&[(0, 9_000)]), v(&[(30_000, 40_000)])];
        assert_eq!(carry(&split, &old), vec![None, Some(0)]);
    }

    #[test]
    fn a_name_reaches_only_what_was_written_with_its_number() {
        use crate::kernel::hub::Hub;
        let root = std::env::temp_dir().join(format!("newdawn-relabel-{}", uuid::Uuid::now_v7()));
        tauri::async_runtime::block_on(async {
            let hub = Hub::open(root.clone()).await.unwrap();
            assert!(hub.open_library().await.unwrap());
            let pool = hub.pool().unwrap();
            let at = "2026-12-01T05:00:00.000Z";
            sqlx::query("INSERT INTO meeting (id, title, held_on, status) VALUES ('m1', 'Weekly', '2026-12-01T03:00:00Z', 'summarised')")
                .execute(&pool)
                .await
                .unwrap();
            sqlx::query("INSERT INTO summary (id, meeting_id, sections_json, email_md, updated_at) VALUES ('s1', 'm1', ?, 'Speaker 2 sends it', ?)")
                .bind(r#"[{"markdown":"Speaker 2 sends the deck; Speaker 21 agrees"}]"#)
                .bind(at)
                .execute(&pool)
                .await
                .unwrap();
            sqlx::query(
                "INSERT INTO task (id, title, owner, origin, meeting_id, source_key, created_at) \
                 VALUES ('t1', 'Send the deck', 'Speaker 2', 'auto', 'm1', 'speaker 2|send the deck', ?)",
            )
            .bind(at)
            .execute(&pool)
            .await
            .unwrap();
            let now = || async {
                let (sections, email): (String, String) =
                    sqlx::query_as("SELECT sections_json, email_md FROM summary WHERE meeting_id = 'm1'").fetch_one(&pool).await.unwrap();
                let task: (String, String) = sqlx::query_as("SELECT owner, source_key FROM task WHERE id = 't1'").fetch_one(&pool).await.unwrap();
                (sections, email, task)
            };
            // Voices found again after the summary: its "Speaker 2" may be someone else.
            relabel(&pool, "m1", "Speaker 2", "Lan", "2026-12-01T06:00:00.000Z").await.unwrap();
            let (sections, email, task) = now().await;
            assert!(sections.contains("Speaker 2 sends") && email == "Speaker 2 sends it" && task.0 == "Speaker 2");
            // Numbered before the summary was written: the name goes in everywhere.
            relabel(&pool, "m1", "Speaker 2", "Lan", "2026-12-01T04:00:00.000Z").await.unwrap();
            let (sections, email, task) = now().await;
            assert!(sections.contains("Lan sends the deck; Speaker 21 agrees"), "{sections}");
            assert_eq!(email, "Lan sends it");
            assert_eq!(task, ("Lan".to_owned(), "lan|send the deck".to_owned()));
        });
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_name_replaces_only_the_whole_label() {
        assert_eq!(swap("Speaker 2 and Speaker 21 agreed; Speaker 2's plan", "Speaker 2", "Lan"), "Lan and Speaker 21 agreed; Lan's plan");
        assert_eq!(swap("**Speaker 2** — send it", "Speaker 2", "Lan"), "**Lan** — send it");
        assert_eq!(swap("No one here", "Speaker 2", "Lan"), "No one here");
        let mut doc = serde_json::json!({
            "attendees": [{ "name": "Speaker 2" }, { "name": "Speaker 12" }],
            "items": ["Speaker 2 sends the deck", 3],
        });
        assert!(swap_in(&mut doc, "Speaker 2", "Lan"));
        assert_eq!(doc["attendees"][0]["name"], "Lan");
        assert_eq!(doc["attendees"][1]["name"], "Speaker 12");
        assert_eq!(doc["items"][0], "Lan sends the deck");
        assert!(!swap_in(&mut doc, "Speaker 2", "Lan"));
    }

    fn voice(print: &[f32], turns: &[(u32, u32)]) -> Voice {
        Voice {
            print: print.to_vec(),
            talk_ms: turns.iter().map(|(s, e)| e - s).sum(),
            turns: turns.to_vec(),
        }
    }

    #[test]
    fn the_owners_turns_are_claimed_from_other_voices() {
        let owner: [&[f32]; 1] = [&[0.0, 0.0, 1.0]];
        let voices = vec![
            voice(&[1.0, 0.0, 0.0], &[(0, 10_000), (20_000, 30_000)]),
            voice(&[0.0, 1.0, 0.0], &[(40_000, 50_000), (60_000, 62_000)]),
        ];
        let turns = [(0, (0, 10_000)), (0, (20_000, 30_000)), (1, (40_000, 50_000)), (1, (60_000, 62_000))];
        let prints = vec![
            vec![1.0, 0.0, 0.1],
            // Sounds like the owner, not like the voice it was put in: theirs.
            vec![0.2, 0.0, 1.0],
            vec![0.0, 1.0, 0.0],
            vec![0.1, 0.2, 1.0],
        ];
        let (out, theirs) = claim(voices, &turns, &prints, &owner, &[]);
        let (k, score) = theirs.unwrap();
        assert_eq!(out.len(), 3);
        assert_eq!(k, 1, "voices stay in order of first word");
        assert_eq!(out[k].turns, vec![(20_000, 30_000), (60_000, 62_000)]);
        assert_eq!(out[k].talk_ms, 12_000);
        assert!(score > 0.9);
        assert_eq!(out[0].turns, vec![(0, 10_000)]);
        assert_eq!(out[2].turns, vec![(40_000, 50_000)]);
    }

    #[test]
    fn claimed_turns_join_the_owners_own_voice() {
        let owner: [&[f32]; 1] = [&[0.0, 1.0]];
        let voices = vec![
            voice(&[1.0, 0.0], &[(0, 5_000), (10_000, 13_000)]),
            // Recognised as the owner's (0.99).
            voice(&[0.1, 1.0], &[(20_000, 40_000)]),
        ];
        let turns = [(0, (0, 5_000)), (0, (10_000, 13_000)), (1, (20_000, 40_000))];
        let prints = vec![vec![1.0, 0.0], vec![0.3, 1.0], vec![0.0, 1.0]];
        let (out, theirs) = claim(voices, &turns, &prints, &owner, &[]);
        assert_eq!(theirs.map(|t| t.0), Some(1));
        assert_eq!(out[1].turns, vec![(10_000, 13_000), (20_000, 40_000)]);
        // No one sounds like the owner: nothing moves, no owner.
        let plain = vec![voice(&[1.0, 0.0], &[(0, 5_000)])];
        let (same, none) = claim(plain, &[(0, (0, 5_000))], &[vec![1.0, 0.1]], &owner, &[]);
        assert!(none.is_none());
        assert_eq!(same[0].turns, vec![(0, 5_000)]);
    }

    /// `NEWDAWN_EVAL_ROOT=<a copy of a data folder> cargo test eval_voices -- --ignored --nocapture`:
    /// "Who spoke" on every transcribed meeting of the copy that has no voices yet, as the
    /// background rescan does it (the library's prints, not the owner's recorded voice): voices
    /// found, recognised, lines labelled. For the one-model comparison (D-105); only ever on a copy.
    #[test]
    #[ignore]
    fn eval_voices() {
        let models = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join(gateway::BUNDLED_MODELS);
        let root = PathBuf::from(std::env::var("NEWDAWN_EVAL_ROOT").expect("set NEWDAWN_EVAL_ROOT"));
        assert!(!root.ends_with("co.majorisdigital.newdawn"), "a copy, never the app's own data");
        tauri::async_runtime::block_on(async {
            let hub = crate::kernel::hub::Hub::open(root).await.unwrap();
            assert!(hub.open_library().await.unwrap());
            let pool = hub.pool().unwrap();
            let ids: Vec<(String,)> = sqlx::query_as(
                "SELECT id FROM meeting m WHERE EXISTS (SELECT 1 FROM transcript_segment t WHERE t.meeting_id = m.id) \
                 AND NOT EXISTS (SELECT 1 FROM meeting_speaker s WHERE s.meeting_id = m.id) ORDER BY id",
            )
            .fetch_all(&pool)
            .await
            .unwrap();
            for (id,) in ids {
                let meeting = super::super::get(&pool, &id).await.unwrap();
                let audio = PathBuf::from(meeting.audio_path.clone().unwrap());
                let lines = super::super::transcript(&pool, &id).await.unwrap();
                let from = source(&audio, meeting.format, Some(&lines));
                let known = remembered_in(&pool, !from.call).await.unwrap();
                let voices = gateway::diarize_at(&models, &from.path, &prints_of(&known)).await.unwrap();
                save(&pool, &id, &voices, &known, None, &[]).await.unwrap();
                assign(&pool, &id).await.unwrap();
                let found = list(&pool, &id).await.unwrap();
                eprintln!("{id}: {} voices from {}", found.voices.len(), from.path.display());
            }
        });
    }

    /// `NEWDAWN_OWNER_WAV=<the owner reading> NEWDAWN_MEETING_WAV=<a meeting> cargo test
    /// owner_turns_in_a_meeting -- --ignored --nocapture`: the owner's voice learned as the
    /// welcome step does, then a meeting's voices found and the owner's turns claimed; prints the
    /// owner's voice and its turns (D-095).
    #[test]
    #[ignore]
    fn owner_turns_in_a_meeting() {
        let models = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join(gateway::BUNDLED_MODELS);
        let env = |k: &str| PathBuf::from(std::env::var(k).unwrap());
        let (owner_wav, meeting) = (env("NEWDAWN_OWNER_WAV"), env("NEWDAWN_MEETING_WAV"));
        tauri::async_runtime::block_on(async {
            let enrolled = gateway::diarize_at(&models, &owner_wav, &[]).await.unwrap();
            let owner = enrolled.into_iter().max_by_key(|v| v.talk_ms).unwrap();
            eprintln!("owner's recording: {} s of speech", owner.talk_ms / 1000);
            let voices = gateway::diarize_at(&models, &meeting, std::slice::from_ref(&owner.print)).await.unwrap();
            let turns: Vec<(usize, (u32, u32))> = voices
                .iter()
                .enumerate()
                .flat_map(|(k, v)| v.turns.iter().filter(|(s, e)| e - s >= TURN_MIN_MS).map(move |t| (k, *t)))
                .collect();
            let spans: Vec<(u32, u32)> = turns.iter().map(|(_, (s, e))| (*s, (*e).min(s + TURN_PIECE_MS))).collect();
            let prints = gateway::prints_at(&models, &meeting, &spans).await.unwrap();
            let (voices, theirs) = claim(voices, &turns, &prints, &[owner.print.as_slice()], &[]);
            for (k, v) in voices.iter().enumerate() {
                let mark = if theirs.is_some_and(|t| t.0 == k) { " ← the owner" } else { "" };
                eprintln!("voice {}: {} s in {} turns{mark}", k + 1, v.talk_ms / 1000, v.turns.len());
            }
            match theirs {
                Some((k, score)) => eprintln!("the owner ({score:.2}): {:?}", voices[k].turns),
                None => eprintln!("the owner isn't in this meeting"),
            }
        });
    }

    #[test]
    fn a_name_is_the_same_in_any_order() {
        assert!(same_name("Khoa, Pham Viet", "Phạm Việt Khoa"));
        assert!(same_name("Owen Lee", "lee, owen"));
        assert!(!same_name("Pham Khoa Hieu", "Khoa Pham"));
        assert!(!same_name("", ""));
    }

    #[test]
    fn voices_take_the_name_the_platform_showed_speaking() {
        let spoken = |name: &str, s: u32, e: u32| Spoken {
            name: name.into(),
            start_ms: s,
            end_ms: e,
            text: String::new(),
        };
        let marks = [
            spoken("Owen Lee", 0, 9_000),
            spoken("Mai Tran", 10_000, 19_000),
            spoken("Owen Lee", 20_000, 21_000),
            spoken("Khoa Pham", 30_000, 39_000),
        ];
        let voices = [
            voice(&[1.0], &[(500, 8_500), (20_000, 21_000)]),
            voice(&[1.0], &[(10_500, 18_000)]),
            // The owner, one of the call as the notetaker hears it.
            voice(&[1.0], &[(30_500, 38_000)]),
            // Mostly when nobody was shown: no name.
            voice(&[1.0], &[(40_000, 50_000), (18_500, 19_500)]),
        ];
        let names = platform_names(&voices, &marks);
        assert_eq!(
            names,
            vec![Some("Owen Lee".into()), Some("Mai Tran".into()), Some("Khoa Pham".into()), None]
        );
    }

    #[test]
    fn a_live_line_joins_the_voice_it_sounds_like() {
        let sums = [vec![3.0f32, 0.0], vec![0.0, 2.0]];
        let of = |p: &[f32]| grouped(p, sums.iter().map(Vec::as_slice));
        assert_eq!(of(&[0.9, 0.1]), Some(0));
        assert_eq!(of(&[0.3, 0.95]), Some(1));
        // Like neither: a new voice, or none.
        assert_eq!(of(&[-0.6, -0.8]), None);
        assert_eq!(grouped(&[1.0, 0.0], std::iter::empty()), None);
    }

    #[test]
    fn a_close_second_is_not_recognised() {
        let known = vec![
            (Some("a".to_owned()), vec![1.0, 0.0]),
            (Some("b".to_owned()), vec![0.0, 1.0]),
        ];
        // 0.72 vs 0.69: too close to call.
        let v = [0.72f32, 0.69];
        let out = recognise(&[&v], &known);
        let (_, score, auto) = out[0].clone().unwrap();
        assert!(score >= AUTO && !auto);
    }
}
