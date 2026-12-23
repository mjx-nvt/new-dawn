//! A notetaker in one meeting (D-096): Chrome opened on the link with the capture script and the
//! platform's own script. When one is sent it is the recording — this Mac's microphone and sound
//! play no part: the page's messages become its state, the meeting's audio (the recording's WAV,
//! on a clock that runs only while it is in the meeting and the recording isn't paused) and what
//! the platform says about who speaks (`notetaker.json`). Stop makes it leave; Chrome closes with
//! it.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use specta::Type;
use tokio::sync::{mpsc, oneshot};

use super::cdp::Browser;
use super::{CAPTURE, Page, audio, flags, message};
use crate::recorder::mixer::Shared;
use crate::recorder::saver::{RATE, WavWriter};

/// The platform's join, captions and leave steps (`resources/bot/`).
const MEET: &str = include_str!("../../../resources/bot/meet.js");
const TEAMS: &str = include_str!("../../../resources/bot/teams.js");

/// Alone and hearing nothing this long, once others were there (everyone left): it leaves.
const ALONE: Duration = Duration::from_secs(60);
/// Waiting this long — to be let in, or in with nobody else yet: it gives up.
const WAIT: Duration = Duration::from_secs(10 * 60);
/// Its page's leave steps.
const LEAVE: &str = "window.__ndLeave && window.__ndLeave()";
/// A caption row is shown a moment after the words: its start is moved back by this much…
const CAPTION_LAG_MS: f64 = 1_000.0;
/// …and a speaking mark a little after the voice.
const MARK_LAG_MS: f64 = 300.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    Meet,
    Teams,
}

impl Platform {
    /// The platform of a meeting link; Err with what to do instead (Zoom: recorded on this Mac).
    pub fn of(link: &str) -> Result<(Self, String)> {
        let link = link.trim();
        // As the Start dialog reads it: any scheme, in any case.
        let bare = link.split_once("://").map_or(link, |(_, rest)| rest);
        let host = bare
            .split(['/', '?', '#', ' '])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        let url = format!("https://{bare}");
        match host.as_str() {
            // English pages: the join steps look for English words.
            "meet.google.com" => Ok((Self::Meet, format!("{url}{}hl=en", if url.contains('?') { '&' } else { '?' }))),
            "teams.microsoft.com" | "teams.live.com" | "teams.cloud.microsoft" => Ok((Self::Teams, url)),
            h if h == "zoom.us" || h.ends_with(".zoom.us") => Err(crate::error::AppError::invalid(
                "The notetaker joins Google Meet and Teams — a Zoom meeting is recorded on this Mac",
            )
            .into()),
            _ => Err(crate::error::AppError::invalid(
                "Paste a Google Meet or Microsoft Teams meeting link",
            )
            .into()),
        }
    }

    fn script(self) -> &'static str {
        match self {
            Self::Meet => MEET,
            Self::Teams => TEAMS,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum NotetakerState {
    Starting,
    Joining,
    /// Waiting to be let in.
    Lobby,
    In,
    Left,
}

/// What the record pill shows.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct NotetakerStatus {
    pub platform: Platform,
    pub state: NotetakerState,
    /// People in the meeting, the notetaker included (0 until it knows).
    pub people: u32,
    /// Why it left or couldn't join, in a few words.
    pub reason: Option<String>,
}

/// Someone speaking, as the platform shows it — a caption row (with its words) or the speaking
/// mark on their tile — on the recording's clock (ms).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Spoken {
    pub name: String,
    pub start_ms: u32,
    pub end_ms: u32,
    pub text: String,
}

/// What the notetaker brings back (`notetaker.json`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Report {
    pub platform: Option<Platform>,
    pub link: String,
    pub participants: Vec<String>,
    pub spoken: Vec<Spoken>,
    pub reason: Option<String>,
}

impl Report {
    pub fn read(folder: &Path) -> Option<Self> {
        serde_json::from_slice(&std::fs::read(folder.join(REPORT)).ok()?).ok()
    }
}

pub const REPORT: &str = "notetaker.json";

pub struct Notetaker {
    status: Arc<Mutex<NotetakerStatus>>,
    leave: Option<oneshot::Sender<()>>,
    task: tauri::async_runtime::JoinHandle<Report>,
    show: mpsc::Sender<()>,
}

