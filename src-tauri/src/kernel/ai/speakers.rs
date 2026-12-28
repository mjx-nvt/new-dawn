//! Who spoke (D-093, D-094): the fourth AI capability beside `transcribe()`, `complete()` and
//! `translate()`. FluidAudio on the Neural Engine, in the bundled `newdawn-voices` helper
//! (`helpers/voices`): pyannote community-1 finds who speaks when, turns each voice into a print
//! and groups them (PLDA + VBx); prints are compared by cosine. The models ship with the app
//! (`resources/models/voices`). Small and fast — an hour of audio in about 20 s —, so it runs beside
//! Whisper or Qwen and holds no AI-queue turn; one diarization runs at a time. A separate process:
//! a Core ML failure can't take the app down, and dropping a job stops it.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use sqlx::SqlitePool;
use tauri::path::BaseDirectory;
use tauri::{AppHandle, Manager};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

use crate::kernel::ai::log::{self as ai_log, AiLogEntry};

/// What a print is made by: stored with every print (`meeting_speaker.model`, `voice_print.model`);
/// prints of another model are never compared (0.12.7's were "titanet-large").
pub const MODEL: &str = "fluidaudio-community-1";
/// Ships inside the app (`resources/models/README.md`).
pub const BUNDLED_MODELS: &str = "models/voices";
const HELPER: &str = "newdawn-voices";
/// What `ai_log` calls this engine.
const ENGINE: &str = "fluidaudio community-1";

/// Two voices this alike are one voice split in two (community-1 prints: the same person 0.87–0.91
/// across meetings; two people in one meeting up to 0.70).
const SAME_VOICE: f32 = 0.85;
/// A voice with less speech than this is a fragment: it joins the voice it sounds most like…
const FRAGMENT_MS: u32 = 20_000;
/// …when it is at least this alike; else it's dropped (noise, laughter, a word). A fragment this
/// alike to a known voice stays a voice (D-095: a person who says little, the owner taking minutes).
const FRAGMENT_JOIN: f32 = 0.5;
/// A print is made of up to this much of a voice's longest turns…
const PRINT_MS: u32 = 30_000;
/// …each at least this long (a shorter one only when there is nothing else)…
const MIN_TURN_MS: u32 = 1_000;
/// …and at most this long: the voice model hears 10 s at a time.
const MAX_PIECE_MS: u32 = 10_000;
/// A whole recording: an hour takes ~20 s on an M1 Pro; this only stops a helper that hangs.
const DIARIZE_LIMIT: Duration = Duration::from_secs(30 * 60);
/// Loading the models (a first run compiles them for this Mac) and one request.
const REQUEST_LIMIT: Duration = Duration::from_secs(60);
/// One live line's print (tens of ms): longer means the helper is stuck.
const LIVE_LIMIT: Duration = Duration::from_secs(5);

/// One voice found in a recording: when it spoke and its print (unit length).
#[derive(Debug, Clone)]
pub struct Voice {
    pub turns: Vec<(u32, u32)>,
    pub print: Vec<f32>,
    pub talk_ms: u32,
}

/// The helper's lines.
#[derive(Deserialize)]
#[serde(untagged)]
enum Reply {
    Voices { voices: Vec<Found> },
    Prints { prints: Vec<Vec<f32>> },
    Print { print: Vec<f32> },
    Error { error: String },
    Ready {
        #[serde(rename = "ready")]
        _ready: bool,
    },
}

#[derive(Deserialize)]
struct Found {
    turns: Vec<(u32, u32)>,
    print: Vec<f32>,
}

static ONE_AT_A_TIME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// The helper: in the app bundle beside the binary; a test runs from `target/<profile>/deps`.
fn helper() -> Result<PathBuf> {
    let exe = std::env::current_exe().context("finding the app")?;
    exe.ancestors()
        .skip(1)
        .take(2)
        .map(|dir| dir.join(HELPER))
        .find(|path| path.exists())
        .context("Who spoke isn't part of this build")
}

pub fn models(app: &AppHandle) -> Result<PathBuf> {
    Ok(app.path().resolve(BUNDLED_MODELS, BaseDirectory::Resource)?)
}

fn spawn(args: &[&Path]) -> Result<Child> {
    Command::new(helper()?)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .context("starting who spoke")
}

