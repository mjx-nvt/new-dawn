//! Who spoke (D-093): the fourth AI capability beside `transcribe()`, `complete()` and
//! `translate()`. sherpa-onnx on the CPU: pyannote segmentation 3.0 (bundled, 6 MB) finds who
//! speaks when, TitaNet-large (downloaded, Settings → Models) turns each voice into a print, and
//! prints are compared by cosine. Small models: they run beside Whisper or Qwen and hold no
//! AI-queue turn; one diarization runs at a time.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

use anyhow::{Context, Result};
use sherpa_onnx::{
    OfflineSpeakerDiarization, OfflineSpeakerDiarizationConfig, SpeakerEmbeddingExtractor,
    SpeakerEmbeddingExtractorConfig,
};
use sqlx::SqlitePool;
use tauri::path::BaseDirectory;
use tauri::{AppHandle, Manager};

use crate::kernel::ai::log::{self as ai_log, AiLogEntry};
use crate::kernel::ai::models::ModelStore;

/// Ships inside the app beside the VAD (`resources/models/README.md`).
pub const BUNDLED_SEGMENTATION: &str = "models/pyannote-segmentation-3.0.onnx";

const SAMPLE_RATE: i32 = 16_000;
/// 4 threads diarized 30 minutes in 264 s on an M1 Pro; 8 took 434 s (D-093).
const THREADS: i32 = 4;
/// sherpa's clustering threshold: 0.8 splits a voice rather than joining two (D-051, D-093).
const CLUSTER_THRESHOLD: f32 = 0.8;
/// Two clusters this alike are one voice split in two (measured: 0.87–0.92 within a voice;
/// two different people at 0.75 in one meeting, so lower would join them).
const SAME_VOICE: f32 = 0.85;
/// A voice with less speech than this is a fragment: it joins the voice it sounds most like…
const FRAGMENT_MS: u32 = 20_000;
/// …when it is at least this alike; else it's dropped (noise, laughter, a word).
const FRAGMENT_JOIN: f32 = 0.5;
/// A print is made of up to this much of a voice's longest turns…
const PRINT_MS: u32 = 30_000;
/// …each at least this long (a shorter one only when there is nothing else)…
const MIN_TURN_MS: u32 = 1_000;
/// …and at most this long: TitaNet takes ~123 s at a time, and an ONNX error is a C++ exception
/// that aborts the app (a 125 s turn did, in an 88-minute meeting).
const MAX_PIECE_MS: u32 = 20_000;

/// One voice found in a recording: when it spoke and its print (unit length).
#[derive(Debug, Clone)]
pub struct Voice {
    pub turns: Vec<(u32, u32)>,
    pub print: Vec<f32>,
    pub talk_ms: u32,
}

static ONE_AT_A_TIME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Who speaks when in `samples` (16 kHz mono), one `Voice` per person, in order of first word.
/// `progress` gets 0–100. Can't be stopped once started (sherpa's callback can't cancel):
/// ≈ 9 minutes for an hour of audio.
pub async fn diarize(
    app: &AppHandle,
    pool: &SqlitePool,
    meeting_id: &str,
    samples: Vec<f32>,
    progress: impl Fn(u32) + Send + 'static,
) -> Result<Vec<Voice>> {
    let voices = app.state::<ModelStore>().voice_model()?;
    let segmentation = app
        .path()
        .resolve(BUNDLED_SEGMENTATION, BaseDirectory::Resource)?;
    let _turn = ONE_AT_A_TIME.lock().await;
    let started = Instant::now();
    let result =
        tokio::task::spawn_blocking(move || run(&segmentation, &voices, &samples, progress))
            .await
            .map_err(anyhow::Error::from)
            .and_then(|r| r);
    log(pool, meeting_id, started, &result).await;
    result
}

/// One print of the audio in `ranges` (ms) of `samples` (16 kHz mono): the owner's microphone.
pub async fn print_of(
    app: &AppHandle,
    pool: &SqlitePool,
    meeting_id: &str,
    samples: Vec<f32>,
    ranges: Vec<(u32, u32)>,
) -> Result<Option<Vec<f32>>> {
    let model = app.state::<ModelStore>().voice_model()?;
    let started = Instant::now();
    let result = tokio::task::spawn_blocking(move || Ok(print(&extractor(&model)?, &samples, &ranges)))
        .await
        .map_err(anyhow::Error::from)
        .and_then(|r| r);
    log(pool, meeting_id, started, &result).await;
    result
}

/// What `ai_log` calls this engine (`kind` stays `complete`, as translation's: the table allows two
/// kinds, and `transcribe` rows say which Whisper model wrote a transcript).
const ENGINE: &str = "sherpa-onnx titanet-large";

