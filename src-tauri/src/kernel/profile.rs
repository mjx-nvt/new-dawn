//! The person using the app (D-039). The name is app-wide (registry setting `owner_name`); the
//! job title and organisation are a brand's (its signature, D-098): the meeting's entity's brand,
//! else the default one. No account yet: an email arrives with sign-in.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::kernel::ai::translate::SummaryLang;
use crate::kernel::hub::Hub;

const NAME: &str = "owner_name";
/// "1" (the default) or "0": new summaries count everyone the meeting involves as attending.
const EVERYONE_ATTENDS: &str = "attendees_everyone";
/// The language the Summary tab offers beside English (D-046); Vietnamese until set.
const SUMMARY_LANGUAGE: &str = "summary_language";

#[derive(Debug, Clone, Serialize, Type)]
pub struct Profile {
    /// "" until the owner sets it.
    pub name: String,
    /// New summaries put everyone the meeting involves in the attendees (the minutes); off,
    /// only the owner and the presenter are, and the owner ticks the rest.
    pub everyone_attends: bool,
    /// The summary's second language, chosen once for every meeting.
    pub summary_language: SummaryLang,
}

#[derive(Debug, Deserialize, Type)]
pub struct ProfilePatch {
    pub name: Option<String>,
    pub everyone_attends: Option<bool>,
    pub summary_language: Option<SummaryLang>,
}

/// The owner as a meeting's brand presents them.
#[derive(Debug, Clone, Default)]
pub struct Owner {
    pub name: String,
    /// The brand's signature title ("" when not set).
    pub title: String,
    /// The brand's organisation (else its name).
    pub organisation: String,
    /// The meeting's entity ("" without one, or outside a meeting).
    pub topic: String,
}

/// Text the owner typed: no control characters or angle brackets, trimmed, capped.
pub fn clean(text: &str, max: usize) -> String {
    let text: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .filter(|c| !matches!(c, '<' | '>'))
        .collect();
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(max)
        .collect()
}

pub async fn get(hub: &Hub) -> Result<Profile> {
    Ok(Profile {
        name: hub.app_setting(NAME).await?.unwrap_or_default(),
        everyone_attends: hub.app_setting(EVERYONE_ATTENDS).await?.as_deref() != Some("0"),
        summary_language: hub
            .app_setting(SUMMARY_LANGUAGE)
            .await?
            .as_deref()
            .and_then(SummaryLang::from_key)
            .unwrap_or(SummaryLang::Vi),
    })
}

pub async fn set(hub: &Hub, patch: ProfilePatch) -> Result<Profile> {
    if let Some(name) = patch.name {
        hub.set_app_setting(NAME, &clean(&name, 120)).await?;
    }
    if let Some(on) = patch.everyone_attends {
        hub.set_app_setting(EVERYONE_ATTENDS, if on { "1" } else { "0" })
            .await?;
    }
    if let Some(lang) = patch.summary_language {
        hub.set_app_setting(SUMMARY_LANGUAGE, lang.key()).await?;
    }
    get(hub).await
}

/// The owner in meeting `meeting_id` (its entity's brand), or under the Default entity's (D-103);
/// None until the name is set.
pub async fn owner(hub: &Hub, meeting_id: Option<&str>) -> Result<Option<Owner>> {
    let name = get(hub).await?.name;
    if name.is_empty() {
        return Ok(None);
    }
    let found: Option<(String, String, String)> = sqlx::query_as(
        "SELECT coalesce(json_extract(b.tokens_json, '$.signature_title'), ''), \
         coalesce(nullif(b.organisation, ''), b.name), \
         coalesce((SELECT e.name FROM meeting m JOIN entity e ON e.id = m.entity_id WHERE m.id = ?1), '') \
         FROM brand b WHERE b.id = coalesce( \
           (SELECT e.brand_id FROM meeting m JOIN entity e ON e.id = m.entity_id WHERE m.id = ?1), \
           (SELECT brand_id FROM entity WHERE is_default = 1))",
    )
    .bind(meeting_id)
    .fetch_optional(&hub.pool()?)
    .await?;
    let (title, organisation, topic) = found.unwrap_or_default();
    Ok(Some(Owner { name, title, organisation, topic }))
}

#[cfg(test)]
mod tests {
    #[test]
    fn cleans_what_the_owner_types() {
        assert_eq!(
            super::clean("  Nguyễn  Văn\tTiến <x> ", 120),
            "Nguyễn Văn Tiến x"
        );
        assert_eq!(super::clean("abcdef", 3), "abc");
    }

    #[test]
    fn the_owner_takes_the_meetings_brand() {
        use crate::kernel::brand::brands::{self, BrandEdit};
        use crate::kernel::hub::Hub;
        use crate::modules::entities::{self, EntityInput};
        let root = std::env::temp_dir().join(format!("newdawn-owner-{}", uuid::Uuid::now_v7()));
        tauri::async_runtime::block_on(async {
            let hub = Hub::open(root.clone()).await.unwrap();
            assert!(hub.open_library().await.unwrap());
            let pool = hub.pool().unwrap();
            assert!(super::owner(&hub, None).await.unwrap().is_none(), "no name yet");
            let named = super::ProfilePatch { name: Some("Tien".into()), everyone_attends: None, summary_language: None };
            super::set(&hub, named).await.unwrap();

            let library = crate::kernel::upgrade::library_dir(hub.root());
            let input = EntityInput { name: "Board".into(), color: String::new(), meeting_type_id: None };
            let board = entities::create(&pool, input).await.unwrap();
            let tokens = brands::BrandTokens { signature_title: "Director".into(), ..Default::default() };
            let edit = BrandEdit { organisation: Some("Saigon IFC".into()), tokens: Some(tokens) };
            brands::update(&pool, &library, &board.brand_id, edit).await.unwrap();
            sqlx::query("INSERT INTO meeting (id, title, held_on) VALUES ('m1', 'Weekly', '2026-12-01T00:00:00Z')")
                .execute(&pool)
                .await
                .unwrap();
            entities::set_meeting(&pool, "m1", Some(&board.id)).await.unwrap();

            let o = super::owner(&hub, Some("m1")).await.unwrap().unwrap();
            assert_eq!((o.name.as_str(), o.title.as_str(), o.organisation.as_str(), o.topic.as_str()), ("Tien", "Director", "Saigon IFC", "Board"));
            let o = super::owner(&hub, None).await.unwrap().unwrap();
            assert_eq!((o.title.as_str(), o.topic.as_str()), ("Director", ""), "the Default entity's, no meeting");
            sqlx::query("UPDATE entity SET is_default = 0").execute(&pool).await.unwrap();
            let o = super::owner(&hub, None).await.unwrap().unwrap();
            assert_eq!((o.title.as_str(), o.organisation.as_str()), ("", ""), "no Default: no title");
            hub.close_all().await;
        });
        let _ = std::fs::remove_dir_all(root);
    }
}
