//! New Dawn's own small IMAP reader (D-110; CLAUDE.md rule 3's fifth exception): TLS to Gmail's
//! IMAP server, the owner's mailbox address and app password, and five commands — LOGIN, EXAMINE
//! (read-only), UID SEARCH, UID FETCH with BODY.PEEK (nothing is marked read), LOGOUT. It never
//! sends, moves or deletes mail. No dependency beyond the TLS crates reqwest already brings.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;

/// The one server New Dawn reads mail from: Gmail's (a Gmail or Google Workspace address).
pub const HOST: &str = "imap.gmail.com";
const PORT: u16 = 993;
/// Each step's time limit: a server that stops answering doesn't hold the reader.
const STEP: Duration = Duration::from_secs(30);
/// An email is read up to here (BODY.PEEK[]<0.n>): its text comes before its attachments, and only
/// 20,000 characters of it are kept, so a 20 MB attachment isn't downloaded — and can't time a slow
/// link out at every run, holding back the emails after it.
pub const EMAIL_BYTES: usize = 4 * 1024 * 1024;
/// A line of the server's answer longer than this is refused (a real one is a few hundred bytes).
const LINE_BYTES: usize = 256 * 1024;

/// What went wrong, in words for the Mailbox pane.
#[derive(Debug)]
pub struct Problem {
    pub message: String,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Problem {}

fn offline(message: &str) -> anyhow::Error {
    Problem { message: message.into() }.into()
}

/// One line of the server's answer, and the literal that followed it (`{n}` then n bytes).
struct Answer {
    text: String,
    literal: Option<Vec<u8>>,
}

pub struct Session {
    stream: BufReader<TlsStream<TcpStream>>,
    tag: u32,
}

async fn step<T>(what: &str, f: impl std::future::Future<Output = Result<T>>) -> Result<T> {
    tokio::time::timeout(STEP, f).await.map_err(|_| offline(&format!("Gmail didn't answer in time ({what})")))?
}

/// An IMAP quoted string (RFC 3501): backslash and double quote escaped; no line breaks.
fn quoted(s: &str) -> Result<String> {
    if s.contains(['\r', '\n']) {
        bail!("a line break in a quoted string");
    }
    Ok(format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")))
}

impl Session {
    /// Connects and signs in with the address and its app password.
    pub async fn open(address: &str, password: &str) -> Result<Self> {
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let config = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .context("TLS versions")?;
        let config = rustls_platform_verifier::BuilderVerifierExt::with_platform_verifier(config)
            .context("TLS verifier")?
            .with_no_client_auth();
        let connector = TlsConnector::from(Arc::new(config));
        let tcp = step("connecting", async {
            TcpStream::connect((HOST, PORT)).await.map_err(|_| offline("Gmail couldn't be reached — is this Mac online?"))
        })
        .await?;
        let name = rustls::pki_types::ServerName::try_from(HOST).context("server name")?;
        let tls = step("TLS", async { connector.connect(name, tcp).await.map_err(|e| offline(&format!("A secure connection to Gmail failed: {e}"))) }).await?;
        let mut session = Session { stream: BufReader::new(tls), tag: 0 };
        let greeting = step("greeting", session.line()).await?;
        if !greeting.starts_with("* OK") {
            bail!("Gmail's greeting wasn't OK");
        }
        let login = format!("LOGIN {} {}", quoted(address.trim())?, quoted(password)?);
        if let Err(err) = session.command(&login).await {
            // A lost connection says so; any answer to LOGIN gets fixed words, never the server's
            // own (they could echo what was sent).
            if err.downcast_ref::<Problem>().is_some() {
                return Err(err);
            }
            bail!(Problem {
                message: "Gmail refused the address or the app password — check both (an app password, not the account's password)".into(),
            });
        }
        Ok(session)
    }

    /// Selects the inbox read-only: its UIDVALIDITY and how many emails it holds.
    pub async fn examine(&mut self) -> Result<(u32, u32)> {
        let answers = self.command("EXAMINE INBOX").await?;
        let mut validity = 0;
        let mut exists = 0;
        for a in &answers {
            if let Some(rest) = a.text.split("[UIDVALIDITY ").nth(1) {
                validity = rest.split(']').next().and_then(|n| n.trim().parse().ok()).unwrap_or(0);
            }
            let words: Vec<&str> = a.text.split_whitespace().collect();
            if let ["*", n, "EXISTS"] = words[..] {
                exists = n.parse().unwrap_or(0);
            }
        }
        Ok((validity, exists))
    }

    /// The UIDs above `last`, oldest first.
    pub async fn uids_after(&mut self, last: u32) -> Result<Vec<u32>> {
        let answers = self.command(&format!("UID SEARCH UID {}:*", last.saturating_add(1))).await?;
        let mut uids: Vec<u32> = answers
            .iter()
            .filter_map(|a| a.text.strip_prefix("* SEARCH"))
            .flat_map(|rest| rest.split_whitespace().filter_map(|n| n.parse().ok()).collect::<Vec<u32>>())
            // "n:*" answers the newest UID even when it is below n.
            .filter(|uid| *uid > last)
            .collect();
        uids.sort_unstable();
        uids.dedup();
        Ok(uids)
    }

    /// One email's raw bytes (RFC 5322), without marking it read; cut at EMAIL_BYTES.
    pub async fn fetch(&mut self, uid: u32) -> Result<Vec<u8>> {
        let answers = self.command(&format!("UID FETCH {uid} BODY.PEEK[]<0.{EMAIL_BYTES}>")).await?;
        answers
            .into_iter()
            .find_map(|a| a.literal.filter(|_| a.text.contains("FETCH")))
            .ok_or_else(|| anyhow!("Gmail sent no email for UID {uid}"))
    }

    pub async fn logout(mut self) {
        let _ = tokio::time::timeout(Duration::from_secs(5), self.command("LOGOUT")).await;
    }

    /// Sends a tagged command; the untagged answers until its tagged one, which must be OK.
    async fn command(&mut self, command: &str) -> Result<Vec<Answer>> {
        self.tag += 1;
        let tag = format!("a{}", self.tag);
        step("sending", async {
            self.stream.get_mut().write_all(format!("{tag} {command}\r\n").as_bytes()).await.map_err(|_| offline("The connection to Gmail closed"))?;
            self.stream.get_mut().flush().await.map_err(|_| offline("The connection to Gmail closed"))
        })
        .await?;
        let mut answers = Vec::new();
        loop {
            let mut text = step("reading", self.line()).await?;
            let mut literal = None;
            // A line ending in {n} is followed by n bytes, then the rest of the line.
            while let Some(n) = literal_size(&text) {
                if n > EMAIL_BYTES + 1024 {
                    bail!("Gmail sent more than an email's worth ({n} bytes)");
                }
                let mut bytes = vec![0; n];
                step("reading an email", async { self.stream.read_exact(&mut bytes).await.map_err(|_| offline("The connection to Gmail closed")) }).await?;
                literal = Some(bytes);
                let rest = step("reading", self.line()).await?;
                text.push_str(&rest);
            }
            if let Some(status) = text.strip_prefix(&format!("{tag} ")) {
                if status.starts_with("OK") {
                    return Ok(answers);
                }
                bail!("Gmail answered {}: {status}", command.split_whitespace().next().unwrap_or(""));
            }
            answers.push(Answer { text, literal });
        }
    }

    /// One line, without its CRLF; bounded.
    async fn line(&mut self) -> Result<String> {
        let mut buf = Vec::new();
        let read = (&mut self.stream).take(LINE_BYTES as u64 + 1).read_until(b'\n', &mut buf).await.map_err(|_| offline("The connection to Gmail closed"))?;
        if read == 0 {
            return Err(offline("The connection to Gmail closed"));
        }
        if buf.len() > LINE_BYTES {
            bail!("Gmail sent a line too long to read");
        }
        while matches!(buf.last(), Some(b'\n' | b'\r')) {
            buf.pop();
        }
        Ok(String::from_utf8_lossy(&buf).into_owned())
    }
}

/// The n of a line ending in "{n}" (an IMAP literal follows).
fn literal_size(line: &str) -> Option<usize> {
    let open = line.strip_suffix('}')?.rfind('{')?;
    line[open + 1..line.len() - 1].parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literals_and_quoted_strings_read_right() {
        assert_eq!(literal_size("* 3 FETCH (UID 12 BODY[]<0> {1234}"), Some(1234));
        assert_eq!(literal_size("* 3 FETCH (UID 12)"), None);
        assert_eq!(literal_size("{x}"), None);
        assert_eq!(quoted("abcd efgh").unwrap(), "\"abcd efgh\"");
        assert_eq!(quoted("a\"b\\c").unwrap(), "\"a\\\"b\\\\c\"");
        assert!(quoted("a\r\nb").is_err());
    }
}
