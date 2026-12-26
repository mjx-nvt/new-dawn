//! Brands (plan v6, D-098): a document's identity, made once and reused like an email signature —
//! name and organisation, logo (and the white one made from it), colours, fonts, the header's two
//! lines, the footer, the minute-taker's signature, the labels' language, classification and
//! reference prefix. Several brands, one default; a tag picks a meeting's. The row's `tokens_json`
//! is the source; its files (logos, uploaded fonts) are in `library/brands/<id>/`.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use specta::Type;
use sqlx::SqlitePool;

use super::logo;
use crate::error::AppError;

/// The fonts bundled for documents (`resources/fonts/<id>/`, OFL, with Vietnamese).
pub const BUNDLED_FONTS: [(&str, &str); 4] = [
    ("be-vietnam-pro", "Be Vietnam Pro"),
    ("inter", "Inter"),
    ("noto-serif", "Noto Serif"),
    ("playfair-display", "Playfair Display"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type, Default)]
#[serde(rename_all = "snake_case")]
pub enum LogoPosition {
    #[default]
    Left,
    Center,
    Right,
}

/// Which language the document's labels are in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type, Default)]
#[serde(rename_all = "snake_case")]
pub enum Labels {
    #[default]
    EnVi,
    En,
    Vi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type, Default)]
#[serde(rename_all = "snake_case")]
pub enum FontKind {
    /// Installed on this Mac (Palatino, Arial…), by family name.
    #[default]
    System,
    /// One of `BUNDLED_FONTS`, by id.
    Bundled,
    /// A file kept with the brand (`fonts/<file>`).
    File,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(default)]
pub struct FontChoice {
    pub kind: FontKind,
    /// The family name CSS uses.
    pub family: String,
    /// Bundled: the font's id; file: the file's name in the brand's `fonts/`.
    pub source: String,
}

