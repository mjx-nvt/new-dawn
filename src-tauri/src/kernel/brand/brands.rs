//! Brands (plan v6, D-098; D-103): an entity's document identity, like an email signature —
//! organisation as printed, logo (and the white one made from it), colours, fonts, the header's
//! two lines, the footer, the minute-taker's signature, the labels' language, classification and
//! reference prefix. Each entity owns one (`entity.brand_id`, made with it; its `name` follows the
//! entity's). The row's `tokens_json` is the source; its files (logos, uploaded fonts) are in
//! `library/brands/<id>/`. A meeting with no entity takes the Default entity's, else the plain look.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use specta::Type;
use sqlx::SqlitePool;

use super::logo;
use crate::error::AppError;

/// The fonts bundled for documents (`resources/fonts/<id>/`, OFL, with Vietnamese).
pub const BUNDLED_FONTS: [(&str, &str); 8] = [
    ("be-vietnam-pro", "Be Vietnam Pro"),
    ("ibm-plex-sans", "IBM Plex Sans"),
    ("ibm-plex-serif", "IBM Plex Serif"),
    ("inter", "Inter"),
    ("noto-sans", "Noto Sans"),
    ("noto-serif", "Noto Serif"),
    ("playfair-display", "Playfair Display"),
    ("source-serif-4", "Source Serif 4"),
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
    /// Table header rows and the section titles' rule; "" = made from the primary (as before 0.13.1).
    pub accent: String,
    pub heading_font: FontChoice,
    pub body_font: FontChoice,
    /// Under the logo or beside it (the slogans, in two languages).
    pub header_lines: Vec<String>,
    /// The footer's left and right blocks: lines of `**bold**`, `*italic*`, `[text](url)` and the
    /// placeholders `{organisation}` `{date}` `{page}` `{pages}` (`\` escapes a mark).
    pub footer_left: String,
    pub footer_right: String,
    /// The page number is in the footer's text (0.13.1); before, it was printed apart, after the
    /// right block — `own_page_number` moves it in, as it read.
    #[serde(default)]
    pub page_in_footer: bool,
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
            accent: String::new(),
            heading_font: FontChoice::default(),
            body_font: FontChoice::default(),
            header_lines: vec![String::new(), String::new()],
            footer_left: "{organisation}".into(),
            footer_right: String::new(),
            page_in_footer: false,
            signature_name: String::new(),
            signature_title: String::new(),
            labels: Labels::EnVi,
            classification: "Internal".into(),
            reference_prefix: "BB".into(),
        }
    }
}

