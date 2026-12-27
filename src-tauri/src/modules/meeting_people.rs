//! Who is in which meeting, as rows (`meeting_person`, plan v6, D-097): the summary's attendees
//! (in the minutes) and the others it names (involved), matched to People by name or another
//! spelling the way the CRM's calendar does, and the voices named after someone. People's Entities
//! column is the entities of these meetings. Rebuilt for a meeting from what it says now.

use anyhow::Result;
use sqlx::SqlitePool;

use crate::modules::meetings::summarise::Attendee;
use crate::modules::people::{self, Person};

/// Rebuilds one meeting's rows from its summary and its voices.
pub async fn refresh(pool: &SqlitePool, meeting_id: &str) -> Result<()> {
    let known = people::list(pool).await?;
    refresh_with(pool, meeting_id, &known).await?;
    people::refresh_entities(pool).await
}

/// Rebuilds every meeting's rows; the number of rows made.
pub async fn refresh_all(pool: &SqlitePool) -> Result<u32> {
    let known = people::list(pool).await?;
    let ids: Vec<(String,)> = sqlx::query_as("SELECT id FROM meeting").fetch_all(pool).await?;
    for (id,) in &ids {
        refresh_with(pool, id, &known).await?;
    }
    people::refresh_entities(pool).await?;
    let (rows,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM meeting_person").fetch_one(pool).await?;
    Ok(rows as u32)
}

async fn refresh_with(pool: &SqlitePool, meeting_id: &str, known: &[Person]) -> Result<()> {
    let attendees: Option<(Option<String>,)> = sqlx::query_as(
        "SELECT json_extract(sections_json, '$.attendees') FROM summary WHERE meeting_id = ?",
    )
    .bind(meeting_id)
    .fetch_optional(pool)
    .await?;
    let attendees: Vec<Attendee> = attendees
        .and_then(|(json,)| json)
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default();
    let mut rows: Vec<(String, &str)> = attendees
        .iter()
        .filter_map(|a| {
            crate::modules::crm::match_person(known, &a.name)
                .map(|p| (p.id.clone(), if a.attending { "attendee" } else { "involved" }))
        })
        .collect();
    // A voice counts once it is someone's: named by the owner, or recognised.
    let voices: Vec<(String,)> = sqlx::query_as(
        "SELECT DISTINCT person_id FROM meeting_speaker \
         WHERE meeting_id = ? AND person_id IS NOT NULL AND state IN ('named', 'auto')",
    )
    .bind(meeting_id)
    .fetch_all(pool)
    .await?;
    rows.extend(voices.into_iter().map(|(id,)| (id, "voice")));
    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM meeting_person WHERE meeting_id = ?")
        .bind(meeting_id)
        .execute(&mut *tx)
        .await?;
    for (person_id, role) in rows {
        sqlx::query(
            "INSERT OR IGNORE INTO meeting_person (meeting_id, person_id, role, created_at) \
             VALUES (?, ?, ?, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))",
        )
        .bind(meeting_id)
        .bind(&person_id)
        .bind(role)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}
