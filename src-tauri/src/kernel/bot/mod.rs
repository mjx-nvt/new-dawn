//! The companion notetaker (D-096): a second participant, run by New Dawn on this Mac, that
//! joins a Google Meet or Teams meeting beside the owner — to hear everyone straight from the
//! platform and to read who is speaking. See `docs/plan-bot.md`.

pub mod cdp;
pub mod session;

use std::path::Path;

use anyhow::{Context, Result};
use serde_json::{Value, json};

use cdp::{Browser, Event};

/// Chrome's flags for the notetaker: its own window, sound muted (the owner hears the meeting in
/// their own app), a camera and microphone it turns off — and that show black and say nothing even
/// if a page turns them on (`quiet` files in its profile) —, no throttling when hidden, no
/// automation banner, English pages (the join steps look for English words).
pub fn flags(profile: &Path) -> Result<Vec<String>> {
    let (silence, black) = quiet(profile)?;
    let mut flags: Vec<String> = [
        "--no-first-run",
        "--no-startup-window",
        "--no-default-browser-check",
        "--mute-audio",
        "--use-fake-ui-for-media-stream",
        "--use-fake-device-for-media-stream",
        "--autoplay-policy=no-user-gesture-required",
        "--disable-background-timer-throttling",
        "--disable-backgrounding-occluded-windows",
        "--disable-renderer-backgrounding",
        "--disable-blink-features=AutomationControlled",
        "--lang=en-US",
        "--window-size=960,640",
        // Chrome opens the meeting and nothing else (rule 3, D-096).
        "--disable-background-networking",
        "--disable-sync",
        "--disable-component-update",
        "--disable-domain-reliability",
        "--disable-default-apps",
        "--no-pings",
    ]
    .map(str::to_owned)
    .to_vec();
    flags.push(format!("--use-file-for-fake-audio-capture={}", silence.display()));
    flags.push(format!("--use-file-for-fake-video-capture={}", black.display()));
    Ok(flags)
}

/// A second of silence (WAV) and a black frame (Y4M) for Chrome's fake devices, in `profile`.
fn quiet(profile: &Path) -> Result<(std::path::PathBuf, std::path::PathBuf)> {
    std::fs::create_dir_all(profile)?;
    let silence = profile.join("silence.wav");
    if !silence.exists() {
        let mut wav = crate::recorder::saver::WavWriter::create(&silence)?;
        wav.write(&[0.0; 16_000])?;
        wav.finish()?;
    }
    let black = profile.join("black.y4m");
    if !black.exists() {
        let (w, h) = (320usize, 240usize);
        let mut y4m = format!("YUV4MPEG2 W{w} H{h} F1:1 Ip A1:1 C420jpeg\nFRAME\n").into_bytes();
        y4m.extend(std::iter::repeat_n(16u8, w * h));
        y4m.extend(std::iter::repeat_n(128u8, w * h / 2));
        std::fs::write(&black, y4m)?;
    }
    Ok((silence, black))
}

/// The notetaker's name and its consent message, from the owner's name (Settings → General).
pub fn introduce(owner: &str) -> (String, String) {
    let owner = owner.trim();
    if owner.is_empty() {
        return (
            "New Dawn notetaker".into(),
            "Hi — I'm a New Dawn notetaker. I'm recording audio for meeting notes; the recording stays on the computer that sent me. / Xin chào — tôi là trợ lý ghi chép New Dawn, ghi âm cho biên bản cuộc họp; bản ghi chỉ lưu trên máy đã gửi tôi vào.".into(),
        );
    }
    (
        format!("{owner}'s notetaker · New Dawn"),
        format!(
            "Hi — I'm {owner}'s notetaker (New Dawn). I'm recording audio for {owner}'s meeting notes; the recording stays on {owner}'s computer. / Xin chào — tôi là trợ lý ghi chép của {owner} (New Dawn), ghi âm cho biên bản cuộc họp; bản ghi chỉ lưu trên máy của {owner}."
        ),
    )
}

/// The script every page of the notetaker runs before its own (`resources/bot/capture.js`).
pub const CAPTURE: &str = include_str!("../../../resources/bot/capture.js");

/// A page of the notetaker's browser, attached and listening to `__nd`.
pub struct Page {
    pub session: String,
}

impl Page {
    /// A new window, its page attached, the binding added and `scripts` set to run first.
    pub async fn open(browser: &Browser, scripts: &[&str]) -> Result<Self> {
        let target = browser
            .call(
                None,
                "Target.createTarget",
                // Minimised from the start: the owner's screen is theirs; "Show notetaker" opens it.
                json!({ "url": "about:blank", "newWindow": true, "windowState": "minimized" }),
            )
            .await?;
        let target = target["targetId"].as_str().context("no target")?.to_owned();
        let attached = browser
            .call(None, "Target.attachToTarget", json!({ "targetId": target, "flatten": true }))
            .await?;
        let session = attached["sessionId"].as_str().context("no session")?.to_owned();
        let s = Some(session.as_str());
        browser.call(s, "Page.enable", json!({})).await?;
        browser.call(s, "Runtime.enable", json!({})).await?;
        browser.call(s, "Runtime.addBinding", json!({ "name": "__nd" })).await?;
        for script in scripts {
            browser
                .call(s, "Page.addScriptToEvaluateOnNewDocument", json!({ "source": script }))
                .await?;
        }
        Ok(Self { session })
    }