impl Notetaker {
    /// Sends a notetaker into the meeting at `link`, named `name`, posting `message` once in.
    /// What it hears is the recording, written to `wav` (`notetaker.json` beside it); `shared`
    /// carries the recording's pause, its length and level.
    pub fn start(
        data_dir: &Path,
        link: &str,
        name: &str,
        message: &str,
        wav: &Path,
        shared: Arc<Shared>,
    ) -> Result<Self> {
        let (platform, url) = Platform::of(link)?;
        super::cdp::installed()?;
        if RUNNING.swap(true, std::sync::atomic::Ordering::AcqRel) {
            anyhow::bail!(crate::error::AppError::invalid(
                "The last notetaker is still leaving its meeting — try again in a few seconds"
            ));
        }
        let status = Arc::new(Mutex::new(NotetakerStatus {
            platform,
            state: NotetakerState::Starting,
            people: 0,
            reason: None,
        }));
        let (leave_tx, leave_rx) = oneshot::channel();
        let (show_tx, show_rx) = mpsc::channel(2);
        let config = format!(
            "window.__ndConfig = {};",
            json!({ "name": name, "message": message, "platform": platform })
        );
        let run = Run {
            profile: super::cdp::profile(data_dir),
            url,
            scripts: [config, CAPTURE.to_owned(), platform.script().to_owned()],
            wav: wav.to_owned(),
            report: wav.with_file_name(REPORT),
            shared,
            status: status.clone(),
            platform,
        };
        let task = tauri::async_runtime::spawn(run.go(leave_rx, show_rx));
        Ok(Self {
            status,
            leave: Some(leave_tx),
            task,
            show: show_tx,
        })
    }

    pub fn status(&self) -> NotetakerStatus {
        self.status.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Brings its window forward (a sign-in, a stuck screen).
    pub fn show(&self) {
        let _ = self.show.try_send(());
    }

    /// Leaves the meeting, closes its browser; what it brought back (also in `notetaker.json`).
    pub async fn finish(mut self) -> Report {
        if let Some(leave) = self.leave.take() {
            let _ = leave.send(());
        }
        (&mut self.task).await.unwrap_or_default()
    }
}

struct Run {
    profile: PathBuf,
    url: String,
    scripts: [String; 3],
    wav: PathBuf,
    report: PathBuf,
    shared: Arc<Shared>,
    status: Arc<Mutex<NotetakerStatus>>,
    platform: Platform,
}

impl Run {
    fn set(&self, change: impl FnOnce(&mut NotetakerStatus)) {
        change(&mut self.status.lock().unwrap_or_else(PoisonError::into_inner));
    }

    async fn go(self, mut leave: oneshot::Receiver<()>, mut show: mpsc::Receiver<()>) -> Report {
        // The next notetaker may start once this one is gone, however it ends.
        struct Gone;
        impl Drop for Gone {
            fn drop(&mut self) {
                RUNNING.store(false, Ordering::Release);
            }
        }
        let _gone = Gone;
        let mut report = Report {
            platform: Some(self.platform),
            ..Report::default()
        };
        if let Err(err) = self.meet(&mut report, &mut leave, &mut show).await {
            tracing::warn!("the notetaker stopped: {err:#}");
            report.reason.get_or_insert_with(|| format!("{err:#}"));
        }
        report.link = self.url.clone();
        self.set(|s| {
            s.state = NotetakerState::Left;
            s.reason.clone_from(&report.reason);
        });
        if let Ok(json) = serde_json::to_vec_pretty(&report) {
            if let Err(err) = std::fs::write(&self.report, json) {
                tracing::warn!("couldn't keep what the notetaker heard: {err:#}");
            }
        }
        report
    }