/// The next reply; Err for an error or a helper that ended.
async fn next(lines: &mut Lines<BufReader<ChildStdout>>) -> Result<Reply> {
    while let Some(line) = lines.next_line().await? {
        match serde_json::from_str::<Reply>(&line) {
            Ok(Reply::Error { error }) => bail!("{error}"),
            Ok(reply) => return Ok(reply),
            Err(_) => tracing::warn!("who spoke: an unreadable line from the helper"),
        }
    }
    bail!("the voice helper stopped")
}

/// Who speaks when in the recording at `audio`, one `Voice` per person, in order of first word.
/// A small voice that sounds like one of `known` (the people the library knows — the owner's
/// recorded voice above all) stays a voice of its own (D-095). Dropping the future stops the
/// helper.
pub async fn diarize(
    app: &AppHandle,
    pool: &SqlitePool,
    meeting_id: &str,
    audio: &Path,
    known: &[Vec<f32>],
) -> Result<Vec<Voice>> {
    diarize_counted(app, pool, meeting_id, audio, known, None).await
}

/// `diarize` told how many people spoke (`speakers`, the owner's "Find again" with a count): the
/// helper finds that many, and they aren't joined afterwards.
pub async fn diarize_counted(
    app: &AppHandle,
    pool: &SqlitePool,
    meeting_id: &str,
    audio: &Path,
    known: &[Vec<f32>],
    speakers: Option<u32>,
) -> Result<Vec<Voice>> {
    let models = models(app)?;
    let _turn = ONE_AT_A_TIME.lock().await;
    let started = Instant::now();
    let result = run_diarize(&models, audio, known, speakers).await;
    log(pool, meeting_id, started, &result).await;
    result
}

/// `diarize` with no meeting to log it under (the owner's voice recording, D-095).
pub async fn diarize_unlogged(app: &AppHandle, audio: &Path) -> Result<Vec<Voice>> {
    diarize_at(&models(app)?, audio, &[]).await
}

/// `diarize` with the models' folder given, unlogged (tests run without an app).
pub async fn diarize_at(models: &Path, audio: &Path, known: &[Vec<f32>]) -> Result<Vec<Voice>> {
    let _turn = ONE_AT_A_TIME.lock().await;
    run_diarize(models, audio, known, None).await
}

async fn run_diarize(models: &Path, audio: &Path, known: &[Vec<f32>], speakers: Option<u32>) -> Result<Vec<Voice>> {
    let count = speakers.map(|n| n.to_string());
    let mut args = vec![Path::new("diarize"), models, audio];
    args.extend(count.as_deref().map(Path::new));
    let mut child = spawn(&args)?;
    let out = child.stdout.take().context("the helper's output")?;
    let mut lines = BufReader::new(out).lines();
    let reply = tokio::time::timeout(DIARIZE_LIMIT, next(&mut lines))
        .await
        .context("finding who spoke took too long")??;
    let Reply::Voices { voices } = reply else {
        bail!("the voice helper answered something else");
    };
    let found = voices
        .into_iter()
        .map(|f| Voice {
            talk_ms: talk(&f.turns),
            turns: f.turns,
            print: unit(f.print),
        })
        .filter(|v| v.talk_ms > 0)
        .collect();
    Ok(if speakers.is_some() { found } else { merge(found, known) })
}

/// The print of each of `spans` (ms) of the recording at `audio`, in step with them (empty for a
/// span outside the audio).
pub async fn prints(
    app: &AppHandle,
    pool: &SqlitePool,
    meeting_id: &str,
    audio: &Path,
    spans: &[(u32, u32)],
) -> Result<Vec<Vec<f32>>> {
    let models = models(app)?;
    let started = Instant::now();
    let result = prints_at(&models, audio, spans).await;
    log(pool, meeting_id, started, &result).await;
    result
}

/// `prints` with the models' folder given, unlogged.
pub async fn prints_at(models: &Path, audio: &Path, spans: &[(u32, u32)]) -> Result<Vec<Vec<f32>>> {
    if spans.is_empty() {
        return Ok(Vec::new());
    }
    let mut child = spawn(&[Path::new("prints"), models, audio])?;
    let mut stdin = child.stdin.take().context("the helper's input")?;
    let request = serde_json::to_vec(&serde_json::json!({ "spans": spans }))?;
    stdin.write_all(&request).await?;
    drop(stdin);
    let out = child.stdout.take().context("the helper's output")?;
    let mut lines = BufReader::new(out).lines();
    let reply = tokio::time::timeout(DIARIZE_LIMIT, next(&mut lines))
        .await
        .context("printing the voices took too long")??;
    let Reply::Prints { prints } = reply else {
        bail!("the voice helper answered something else");
    };
    Ok(prints.into_iter().map(|p| if p.is_empty() { p } else { unit(p) }).collect())
}