impl Default for FontChoice {
    fn default() -> Self {
        Self { kind: FontKind::Bundled, family: "Be Vietnam Pro".into(), source: "be-vietnam-pro".into() }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(default)]
pub struct BrandTokens {
    /// File names in the brand's folder.
    pub logo: Option<String>,
    pub logo_white: Option<String>,
    pub logo_position: LogoPosition,
    pub logo_height_mm: f32,
    /// `#RRGGBB`.
    pub primary: String,
    pub text: String,
    pub heading_font: FontChoice,
    pub body_font: FontChoice,
    /// Under the logo or beside it (the slogans, in two languages).
    pub header_lines: Vec<String>,
    /// The footer's left and right blocks (several lines each); the page number is the minutes'.
    pub footer_left: String,
    pub footer_right: String,
    /// The minute-taker as the minutes sign it ("" = the owner's name in Settings).
    pub signature_name: String,
    pub signature_title: String,
    pub labels: Labels,
    pub classification: String,
    pub reference_prefix: String,
}

impl Default for BrandTokens {
    fn default() -> Self {
        Self {
            logo: None,
            logo_white: None,
            logo_position: LogoPosition::Left,
            logo_height_mm: 14.0,
            primary: "#253C48".into(),
            text: "#0B1220".into(),
            heading_font: FontChoice::default(),
            body_font: FontChoice::default(),
            header_lines: vec![String::new(), String::new()],
            footer_left: "{organisation}".into(),
            footer_right: String::new(),
            signature_name: String::new(),
            signature_title: String::new(),
            labels: Labels::EnVi,
            classification: "Internal".into(),
            reference_prefix: "BB".into(),
        }
    }
}

/// The colours a document uses, made from the primary (`#RRGGBB`): see `tokens::document_palette`.
#[derive(Debug, Clone, Serialize, Type)]
pub struct Palette {
    pub accent: String,
    pub deep: String,
    pub tint97: String,
    pub tint93: String,
    pub tint88: String,
    pub tint78: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct Brand {
    pub id: String,
    pub name: String,
    pub organisation: String,
    pub is_default: bool,
    pub tokens: BrandTokens,
    pub palette: Palette,
    /// Its folder (logos and fonts are read from here by the window and the PDF maker).
    pub folder: String,
    /// Tags that use it.
    pub tags: u32,
}

#[derive(Debug, Deserialize, Type)]
pub struct BrandEdit {
    pub name: Option<String>,
    pub organisation: Option<String>,
    pub tokens: Option<BrandTokens>,
}

fn invalid(message: impl Into<String>) -> anyhow::Error {
    anyhow::anyhow!(AppError::invalid(message))
}

/// A brand's folder in the library (`library/brands/<id>`).
pub fn folder(library: &Path, id: &str) -> PathBuf {
    library.join("brands").join(id)
}

fn palette(primary: &str) -> Palette {
    let p = super::tokens::document_palette(primary);
    let hash = |s: String| format!("#{s}");
    Palette {
        accent: hash(p.accent),
        deep: hash(p.deep),
        tint97: hash(p.tint97),
        tint93: hash(p.tint93),
        tint88: hash(p.tint88),
        tint78: hash(p.tint78),
    }
}

#[derive(sqlx::FromRow)]
struct Row {
    id: String,
    name: String,
    organisation: String,
    is_default: bool,
    tokens_json: String,
    tags: i64,
}

const SELECT: &str = "SELECT b.id, b.name, b.organisation, b.is_default, b.tokens_json, \
     (SELECT COUNT(*) FROM tag t WHERE t.brand_id = b.id) AS tags FROM brand b";

fn from_row(library: &Path, row: Row) -> Brand {
    let tokens: BrandTokens = serde_json::from_str(&row.tokens_json).unwrap_or_default();
    Brand {
        palette: palette(&tokens.primary),
        folder: folder(library, &row.id).display().to_string(),
        id: row.id,
        name: row.name,
        organisation: row.organisation,
        is_default: row.is_default,
        tokens,
        tags: row.tags as u32,
    }
}

/// The default first, then by name.
pub async fn list(pool: &SqlitePool, library: &Path) -> Result<Vec<Brand>> {
    let rows: Vec<Row> = sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT} ORDER BY b.is_default DESC, b.name COLLATE NOCASE")))
        .fetch_all(pool)
        .await?;
    Ok(rows.into_iter().map(|r| from_row(library, r)).collect())
}

pub async fn get(pool: &SqlitePool, library: &Path, id: &str) -> Result<Brand> {
    let row: Option<Row> = sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT} WHERE b.id = ?")))
        .bind(id)
        .fetch_optional(pool)
        .await?;
    row.map(|r| from_row(library, r)).ok_or_else(|| anyhow::anyhow!(AppError::not_found("No such brand")))
}

/// The brand of a meeting: its tag's, else the default.
#[allow(dead_code)] // ponytail: the minutes (M3) call it, in this same release
pub async fn of_meeting(pool: &SqlitePool, library: &Path, meeting_id: &str) -> Result<Brand> {
    let id: Option<(String,)> = sqlx::query_as(
        "SELECT coalesce((SELECT t.brand_id FROM meeting m JOIN tag t ON t.id = m.tag_id WHERE m.id = ?), \
         (SELECT id FROM brand ORDER BY is_default DESC, name LIMIT 1))",
    )
    .bind(meeting_id)
    .fetch_optional(pool)
    .await?;
    match id {
        Some((id,)) => get(pool, library, &id).await,
        None => bail!(invalid("Make a brand first")),
    }
}

fn clean_name(name: &str) -> Result<String> {
    let name = crate::modules::people::clean(name, 80);
    if name.is_empty() {
        bail!(invalid("Give the brand a name"));
    }
    Ok(name)
}

