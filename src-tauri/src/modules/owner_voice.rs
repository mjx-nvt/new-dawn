//! The owner's voice (D-095): recorded once in Vietnamese and once in English (the welcome steps,
//! Settings → General), so meetings know the owner even when they say little. Each recording is a
//! read passage then free talk, through the meeting microphone's own chain
//! (`recorder::voice_sample`); its voice is found as in a meeting (the largest voice of the clip)
//! and its print kept app-wide in the registry (`owner_voice`), one per language — a voice in one
//! language is a weaker match in the other. The clips stay in the data folder
//! (`voice/owner-<lang>.wav`) so a new voice model can print them again; nothing leaves the Mac.

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Manager};

use crate::error::AppError;
use crate::kernel::ai::speakers::{self as gateway, MODEL};
use crate::kernel::hub::Hub;
use crate::recorder::session::Recorder;
use crate::recorder::voice_sample::VoiceSample;

/// Registry setting: the prints, as JSON (`Stored`).
const SETTING: &str = "owner_voice";
/// Speech a recording must hold to teach a voice (about 20–30 s of net speech is where
/// enrollment stops gaining much; 15 s is the floor).
pub const MIN_SPEECH_MS: u32 = 15_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum VoiceLang {
    Vi,
    En,
}

impl VoiceLang {
    fn key(self) -> &'static str {
        match self {
            Self::Vi => "vi",
            Self::En => "en",
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Stored {
    model: String,
    samples: Vec<StoredSample>,
}

#[derive(Clone, Serialize, Deserialize)]
struct StoredSample {
    lang: VoiceLang,
    print: Vec<f32>,
    talk_ms: u32,
    recorded_at: String,
}

/// What Settings and the welcome steps show.
#[derive(Debug, Clone, Serialize, Type)]
pub struct OwnerVoice {
    pub samples: Vec<VoiceSampleInfo>,
    /// A recording under way.
    pub recording: Option<Recording>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct VoiceSampleInfo {
    pub lang: VoiceLang,
    /// Speech found in it.
    pub talk_ms: u32,
    pub recorded_at: String,
    /// The recording itself, to listen to (None when its file is gone).
    pub path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct Recording {
    pub lang: VoiceLang,
    pub ms: u32,
    /// The microphone's level now, 0–1.
    pub level: f32,
}

/// The recording under way, if any (app state).
#[derive(Default)]
pub struct Sampling(Mutex<Option<(VoiceLang, VoiceSample)>>);

impl Sampling {
    fn lock(&self) -> std::sync::MutexGuard<'_, Option<(VoiceLang, VoiceSample)>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A sample is recording (a meeting can't start meanwhile).
    pub fn busy(&self) -> bool {
        self.lock().is_some()
    }
}

/// One read-and-write of the stored prints at a time (a recording kept, a forget, a print again).
static STORED: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn folder(app: &AppHandle) -> Result<PathBuf> {
    let dir = crate::kernel::storage::data_dir(app)?.join("voice");
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    Ok(dir)
}

fn clip(app: &AppHandle, lang: VoiceLang) -> Result<PathBuf> {
    Ok(folder(app)?.join(format!("owner-{}.wav", lang.key())))
}

async fn stored(app: &AppHandle) -> Result<Stored> {
    let raw = app.state::<Hub>().app_setting(SETTING).await?;
    Ok(raw
        .and_then(|r| serde_json::from_str(&r).ok())
        .unwrap_or_default())
}

async fn store(app: &AppHandle, stored: &Stored) -> Result<()> {
    app.state::<Hub>()
        .set_app_setting(SETTING, &serde_json::to_string(stored)?)
        .await
}

pub async fn get(app: &AppHandle) -> Result<OwnerVoice> {
    let stored = stored(app).await?;
    let recording = app
        .state::<Sampling>()
        .lock()
        .as_ref()
        .map(|(lang, sample)| Recording {
            lang: *lang,
            ms: sample.ms(),
            level: sample.level(),
        });
    let mut samples: Vec<VoiceSampleInfo> = stored
        .samples
        .into_iter()
        .map(|s| VoiceSampleInfo {
            path: clip(app, s.lang).ok().filter(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned()),
            lang: s.lang,
            talk_ms: s.talk_ms,
            recorded_at: s.recorded_at,
        })
        .collect();
    samples.sort_by_key(|s| s.lang.key());
    Ok(OwnerVoice { samples, recording })
}

/// Starts recording the owner's voice in `lang`; refused while a meeting records or another
/// sample runs.
pub async fn start(app: &AppHandle, lang: VoiceLang) -> Result<OwnerVoice> {
    let dir = folder(app)?;
    {
        let sampling = app.state::<Sampling>();
        // Held while the microphone opens (a fraction of a second): a meeting starting meanwhile
        // waits for it in `session::start` and then sees the sample — and this sees the meeting.
        let mut now = sampling.lock();
        if app.state::<Recorder>().busy() {
            bail!(AppError::invalid("A recording is running — record your voice after it"));
        }
        if now.is_some() {
            bail!(AppError::invalid("Your voice is being recorded already"));
        }
        // What a quit in the middle of a take left behind.
        for lang in [VoiceLang::Vi, VoiceLang::En] {
            let _ = std::fs::remove_file(temp(&dir, lang));
        }
        let sample = tokio::task::block_in_place(|| VoiceSample::start(&temp(&dir, lang)))?;
        *now = Some((lang, sample));
    }
    get(app).await
}

fn temp(dir: &std::path::Path, lang: VoiceLang) -> PathBuf {
    dir.join(format!("owner-{}.recording.wav", lang.key()))
}

/// Stops the recording; `keep`: learn the voice from it (Err when it holds too little speech,
/// and nothing changes), else throw it away.
pub async fn stop(app: &AppHandle, keep: bool) -> Result<OwnerVoice> {
    let Some((lang, sample)) = app.state::<Sampling>().lock().take() else {
        return get(app).await;
    };
    let stopped = tokio::task::spawn_blocking(move || sample.stop()).await;
    let path = match stopped.map_err(anyhow::Error::from).and_then(|r| r) {
        Ok(path) => path,
        Err(err) => {
            let _ = std::fs::remove_file(temp(&folder(app)?, lang));
            return Err(err);
        }
    };
    if !keep {
        let _ = std::fs::remove_file(&path);
        return get(app).await;
    }
    let learned = learn(app, &path).await;
    let (print, talk_ms) = match learned {
        Ok(found) => found,
        Err(err) => {
            let _ = std::fs::remove_file(&path);
            return Err(err);
        }
    };
    std::fs::rename(&path, clip(app, lang)?).context("keeping the voice recording")?;
    let _one = STORED.lock().await;
    let mut stored = stored(app).await?;
    if stored.model != MODEL {
        // Prints of another model can't sit beside these: the other language is printed again
        // (dropped if that fails — this one is the owner's newest word).
        stored = reprint(app, stored).await.unwrap_or_else(|| Stored {
            model: MODEL.to_owned(),
            samples: Vec::new(),
        });
    }
    stored.samples.retain(|s| s.lang != lang);
    stored.samples.push(StoredSample {
        lang,
        print,
        talk_ms,
        recorded_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
    });
    store(app, &stored).await?;
    get(app).await
}

/// The voice of a recording: its largest voice (the owner speaks most), when it said enough.
async fn learn(app: &AppHandle, path: &std::path::Path) -> Result<(Vec<f32>, u32)> {
    let voices = gateway::diarize_unlogged(app, path).await?;
    let Some(voice) = voices.into_iter().max_by_key(|v| v.talk_ms) else {
        bail!(AppError::invalid(
            "No speech was heard — check the microphone in System Settings → Sound, then record again"
        ));
    };
    if voice.talk_ms < MIN_SPEECH_MS {
        bail!(AppError::invalid(format!(
            "Only {} s of speech was heard — read the passage, then keep talking for about half a minute",
            voice.talk_ms / 1000
        )));
    }
    Ok((voice.print, voice.talk_ms))
}

/// The prints printed again from their clips by the current model; a language whose clip is
/// gone is dropped. None when printing failed (the helper, Core ML): kept as it is, tried again
/// next time.
async fn reprint(app: &AppHandle, old: Stored) -> Option<Stored> {
    let mut new = Stored {
        model: MODEL.to_owned(),
        samples: Vec::new(),
    };
    for sample in old.samples {
        let path = clip(app, sample.lang).ok().filter(|p| p.exists());
        let Some(path) = path else {
            continue;
        };
        match learn(app, &path).await {
            Ok((print, talk_ms)) => new.samples.push(StoredSample {
                print,
                talk_ms,
                ..sample
            }),
            Err(err) => {
                tracing::warn!("the owner's {} voice can't be printed again: {err:#}", sample.lang.key());
                return None;
            }
        }
    }
    Some(new)
}

/// The owner's recorded voice prints for the current model (printed again first when another
/// model made them); none when they haven't recorded it.
pub async fn prints(app: &AppHandle) -> Vec<Vec<f32>> {
    let _one = STORED.lock().await;
    let stored = match stored(app).await {
        Ok(stored) => stored,
        Err(err) => {
            tracing::warn!("couldn't read the owner's voice: {err:#}");
            return Vec::new();
        }
    };
    if stored.samples.is_empty() {
        return Vec::new();
    }
    let stored = if stored.model == MODEL {
        stored
    } else {
        let Some(new) = reprint(app, stored).await else {
            return Vec::new();
        };
        if let Err(err) = store(app, &new).await {
            tracing::warn!("couldn't keep the owner's voice: {err:#}");
        }
        new
    };
    stored.samples.into_iter().map(|s| s.print).collect()
}

/// Forgets the owner's recorded voice in `lang`, or both; their clips go too.
pub async fn forget(app: &AppHandle, lang: Option<VoiceLang>) -> Result<OwnerVoice> {
    let _one = STORED.lock().await;
    let mut stored = stored(app).await?;
    for gone in [VoiceLang::Vi, VoiceLang::En]
        .into_iter()
        .filter(|l| lang.is_none_or(|x| x == *l))
    {
        stored.samples.retain(|s| s.lang != gone);
        let _ = std::fs::remove_file(clip(app, gone)?);
    }
    store(app, &stored).await?;
    drop(_one);
    get(app).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_prints_round_trip() {
        let stored = Stored {
            model: MODEL.to_owned(),
            samples: vec![StoredSample {
                lang: VoiceLang::Vi,
                print: vec![0.5, -0.25],
                talk_ms: 24_000,
                recorded_at: "2026-12-22T05:00:00.000Z".into(),
            }],
        };
        let back: Stored = serde_json::from_str(&serde_json::to_string(&stored).unwrap()).unwrap();
        assert_eq!(back.samples[0].lang, VoiceLang::Vi);
        assert_eq!(back.samples[0].print, vec![0.5, -0.25]);
        // Unreadable or missing: nothing recorded.
        let none: Stored = serde_json::from_str("{}").unwrap_or_default();
        assert!(none.samples.is_empty());
    }
}
