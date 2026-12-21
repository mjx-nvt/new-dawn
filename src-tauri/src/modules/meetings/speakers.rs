//! Who spoke in a meeting (D-093). The gateway (`kernel/ai/speakers.rs`) finds the voices of a
//! recording; here they become Speaker 1, 2… (`meeting_speaker`), each transcript line gets the
//! voice that spoke longest during it, and every voice is compared with the voices the workspace
//! remembers (`voice_print`): one that sounds like a person is recognised, one close to a person
//! is asked about, the rest wait for the owner to name them. Naming a voice remembers it.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use specta::Type;
use sqlx::SqlitePool;
use tauri::{AppHandle, Manager};

use super::{MeetingFormat, Speaker, TranscriptSegment, audio};
use crate::error::AppError;
use crate::kernel::ai::models::{ModelStore, VOICE_MODEL};
use crate::kernel::ai::speakers::{self as gateway, Voice};
use crate::kernel::hub::WorkspaceHub;
use crate::modules::feedback::{self, Feedback, Kind, Source};
use crate::modules::people::{self, PersonInput};

/// Recognised by voice: at least this alike to one of a person's prints (TitaNet: the same
/// person 0.7–0.8 across meetings, different people ≤ 0.21 — but two alike voices in one meeting
/// measured 0.75, hence one voice per person and a margin over the next, D-093).
const AUTO: f32 = 0.70;
/// Asked about ("Speaker 2 — Ryan?"): at least this alike.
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
    /// The voice model is downloaded (Settings → Models → Who spoke).
    pub model_ready: bool,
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