    pub async fn go(&self, browser: &Browser, url: &str) -> Result<()> {
        browser
            .call(Some(&self.session), "Page.navigate", json!({ "url": url }))
            .await
            .map(|_| ())
    }

    pub async fn eval(&self, browser: &Browser, expression: &str) -> Result<Value> {
        let answer = browser
            .call(
                Some(&self.session),
                "Runtime.evaluate",
                json!({ "expression": expression, "returnByValue": true }),
            )
            .await?;
        Ok(answer["result"]["value"].clone())
    }
}

/// A message the page sent through `__nd`, when `event` is one.
pub fn message(event: &Event) -> Option<Value> {
    (event.method == "Runtime.bindingCalled" && event.params["name"] == "__nd")
        .then(|| serde_json::from_str(event.params["payload"].as_str()?).ok())
        .flatten()
}

/// An audio message's samples (f32 little-endian, 16 kHz mono) and the wall-clock ms of the first.
pub fn audio(message: &Value) -> Option<(f64, Vec<f32>)> {
    use base64::Engine;
    if message["t"] != "audio" {
        return None;
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(message["d"].as_str()?)
        .ok()?;
    let samples = bytes
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect();
    Some((message["at"].as_f64()?, samples))
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::anyhow;
    use std::time::Duration;

    /// Waits up to `limit` for the next message the page sends.
    pub async fn next_message(
        events: &mut tokio::sync::mpsc::Receiver<Event>,
        limit: Duration,
    ) -> Result<Option<Value>> {
        let deadline = tokio::time::Instant::now() + limit;
        loop {
            let event = match tokio::time::timeout_at(deadline, events.recv()).await {
                Ok(Some(event)) => event,
                Ok(None) => return Err(anyhow!("the notetaker's browser closed")),
                Err(_) => return Ok(None),
            };
            if let Some(message) = message(&event) {
                return Ok(Some(message));
            }
        }
    }

    /// `cargo test notetaker_hears_a_webrtc_call -- --ignored --nocapture`: Chrome (muted) opens a
    /// page where one RTCPeerConnection sends a 440 Hz tone to another; the capture script must
    /// hand New Dawn the tone through the binding, at 16 kHz.
    #[test]
    #[ignore]
    fn notetaker_hears_a_webrtc_call() {
        // The page never plays the call itself (Teams doesn't either): the capture script must
        // make Chrome hand Web Audio real sound anyway.
        let page = r#"<!doctype html><script>
(async () => {
  const ctx = new AudioContext(); const osc = ctx.createOscillator(); osc.frequency.value = 440;
  const dest = ctx.createMediaStreamDestination(); osc.connect(dest); osc.start();
  const a = new RTCPeerConnection(), b = new RTCPeerConnection();
  a.onicecandidate = (e) => e.candidate && b.addIceCandidate(e.candidate);
  b.onicecandidate = (e) => e.candidate && a.addIceCandidate(e.candidate);
  dest.stream.getTracks().forEach((t) => a.addTrack(t, dest.stream));
  const offer = await a.createOffer(); await a.setLocalDescription(offer); await b.setRemoteDescription(offer);
  const answer = await b.createAnswer(); await b.setLocalDescription(answer); await a.setRemoteDescription(answer);
})();
</script>"#;
        let dir = std::env::temp_dir().join(format!("newdawn-notetaker-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("call.html");
        std::fs::write(&file, page).unwrap();
        tauri::async_runtime::block_on(async {
            let profile = dir.join("profile");
            let (browser, mut events) = Browser::launch(&profile, &flags(&profile).unwrap()).unwrap();
            let page = Page::open(&browser, &[CAPTURE]).await.unwrap();
            page.go(&browser, &format!("file://{}", file.display())).await.unwrap();
            let (mut samples, mut tracks, mut first) = (Vec::new(), 0, None);
            let started = std::time::Instant::now();
            while started.elapsed() < Duration::from_secs(8) && samples.len() < 16_000 * 3 {
                let Some(m) = next_message(&mut events, Duration::from_secs(8)).await.unwrap() else {
                    break;
                };
                if m["t"] == "track" {
                    tracks += 1;
                }
                if let Some((at, s)) = audio(&m) {
                    first.get_or_insert(at);
                    samples.extend(s);
                }
            }
            let rms = (samples.iter().map(|x| x * x).sum::<f32>() / samples.len().max(1) as f32).sqrt();
            // 440 Hz at 16 kHz: about 55 zero crossings in 1000 samples.
            let crossings = samples
                .windows(2)
                .skip(samples.len().saturating_sub(16_000))
                .filter(|w| (w[0] < 0.0) != (w[1] < 0.0))
                .count();
            eprintln!(
                "notetaker heard {} tracks, {:.1} s, rms {rms:.3}, {crossings} zero crossings in the last second, first sample at {:?}",
                tracks,
                samples.len() as f32 / 16_000.0,
                first
            );
            assert!(tracks >= 1, "the remote track was seen");
            assert!(samples.len() >= 16_000, "a second of audio");
            assert!(rms > 0.05, "the tone, not silence");
            assert!((800..=960).contains(&crossings), "440 Hz → ~880 crossings a second");
            drop(browser);
        });
        let _ = std::fs::remove_dir_all(dir);
    }
}