impl BrandTokens {
    /// Before 0.13.1 the page number printed after the footer's right block, in the minutes'
    /// labels; it becomes that block's last line, in the brand's, so nothing moves on paper.
    fn own_page_number(&mut self) {
        if self.page_in_footer {
            return;
        }
        let page = match self.labels {
            Labels::En => "Page {page} / {pages}",
            Labels::Vi => "Trang {page} / {pages}",
            Labels::EnVi => "Page {page} / {pages} · Trang {page} / {pages}",
        };
        let right = self.footer_right.trim_end();
        self.footer_right = if right.trim().is_empty() { page.into() } else { format!("{right}\n{page}") };
        self.page_in_footer = true;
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
    /// Table header rows: the accent, darkened until white reads on it (4.5:1); else `deep`.
    pub table: String,
    /// The section titles' rule: the accent; else `tint88`.
    pub rule: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct Brand {
    /// "" for the plain look (no entity to take a brand from).
    pub id: String,
    /// Its entity's name.
    pub name: String,
    /// As printed ("" = the name).
    pub organisation: String,
    pub tokens: BrandTokens,
    pub palette: Palette,
    /// Its folder (logos and fonts are read from here by the window and the PDF maker).
    pub folder: String,
}

#[derive(Debug, Deserialize, Type)]
pub struct BrandEdit {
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

fn palette(tokens: &BrandTokens) -> Palette {
    let p = super::tokens::document_palette(&tokens.primary);
    let hash = |s: &str| format!("#{s}");
    let (table, rule) = match tokens.accent.as_str() {
        "" => (hash(&p.deep), hash(&p.tint88)),
        accent => (hash(&super::tokens::document_palette(accent).accent), accent.to_owned()),
    };
    Palette {
        accent: hash(&p.accent),
        deep: hash(&p.deep),
        tint97: hash(&p.tint97),
        tint93: hash(&p.tint93),
        tint88: hash(&p.tint88),
        tint78: hash(&p.tint78),
        table,
        rule,
    }
}

#[derive(sqlx::FromRow)]
struct Row {
    id: String,
    name: String,
    organisation: String,
    tokens_json: String,
}

const SELECT: &str = "SELECT b.id, b.name, b.organisation, b.tokens_json FROM brand b";

fn from_row(library: &Path, row: Row) -> Brand {
    let mut tokens: BrandTokens = serde_json::from_str(&row.tokens_json).unwrap_or_default();
    tokens.own_page_number();
    Brand {
        palette: palette(&tokens),
        folder: folder(library, &row.id).display().to_string(),
        id: row.id,
        name: row.name,
        organisation: row.organisation,
        tokens,
    }
}

/// The look of a meeting with no entity when no entity is the Default: no logo, New Dawn's fonts.
pub fn plain() -> Brand {
    let mut tokens = BrandTokens::default();
    tokens.own_page_number();
    Brand { id: String::new(), name: String::new(), organisation: String::new(), palette: palette(&tokens), folder: String::new(), tokens }
}

/// By name.
pub async fn list(pool: &SqlitePool, library: &Path) -> Result<Vec<Brand>> {
    let rows: Vec<Row> = sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT} ORDER BY b.name COLLATE NOCASE")))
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

/// The brand of a meeting: its entity's, else the Default entity's, else the plain look.
pub async fn of_meeting(pool: &SqlitePool, library: &Path, meeting_id: &str) -> Result<Brand> {
    let (id,): (Option<String>,) = sqlx::query_as(
        "SELECT coalesce((SELECT e.brand_id FROM meeting m JOIN entity e ON e.id = m.entity_id WHERE m.id = ?), \
         (SELECT brand_id FROM entity WHERE is_default = 1))",
    )
    .bind(meeting_id)
    .fetch_one(pool)
    .await?;
    match id {
        Some(id) => get(pool, library, &id).await,
        None => Ok(plain()),
    }
}

fn check(tokens: &BrandTokens) -> Result<()> {
    let hex = |c: &str| c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|h| h.is_ascii_hexdigit());
    if !hex(&tokens.primary) || !hex(&tokens.text) || !(tokens.accent.is_empty() || hex(&tokens.accent)) {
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

/// `to` takes `from`'s look: its tokens and files, not its organisation (an entity's "Copy brand from…").
pub async fn copy_look(pool: &SqlitePool, library: &Path, from: &str, to: &str) -> Result<Brand> {
    let source = get(pool, library, from).await?;
    get(pool, library, to).await?;
    let dir = folder(library, from);
    if dir.is_dir() {
        crate::kernel::hub::copy_dir(&dir, &folder(library, to))?;
    }
    update(pool, library, to, BrandEdit { organisation: None, tokens: Some(source.tokens) }).await
}

pub async fn update(pool: &SqlitePool, library: &Path, id: &str, patch: BrandEdit) -> Result<Brand> {
    let brand = get(pool, library, id).await?;
    let organisation = patch
        .organisation
        .map(|o| crate::modules::people::clean(&o, 120))
        .unwrap_or(brand.organisation);
    let tokens = patch.tokens.unwrap_or(brand.tokens);
    check(&tokens)?;
    sqlx::query(
        "UPDATE brand SET organisation = ?, tokens_json = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?",
    )
    .bind(&organisation)
    .bind(serde_json::to_string(&tokens)?)
    .bind(id)
    .execute(pool)
    .await?;
    get(pool, library, id).await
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
    update(pool, library, id, BrandEdit { organisation: None, tokens: Some(tokens) }).await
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
    update(pool, library, id, BrandEdit { organisation: None, tokens: Some(tokens) }).await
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
    use crate::kernel::hub::Hub;

    #[test]
    fn the_page_number_moves_into_the_footer_once_and_the_accent_colours_the_tables() {
        let mut t = BrandTokens { footer_right: "12 Ly Tu Trong\n".into(), ..BrandTokens::default() };
        t.own_page_number();
        assert_eq!(t.footer_right, "12 Ly Tu Trong\nPage {page} / {pages} · Trang {page} / {pages}");
        t.own_page_number();
        assert_eq!(t.footer_right.matches("{pages}").count(), 2, "once");
        let mut vi = BrandTokens { labels: Labels::Vi, ..BrandTokens::default() };
        vi.own_page_number();
        assert_eq!(vi.footer_right, "Trang {page} / {pages}");

        let p = palette(&t);
        assert_eq!((p.table.as_str(), p.rule.as_str()), (p.deep.as_str(), p.tint88.as_str()), "no accent: as before");
        let orange = palette(&BrandTokens { accent: "#F97316".into(), ..BrandTokens::default() });
        assert_eq!(orange.rule, "#F97316");
        assert!(super::super::tokens::contrast(&orange.table, "#FFFFFF") >= 4.5, "white reads on the header rows");
        assert!(check(&BrandTokens { accent: "orange".into(), ..BrandTokens::default() }).is_err());
    }

    #[test]
    fn brands_adopt_the_pack_then_live_on_their_own() {
        let root = std::env::temp_dir().join(format!("newdawn-brands-{}", uuid::Uuid::now_v7()));
        tauri::async_runtime::block_on(async {
            let hub = Hub::open(root.clone()).await.unwrap();
            assert!(hub.open_library().await.unwrap());
            let pool = hub.pool().unwrap();
            let library = root.join("library");
            let input = |name: &str| crate::modules::entities::EntityInput { name: name.into(), color: String::new(), meeting_type_id: None };
            let fabrikam = crate::modules::entities::create(&pool, input("Fabrikam")).await.unwrap();
            // The old pack, as the upgrade copied it, and the upgrade's still-empty brand.
            std::fs::create_dir_all(library.join("brand/logo")).unwrap();
            std::fs::write(library.join("brand/logo/logo-1.png"), b"png").unwrap();
            std::fs::write(
                library.join("brand/tokens.json"),
                r##"{"logo":{"primary":"logo/logo-1.png"},"colors":{"primary":"#253c48","text":"#0B1220"},
                    "slogan":{"en":"Heart of the city","vi":"Trái tim thành phố"},
                    "document_fonts":{"heading":"Palatino","body":"Inter"}}"##,
            )
            .unwrap();
            sqlx::query("UPDATE brand SET tokens_json = '{}'").execute(&pool).await.unwrap();
            adopt_pack(&pool, &library, "Growth Manager").await.unwrap();
            let brand = get(&pool, &library, &fabrikam.brand_id).await.unwrap();
            assert_eq!(brand.name, "Fabrikam", "named after its entity");
            let t = &brand.tokens;
            assert_eq!(t.logo.as_deref(), Some("logo-1.png"));
            assert!(library.join("brands").join(&brand.id).join("logo-1.png").is_file(), "the logo copied");
            assert_eq!(t.primary, "#253C48");
            assert_eq!((t.heading_font.kind, t.heading_font.family.as_str()), (FontKind::System, "Palatino"));
            assert_eq!((t.body_font.kind, t.body_font.source.as_str()), (FontKind::Bundled, "inter"));
            assert_eq!(t.header_lines, ["Heart of the city", "Trái tim thành phố"]);
            assert_eq!(t.signature_title, "Growth Manager");
            adopt_pack(&pool, &library, "x").await.unwrap();
            assert_eq!(get(&pool, &library, &brand.id).await.unwrap().tokens.signature_title, "Growth Manager", "once");

            // Another entity copies the look, files and all; a bad colour is refused.
            let contoso = crate::modules::entities::create(&pool, input("Contoso")).await.unwrap();
            update(&pool, &library, &brand.id, BrandEdit { organisation: Some("Fabrikam Center".into()), tokens: None }).await.unwrap();
            let copied = copy_look(&pool, &library, &brand.id, &contoso.brand_id).await.unwrap();
            assert_eq!((copied.tokens.clone(), copied.name.as_str()), (brand.tokens.clone(), "Contoso"));
            assert_eq!(copied.organisation, "", "it keeps its own organisation");
            assert!(library.join("brands").join(&contoso.brand_id).join("logo-1.png").is_file(), "its files too");
            let bad = BrandTokens { primary: "red".into(), ..BrandTokens::default() };
            assert!(update(&pool, &library, &contoso.brand_id, BrandEdit { organisation: None, tokens: Some(bad) }).await.is_err());

            // A meeting with no entity: the Default entity's brand (the first made), else plain.
            sqlx::query("INSERT INTO meeting (id, title, held_on) VALUES ('m1', 'Weekly', '2026-12-01T00:00:00Z')").execute(&pool).await.unwrap();
            assert_eq!(of_meeting(&pool, &library, "m1").await.unwrap().id, fabrikam.brand_id);
            sqlx::query("UPDATE entity SET is_default = 0").execute(&pool).await.unwrap();
            assert_eq!(of_meeting(&pool, &library, "m1").await.unwrap().id, "", "the plain look");
            crate::modules::entities::set_meeting(&pool, "m1", Some(&contoso.id)).await.unwrap();
            assert_eq!(of_meeting(&pool, &library, "m1").await.unwrap().id, contoso.brand_id);
            hub.close_all().await;
        });
        let _ = std::fs::remove_dir_all(root);
    }
}