async fn log<T>(pool: &SqlitePool, meeting_id: &str, started: Instant, result: &Result<T>) {
    let entry = AiLogEntry {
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

fn run(
    segmentation: &Path,
    voices: &Path,
    samples: &[f32],
    progress: impl Fn(u32),
) -> Result<Vec<Voice>> {
    let mut config = OfflineSpeakerDiarizationConfig::default();
    config.segmentation.pyannote.model = Some(path_text(segmentation));
    config.segmentation.num_threads = THREADS;
    config.embedding.model = Some(path_text(voices));
    config.embedding.num_threads = THREADS;
    config.clustering.num_clusters = -1;
    config.clustering.threshold = CLUSTER_THRESHOLD;
    let diarizer =
        OfflineSpeakerDiarization::create(&config).context("loading the speaker models")?;
    let result = diarizer
        .process_with_callback(samples, |done, total| {
            progress((done.max(0) as u32 * 100) / total.max(1) as u32)
        })
        .context("finding who spoke")?;
    let mut clusters: BTreeMap<i32, Vec<(u32, u32)>> = BTreeMap::new();
    for s in result.sort_by_start_time() {
        let (start, end) = ((s.start * 1000.0) as u32, (s.end * 1000.0) as u32);
        if end > start {
            clusters.entry(s.speaker).or_default().push((start, end));
        }
    }
    drop(diarizer);
    let extractor = extractor(voices)?;
    let found = clusters
        .into_values()
        .filter_map(|turns| {
            let print = print(&extractor, samples, &turns)?;
            Some(Voice {
                talk_ms: talk(&turns),
                turns,
                print,
            })
        })
        .collect();
    Ok(merge(found))
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn extractor(model: &Path) -> Result<SpeakerEmbeddingExtractor> {
    SpeakerEmbeddingExtractor::create(&SpeakerEmbeddingExtractorConfig {
        model: Some(path_text(model)),
        num_threads: THREADS,
        debug: false,
        provider: None,
    })
    .context("loading the voice model")
}

/// The talk-weighted mean of the prints of a voice's longest turns (up to `PRINT_MS`).
fn print(extractor: &SpeakerEmbeddingExtractor, samples: &[f32], turns: &[(u32, u32)]) -> Option<Vec<f32>> {
    let mut longest = turns.to_vec();
    longest.sort_by_key(|(s, e)| std::cmp::Reverse(e.saturating_sub(*s)));
    let mut sum = vec![0f32; extractor.dim().max(0) as usize];
    let mut used = 0u32;
    for (start, end) in longest {
        if end <= start {
            continue;
        }
        if used >= PRINT_MS || (end - start < MIN_TURN_MS && used > 0) {
            break;
        }
        let end = end.min(start + MAX_PIECE_MS);
        let at = |ms: u32| ((ms as usize) * SAMPLE_RATE as usize / 1000).min(samples.len());
        let stream = extractor.create_stream()?;
        stream.accept_waveform(SAMPLE_RATE, &samples[at(start)..at(end)]);
        stream.input_finished();
        if !extractor.is_ready(&stream) {
            continue;
        }
        let one = unit(extractor.compute(&stream)?);
        let weight = (end - start) as f32;
        sum.iter_mut().zip(&one).for_each(|(s, x)| *s += x * weight);
        used += end - start;
    }
    (used > 0).then(|| unit(sum))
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

/// sherpa splits a voice rather than join two: the parts that sound the same join (their print
/// the talk-weighted mean); then fragments join the voice they sound most like, or go. Voices come
/// out in order of first word.
fn merge(mut voices: Vec<Voice>) -> Vec<Voice> {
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
        let out = merge(voices);
        assert_eq!(out.len(), 2);
        // In order of first word.
        assert_eq!(out[0].turns, vec![(0, 25_000), (40_000, 45_000)]);
        assert_eq!(out[0].talk_ms, 30_000);
        assert_eq!(out[1].turns, vec![(60_000, 90_000), (100_000, 130_000)]);
        assert!((cosine(&out[0].print, &[0.0, 1.0, 0.0]) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn short_recordings_keep_everyone() {
        let out = merge(vec![
            voice(&[1.0, 0.0], &[(5_000, 9_000)]),
            voice(&[0.0, 1.0], &[(0, 4_000)]),
        ]);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].turns[0].0, 0);
    }

    #[test]
    fn prints_round_trip_as_blobs() {
        let p = vec![0.25f32, -1.5, 3.0];
        assert_eq!(from_blob(&to_blob(&p)), p);
        assert_eq!(cosine(&p, &[1.0]), 0.0);
    }

    fn sha256(path: &Path) -> String {
        use sha2::Digest;
        sha2::Sha256::digest(std::fs::read(path).unwrap())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// The bundled segmentation model is the pinned file, byte for byte.
    #[test]
    fn bundled_segmentation_matches_pin() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join(BUNDLED_SEGMENTATION);
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 5_992_913);
        assert_eq!(
            sha256(&path),
            "220ad67ca923bef2fa91f2390c786097bf305bceb5e261d4af67b38e938e1079"
        );
    }

    /// The sherpa-onnx library linked in is the pinned release archive: the crate's build script
    /// downloads it unchecked (`scripts/release-local.sh` also refuses to publish otherwise).
    #[test]
    fn sherpa_library_matches_pin() {
        let archive = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/sherpa-onnx-prebuilt/sherpa-onnx-v2.0.4-osx-arm64-static-lib.tar.bz2");
        if archive.exists() {
            assert_eq!(
                sha256(&archive),
                "9ad41dac6b0dec78a6750a494eb596c9eadce91e0f232bfe1b361b1ced7cd25e"
            );
        }
    }
}