fn check(tokens: &BrandTokens) -> Result<()> {
    let hex = |c: &str| c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|h| h.is_ascii_hexdigit());
    if !hex(&tokens.primary) || !hex(&tokens.text) {
        bail!(invalid("Colours are #RRGGBB"));
    }
    if !(6.0..=40.0).contains(&tokens.logo_height_mm) {
        bail!(invalid("The logo's height is between 6 and 40 mm"));
    }
    for font in [&tokens.heading_font, &tokens.body_font] {
        if font.kind == FontKind::Bundled && !BUNDLED_FONTS.iter().any(|(id, _)| *id == font.source) {
            bail!(invalid("That font isn't one of New Dawn's"));
        }
        if font.family.trim().is_empty() {
            bail!(invalid("Pick a font"));
        }
    }
    Ok(())
}

/// A new brand: the default's look, under a new name (the first one made is the default).
pub async fn create(pool: &SqlitePool, library: &Path, name: &str) -> Result<Brand> {
    let name = clean_name(name)?;
    let first: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM brand").fetch_one(pool).await?;
    let id = uuid::Uuid::now_v7().to_string();
    sqlx::query("INSERT INTO brand (id, name, organisation, is_default, tokens_json) VALUES (?, ?, ?, ?, ?)")
        .bind(&id)
        .bind(&name)
        .bind(&name)
        .bind(first.0 == 0)
        .bind(serde_json::to_string(&BrandTokens::default())?)
        .execute(pool)
        .await?;
    get(pool, library, &id).await
}

/// A copy of a brand (its files too), named "<name> copy".
pub async fn duplicate(pool: &SqlitePool, library: &Path, id: &str) -> Result<Brand> {
    let from = get(pool, library, id).await?;
    let copy = create(pool, library, &format!("{} copy", from.name)).await?;
    crate::kernel::hub::copy_dir(&folder(library, id), &folder(library, &copy.id))?;
    update(
        pool,
        library,
        &copy.id,
        BrandEdit { name: None, organisation: Some(from.organisation), tokens: Some(from.tokens) },
    )
    .await
}

pub async fn update(pool: &SqlitePool, library: &Path, id: &str, patch: BrandEdit) -> Result<Brand> {
    let brand = get(pool, library, id).await?;
    let name = match patch.name {
        Some(n) => clean_name(&n)?,
        None => brand.name,
    };
    let organisation = patch
        .organisation
        .map(|o| crate::modules::people::clean(&o, 120))
        .unwrap_or(brand.organisation);
    let tokens = patch.tokens.unwrap_or(brand.tokens);
    check(&tokens)?;
    sqlx::query(
        "UPDATE brand SET name = ?, organisation = ?, tokens_json = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?",
    )
    .bind(&name)
    .bind(&organisation)
    .bind(serde_json::to_string(&tokens)?)
    .bind(id)
    .execute(pool)
    .await?;
    get(pool, library, id).await
}

pub async fn set_default(pool: &SqlitePool, library: &Path, id: &str) -> Result<Brand> {
    get(pool, library, id).await?;
    let mut tx = pool.begin().await?;
    // The old default first: the one-default index is checked row by row.
    sqlx::query("UPDATE brand SET is_default = 0 WHERE is_default = 1").execute(&mut *tx).await?;
    sqlx::query("UPDATE brand SET is_default = 1 WHERE id = ?").bind(id).execute(&mut *tx).await?;
    tx.commit().await?;
    get(pool, library, id).await
}