    async fn meet(
        &self,
        report: &mut Report,
        leave: &mut oneshot::Receiver<()>,
        show: &mut mpsc::Receiver<()>,
    ) -> Result<()> {
        let (browser, mut events) = Browser::launch(&self.profile, &flags(&self.profile)?)?;
        let scripts: Vec<&str> = self.scripts.iter().map(String::as_str).collect();
        let page = Page::open(&browser, &scripts).await?;
        self.set(|s| s.state = NotetakerState::Joining);
        page.go(&browser, &self.url).await?;
        let wav = PlacedWriter::new(&self.wav)?;
        let mut tick = tokio::time::interval(Duration::from_millis(250));
        let mut clock = Clock::default();
        let mut inside = false;
        // Others were there (seen, or heard); since when it has waited — to be let in, or for
        // someone else — and since when it has been alone.
        let mut others = false;
        let mut waiting_since: Option<Instant> = None;
        let mut alone_since: Option<Instant> = None;
        let mut leaving: Option<Instant> = None;
        let mut rows: Vec<(String, Spoken)> = Vec::new();
        let mut marked: Vec<(String, f64)> = Vec::new();
        loop {
            if leaving.is_some_and(|at| at.elapsed() > Duration::from_secs(5)) {
                break;
            }
            let event = tokio::select! {
                event = events.recv() => match event {
                    Some(event) => Some(event),
                    None => break, // Chrome closed
                },
                _ = &mut *leave, if leaving.is_none() => {
                    leaving = Some(Instant::now());
                    let _ = page.eval(&browser, LEAVE).await;
                    None
                }
                Some(()) = show.recv() => {
                    let _ = show_window(&browser, &page).await;
                    None
                }
                _ = tick.tick() => None,
            };
            // The recording runs while it is in the meeting, not leaving, not paused.
            let wall = wall_ms();
            clock.run(inside && leaving.is_none() && !self.shared.paused.load(Ordering::Relaxed), wall);
            let now = clock.now(wall);
            self.shared.recorded_ms.store(now as u64, Ordering::Relaxed);
            let Some(event) = event else {
                if !clock.running() {
                    self.shared.heard(0.0);
                }
                #[cfg(test)]
                tests::snapshot(&browser, &page, &self.wav).await;
                let why = if waiting_since.is_some_and(|at| at.elapsed() > WAIT) {
                    Some(if inside { "Nobody else came" } else { "Nobody let it in" })
                } else if alone_since.is_some_and(|at| at.elapsed() > ALONE) {
                    Some("Everyone else left")
                } else {
                    None
                };
                if let (Some(why), None) = (why, leaving) {
                    report.reason = Some(why.into());
                    leaving = Some(Instant::now());
                    let _ = page.eval(&browser, LEAVE).await;
                }
                continue;
            };
            if event.method == "Target.detachedFromTarget" {
                if event.params["sessionId"].as_str() == Some(page.session.as_str()) {
                    report.reason.get_or_insert_with(|| "Its window was closed".into());
                    break;
                }
                continue;
            }
            let Some(m) = message(&event) else {
                continue;
            };
            if let Some((at, samples)) = audio(&m) {
                // A burst of at most a second, landing on the recording no later than a second
                // from now; someone heard is someone there.
                if let Some(position) = clock.at(at) {
                    if samples.len() <= RATE as usize && (0.0..=now + 1_000.0).contains(&position) {
                        let level = rms(&samples);
                        self.shared.heard(level);
                        if level > HEARD {
                            others = true;
                            waiting_since = None;
                            alone_since = None;
                        }
                        if !wav.put(position, samples) && leaving.is_none() {
                            report.reason = Some("Its recording couldn't be written".into());
                            leaving = Some(Instant::now());
                            let _ = page.eval(&browser, LEAVE).await;
                        }
                    }
                }
                continue;
            }
            match m["t"].as_str() {
                Some("state") => {
                    let state = match m["s"].as_str() {
                        Some("lobby") => NotetakerState::Lobby,
                        Some("in") => NotetakerState::In,
                        Some("left") => NotetakerState::Left,
                        _ => NotetakerState::Joining,
                    };
                    inside = state == NotetakerState::In;
                    waiting_since = (state == NotetakerState::Lobby || inside && !others)
                        .then(|| waiting_since.unwrap_or_else(Instant::now));
                    if let Some(why) = said(&m["why"], 200) {
                        report.reason = Some(why);
                    }
                    self.set(|s| s.state = state);
                    if state == NotetakerState::Left {
                        break;
                    }
                }
                Some("people") => {
                    let count = m["n"].as_u64().unwrap_or(0).min(1_000) as u32;
                    for name in m["names"].as_array().into_iter().flatten().filter_map(|n| said(n, 120)) {
                        if report.participants.len() < 300 && !report.participants.contains(&name) {
                            report.participants.push(name);
                        }
                    }
                    if count > 1 {
                        others = true;
                        waiting_since = None;
                    }
                    alone_since = (count == 1 && others).then(|| alone_since.unwrap_or_else(Instant::now));
                    self.set(|s| s.people = count);
                }
                Some("caption") => {
                    let (Some(id), Some(name), Some(text)) =
                        (said(&m["id"], 40), said(&m["name"], 120), said(&m["text"], 2_000))
                    else {
                        continue;
                    };
                    let (id, name, text) = (id.as_str(), name.as_str(), text.as_str());
                    match rows.iter_mut().find(|(row, _)| row == id) {
                        Some((_, caption)) => {
                            caption.end_ms = now as u32;
                            caption.text = text.to_owned();
                        }
                        None => rows.push((
                            id.to_owned(),
                            Spoken {
                                name: name.to_owned(),
                                start_ms: (now - CAPTION_LAG_MS).max(0.0) as u32,
                                end_ms: now as u32,
                                text: text.to_owned(),
                            },
                        )),
                    }
                }
                Some("speaking") => {
                    let names: Vec<String> =
                        m["names"].as_array().into_iter().flatten().take(50).filter_map(|n| said(n, 120)).collect();
                    let names: Vec<&str> = names.iter().map(String::as_str).collect();
                    let start = (now - MARK_LAG_MS).max(0.0);
                    marked.retain(|(name, since)| {
                        let still = names.contains(&name.as_str());
                        if !still {
                            report.spoken.push(Spoken {
                                name: name.clone(),
                                start_ms: *since as u32,
                                end_ms: start as u32,
                                text: String::new(),
                            });
                        }
                        still
                    });
                    for name in names {
                        if !marked.iter().any(|(m, _)| m == name) {
                            marked.push((name.to_owned(), start));
                        }
                    }
                }
                Some("log") => tracing::info!("notetaker: {}", said(&m["m"], 300).unwrap_or_default()),
                Some("track") => tracing::info!(
                    "notetaker: hears {} audio tracks (the last from a {})",
                    m["n"].as_u64().unwrap_or(0),
                    said(&m["how"], 20).unwrap_or_default()
                ),
                _ => {}
            }
        }
        wav.finish().await?;
        let end = clock.now(wall_ms()) as u32;
        report.spoken.extend(marked.into_iter().map(|(name, since)| Spoken {
            name,
            start_ms: since as u32,
            end_ms: end,
            text: String::new(),
        }));
        report.spoken.extend(rows.into_iter().map(|(_, c)| c));
        report.spoken.sort_by_key(|s| s.start_ms);
        Ok(())
    }
}

/// The recording's clock, ms: it runs only while the notetaker is in the meeting and the recording
/// isn't paused, so the file holds the meeting and nothing else (not the lobby, not a pause).
#[derive(Default)]
struct Clock {
    /// Recorded before the current run.
    ms: f64,
    /// The wall-clock ms the current run began at.
    since: Option<f64>,
}

impl Clock {
    fn run(&mut self, running: bool, wall: f64) {
        match (running, self.since) {
            (true, None) => self.since = Some(wall),
            (false, Some(since)) => {
                self.ms += (wall - since).max(0.0);
                self.since = None;
            }
            _ => {}
        }
    }

