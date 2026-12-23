//! The notetaker's browser (D-096): the installed Google Chrome, with its own profile in New
//! Dawn's data folder, driven over the DevTools protocol through a pipe (`--remote-debugging-pipe`:
//! file descriptors 3 and 4, so no port is opened — nothing else on the Mac can talk to it).
//! Messages are JSON, each ended by a NUL byte. A reader thread routes answers to their callers
//! and hands events to a bounded channel: when it is full an audio burst is dropped, anything
//! else waits for room (the pages send their state only when it changes).

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::fd::AsRawFd;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};
use tokio::sync::{mpsc, oneshot};

/// Where Google Chrome lives (the notetaker uses the copy you have; New Dawn ships none).
pub const CHROME: &str = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
/// Events waiting for the session (audio frames are ~10 a second).
const EVENTS: usize = 256;
/// A command's answer.
const ANSWER: Duration = Duration::from_secs(30);
/// The largest message read (a page's audio burst is ~22 KB): a longer one is skipped.
const MAX_MESSAGE: usize = 8 * 1024 * 1024;

/// One DevTools event: its method and params.
#[derive(Debug)]
pub struct Event {
    pub method: String,
    pub params: Value,
}

type Waiting = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value>>>>>;

pub struct Browser {
    child: Child,
    writer: Mutex<std::io::PipeWriter>,
    next: AtomicU64,
    waiting: Waiting,
}

impl Drop for Browser {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Browser {
    /// Starts Chrome with `profile` as its data folder and `args` added; its events come on the
    /// returned channel. Err when Chrome isn't installed.
    pub fn launch(profile: &Path, args: &[String]) -> Result<(Self, mpsc::Receiver<Event>)> {
        installed()?;
        std::fs::create_dir_all(profile)?;
        let (to_chrome_read, to_chrome_write) = std::io::pipe()?;
        let (from_chrome_read, from_chrome_write) = std::io::pipe()?;
        let (fd_in, fd_out) = (to_chrome_read.as_raw_fd(), from_chrome_write.as_raw_fd());
        let mut command = Command::new(CHROME);
        command
            .arg("--remote-debugging-pipe")
            .arg(format!("--user-data-dir={}", profile.display()))
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        // SAFETY: only async-signal-safe calls (fcntl, dup2) between fork and exec: Chrome reads
        // the protocol on fd 3 and writes it on fd 4. Both ends are first moved above 9, so
        // neither is overwritten when the other lands on 3 or 4.
        unsafe {
            command.pre_exec(move || {
                let (a, b) = (libc::fcntl(fd_in, libc::F_DUPFD, 10), libc::fcntl(fd_out, libc::F_DUPFD, 10));
                if a < 0 || b < 0 || libc::dup2(a, 3) < 0 || libc::dup2(b, 4) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let child = command.spawn().context("starting Google Chrome")?;
        drop(to_chrome_read);
        drop(from_chrome_write);
        let waiting: Waiting = Arc::default();
        let (events, receiver) = mpsc::channel(EVENTS);
        {
            let waiting = waiting.clone();
            std::thread::Builder::new()
                .name("notetaker-cdp".into())
                .spawn(move || read(from_chrome_read, &waiting, &events))
                .context("starting the notetaker's reader")?;
        }
        Ok((
            Self {
                child,
                writer: Mutex::new(to_chrome_write),
                next: AtomicU64::new(1),
                waiting,
            },
            receiver,
        ))
    }

    /// Sends `method` (to `session`, or the browser) and waits for its answer.
    pub async fn call(&self, session: Option<&str>, method: &str, params: Value) -> Result<Value> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let mut message = json!({ "id": id, "method": method, "params": params });
        if let Some(session) = session {
            message["sessionId"] = json!(session);
        }
        let (tx, rx) = oneshot::channel();
        self.waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id, tx);
        let mut bytes = serde_json::to_vec(&message)?;
        bytes.push(0);
        self.writer
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .write_all(&bytes)
            .context("writing to Chrome")?;
        tokio::time::timeout(ANSWER, rx)
            .await
            .map_err(|_| anyhow!("Chrome didn't answer {method}"))?
            .map_err(|_| anyhow!("Chrome closed"))?
    }
}

/// The reader thread: answers to their callers, events to the channel; ends with Chrome.
fn read(pipe: std::io::PipeReader, waiting: &Waiting, events: &mpsc::Sender<Event>) {
    use std::io::Read;
    let mut reader = BufReader::new(pipe);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match (&mut reader).take(MAX_MESSAGE as u64).read_until(0, &mut buf) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        if buf.last() == Some(&0) {
            buf.pop();
        } else if buf.len() >= MAX_MESSAGE {
            // Too long: skip the rest of it.
            let mut rest = Vec::new();
            if !matches!(reader.read_until(0, &mut rest), Ok(n) if n > 0) {
                break;
            }
            continue;
        }
        let Ok(message) = serde_json::from_slice::<Value>(&buf) else {
            continue;
        };
        if let Some(id) = message.get("id").and_then(Value::as_u64) {
            let answer = match message.get("error") {
                Some(err) => Err(anyhow!("Chrome: {}", err["message"].as_str().unwrap_or("error"))),
                None => Ok(message.get("result").cloned().unwrap_or(Value::Null)),
            };
            if let Some(tx) = waiting.lock().unwrap_or_else(PoisonError::into_inner).remove(&id) {
                let _ = tx.send(answer);
            }
        } else if let Some(method) = message
            .get("method")
            .and_then(Value::as_str)
            // Only what New Dawn reads: the page's messages, and its page going away. The rest
            // (console, page and network events) would only fill the queue.
            .filter(|m| matches!(*m, "Runtime.bindingCalled" | "Target.detachedFromTarget"))
        {
            let event = Event {
                method: method.to_owned(),
                params: message.get("params").cloned().unwrap_or(Value::Null),
            };
            let audio = event.params["payload"]
                .as_str()
                .is_some_and(|p| p.starts_with(r#"{"t":"audio""#));
            let sent = if audio {
                events.try_send(event).is_ok() || !events.is_closed()
            } else {
                events.blocking_send(event).is_ok()
            };
            if !sent {
                break;
            }
        }
    }
    // Chrome is gone: whoever waits hears so.
    waiting.lock().unwrap_or_else(PoisonError::into_inner).clear();
}

/// Err when Google Chrome isn't installed in Applications.
pub fn installed() -> Result<()> {
    if !Path::new(CHROME).exists() {
        bail!(crate::error::AppError::new(
            "chrome_missing",
            "The notetaker uses Google Chrome, which isn't installed in Applications"
        ));
    }
    Ok(())
}

/// The notetaker's Chrome profile folder.
pub fn profile(data_dir: &Path) -> PathBuf {
    data_dir.join("notetaker").join("profile")
}