pub async fn list(app: &AppHandle, pool: &SqlitePool, meeting_id: &str) -> Result<MeetingSpeakers> {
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
        model_ready: app.state::<ModelStore>().voice_model().is_ok(),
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

pub async fn load(path: PathBuf) -> Result<Vec<f32>> {
    tokio::task::spawn_blocking(move || audio::load_16k_mono(&path)).await?
}

/// "Find who spoke" on a meeting that has a transcript (older meetings, a live session): finds
/// the voices, recognises them, labels the lines. Replaces the meeting's voices and names.
pub async fn find(app: &AppHandle, slug: &str, meeting_id: &str) -> Result<MeetingSpeakers> {
    let pool = app.state::<WorkspaceHub>().pool(slug)?;
    let meeting = super::get(&pool, meeting_id).await?;
    let audio_path = PathBuf::from(meeting.audio_path.clone().ok_or_else(|| {
        AppError::invalid("This meeting has no recording left to listen to")
    })?);
    let lines = super::transcript(&pool, meeting_id).await?;
    if lines.is_empty() {
        bail!(AppError::invalid("Transcribe the meeting first"));
    }
    app.state::<ModelStore>().voice_model()?;
    let _busy = Busy::take(meeting_id)
        .ok_or_else(|| AppError::invalid("Already finding who spoke in this meeting"))?;
    let from = source(&audio_path, meeting.format, Some(&lines));
    let samples = load(from.path).await?;
    let voices = gateway::diarize(app, &pool, meeting_id, samples, |_| {}).await?;
    // Deleted meanwhile (Delete waits for this, but a quit-and-reopen doesn't): nothing to save.
    super::get(&pool, meeting_id).await?;
    save(&pool, meeting_id, &voices, from.call).await?;
    if from.call {
        learn_owner(app, &pool, meeting_id, &audio_path).await;
    }
    list(app, &pool, meeting_id).await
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
        let (voices, call) = if from.call && !source(audio_path, format, Some(&lines)).call {
            // A meeting in a room after all (next to no call speech): the whole recording it is.
            let from = source(audio_path, format, Some(&lines));
            let samples = load(from.path).await?;
            (gateway::diarize(app, pool, meeting_id, samples, |_| {}).await?, false)
        } else {
            (voices?, from.call)
        };
        save(pool, meeting_id, &voices, call).await?;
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

/// Whether this meeting's voices should be found along with its transcript: the model is there
/// and the meeting has none yet (a re-transcription keeps the voices it has, and their names).
pub async fn wanted(app: &AppHandle, pool: &SqlitePool, meeting_id: &str) -> bool {
    if running(meeting_id) || app.state::<ModelStore>().voice_model().is_err() {
        return false;
    }
    let (has,): (bool,) =
        sqlx::query_as("SELECT EXISTS (SELECT 1 FROM meeting_speaker WHERE meeting_id = ?)")
            .bind(meeting_id)
            .fetch_one(pool)
            .await
            .unwrap_or((true,));
    !has
}

/// Starts finding the voices of `from` while Whisper works; the result is collected after.
/// None when the meeting's voices are being found already. The caller keeps the `Busy` until
/// `after_transcript` is done (a stopped transcription drops it; the work then ends unused).
pub fn start_alongside(
    app: &AppHandle,
    pool: &SqlitePool,
    meeting_id: &str,
    from: PathBuf,
) -> Option<(Busy, tauri::async_runtime::JoinHandle<Result<Vec<Voice>>>)> {
    let busy = Busy::take(meeting_id)?;
    let (app, pool, id) = (app.clone(), pool.clone(), meeting_id.to_owned());
    let job = tauri::async_runtime::spawn(async move {
        let samples = load(from).await?;
        gateway::diarize(&app, &pool, &id, samples, |_| {}).await
    });
    Some((busy, job))
}

/// The voices become the meeting's Speaker 1, 2…, each recognised when it can be, then every
/// line gets its voice. `call`: the voices are the call's (the owner is on the microphone).
async fn save(
    pool: &SqlitePool,
    meeting_id: &str,
    voices: &[Voice],
    call: bool,
) -> Result<()> {
    let known = remembered(pool, !call).await?;
    let prints: Vec<&[f32]> = voices.iter().map(|v| v.print.as_slice()).collect();
    let who = recognise(&prints, &known);
    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM meeting_speaker WHERE meeting_id = ?")
        .bind(meeting_id)
        .execute(&mut *tx)
        .await?;
    for (k, (voice, who)) in voices.iter().zip(who).enumerate() {
        let (person, owner, state, score) = match who {
            Some((Some(person), score, auto)) => (
                Some(person),
                false,
                if auto { VoiceState::Auto } else { VoiceState::Proposed },
                Some(score),
            ),
            // The owner only when sure: a guess at the owner would make others' words theirs.
            Some((None, score, true)) => (None, true, VoiceState::Auto, Some(score)),
            _ => (None, false, VoiceState::Unknown, None),
        };
        sqlx::query(
            "INSERT INTO meeting_speaker (id, meeting_id, n, person_id, owner, state, score, print, model, turns_json, talk_ms) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(super::new_id())
        .bind(meeting_id)
        .bind(k as u32 + 1)
        .bind(person)
        .bind(owner)
        .bind(state)
        .bind(score)
        .bind(gateway::to_blob(&voice.print))
        .bind(VOICE_MODEL)
        .bind(serde_json::to_string(&voice.turns)?)
        .bind(voice.talk_ms)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    assign(pool, meeting_id).await
}

/// Every remembered voice: (person, print); person None = the owner (left out when `owner` is
/// false: the owner can't be on the call).
async fn remembered(pool: &SqlitePool, owner: bool) -> Result<Vec<(Option<String>, Vec<f32>)>> {
    let rows: Vec<(Option<String>, Vec<u8>)> = sqlx::query_as(
        "SELECT person_id, print FROM voice_print \
         WHERE model = ? AND (person_id IS NULL AND ? OR person_id IN (SELECT id FROM person WHERE deleted_at IS NULL))",
    )
    .bind(VOICE_MODEL)
    .bind(owner)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(p, b)| (p, gateway::from_blob(&b)))
        .collect())
}

/// Who each voice is: (person — None for the owner —, score, recognised?) when someone is close
/// enough. Best pairs first, each person once a meeting (two alike voices can't both be Ryan);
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
        if let Some(print) = gateway::print_of(app, pool, meeting_id, load(mic).await?, ranges).await? {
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
    .bind(VOICE_MODEL)
    .bind(gateway::to_blob(print))
    .bind(talk_ms)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "DELETE FROM voice_print WHERE person_id IS ?1 AND model = ?2 AND id NOT IN \
         (SELECT id FROM voice_print WHERE person_id IS ?1 AND model = ?2 ORDER BY created_at DESC, id DESC LIMIT ?3)",
    )
    .bind(person)
    .bind(VOICE_MODEL)
    .bind(PRINTS_KEPT)
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// A voice as it stands: n, person, owner, print, talk, the person's name.
type VoiceNow = (u32, Option<String>, bool, Vec<u8>, u32, Option<String>);

/// The owner says who a voice is. Naming (a person, a new person, "Me") or confirming remembers
/// the voice for the next meetings; "Someone else" and "Ignore" forget what this meeting taught.
pub async fn name(
    app: &AppHandle,
    slug: &str,
    meeting_id: &str,
    speaker_id: &str,
    who: Who,
) -> Result<MeetingSpeakers> {
    let pool = app.state::<WorkspaceHub>().pool(slug)?;
    let row: Option<VoiceNow> = sqlx::query_as(
        "SELECT v.n, v.person_id, v.owner, v.print, v.talk_ms, p.name FROM meeting_speaker v \
         LEFT JOIN person p ON p.id = v.person_id WHERE v.id = ? AND v.meeting_id = ?",
    )
    .bind(speaker_id)
    .bind(meeting_id)
    .fetch_optional(&pool)
    .await?;
    let Some((n, was_person, was_owner, print, talk_ms, was_name)) = row else {
        bail!(AppError::not_found("That voice is no longer in this meeting"));
    };
    let owner_name = crate::kernel::profile::owner(&app.state::<WorkspaceHub>(), slug)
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
                _ => label(owner, new_name),
            },
            context: serde_json::json!({ "speaker": n }),
        },
    )
    .await;
    list(app, &pool, meeting_id).await
}