/// One print of the audio in `ranges` (ms) of the recording at `audio`: the talk-weighted mean of
/// its longest pieces (the owner's microphone in a call).
pub async fn print_of(
    app: &AppHandle,
    pool: &SqlitePool,
    meeting_id: &str,
    audio: &Path,
    ranges: Vec<(u32, u32)>,
) -> Result<Option<Vec<f32>>> {
    let spans = pieces(&ranges);
    if spans.is_empty() {
        return Ok(None);
    }
    let prints = prints(app, pool, meeting_id, audio, &spans).await?;
    Ok(mean(&spans, &prints))
}

/// The pieces a print is made of: the longest of `ranges`, up to `PRINT_MS` in all.
fn pieces(ranges: &[(u32, u32)]) -> Vec<(u32, u32)> {
    let mut longest: Vec<(u32, u32)> = ranges.iter().copied().filter(|(s, e)| e > s).collect();
    longest.sort_by_key(|(s, e)| std::cmp::Reverse(e - s));
    let mut used = 0;
    let mut out = Vec::new();
    for (start, end) in longest {
        if used >= PRINT_MS || (end - start < MIN_TURN_MS && used > 0) {
            break;
        }
        let end = end.min(start + MAX_PIECE_MS);
        used += end - start;
        out.push((start, end));
    }
    out
}

/// The talk-weighted mean of prints (unit length); None without any.
fn mean(spans: &[(u32, u32)], prints: &[Vec<f32>]) -> Option<Vec<f32>> {
    let dim = prints.iter().map(Vec::len).max().filter(|d| *d > 0)?;
    let mut sum = vec![0f32; dim];
    for ((start, end), print) in spans.iter().zip(prints).filter(|(_, p)| p.len() == dim) {
        let weight = (end - start) as f32;
        sum.iter_mut().zip(print).for_each(|(s, x)| *s += x * weight);
    }
    sum.iter().any(|x| *x != 0.0).then(|| unit(sum))
}

/// A live session's voice prints (D-094): one helper, its models loaded once, a print per line.
pub struct LivePrints {
    _child: Child,
    stdin: ChildStdin,
    lines: Lines<BufReader<ChildStdout>>,
}

impl LivePrints {
    /// `models`: the bundled models' folder (`models(app)`).
    pub async fn start(models: &Path) -> Result<Self> {
        let mut child = spawn(&[Path::new("live"), models])?;
        let stdin = child.stdin.take().context("the helper's input")?;
        let out = child.stdout.take().context("the helper's output")?;
        let mut lines = BufReader::new(out).lines();
        match tokio::time::timeout(REQUEST_LIMIT, next(&mut lines)).await {
            Ok(Ok(Reply::Ready { .. })) => Ok(Self {
                _child: child,
                stdin,
                lines,
            }),
            Ok(Ok(_)) => bail!("the voice helper answered something else"),
            Ok(Err(err)) => Err(err),
            Err(_) => bail!("the voice models took too long to load"),
        }
    }

    /// The print of `samples` (16 kHz mono; an utterance). After an error the helper can't be
    /// trusted to answer in step: drop it.
    pub async fn print(&mut self, samples: &[f32]) -> Result<Vec<f32>> {
        let mut request = Vec::with_capacity(4 + samples.len() * 4);
        request.extend_from_slice(&u32::try_from(samples.len())?.to_le_bytes());
        samples
            .iter()
            .for_each(|x| request.extend_from_slice(&x.to_le_bytes()));
        self.stdin.write_all(&request).await?;
        self.stdin.flush().await?;
        match tokio::time::timeout(LIVE_LIMIT, next(&mut self.lines)).await {
            Ok(Ok(Reply::Print { print })) => Ok(unit(print)),
            Ok(Ok(_)) => bail!("the voice helper answered something else"),
            Ok(Err(err)) => Err(err),
            Err(_) => bail!("printing the voice took too long"),
        }
    }
}

async fn log<T>(pool: &SqlitePool, meeting_id: &str, started: Instant, result: &Result<T>) {
    let entry = AiLogEntry {
        // `kind` stays `complete`, as translation's: the table allows two kinds, and `transcribe`
        // rows say which Whisper model wrote a transcript.
        kind: "complete",
        agent: Some("speakers"),
        model: ENGINE,
        meeting_id: Some(meeting_id),
        duration_ms: started.elapsed().as_millis() as u32,
        status: if result.is_ok() { "ok" } else { "error" },
        error: result.as_ref().err().map(|e| format!("{e:#}")),
        prompt_tokens: None,
        output_tokens: None,
    };
    if let Err(err) = ai_log::record(pool, entry).await {
        tracing::warn!("couldn't log who spoke: {err:#}");
    }
}

