//! The one place New Dawn downloads a calendar (D-104, CLAUDE.md rule 3's third exception): an HTTPS
//! GET of the owner's own private calendar link, at Google or Microsoft only, when the app loads, when
//! the Mac wakes and on Refresh. Nothing is sent but the request; no cookies are kept.

use std::time::Duration;

/// A calendar larger than this isn't read.
pub const MAX_BYTES: usize = 10 * 1024 * 1024;

/// Where each provider serves private calendar links.
fn hosts(provider: &str) -> &'static [&'static str] {
    match provider {
        "google" => &["calendar.google.com"],
        "outlook" => &["outlook.office365.com", "outlook.live.com", "outlook.office.com"],
        _ => &[],
    }
}

fn provider_name(provider: &str) -> &'static str {
    if provider == "google" { "Google" } else { "Outlook" }
}

/// A link as pasted (`webcal://` too), checked to be the provider's: the https link to read.
pub fn link(provider: &str, pasted: &str) -> Result<String, String> {
    let text = pasted.trim();
    let text = match text.split_once("://") {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("webcal") => format!("https://{rest}"),
        _ => text.to_owned(),
    };
    match reqwest::Url::parse(&text) {
        Ok(url) if theirs(provider, &url) => Ok(url.into()),
        _ => Err(not_theirs(provider)),
    }
}

/// Is `url` one of the provider's calendar addresses: https, no user or password, their host.
/// Checked on the pasted link, again before every read (the stored one) and on every redirect.
/// Debug builds also read a feed served on this Mac (the tests' and the dev checks' fixtures).
fn theirs(provider: &str, url: &reqwest::Url) -> bool {
    let host = url.host_str().unwrap_or_default();
    let bare = url.username().is_empty() && url.password().is_none();
    let provider_host = url.scheme() == "https" && hosts(provider).contains(&host);
    let local = cfg!(debug_assertions) && matches!(url.scheme(), "http" | "https") && matches!(host, "127.0.0.1" | "localhost");
    bare && (provider_host || local)
}

fn not_theirs(provider: &str) -> String {
    match provider {
        "google" => "That isn't a Google Calendar link: copy the Secret address in iCal format.".into(),
        _ => "That isn't an Outlook calendar link: copy the ICS link under Publish a calendar.".into(),
    }
}

/// What went wrong, in words for the account's row. `offline` when the provider couldn't be reached
/// (worth trying again soon, e.g. just after the Mac wakes).
#[derive(Debug)]
pub struct Problem {
    pub message: String,
    pub offline: bool,
}

/// The calendar behind `url` as text. The link is checked again here, so a stored one edited by
/// hand goes nowhere else.
pub async fn get(provider: &str, url: &str) -> Result<String, Problem> {
    let who = provider_name(provider);
    let url = match reqwest::Url::parse(url) {
        Ok(url) if theirs(provider, &url) => url,
        _ => return Err(Problem { message: not_theirs(provider), offline: false }),
    };
    let only = provider.to_owned();
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .user_agent("New Dawn")
        .redirect(reqwest::redirect::Policy::custom(move |attempt| {
            if attempt.previous().len() < 5 && theirs(&only, attempt.url()) {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()
        .map_err(|e| Problem { message: format!("Couldn't read the calendar: {e}"), offline: false })?;
    let mut response = client.get(url).send().await.map_err(|e| Problem {
        message: format!("Couldn't reach {who}: is the Mac online?"),
        offline: e.is_connect() || e.is_timeout() || e.is_request(),
    })?;
    let status = response.status();
    if status.is_redirection() {
        return Err(Problem { message: format!("{who} sent the calendar elsewhere, so it wasn't read."), offline: false });
    }
    if matches!(status.as_u16(), 401 | 403 | 404 | 410) {
        return Err(Problem { message: format!("{who} says this link no longer works: paste the new one."), offline: false });
    }
    if !status.is_success() {
        return Err(Problem { message: format!("{who} answered {status}; try Refresh later."), offline: status.is_server_error() });
    }
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| Problem { message: format!("The calendar from {who} was cut off; try Refresh."), offline: true })?
    {
        body.extend_from_slice(&chunk);
        if body.len() > MAX_BYTES {
            return Err(Problem { message: "The calendar is larger than 10 MB, so it wasn't read.".into(), offline: false });
        }
    }
    let text = String::from_utf8_lossy(&body).into_owned();
    if !text.trim_start().starts_with("BEGIN:VCALENDAR") {
        return Err(Problem { message: format!("That link didn't give a calendar: copy the ICS link from {who} again."), offline: false });
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_providers_links() {
        assert_eq!(link("outlook", " webcal://outlook.office365.com/owa/calendar/a@b.co/k/calendar.ics ").unwrap(), "https://outlook.office365.com/owa/calendar/a@b.co/k/calendar.ics");
        assert!(link("google", "https://calendar.google.com/calendar/ical/x/private-y/basic.ics").is_ok());
        assert!(link("google", "https://outlook.office365.com/owa/calendar/x/calendar.ics").is_err(), "not Google's");
        assert!(link("outlook", "https://evil.example/outlook.office365.com/calendar.ics").is_err());
        assert!(link("outlook", "https://outlook.office365.com.evil.example/c.ics").is_err());
        assert!(link("outlook", "ftp://outlook.office365.com/c.ics").is_err());
        assert!(link("google", "https://calendar.google.com:1@evil.example/x.ics").is_err(), "a user part hides the real host");
        assert!(link("google", "https://u:p@calendar.google.com/x.ics").is_err());
        assert!(link("google", "http://calendar.google.com/x.ics").is_err(), "the secret link only over https");
        assert!(link("google", "HTTPS://Calendar.Google.com/x.ics").is_ok());
    }

    /// Serves one answer per connection on this Mac; the address to read.
    async fn serve(answer: &'static str) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let _ = stream.read(&mut [0; 4096]).await;
                let _ = stream.write_all(answer.as_bytes()).await;
            }
        });
        format!("http://127.0.0.1:{port}/basic.ics")
    }

    #[tokio::test]
    async fn reads_a_feed_and_follows_no_one_else() {
        let feed = serve("HTTP/1.1 200 OK\r\nContent-Length: 30\r\nConnection: close\r\n\r\nBEGIN:VCALENDAR\r\nEND:VCALENDAR").await;
        assert!(get("google", &feed).await.unwrap().starts_with("BEGIN:VCALENDAR"));
        let away = serve("HTTP/1.1 302 Found\r\nLocation: https://evil.example/x.ics\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
        assert!(get("google", &away).await.unwrap_err().message.contains("elsewhere"));
        let stored = get("google", "https://calendar.google.com:1@evil.example/x.ics").await.unwrap_err();
        assert!(stored.message.contains("isn't a Google Calendar link"), "a stored link is checked again");
    }
}