/// A brand no tag uses (archived ones count) goes, its files to the Trash; never the last one.
pub async fn delete(pool: &SqlitePool, library: &Path, id: &str) -> Result<()> {
    let brand = get(pool, library, id).await?;
    let (tags,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM tag WHERE brand_id = ?").bind(id).fetch_one(pool).await?;
    if tags > 0 {
        bail!(invalid(format!(
            "{} {} use this brand — give {} another brand first",
            tags,
            if tags == 1 { "tag" } else { "tags" },
            if tags == 1 { "it" } else { "them" }
        )));
    }
    let (all,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM brand").fetch_one(pool).await?;
    if all <= 1 {
        bail!(invalid("Keep at least one brand"));
    }
    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE minutes SET brand_id = NULL WHERE brand_id = ?").bind(id).execute(&mut *tx).await.ok();
    sqlx::query("DELETE FROM brand WHERE id = ?").bind(id).execute(&mut *tx).await?;
    if brand.is_default {
        sqlx::query("UPDATE brand SET is_default = 1 WHERE id = (SELECT id FROM brand ORDER BY name LIMIT 1)")
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    let dir = folder(library, id);
    if dir.exists() {
        crate::modules::meetings::review::to_trash(dir).await.ok();
    }
    Ok(())
}

/// A logo picked for the brand (SVG or PNG): kept in its folder, and a white version made from it
/// for dark backgrounds. `white`: the file is the white logo itself.
pub async fn set_logo(pool: &SqlitePool, library: &Path, id: &str, source: Option<&str>, white: bool) -> Result<Brand> {
    let brand = get(pool, library, id).await?;
    let dir = folder(library, id);
    let mut tokens = brand.tokens.clone();
    match source {
        None if white => tokens.logo_white = None,
        None => {
            tokens.logo = None;
            tokens.logo_white = None;
        }
        Some(source) => {
            let path = Path::new(source);
            let ext = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).unwrap_or_default();
            if !path.is_file() || !matches!(ext.as_str(), "svg" | "png") {
                bail!(invalid("Choose an SVG or PNG file"));
            }
            let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
            std::fs::create_dir_all(&dir)?;
            // A new name each time, so the window never shows a cached older logo.
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0);
            if white {
                let name = format!("logo-white-{stamp}.{ext}");
                std::fs::write(dir.join(&name), &bytes)?;
                tokens.logo_white = Some(name);
            } else {
                let svg = ext == "svg";
                let picked = bytes.clone();
                let made = tauri::async_runtime::spawn_blocking(move || -> Result<Vec<u8>> {
                    Ok(if svg {
                        logo::white_svg(std::str::from_utf8(&picked)?)?.into_bytes()
                    } else {
                        logo::white_png(&logo::raster(&picked, false, 0)?)?
                    })
                })
                .await?
                .map_err(|_| invalid("This logo couldn't be read — choose another SVG or PNG"))?;
                let (name, white_name) = (format!("logo-{stamp}.{ext}"), format!("logo-white-{stamp}.{ext}"));
                std::fs::write(dir.join(&name), &bytes)?;
                std::fs::write(dir.join(&white_name), made)?;
                tokens.logo = Some(name);
                tokens.logo_white = Some(white_name);
            }
        }
    }
    update(pool, library, id, BrandEdit { name: None, organisation: None, tokens: Some(tokens) }).await
}

/// A font file (TTF, OTF, WOFF2) kept with the brand and used for its headings or body.
pub async fn set_font(pool: &SqlitePool, library: &Path, id: &str, source: &str, heading: bool) -> Result<Brand> {
    let brand = get(pool, library, id).await?;
    let path = Path::new(source);
    let ext = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).unwrap_or_default();
    if !path.is_file() || !matches!(ext.as_str(), "ttf" | "otf" | "woff2" | "woff") {
        bail!(invalid("Choose a TTF, OTF or WOFF2 font file"));
    }
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("font");
    let name = format!("{}.{ext}", crate::modules::people::clean(stem, 60).replace(['/', '\\'], "-"));
    let dir = folder(library, id).join("fonts");
    std::fs::create_dir_all(&dir)?;
    std::fs::copy(path, dir.join(&name)).with_context(|| format!("keeping {}", path.display()))?;
    let choice = FontChoice { kind: FontKind::File, family: format!("{} ({})", stem, brand.name), source: name };
    let mut tokens = brand.tokens.clone();
    if heading {
        tokens.heading_font = choice;
    } else {
        tokens.body_font = choice;
    }
    update(pool, library, id, BrandEdit { name: None, organisation: None, tokens: Some(tokens) }).await
}