    fn running(&self) -> bool {
        self.since.is_some()
    }

    fn now(&self, wall: f64) -> f64 {
        self.ms + self.since.map_or(0.0, |since| (wall - since).max(0.0))
    }

    /// Where the wall-clock moment `at` falls on the recording; None while it doesn't run.
    fn at(&self, at: f64) -> Option<f64> {
        self.since.map(|since| self.ms + at - since)
    }
}

/// Milliseconds since the Unix epoch: the clock the page stamps its audio with.
fn wall_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64() * 1000.0)
}

/// Louder than this, someone is there (a silent track sends zeros).
const HEARD: f32 = 0.001;

fn rms(samples: &[f32]) -> f32 {
    (samples.iter().map(|x| x * x).sum::<f32>() / samples.len().max(1) as f32).sqrt()
}

async fn show_window(browser: &Browser, page: &Page) -> Result<()> {
    let window = browser
        .call(Some(&page.session), "Browser.getWindowForTarget", json!({}))
        .await?;
    let id = window["windowId"].as_i64().context("no window")?;
    browser
        .call(None, "Browser.setWindowBounds", json!({ "windowId": id, "bounds": { "windowState": "normal" } }))
        .await?;
    Ok(())
}

/// The recording's WAV, its samples placed on the notetaker's clock: silence where nothing was heard,
/// a burst that comes early or late by more than `JITTER_MS` set where it belongs, the small
/// wobble of the page's own timing ignored (appended as it comes).
struct Placed {
    wav: WavWriter,
    written: u64,
}

/// The page stamps each 256 ms burst when its callback runs, which wobbles with the page's work.
const JITTER_MS: u64 = 300;

impl Placed {
    fn new(path: &Path) -> Result<Self> {
        Ok(Self {
            wav: WavWriter::create(path)?,
            written: 0,
        })
    }

    fn put(&mut self, at_ms: f64, samples: &[f32]) -> Result<()> {
        let at = (at_ms.max(0.0) * RATE as f64 / 1000.0) as u64;
        let jitter = JITTER_MS * u64::from(RATE) / 1000;
        let skip = if at > self.written + jitter {
            let gap = vec![0f32; (at - self.written) as usize];
            self.wav.write(&gap)?;
            self.written = at;
            0
        } else if at + jitter < self.written {
            (self.written - at) as usize
        } else {
            0
        };
        if skip < samples.len() {
            self.wav.write(&samples[skip..])?;
            self.written += (samples.len() - skip) as u64;
        }
        Ok(())
    }

    fn finish(self) -> Result<()> {
        self.wav.finish().map(|_| ())
    }
}