fn talk(turns: &[(u32, u32)]) -> u32 {
    turns.iter().map(|(s, e)| e.saturating_sub(*s)).sum()
}

fn unit(mut v: Vec<f32>) -> Vec<f32> {
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 0.0 {
        v.iter_mut().for_each(|x| *x /= norm);
    }
    v
}

/// How alike two prints are: 1 the same voice, ~0 unrelated (0 when they can't be compared).
pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let (mut dot, mut na, mut nb) = (0f32, 0f32, 0f32);
    for (x, y) in a.iter().zip(b) {
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    if na == 0.0 || nb == 0.0 { 0.0 } else { dot / (na.sqrt() * nb.sqrt()) }
}

/// A print as stored (`BLOB`, f32 little-endian).
pub fn to_blob(print: &[f32]) -> Vec<u8> {
    print.iter().flat_map(|f| f.to_le_bytes()).collect()
}

pub fn from_blob(bytes: &[u8]) -> Vec<f32> {
    bytes
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect()
}

/// Voices that sound the same join (their print the talk-weighted mean); then fragments stay when
/// they sound like someone `known`, else join the voice they sound most like, or go. Voices come
/// out in order of first word.
fn merge(mut voices: Vec<Voice>, known: &[Vec<f32>]) -> Vec<Voice> {
    loop {
        let mut best: Option<(usize, usize, f32)> = None;
        for i in 0..voices.len() {
            for j in i + 1..voices.len() {
                let c = cosine(&voices[i].print, &voices[j].print);
                if c >= SAME_VOICE && best.is_none_or(|(.., b)| c > b) {
                    best = Some((i, j, c));
                }
            }
        }
        let Some((i, j, _)) = best else { break };
        let other = voices.remove(j);
        let one = &mut voices[i];
        let (a, b) = (one.talk_ms as f32, other.talk_ms as f32);
        one.print = unit(one.print.iter().zip(&other.print).map(|(x, y)| x * a + y * b).collect());
        one.turns.extend(other.turns);
        one.talk_ms += other.talk_ms;
    }
    let (mut big, small): (Vec<Voice>, Vec<Voice>) =
        voices.into_iter().partition(|v| v.talk_ms >= FRAGMENT_MS);
    if big.is_empty() {
        // A short recording: everyone said little, and everyone counts.
        big = small;
    } else {
        // A fragment more like someone known than like any voice here is that person saying
        // little; the rest is a voice split off.
        let like_known = |v: &Voice| known.iter().map(|k| cosine(&v.print, k)).fold(f32::MIN, f32::max);
        let like_big = |v: &Voice, big: &[Voice]| {
            big.iter().map(|b| cosine(&v.print, &b.print)).fold(f32::MIN, f32::max)
        };
        let (kept, small): (Vec<Voice>, Vec<Voice>) = small.into_iter().partition(|f| {
            let k = like_known(f);
            k >= FRAGMENT_JOIN && k > like_big(f, &big)
        });
        for fragment in small {
            let nearest = big
                .iter_mut()
                .map(|v| (cosine(&v.print, &fragment.print), v))
                .max_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((c, voice)) = nearest {
                if c >= FRAGMENT_JOIN {
                    voice.turns.extend(fragment.turns);
                    voice.talk_ms += fragment.talk_ms;
                }
            }
        }
        big.extend(kept);
    }
    for v in &mut big {
        v.turns.sort_unstable();
    }
    big.sort_by_key(|v| v.turns.first().map_or(u32::MAX, |t| t.0));
    big
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice(print: &[f32], turns: &[(u32, u32)]) -> Voice {
        Voice {
            print: unit(print.to_vec()),
            talk_ms: talk(turns),
            turns: turns.to_vec(),
        }
    }

    #[test]
    fn merge_joins_a_split_voice_and_fragments() {
        let voices = vec![
            voice(&[1.0, 0.0, 0.0], &[(60_000, 90_000)]),
            voice(&[0.0, 1.0, 0.0], &[(0, 25_000)]),
            // The first voice again (cosine ≈ 0.99): joins it.
            voice(&[1.0, 0.1, 0.0], &[(100_000, 130_000)]),
            // A fragment like the second voice (≈ 0.76): joins it, its print unchanged.
            voice(&[0.6, 1.0, 0.6], &[(40_000, 45_000)]),
            // A fragment like no one: dropped.
            voice(&[0.0, 0.0, 1.0], &[(50_000, 52_000)]),
        ];
        let out = merge(voices, &[]);
        assert_eq!(out.len(), 2);
        // In order of first word.
        assert_eq!(out[0].turns, vec![(0, 25_000), (40_000, 45_000)]);
        assert_eq!(out[0].talk_ms, 30_000);
        assert_eq!(out[1].turns, vec![(60_000, 90_000), (100_000, 130_000)]);
        assert!((cosine(&out[0].print, &[0.0, 1.0, 0.0]) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn short_recordings_keep_everyone() {
        let out = merge(
            vec![
                voice(&[1.0, 0.0], &[(5_000, 9_000)]),
                voice(&[0.0, 1.0], &[(0, 4_000)]),
            ],
            &[],
        );
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].turns[0].0, 0);
    }

    #[test]
    fn a_known_voice_that_says_little_stays_a_voice() {
        let voices = vec![
            voice(&[1.0, 0.0, 0.0], &[(0, 60_000)]),
            // 6 s that sound like the owner's recorded voice: kept, not joined or dropped.
            voice(&[0.1, 0.0, 1.0], &[(70_000, 76_000)]),
            // 3 s like no one: dropped.
            voice(&[0.0, 1.0, 0.0], &[(80_000, 83_000)]),
        ];
        let out = merge(voices, &[unit(vec![0.0, 0.1, 1.0])]);
        assert_eq!(out.len(), 2);
        assert_eq!(out[1].turns, vec![(70_000, 76_000)]);
        // A piece split off a known person's own voice joins it: no extra Speaker n.
        let owen = vec![
            voice(&[1.0, 0.0, 0.0], &[(0, 60_000)]),
            voice(&[0.95, 0.0, 0.3], &[(70_000, 75_000)]),
        ];
        let out = merge(owen, &[unit(vec![1.0, 0.0, 0.0])]);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].talk_ms, 65_000);
    }

    #[test]
    fn prints_round_trip_as_blobs() {
        let p = vec![0.25f32, -1.5, 3.0];
        assert_eq!(from_blob(&to_blob(&p)), p);
        assert_eq!(cosine(&p, &[1.0]), 0.0);
    }

    #[test]
    fn a_print_is_made_of_the_longest_pieces() {
        // 40 s, 12 s, 9 s, 1 s, 0.5 s: 10 s of the 40 s turn, 10 s of the 12 s one, the 9 s one,
        // the 1 s one (30 s), then nothing more.
        let ranges = [
            (0, 500),
            (1_000, 41_000),
            (50_000, 62_000),
            (70_000, 79_000),
            (90_000, 91_000),
        ];
        assert_eq!(
            pieces(&ranges),
            vec![(1_000, 11_000), (50_000, 60_000), (70_000, 79_000), (90_000, 91_000)]
        );
        // Nothing but a short one: that one.
        assert_eq!(pieces(&[(0, 400)]), vec![(0, 400)]);
        assert!(pieces(&[(5, 5)]).is_empty());
        let m = mean(&[(0, 3_000), (0, 1_000)], &[vec![1.0, 0.0], vec![0.0, 1.0]]).unwrap();
        assert!((m[0] - 0.948_683_3).abs() < 1e-5 && (m[1] - 0.316_227_8).abs() < 1e-5);
    }

    /// The bundled models are the pinned files, byte for byte (`resources/models/README.md`).
    #[test]
    fn bundled_models_match_pin() {
        use sha2::Digest;
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join(BUNDLED_MODELS);
        let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let mut lines = Vec::new();
        let mut folders = vec![root.clone()];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(&folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else if path.file_name().is_some_and(|n| n != "NOTICE.md") {
                    let digest = sha2::Sha256::digest(std::fs::read(&path).unwrap());
                    let name = path.strip_prefix(&root).unwrap().to_string_lossy().into_owned();
                    lines.push(format!("{name} {}", hex(&digest)));
                }
            }
        }
        lines.sort();
        assert_eq!(lines.len(), 21);
        assert_eq!(
            hex(&sha2::Sha256::digest(lines.join("\n"))),
            "6731f5994d15627573a32616a3955726a04b9eeaecec5324b6495a30078f9862"
        );
    }
}