/// The `@font-face` rules a document in this brand needs, with absolute file paths: the bundled
/// fonts' (`fonts`: the bundled fonts folder) and the brand's own files. System fonts need none.
pub fn font_css(fonts: &Path, library: &Path, brand: &Brand) -> String {
    let mut css = String::new();
    let mut seen: Vec<String> = Vec::new();
    for choice in [&brand.tokens.heading_font, &brand.tokens.body_font] {
        if seen.contains(&choice.source) {
            continue;
        }
        seen.push(choice.source.clone());
        match choice.kind {
            FontKind::System => {}
            FontKind::Bundled => {
                let dir = fonts.join(&choice.source);
                if let Ok(text) = std::fs::read_to_string(dir.join("fonts.css")) {
                    // `url(file.woff2)` → the file's absolute path.
                    let mut rest = text.as_str();
                    while let Some(at) = rest.find("url(") {
                        css.push_str(&rest[..at]);
                        let after = &rest[at + 4..];
                        let end = after.find(')').unwrap_or(after.len());
                        let file = after[..end].trim_matches(['"', '\'', ' ']);
                        css.push_str(&format!("url(\"{}\")", dir.join(file).display()));
                        rest = &after[(end + 1).min(after.len())..];
                    }
                    css.push_str(rest);
                }
            }
            FontKind::File => {
                let file = folder(library, &brand.id).join("fonts").join(&choice.source);
                css.push_str(&format!(
                    "@font-face {{ font-family: \"{}\"; src: url(\"{}\"); }}\n",
                    choice.family.replace('"', ""),
                    file.display()
                ));
            }
        }
    }
    css
}