/// One line said by another of the meeting's voices (None: by no one known). A new transcription
/// or "Find who spoke" labels the lines again.
pub async fn set_line(
    pool: &SqlitePool,
    meeting_id: &str,
    seq: u32,
    speaker_id: Option<&str>,
) -> Result<()> {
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
        "UPDATE transcript_segment SET speaker_id = ? WHERE meeting_id = ? AND seq = ?",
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
    .bind(VOICE_MODEL)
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
        let ryan = Some("ryan".to_owned());
        let tom = Some("tom".to_owned());
        let known = vec![
            (ryan.clone(), vec![1.0, 0.0, 0.0]),
            (ryan.clone(), vec![0.9, 0.1, 0.0]),
            (tom.clone(), vec![0.0, 1.0, 0.0]),
            (None, vec![0.0, 0.0, 1.0]),
        ];
        // Ryan (0.99); a voice like Ryan but less (0.8): Ryan is taken, so it's no one;
        // half Tom (≈ 0.6): proposed, not recognised; the owner (1.0).
        let a = [0.99f32, 0.14, 0.0];
        let b = [0.8f32, 0.0, 0.6];
        let c = [0.0f32, 0.6, 0.8];
        let d = [0.0f32, 0.0, 1.0];
        let out = recognise(&[&a, &b, &c, &d], &known);
        assert_eq!(out[0].as_ref().map(|w| (w.0.clone(), w.2)), Some((ryan, true)));
        assert!(out[1].is_none());
        assert_eq!(out[2].as_ref().map(|w| (w.0.clone(), w.2)), Some((tom, false)));
        assert_eq!(out[3].as_ref().map(|w| (w.0.clone(), w.2)), Some((None, true)));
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