/// `Placed` on a thread of its own (the file's writes and flushes never hold the async runtime),
/// fed by a bounded channel: a burst that finds it full is dropped.
struct PlacedWriter {
    tx: std::sync::mpsc::SyncSender<(f64, Vec<f32>)>,
    thread: std::thread::JoinHandle<Result<()>>,
}

impl PlacedWriter {
    fn new(path: &Path) -> Result<Self> {
        let mut placed = Placed::new(path)?;
        let (tx, rx) = std::sync::mpsc::sync_channel::<(f64, Vec<f32>)>(64);
        let thread = std::thread::Builder::new()
            .name("notetaker-wav".into())
            .spawn(move || {
                for (at, samples) in rx {
                    placed.put(at, &samples)?;
                }
                placed.finish()
            })
            .context("starting the notetaker's writer")?;
        Ok(Self { tx, thread })
    }

    /// False once the writer has stopped (it failed): nothing more can be recorded. A burst that
    /// finds the queue full is dropped.
    fn put(&self, at_ms: f64, samples: Vec<f32>) -> bool {
        !matches!(
            self.tx.try_send((at_ms, samples)),
            Err(std::sync::mpsc::TrySendError::Disconnected(_))
        )
    }

    async fn finish(self) -> Result<()> {
        drop(self.tx);
        let thread = self.thread;
        tokio::task::spawn_blocking(move || thread.join())
            .await?
            .map_err(|_| anyhow::anyhow!("the notetaker's writer panicked"))?
    }
}

