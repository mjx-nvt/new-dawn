//! The call's channel with the notetaker (D-096). The notetaker hears everyone straight from the
//! platform, cleaner than the Mac's own call audio; but the platform also sends it the owner's
//! voice, a moment late, which the Mac's call audio never has (a meeting app doesn't play your
//! own voice back). So, 20 ms at a time, the call's channel becomes the notetaker's audio while it
//! was in the meeting and actually heard something — not where the owner's microphone hears them
//! speaking, and not where its audio is silent beside the Mac's (before its sound flowed, a
//! glitch): there it stays the Mac's call audio. Microphone = the owner, call = everyone else, as
//! the transcript has always read the two channels (D-051). Read and written a frame at a time.

use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use anyhow::{Context, Result};

use super::saver::{RATE, WavWriter};

/// 20 ms frames.
const FRAME: usize = RATE as usize / 50;
/// The owner speaks on the microphone when a frame is louder than this many times its quiet
/// level (and an absolute floor)…
const OVER_QUIET: f32 = 4.0;
const FLOOR: f32 = 0.012;
/// …from a little before to well after: their voice reaches the notetaker up to ~0.6 s late.
const BEFORE_FRAMES: usize = 5;
const AFTER_FRAMES: usize = 45;
/// The notetaker's frame is used when at least this loud beside the Mac's (else it heard nothing).
const HEARD: f32 = 0.25;

/// A 16-bit mono WAV of `saver`'s own making, read a frame at a time.
struct Frames(BufReader<File>);

impl Frames {
    fn open(path: &Path) -> Result<Self> {
        let mut file = File::open(path).with_context(|| format!("reading {}", path.display()))?;
        file.seek(SeekFrom::Start(44))?;
        Ok(Self(BufReader::new(file)))
    }

    /// The next frame (shorter at the end, empty after it).
    fn next(&mut self) -> Result<Vec<f32>> {
        let mut bytes = vec![0u8; FRAME * 2];
        let mut got = 0;
        while got < bytes.len() {
            match self.0.read(&mut bytes[got..])? {
                0 => break,
                n => got += n,
            }
        }
        Ok(bytes[..got - got % 2]
            .chunks_exact(2)
            .map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / f32::from(i16::MAX))
            .collect())
    }
}

fn rms(frame: &[f32]) -> f32 {
    (frame.iter().map(|x| x * x).sum::<f32>() / frame.len().max(1) as f32).sqrt()
}

/// For each frame of `mic`, whether the owner is speaking (or just spoke).
fn owner_speaking(levels: &[f32]) -> Vec<bool> {
    let mut sorted = levels.to_vec();
    sorted.sort_by(f32::total_cmp);
    let quiet = sorted.get(sorted.len() / 5).copied().unwrap_or(0.0);
    let threshold = (quiet * OVER_QUIET).max(FLOOR);
    let mut speaking = vec![false; levels.len()];
    for (k, level) in levels.iter().enumerate() {
        if *level > threshold {
            let (from, to) = (k.saturating_sub(BEFORE_FRAMES), (k + AFTER_FRAMES + 1).min(levels.len()));
            speaking[from..to].iter_mut().for_each(|s| *s = true);
        }
    }
    speaking
}

/// Rewrites `folder/call.wav` with the notetaker's audio where it was in (`joined`, ms) and heard
/// something; the notetaker's file goes once it is written. False (nothing changed) when the
/// meeting kept no separate channels or the notetaker was never in.
pub fn splice(folder: &Path, joined: &[(u32, u32)]) -> Result<bool> {
    let (mic, call, notetaker) = (
        folder.join("mic.wav"),
        folder.join("call.wav"),
        folder.join(crate::kernel::bot::session::AUDIO),
    );
    if joined.is_empty() || !mic.is_file() || !call.is_file() || !notetaker.is_file() {
        return Ok(false);
    }
    let mut levels = Vec::new();
    let mut frames = Frames::open(&mic)?;
    loop {
        let frame = frames.next()?;
        if frame.is_empty() {
            break;
        }
        levels.push(rms(&frame));
    }
    let owner = owner_speaking(&levels);
    let (mut call_frames, mut theirs) = (Frames::open(&call)?, Frames::open(&notetaker)?);
    let next = folder.join("call.spliced.wav");
    let mut out = WavWriter::create(&next)?;
    for k in 0.. {
        let mac = call_frames.next()?;
        if mac.is_empty() {
            break;
        }
        let heard = theirs.next()?;
        let ms = (k * 20) as u32;
        let inside = joined.iter().any(|(s, e)| ms >= *s && ms < *e);
        let use_theirs = inside
            && !owner.get(k).copied().unwrap_or(false)
            && heard.len() == mac.len()
            && rms(&heard) > 0.0
            && rms(&heard) >= HEARD * rms(&mac);
        out.write(if use_theirs { &heard } else { &mac })?;
    }
    out.finish()?;
    std::fs::rename(&next, &call).context("keeping the call's channel")?;
    let _ = std::fs::remove_file(&notetaker);
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(path: &Path, samples: &[f32]) {
        let mut w = WavWriter::create(path).unwrap();
        w.write(samples).unwrap();
        w.finish().unwrap();
    }

    fn read(path: &Path) -> Vec<f32> {
        let mut frames = Frames::open(path).unwrap();
        let mut all = Vec::new();
        loop {
            let f = frames.next().unwrap();
            if f.is_empty() {
                break;
            }
            all.extend(f);
        }
        all
    }

    #[test]
    fn the_owner_is_the_macs_and_the_rest_the_notetakers() {
        let dir = std::env::temp_dir().join(format!("newdawn-splice-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let second = RATE as usize;
        // 5 s: the owner speaks in second 1 (on the microphone, and late in the notetaker's audio);
        // someone else in seconds 3–4; the notetaker heard nothing in second 4 (a glitch).
        let mut mic = vec![0.001f32; 5 * second];
        mic[second..2 * second].iter_mut().for_each(|x| *x = 0.2);
        let call = vec![0.3f32; 5 * second];
        let mut notetaker = vec![0.7f32; 6 * second]; // longer: after Stop
        notetaker[4 * second..5 * second].iter_mut().for_each(|x| *x = 0.0);
        wav(&dir.join("mic.wav"), &mic);
        wav(&dir.join("call.wav"), &call);
        wav(&dir.join(crate::kernel::bot::session::AUDIO), &notetaker);
        // In from 0.5 s on.
        assert!(splice(&dir, &[(500, 6_000)]).unwrap());
        let out = read(&dir.join("call.wav"));
        assert_eq!(out.len(), 5 * second, "as long as the recording");
        let near = |x: f32, y: f32| (x - y).abs() < 0.01;
        assert!(near(out[second / 4], 0.3), "before it was in: the Mac's");
        assert!(near(out[3 * second / 4], 0.7), "in, nobody on the mic: the notetaker's");
        assert!(near(out[second + second / 2], 0.3), "the owner speaking: the Mac's");
        assert!(near(out[2 * second + second / 2], 0.3), "just after (the late copy): the Mac's");
        assert!(near(out[3 * second + second / 2], 0.7), "someone else: the notetaker's");
        assert!(near(out[4 * second + second / 2], 0.3), "the notetaker heard nothing: the Mac's");
        assert!(!dir.join(crate::kernel::bot::session::AUDIO).exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