/// A brand still empty since the upgrade (or a new library) takes the old brand pack's look
/// (`library/brand/tokens.json`, schema v2) and its logos: once, at open.
pub async fn adopt_pack(pool: &SqlitePool, library: &Path, owner_title: &str) -> Result<()> {
    let empty: Option<(String,)> =
        sqlx::query_as("SELECT id FROM brand WHERE tokens_json = '{}' ORDER BY is_default DESC LIMIT 1")
            .fetch_optional(pool)
            .await?;
    let Some((id,)) = empty else { return Ok(()) };
    let pack_dir = library.join("brand");
    let pack: serde_json::Value = std::fs::read(pack_dir.join("tokens.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let mut tokens = BrandTokens { signature_title: owner_title.to_owned(), ..BrandTokens::default() };
    let dir = folder(library, &id);
    std::fs::create_dir_all(&dir)?;
    let copy_logo = |key: &str| -> Option<String> {
        let rel = pack["logo"][key].as_str()?;
        let from = pack_dir.join(rel);
        let name = from.file_name()?.to_str()?.to_owned();
        std::fs::copy(&from, dir.join(&name)).ok()?;
        Some(name)
    };
    tokens.logo = copy_logo("primary");
    tokens.logo_white = copy_logo("on_dark");
    if let Some(primary) = pack["colors"]["primary"].as_str() {
        tokens.primary = primary.to_uppercase();
    }
    if let Some(text) = pack["colors"]["text"].as_str() {
        tokens.text = text.to_uppercase();
    }
    let font = |name: Option<&str>| -> FontChoice {
        match name.map(str::trim).filter(|n| !n.is_empty()) {
            None => FontChoice::default(),
            Some(n) => match BUNDLED_FONTS.iter().find(|(_, family)| family.eq_ignore_ascii_case(n)) {
                Some((id, family)) => FontChoice { kind: FontKind::Bundled, family: (*family).into(), source: (*id).into() },
                None => FontChoice { kind: FontKind::System, family: n.into(), source: String::new() },
            },
        }
    };
    tokens.heading_font = font(pack["document_fonts"]["heading"].as_str());
    tokens.body_font = font(pack["document_fonts"]["body"].as_str());
    tokens.header_lines = vec![
        pack["slogan"]["en"].as_str().unwrap_or_default().to_owned(),
        pack["slogan"]["vi"].as_str().unwrap_or_default().to_owned(),
    ];
    if check(&tokens).is_err() {
        tokens.primary = BrandTokens::default().primary;
        tokens.text = BrandTokens::default().text;
    }
    sqlx::query("UPDATE brand SET tokens_json = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?")
        .bind(serde_json::to_string(&tokens)?)
        .bind(&id)
        .execute(pool)
        .await?;
    // Any other still-empty brand gets the plain defaults, so this runs once.
    sqlx::query("UPDATE brand SET tokens_json = ? WHERE tokens_json = '{}'")
        .bind(serde_json::to_string(&BrandTokens::default())?)
        .execute(pool)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::hub::WorkspaceHub;

    #[test]
    fn brands_adopt_the_pack_then_live_on_their_own() {
        let root = std::env::temp_dir().join(format!("newdawn-brands-{}", uuid::Uuid::now_v7()));
        tauri::async_runtime::block_on(async {
            let hub = WorkspaceHub::open(root.clone()).await.unwrap();
            hub.create_workspace("", "").await.unwrap();
            let pool = hub.pool("").unwrap();
            let library = root.join("library");
            // The old pack, as the upgrade copied it.
            std::fs::create_dir_all(library.join("brand/logo")).unwrap();
            std::fs::write(library.join("brand/logo/logo-1.png"), b"png").unwrap();
            std::fs::write(
                library.join("brand/tokens.json"),
                r##"{"logo":{"primary":"logo/logo-1.png"},"colors":{"primary":"#253c48","text":"#0B1220"},
                    "slogan":{"en":"Heart beat of Saigon","vi":"Nhịp đập của Sài Gòn"},
                    "document_fonts":{"heading":"Palatino","body":"Inter"}}"##,
            )
            .unwrap();
            sqlx::query("UPDATE brand SET tokens_json = '{}'").execute(&pool).await.unwrap();
            adopt_pack(&pool, &library, "Growth Manager").await.unwrap();
            let brand = list(&pool, &library).await.unwrap().remove(0);
            assert!(brand.is_default);
            let t = &brand.tokens;
            assert_eq!(t.logo.as_deref(), Some("logo-1.png"));
            assert!(library.join("brands").join(&brand.id).join("logo-1.png").is_file(), "the logo copied");
            assert_eq!(t.primary, "#253C48");
            assert_eq!((t.heading_font.kind, t.heading_font.family.as_str()), (FontKind::System, "Palatino"));
            assert_eq!((t.body_font.kind, t.body_font.source.as_str()), (FontKind::Bundled, "inter"));
            assert_eq!(t.header_lines, ["Heart beat of Saigon", "Nhịp đập của Sài Gòn"]);
            assert_eq!(t.signature_title, "Growth Manager");
            adopt_pack(&pool, &library, "x").await.unwrap();
            assert_eq!(get(&pool, &library, &brand.id).await.unwrap().tokens.signature_title, "Growth Manager", "once");

            // A second brand, the default moves, a brand a tag uses stays.
            let vifc = create(&pool, &library, "VIFC").await.unwrap();
            assert!(!vifc.is_default);
            assert!(set_default(&pool, &library, &vifc.id).await.unwrap().is_default);
            assert!(!get(&pool, &library, &brand.id).await.unwrap().is_default);
            let tag = crate::modules::tags::create(
                &pool,
                crate::modules::tags::TagInput { name: "SMIFC".into(), color: String::new(), brand_id: Some(brand.id.clone()), meeting_type_id: None },
            )
            .await
            .unwrap();
            assert!(delete(&pool, &library, &brand.id).await.is_err(), "a tag uses it");
            assert_eq!(tag.brand_name, brand.name);
            let bad = BrandTokens { primary: "red".into(), ..BrandTokens::default() };
            assert!(update(&pool, &library, &vifc.id, BrandEdit { name: None, organisation: None, tokens: Some(bad) }).await.is_err());
            let copy = duplicate(&pool, &library, &brand.id).await.unwrap();
            assert_eq!(copy.tokens, get(&pool, &library, &brand.id).await.unwrap().tokens);
            delete(&pool, &library, &copy.id).await.unwrap();
            hub.close_all().await;
        });
        let _ = std::fs::remove_dir_all(root);
    }
}