/// One notetaker at a time: Chrome's profile is the notetaker's, and a second Chrome on it would
/// hand its window to the first and quit.
static RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// What the page says, cut to size (it is the page's word, not New Dawn's).
fn said(value: &Value, max: usize) -> Option<String> {
    let text = crate::kernel::profile::clean(value.as_str()?, max);
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_say_their_platform() {
        assert_eq!(Platform::of("https://meet.google.com/abc-defg-hij").unwrap().0, Platform::Meet);
        assert_eq!(Platform::of("meet.google.com/abc-defg-hij").unwrap().1, "https://meet.google.com/abc-defg-hij?hl=en");
        assert_eq!(
            Platform::of("https://teams.microsoft.com/l/meetup-join/19%3ameeting_x%40thread.v2/0").unwrap().0,
            Platform::Teams
        );
        assert_eq!(Platform::of("https://teams.live.com/meet/9312345").unwrap().0, Platform::Teams);
        assert!(Platform::of("https://us02web.zoom.us/j/123").is_err());
        assert!(Platform::of("hello").is_err());
        assert_eq!(Platform::of("HTTPS://Meet.Google.com/abc-defg-hij").unwrap().0, Platform::Meet);
    }

    /// `cargo test notetaker_in_a_pretend_meet -- --ignored --nocapture`: the Meet steps on a page
    /// shaped like Meet's (name, Ask to join, the lobby, tiles with speaking marks, chat, a WebRTC
    /// call) — the join, the consent message, who is in and who speaks, the audio, the leave.
    #[test]
    #[ignore]
    fn notetaker_in_a_pretend_meet() {
        let page = r#"<!doctype html><body>
<div id=pre><input type=text aria-label="Your name"><button aria-label="Turn off microphone">m</button>
<button aria-label="Turn off camera">c</button><button id=ask><span>Ask to join</span></button></div>
<div id=lobby hidden>Asking to be let in…</div>
<div id=call hidden>
 <div data-participant-id="1"><span class="notranslate">Ryan Lee</span><div id=i1></div></div>
 <div data-participant-id="2"><span class="notranslate">Mai Tran</span><div id=i2></div></div>
 <div data-participant-id="3"><div data-self-name="Notetaker"></div></div>
 <div data-avatar-count="4"></div>
 <button data-panel-id="2" aria-pressed="false" onclick="this.setAttribute('aria-pressed', this.getAttribute('aria-pressed') === 'true' ? 'false' : 'true')">chat</button>
 <textarea id=box></textarea><button aria-label="Send a message" onclick="document.title = 'sent: ' + box.value">send</button>
 <button aria-label="Leave call" onclick="call.hidden = true; document.body.append('You left the meeting')">leave</button>
</div><audio id=a autoplay></audio>
<script>
ask.onclick = () => { if (!document.querySelector('input').value) return; pre.hidden = true; lobby.hidden = false;
  setTimeout(() => { lobby.hidden = true; call.hidden = false; talk(); }, 2000); };
async function talk() {
  let k = 0; setInterval(() => { k++; i1.className = k % 4 < 2 ? 'Oaajhc' : ''; i2.className = k % 4 >= 2 ? 'Oaajhc' : ''; }, 1000);
  const ctx = new AudioContext(); const osc = ctx.createOscillator(); const dest = ctx.createMediaStreamDestination(); osc.connect(dest); osc.start();
  const a = new RTCPeerConnection(), b = new RTCPeerConnection();
  a.onicecandidate = (e) => e.candidate && b.addIceCandidate(e.candidate); b.onicecandidate = (e) => e.candidate && a.addIceCandidate(e.candidate);
  b.ontrack = (e) => { document.getElementById('a').srcObject = e.streams[0]; };
  dest.stream.getTracks().forEach((t) => a.addTrack(t, dest.stream));
  const o = await a.createOffer(); await a.setLocalDescription(o); await b.setRemoteDescription(o);
  const r = await b.createAnswer(); await b.setLocalDescription(r); await a.setRemoteDescription(r);
}
</script>"#;
        let (report, bytes, level) = pretend(page, Platform::Meet, MEET.replace("!location.host.endsWith(\"meet.google.com\")", "false"));
        // The page plays the call in an element too (the Meet routes are heard): once, not twice.
        assert!((0.6..0.8).contains(&level), "a full-scale tone heard once: rms {level}");
        assert!(report.participants.contains(&"Ryan Lee".to_owned()) && report.participants.contains(&"Mai Tran".to_owned()));
        assert!(report.spoken.iter().any(|s| s.name == "Ryan Lee") && report.spoken.iter().any(|s| s.name == "Mai Tran"));
        assert!(bytes > 44 + 32_000 * 3, "seconds of the call's audio");
    }

    /// Runs the notetaker on a pretend meeting `page` with `script` as the platform's steps for
    /// 16 s, then Stop; what it brought back, the size of its audio file and the level of its last
    /// second.
    fn pretend(page: &str, platform: Platform, script: String) -> (Report, u64, f32) {
        let dir = std::env::temp_dir().join(format!("newdawn-pretend-{platform:?}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("meeting.html");
        std::fs::write(&file, page).unwrap();
        let shared = Arc::new(Shared::default());
        let status = Arc::new(Mutex::new(NotetakerStatus {
            platform,
            state: NotetakerState::Starting,
            people: 0,
            reason: None,
        }));
        let (name, message) = super::super::introduce("Tien Nguyen");
        let run = Run {
            profile: dir.join("profile"),
            url: format!("file://{}", file.display()),
            scripts: [
                format!("window.__ndConfig = {};", json!({ "name": name, "message": message, "platform": platform })),
                CAPTURE.to_owned(),
                script,
            ],
            wav: dir.join("audio.wav"),
            report: dir.join(REPORT),
            shared: shared.clone(),
            status: status.clone(),
            platform,
        };
        let report = tauri::async_runtime::block_on(async {
            let (leave, leave_rx) = oneshot::channel();
            let (_show, show_rx) = mpsc::channel(1);
            let going = tauri::async_runtime::spawn(run.go(leave_rx, show_rx));
            tokio::time::sleep(Duration::from_secs(16)).await;
            eprintln!("status before Stop: {:?}", status.lock().unwrap());
            let _ = leave.send(());
            going.await.unwrap()
        });
        let bytes = std::fs::metadata(dir.join("audio.wav")).map(|m| m.len()).unwrap_or(0);
        let samples = crate::modules::meetings::audio::load_16k_mono(&dir.join("audio.wav")).unwrap_or_default();
        let last = &samples[samples.len().saturating_sub(16_000)..];
        let level = rms(last);
        let recorded = shared.recorded_ms.load(Ordering::Relaxed);
        eprintln!("report: {}", serde_json::to_string(&report).unwrap());
        eprintln!("audio.wav: {:.1} s; recorded {:.1} s", (bytes.saturating_sub(44)) as f32 / 32_000.0, recorded as f32 / 1000.0);
        // Only the time it was in the meeting (the pretend lobby takes 2 s of the 16).
        assert!(recorded > 3_000 && recorded < 14_500, "recorded {recorded} ms");
        let _ = std::fs::remove_dir_all(dir);
        (report, bytes, level)
    }

    /// The same for Teams: the "use the app" page, the name, camera and microphone, the lobby,
    /// captions turned on from More, caption rows with their authors.
    #[test]
    #[ignore]
    fn notetaker_in_a_pretend_teams() {
        let page = r#"<!doctype html><body>
<div id=launch><button aria-label="Continue on this browser" onclick="launch.hidden = true; pre.hidden = false">go</button></div>
<div id=pre hidden><input data-tid="prejoin-display-name-input"><input type=checkbox data-tid="toggle-video" checked>
<input type=checkbox data-tid="toggle-mute"><button data-tid="prejoin-join-button" id=join>Join now</button></div>
<div id=lobby hidden>Someone will let you in shortly</div>
<div id=call hidden>
 <button id="hangup-button" aria-label="Leave" onclick="call.hidden = true; document.body.append('The meeting has ended')">leave</button>
 <button data-tid="roster-button">4</button>
 <button id="callingButtons-showMoreBtn" onclick="menu.hidden = false">More</button>
 <div id=menu hidden><div role="menuitem" onclick="caps.hidden = false; menu.hidden = true">Turn on live captions</div></div>
 <div data-stream-type="Video" data-tid="Ryan Lee"><div data-tid="voice-level-stream-outline" id=o1 style="display:none"></div></div>
 <div data-stream-type="Video" data-tid="Mai Tran"><div data-tid="voice-level-stream-outline" id=o2 style="display:none"></div></div>
 <div data-tid="closed-caption-renderer-wrapper" id=caps hidden></div>
</div><audio id=a autoplay></audio>
<script>
join.onclick = () => { if (!document.querySelector('[data-tid="prejoin-display-name-input"]').value) return; pre.hidden = true; lobby.hidden = false;
  setTimeout(() => { lobby.hidden = true; call.hidden = false; talk(); }, 2000); };
async function talk() {
  let k = 0;
  setInterval(() => { k++; const ryan = k % 4 < 2; o1.style.display = ryan ? 'block' : 'none'; o2.style.display = ryan ? 'none' : 'block';
    if (k % 2 === 1) { const who = ryan ? 'Ryan Lee' : 'Mai Tran';
      caps.insertAdjacentHTML('beforeend', `<div><span data-tid="author">${who}</span><span data-tid="closed-caption-text">line ${k} from ${who}</span></div>`); } }, 1000);
  const ctx = new AudioContext(); const osc = ctx.createOscillator(); const dest = ctx.createMediaStreamDestination(); osc.connect(dest); osc.start();
  const a = new RTCPeerConnection(), b = new RTCPeerConnection();
  a.onicecandidate = (e) => e.candidate && b.addIceCandidate(e.candidate); b.onicecandidate = (e) => e.candidate && a.addIceCandidate(e.candidate);
  b.ontrack = (e) => { document.getElementById('a').srcObject = e.streams[0]; };
  dest.stream.getTracks().forEach((t) => a.addTrack(t, dest.stream));
  const o = await a.createOffer(); await a.setLocalDescription(o); await b.setRemoteDescription(o);
  const r = await b.createAnswer(); await b.setLocalDescription(r); await a.setRemoteDescription(r);
}
</script>"#;
        let (report, bytes, _) = pretend(page, Platform::Teams, TEAMS.to_owned());
        assert!(report.participants.contains(&"Ryan Lee".to_owned()) && report.participants.contains(&"Mai Tran".to_owned()));
        assert!(report.spoken.iter().any(|s| s.name == "Ryan Lee" && s.text.starts_with("line")), "captions with their author");
        assert!(report.spoken.iter().any(|s| s.name == "Mai Tran"), "both authors");
        // The tiles' speaking outline isn't read: on a real meeting it is drawn all the time.
        assert!(report.spoken.iter().all(|s| !s.text.is_empty()), "captions only");
        assert!(bytes > 44 + 32_000 * 3, "seconds of the call's audio");
    }

    /// Test runs only: with `NEWDAWN_SHOTS` set, the notetaker's own page every 10 s, beside its
    /// recording (to see what a real meeting's page showed it).
    pub(super) async fn snapshot(browser: &Browser, page: &Page, wav: &Path) {
        use std::sync::atomic::AtomicU64;
        static LAST: AtomicU64 = AtomicU64::new(0);
        if std::env::var_os("NEWDAWN_SHOTS").is_none() {
            return;
        }
        // `probe.js` beside the recording: evaluated in the page, its answer in `probe.out`.
        let probe = wav.with_file_name("probe.js");
        if let Ok(expression) = std::fs::read_to_string(&probe) {
            let _ = std::fs::remove_file(&probe);
            let answer = match page.eval(browser, &expression).await {
                Ok(value) => value.to_string(),
                Err(err) => format!("error: {err:#}"),
            };
            let _ = std::fs::write(wav.with_file_name("probe.out"), answer);
        }
        let now = wall_ms() as u64;
        if now.saturating_sub(LAST.load(Ordering::Relaxed)) < 10_000 {
            return;
        }
        LAST.store(now, Ordering::Relaxed);
        if let Ok(shot) = browser.call(Some(&page.session), "Page.captureScreenshot", json!({ "format": "jpeg", "quality": 60 })).await {
            use base64::Engine;
            if let Some(bytes) = shot["data"].as_str().and_then(|d| base64::engine::general_purpose::STANDARD.decode(d).ok()) {
                let _ = std::fs::write(wav.with_file_name(format!("shot-{now}.jpg")), bytes);
            }
        }
    }

    /// A real meeting: `NEWDAWN_LINK=<link> NEWDAWN_OUT=<folder> cargo test live_notetaker --
    /// --ignored --nocapture`. Runs until it leaves, `<folder>/stop` appears, or 20 minutes.
    #[test]
    #[ignore]
    fn live_notetaker() {
        let _ = tracing_subscriber::fmt().with_env_filter("info").with_test_writer().try_init();
        let link = std::env::var("NEWDAWN_LINK").expect("NEWDAWN_LINK");
        let out = PathBuf::from(std::env::var("NEWDAWN_OUT").expect("NEWDAWN_OUT"));
        std::fs::create_dir_all(&out).unwrap();
        let (platform, url) = Platform::of(&link).unwrap();
        let shared = Arc::new(Shared::default());
        let status = Arc::new(Mutex::new(NotetakerStatus { platform, state: NotetakerState::Starting, people: 0, reason: None }));
        let owner = std::env::var("NEWDAWN_OWNER").unwrap_or_else(|_| "Tien Nguyen".into());
        let (name, message) = super::super::introduce(&owner);
        let run = Run {
            profile: out.join("profile"),
            url,
            scripts: [
                format!(
                    "window.__ndConfig = {};",
                    json!({ "name": name, "message": message, "platform": platform, "debug": true })
                ),
                CAPTURE.to_owned(),
                platform.script().to_owned(),
            ],
            wav: out.join("audio.wav"),
            report: out.join(REPORT),
            shared: shared.clone(),
            status: status.clone(),
            platform,
        };
        let report = tauri::async_runtime::block_on(async {
            let (leave, leave_rx) = oneshot::channel();
            let (_show, show_rx) = mpsc::channel(1);
            let going = tauri::async_runtime::spawn(run.go(leave_rx, show_rx));
            let started = Instant::now();
            let mut last = String::new();
            while !going.inner().is_finished() && !out.join("stop").exists() && started.elapsed() < Duration::from_secs(20 * 60) {
                tokio::time::sleep(Duration::from_secs(2)).await;
                let s = status.lock().unwrap().clone();
                let line = format!("{:?} people {} reason {:?}", s.state, s.people, s.reason);
                if line != last {
                    eprintln!("STATE {line}");
                    last = line;
                }
                let (_, level) = shared.levels();
                eprintln!("TICK recorded {:.1} s level {level:.4}", shared.recorded_ms.load(Ordering::Relaxed) as f32 / 1000.0);
            }
            let _ = leave.send(());
            going.await.unwrap()
        });
        eprintln!("REPORT {}", serde_json::to_string(&report).unwrap());
    }

    #[test]
    fn the_recording_runs_only_while_in_and_not_paused() {
        let mut clock = Clock::default();
        // In the lobby: nothing is recorded.
        assert_eq!(clock.at(1_000.0), None);
        clock.run(true, 10_000.0);
        assert_eq!(clock.at(10_500.0), Some(500.0));
        // Paused 2 s in, for 18 s.
        clock.run(false, 12_000.0);
        assert_eq!(clock.now(20_000.0), 2_000.0);
        assert_eq!(clock.at(15_000.0), None);
        clock.run(true, 30_000.0);
        assert_eq!(clock.at(30_250.0), Some(2_250.0));
        assert_eq!(clock.now(31_000.0), 3_000.0);
    }

    #[test]
    fn audio_lands_on_the_recording_clock() {
        let path = std::env::temp_dir().join(format!("newdawn-placed-{}.wav", std::process::id()));
        let mut placed = Placed::new(&path).unwrap();
        // 1 s in: 1 s of silence first.
        placed.put(1_000.0, &[0.5; 1_600]).unwrap();
        assert_eq!(placed.written, 16_000 + 1_600);
        // 50 ms early: the page's wobble — appended as it comes.
        placed.put(1_050.0, &[0.5; 1_600]).unwrap();
        assert_eq!(placed.written, 16_000 + 3_200);
        // A second late: silence until it.
        placed.put(3_000.0, &[0.5; 1_600]).unwrap();
        assert_eq!(placed.written, 48_000 + 1_600);
        // Far behind (more than the wobble): its overlap is dropped.
        placed.put(2_500.0, &[0.5; 16_000]).unwrap();
        assert_eq!(placed.written, 40_000 + 16_000);
        placed.finish().unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 44 + 2 * 56_000);
        std::fs::remove_file(path).unwrap();
    }
}
