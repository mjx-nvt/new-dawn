//! The owner's voice sample (D-095): the microphone alone, through the same chain as a meeting's
//! microphone (`MicChain`), to a 16 kHz WAV — so the voice it teaches sounds as in their meetings.
//! The callback hands chunks to a bounded channel (`mic.rs`, never blocks); a thread of its own
//! does the rest and stops at `MAX_MS`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{RecvTimeoutError, sync_channel};
use std::thread::JoinHandle;
use std::time::Duration;

use anyhow::{Context, Result, anyhow};

use super::mixer::{MicChain, Shared};
use super::saver::{RATE, WavWriter};

/// A sample stops by itself after this long.
pub const MAX_MS: u32 = 90_000;
/// The microphone's 100 ms chunks waiting for the thread (about 6 s).
const CHUNKS: usize = 64;

pub struct VoiceSample {
    path: PathBuf,
    stop: Arc<AtomicBool>,
    /// The last chunk's level (RMS 0–1, f32 bits) and the length so far.
    level: Arc<AtomicU32>,
    written_ms: Arc<AtomicU32>,
    thread: JoinHandle<Result<()>>,
}

impl VoiceSample {
    /// Starts recording to `path`; Err when the microphone can't be opened.
    pub fn start(path: &Path) -> Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let level = Arc::new(AtomicU32::new(0));
        let written_ms = Arc::new(AtomicU32::new(0));
        let (ready_tx, ready_rx) = sync_channel::<Result<()>>(1);
        let thread = {
            let (path, stop, level, written_ms) =
                (path.to_owned(), stop.clone(), level.clone(), written_ms.clone());
            std::thread::Builder::new()
                .name("voice-sample".into())
                .spawn(move || -> Result<()> {
                    let (tx, rx) = sync_channel(CHUNKS);
                    let opened = super::mic::start(tx, Arc::new(Shared::default())).and_then(|mic| {
                        let chain = MicChain::new(mic.sample_rate)?;
                        let wav = WavWriter::create(&path)?;
                        Ok((mic, chain, wav))
                    });
                    let (mic, mut chain, mut wav) = match opened {
                        Ok(open) => {
                            let _ = ready_tx.send(Ok(()));
                            open
                        }
                        Err(err) => {
                            let _ = ready_tx.send(Err(err));
                            return Ok(());
                        }
                    };
                    let mut samples = 0u64;
                    while !stop.load(Ordering::Relaxed) && samples < u64::from(MAX_MS) * 16 {
                        match rx.recv_timeout(Duration::from_millis(200)) {
                            Ok(chunk) => {
                                let out = chain.process(&chunk)?;
                                let rms = (out.iter().map(|s| s * s).sum::<f32>()
                                    / out.len().max(1) as f32)
                                    .sqrt();
                                level.store(rms.to_bits(), Ordering::Relaxed);
                                wav.write(&out)?;
                                samples += out.len() as u64;
                                written_ms.store(
                                    (samples * 1000 / u64::from(RATE)) as u32,
                                    Ordering::Relaxed,
                                );
                            }
                            Err(RecvTimeoutError::Timeout) => {}
                            Err(RecvTimeoutError::Disconnected) => break,
                        }
                    }
                    drop(mic);
                    wav.finish()?;
                    Ok(())
                })
                .context("starting the voice sample")?
        };
        ready_rx
            .recv()
            .map_err(|_| anyhow!("the voice sample stopped before it started"))??;
        Ok(Self {
            path: path.to_owned(),
            stop,
            level,
            written_ms,
            thread,
        })
    }

    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }

    pub fn ms(&self) -> u32 {
        self.written_ms.load(Ordering::Relaxed)
    }

    /// Stops it (blocks until the file is closed: call off the async runtime); its file.
    pub fn stop(self) -> Result<PathBuf> {
        self.stop.store(true, Ordering::Relaxed);
        self.thread
            .join()
            .map_err(|_| anyhow!("the voice sample's thread panicked"))??;
        Ok(self.path)
    }
}

#[cfg(test)]
mod tests {
    /// Live (`cargo test voice_sample_records -- --ignored --nocapture`): 3 s from the microphone
    /// into a 16 kHz WAV, with its level.
    #[test]
    #[ignore]
    fn voice_sample_records() {
        let path = std::env::temp_dir().join("newdawn-voice-sample-test.wav");
        let sample = super::VoiceSample::start(&path).unwrap();
        let mut peak = 0f32;
        for _ in 0..30 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            peak = peak.max(sample.level());
        }
        let ms = sample.ms();
        let path = sample.stop().unwrap();
        let bytes = std::fs::metadata(&path).unwrap().len();
        eprintln!("voice sample: {ms} ms, {bytes} bytes, peak level {peak:.4}");
        assert!((2_500..=3_500).contains(&ms), "{ms} ms");
        // 16 kHz 16-bit mono: 32 bytes a millisecond, to the stop (a chunk or two after `ms`).
        let written = (bytes - 44) / 32;
        assert!((2_500..=3_700).contains(&written), "{written} ms in the file");
        std::fs::remove_file(path).unwrap();
    }
}
