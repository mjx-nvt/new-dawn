//! The minutes' PDF (D-099): the print page — the canvas's sheets, laid out by the window — printed
//! by WebKit in the bundled `newdawn-pdf` helper (`helpers/pdf.swift`): exact A4, vector text, fonts
//! embedded. The page reads files only: the helper refuses other navigations, and the policy put in
//! its head here keeps fonts, pictures and everything else to `file:`. Stopped after 60 s.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use tokio::process::Command;

use crate::error::AppError;

const HELPER: &str = "newdawn-pdf";
const TIMEOUT: Duration = Duration::from_secs(60);
const POLICY: &str = r#"<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; font-src file:; img-src file:">"#;

fn trouble(why: impl Into<String>) -> anyhow::Error {
    anyhow::anyhow!(AppError::new("pdf_failed", why))
}

/// The helper: in the app bundle beside the binary; a test runs from `target/<profile>/deps`.
fn helper() -> Result<PathBuf> {
    let exe = std::env::current_exe().context("finding the app")?;
    exe.ancestors()
        .skip(1)
        .take(2)
        .map(|dir| dir.join(HELPER))
        .find(|path| path.exists())
        .ok_or_else(|| trouble("Couldn't make the PDF: the PDF maker isn't part of this build"))
}

/// The page with the file-only policy first in its head.
fn with_policy(html: &str) -> Result<String> {
    let Some(at) = html.find("<head>") else {
        bail!(AppError::invalid("That isn't a print page"));
    };
    let at = at + "<head>".len();
    Ok(format!("{}{POLICY}{}", &html[..at], &html[at..]))
}

/// Prints `html` (a whole page) to `out`, working in `work` (removed after); the number of pages.
pub async fn print(html: &str, work: &Path, out: &Path) -> Result<u32> {
    let page = with_policy(html)?;
    tokio::fs::create_dir_all(work).await.with_context(|| format!("creating {}", work.display()))?;
    let input = work.join("minutes.html");
    let made = work.join("minutes.pdf");
    let result = async {
        tokio::fs::write(&input, page).await.context("writing the print page")?;
        let run = Command::new(helper()?).arg(&input).arg(&made).kill_on_drop(true).output();
        let output = tokio::time::timeout(TIMEOUT, run)
            .await
            .map_err(|_| trouble("Couldn't make the PDF: it took more than a minute"))?
            .context("starting the PDF maker")?;
        if !output.status.success() {
            let why = String::from_utf8_lossy(&output.stderr);
            bail!(trouble(format!("Couldn't make the PDF: {}", why.trim())));
        }
        let pages = String::from_utf8_lossy(&output.stdout)
            .trim()
            .strip_prefix("ok ")
            .and_then(|n| n.parse::<u32>().ok())
            .ok_or_else(|| trouble("Couldn't make the PDF: the PDF maker gave no answer"))?;
        tokio::fs::rename(&made, out).await.with_context(|| format!("saving {}", out.display()))?;
        Ok(pages)
    }
    .await;
    tokio::fs::remove_dir_all(work).await.ok();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_gets_the_policy_first() {
        let page = with_policy("<!doctype html><html><head><meta charset=\"utf-8\"></head><body></body></html>").unwrap();
        assert!(page.contains(&format!("<head>{POLICY}<meta charset")));
        assert!(with_policy("<p>no head</p>").is_err());
    }

    /// Needs the built helper beside the test binary (`cargo build` makes it): a two-sheet page
    /// with Vietnamese → two A4 pages.
    #[test]
    #[ignore]
    fn prints_sheets_to_a4() {
        let dir = std::env::temp_dir().join(format!("newdawn-pdf-{}", uuid::Uuid::now_v7()));
        let out = dir.join("out.pdf");
        std::fs::create_dir_all(&dir).unwrap();
        let sheet = r#"<section style="width:210mm;height:297mm;padding:20mm;box-sizing:border-box">Biên bản cuộc họp — ạ ế ữ ỗ đ</section>"#;
        let html = format!("<!doctype html><html><head><style>@page {{ size: A4; margin: 0 }} body {{ margin: 0 }} section {{ break-after: page }} section:last-child {{ break-after: auto }}</style></head><body>{sheet}{sheet}<script>window.__ndReady = true</script></body></html>");
        let pages = tauri::async_runtime::block_on(print(&html, &dir.join("work"), &out)).unwrap();
        assert_eq!(pages, 2);
        assert!(std::fs::metadata(&out).unwrap().len() > 1000);
        std::fs::remove_dir_all(dir).ok();
    }
}
