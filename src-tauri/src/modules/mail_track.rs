//! A project's emails (D-110). An email's conversation is the emails that share its subject without
//! Re:/Fwd: and the like (`thread_key`); a conversation is in one project or none. What reaches New
//! Dawn's mailbox (`kernel/mail`) is filed here: to the project of its `+identifier` address, else
//! to its conversation's project, else it waits in the Inbox. A forwarded email shows its original
//! sender and date when its forwarded block can be read.

use anyhow::Result;
use sqlx::SqlitePool;
use tauri::{AppHandle, Manager};

use crate::error::AppError;
use crate::kernel::hub::Hub;
use crate::modules::eml::Email;
use crate::modules::inbox::{self, EmailSource, Kept};
use crate::modules::mailbox::bare_subject;

/// Where an email goes: a project, or the Inbox with a reason when it was meant for one.
#[derive(Debug, Default, PartialEq)]
struct Route {
    project_id: Option<String>,
    note: String,
}

/// A project's name, identifier and whether it takes email: not Done, not archived.
async fn project_state(pool: &SqlitePool, project_id: &str) -> Result<Option<(String, String, bool)>> {
    Ok(sqlx::query_as(
        "SELECT p.name, coalesce(pm.identifier, ''), (p.status <> 'done' AND pm.archived_at IS NULL) \
         FROM project p LEFT JOIN pm_project pm ON pm.project_id = p.id WHERE p.id = ?",
    )
    .bind(project_id)
    .fetch_optional(pool)
    .await?)
}

/// The project a conversation is in, when that project takes email.
pub async fn conversation_project(pool: &SqlitePool, key: &str) -> Result<Option<String>> {
    if key.is_empty() {
        return Ok(None);
    }
    let found: Option<(String,)> = sqlx::query_as(
        "SELECT project_id FROM email_item WHERE thread_key = ? AND project_id IS NOT NULL ORDER BY created_at DESC LIMIT 1",
    )
    .bind(key)
    .fetch_optional(pool)
    .await?;
    let Some((project,)) = found else { return Ok(None) };
    Ok(project_state(pool, &project).await?.filter(|(_, _, open)| *open).map(|_| project))
}

/// The `+tag` of an address delivered to New Dawn's mailbox (`box+ctso@gmail.com` → "CTSO").
fn plus_tag(mailbox: &str, addresses: &str) -> Option<String> {
    let (local, domain) = mailbox.trim().to_lowercase().split_once('@').map(|(l, d)| (l.to_owned(), d.to_owned()))?;
    addresses
        .split([',', ';', ' ', '<', '>', '"'])
        .filter_map(|a| a.trim().to_lowercase().split_once('@').map(|(l, d)| (l.to_owned(), d.to_owned())))
        .find_map(|(l, d)| {
            let tag = l.strip_prefix(&local)?.strip_prefix('+')?;
            (d == domain && !tag.is_empty()).then(|| tag.to_uppercase())
        })
}

async fn route(pool: &SqlitePool, mailbox: &str, email: &Email) -> Result<Route> {
    let closed = |id: &str, name: &str| Route { project_id: None, note: format!("For {id} ({name}), which is done or archived — remove its forwarding rule") };
    if let Some(tag) = plus_tag(mailbox, &format!("{}, {}", email.delivered_to, email.to)) {
        let found: Option<(String,)> = sqlx::query_as("SELECT project_id FROM pm_project WHERE upper(identifier) = ?").bind(&tag).fetch_optional(pool).await?;
        return Ok(match found {
            Some((project,)) => match project_state(pool, &project).await? {
                Some((_, _, true)) => Route { project_id: Some(project), note: String::new() },
                Some((name, _, false)) => closed(&tag, &name),
                None => Route { project_id: None, note: format!("Sent to +{}, but no project is {tag}", tag.to_lowercase()) },
            },
            None => Route { project_id: None, note: format!("Sent to +{}, but no project is {tag}", tag.to_lowercase()) },
        });
    }
    let key = bare_subject(&email.subject);
    if key.is_empty() {
        return Ok(Route::default());
    }
    let found: Option<(String,)> = sqlx::query_as(
        "SELECT project_id FROM email_item WHERE thread_key = ? AND project_id IS NOT NULL ORDER BY created_at DESC LIMIT 1",
    )
    .bind(&key)
    .fetch_optional(pool)
    .await?;
    Ok(match found {
        Some((project,)) => match project_state(pool, &project).await? {
            Some((_, _, true)) => Route { project_id: Some(project), note: String::new() },
            // A reply to a conversation of a closed project: no forwarding rule to blame.
            Some((name, _, false)) => Route { project_id: None, note: format!("A reply in a conversation of {name}, which is done or archived") },
            None => Route::default(),
        },
        None => Route::default(),
    })
}

/// A forwarded email (Fw:, Fwd:, TR:, WG: and kin): its original sender and date from the forwarded
/// block — Outlook's "From: … Sent: …", Gmail's "From: … Date: …", Apple Mail's "From: … Date: …",
/// English or Vietnamese. Returns who forwarded it (the outer sender) when the block was read.
fn forwarded(email: &mut Email) -> Option<String> {
    let subject = email.subject.trim().to_lowercase();
    if !["fw:", "fwd:", "tr:", "wg:", "fw :", "tr :"].iter().any(|p| subject.starts_with(p)) {
        return None;
    }
    let clean = |line: &str| -> String { line.trim().trim_start_matches(['>', ' ']).replace('*', "").trim().to_owned() };
    let value = |line: &str, names: &[&str]| -> Option<String> {
        let lower = line.to_lowercase();
        names.iter().find_map(|n| lower.starts_with(n).then(|| line[n.len()..].trim().to_owned())).filter(|v| !v.is_empty())
    };
    const FROM: [&str; 4] = ["from:", "từ:", "de:", "von:"];
    const WHEN: [&str; 7] = ["sent:", "date:", "đã gửi:", "ngày:", "gesendet:", "datum:", "envoyé :"];
    let lines: Vec<String> = email.body.lines().take(400).map(clean).collect();
    for (i, line) in lines.iter().enumerate() {
        let Some(sender) = value(line, &FROM) else { continue };
        let Some(date) = lines.iter().skip(i + 1).take(8).find_map(|l| value(l, &WHEN)) else { continue };
        let by = std::mem::replace(&mut email.sender, sender.chars().take(500).collect());
        email.date = date.chars().take(200).collect();
        return Some(by);
    }
    None
}

/// Files what reached New Dawn's mailbox: forwarded block read, routed, kept unread and not yet read
/// by the agent. False when the email was kept already.
pub async fn file(pool: &SqlitePool, mailbox: &str, mut email: Email) -> Result<bool> {
    let by = forwarded(&mut email).unwrap_or_default();
    let route = route(pool, mailbox, &email).await?;
    let kept = inbox::keep(
        pool,
        &email,
        EmailSource::Mailbox,
        Kept { project_id: route.project_id.as_deref(), forwarded_by: &by, note: &route.note, read: false },
    )
    .await?;
    Ok(kept.is_some())
}

/// Files an email's whole conversation in a project, or takes it out of its project (None): the
/// conversation's later emails follow it. An email without a subject goes alone.
pub async fn file_conversation(pool: &SqlitePool, email_id: &str, project_id: Option<&str>) -> Result<()> {
    if let Some(project) = project_id {
        if project_state(pool, project).await?.is_none() {
            anyhow::bail!(AppError::not_found("No such project"));
        }
    }
    let mut tx = pool.begin().await?;
    let row: Option<(String, Option<String>)> =
        sqlx::query_as("SELECT subject, project_id FROM email_item WHERE id = ?").bind(email_id).fetch_optional(&mut *tx).await?;
    let (subject, was) = row.ok_or_else(|| AppError::not_found("That email is gone"))?;
    let key = bare_subject(&subject);
    sqlx::query("UPDATE email_item SET thread_key = ? WHERE id = ?").bind(&key).bind(email_id).execute(&mut *tx).await?;
    // The conversation — its emails in the Inbox or where this one was, never another project's
    // emails that happen to share the subject — or the email alone when it has no subject.
    sqlx::query(
        "UPDATE email_item SET project_id = ?1, note = '', updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') \
         WHERE (?2 <> '' AND thread_key = ?2 AND (project_id IS NULL OR project_id IS ?4)) OR id = ?3",
    )
    .bind(project_id)
    .bind(&key)
    .bind(email_id)
    .bind(&was)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// .eml files added to a project (mail from anywhere, saved as files): each kept in the project with
/// its conversation. How many were new.
pub async fn add_files(app: &AppHandle, project_id: &str, paths: &[String]) -> Result<u32> {
    let pool = app.state::<Hub>().pool()?;
    if project_state(&pool, project_id).await?.is_none() {
        anyhow::bail!(AppError::not_found("No such project"));
    }
    let mut added = 0;
    let mut first_error = None;
    for path in paths {
        let filed = async {
            let mut email = inbox::eml_file(path).await?;
            let by = forwarded(&mut email).unwrap_or_default();
            let kept = inbox::keep(&pool, &email, EmailSource::Eml, Kept { project_id: Some(project_id), forwarded_by: &by, read: true, ..Kept::default() }).await?;
            if let Some(id) = &kept {
                file_conversation(&pool, id, Some(project_id)).await?;
            }
            anyhow::Ok(kept.is_some())
        };
        match filed.await {
            Ok(true) => added += 1,
            Ok(false) => {}
            Err(err) => {
                tracing::warn!("an .eml for a project: {err:#}");
                first_error.get_or_insert(err);
            }
        }
    }
    match first_error {
        Some(err) if added == 0 => Err(err),
        _ => Ok(added),
    }
}

/// Emails kept before 0.13.9 have no conversation key yet: worked out once, here in Rust.
pub async fn backfill_keys(pool: &SqlitePool) -> Result<()> {
    let rows: Vec<(String, String)> = sqlx::query_as("SELECT id, subject FROM email_item WHERE thread_key = ''").fetch_all(pool).await?;
    for (id, subject) in rows {
        let key = bare_subject(&subject);
        if !key.is_empty() {
            sqlx::query("UPDATE email_item SET thread_key = ? WHERE id = ?").bind(key).bind(id).execute(pool).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_address_is_its_plus_tag() {
        assert_eq!(plus_tag("Box.NewDawn@gmail.com", "Delivered-To: box.newdawn+ctso@gmail.com"), Some("CTSO".into()));
        assert_eq!(plus_tag("box@gmail.com", "Lan <lan@example.com>, \"Box\" <box+site2@gmail.com>"), Some("SITE2".into()));
        assert_eq!(plus_tag("box@gmail.com", "box@gmail.com"), None);
        assert_eq!(plus_tag("box@gmail.com", "other+ctso@gmail.com"), None);
        assert_eq!(plus_tag("box@gmail.com", "box+ctso@example.com"), None);
    }

    #[test]
    fn a_forwarded_email_shows_its_original_sender() {
        let mut outlook = Email {
            subject: "FW: Block B handover".into(),
            sender: "Owner <owner@example.com>".into(),
            date: "Tue, 29 Dec 2026 08:00:00 +0700".into(),
            body: "See below.\n\n________________________________\n*From:* Lan Tran <lan@example.com>\n*Sent:* Monday, December 28, 2026 9:12 AM\n*To:* Owner <owner@example.com>\n*Subject:* Block B handover\n\nThe keys are ready.".into(),
            ..Email::default()
        };
        assert_eq!(forwarded(&mut outlook), Some("Owner <owner@example.com>".into()));
        assert_eq!(outlook.sender, "Lan Tran <lan@example.com>");
        assert_eq!(outlook.date, "Monday, December 28, 2026 9:12 AM");

        let mut gmail = Email {
            subject: "Fwd: Defects".into(),
            sender: "owner@example.com".into(),
            body: "---------- Forwarded message ---------\nFrom: Minh Le <minh@example.com>\nDate: Mon, Dec 28, 2026 at 10:01 AM\nSubject: Defects\nTo: <owner@example.com>\n\nList attached.".into(),
            ..Email::default()
        };
        assert!(forwarded(&mut gmail).is_some());
        assert_eq!(gmail.sender, "Minh Le <minh@example.com>");

        let mut vietnamese = Email {
            subject: "TR: Bàn giao".into(),
            sender: "owner@example.com".into(),
            body: "Từ: Hoa Pham <hoa@example.com>\nĐã gửi: Thứ Hai, 28 tháng 12, 2026 9:12 SA\nĐến: owner@example.com".into(),
            ..Email::default()
        };
        assert!(forwarded(&mut vietnamese).is_some());
        assert_eq!(vietnamese.sender, "Hoa Pham <hoa@example.com>");

        // Not a forward, or no block: left as it is.
        let mut reply = Email { subject: "Re: Defects".into(), sender: "lan@example.com".into(), body: "From: x\nSent: y".into(), ..Email::default() };
        assert_eq!(forwarded(&mut reply), None);
        assert_eq!(reply.sender, "lan@example.com");
        let mut bare = Email { subject: "Fwd: Note".into(), sender: "owner@example.com".into(), body: "Just a note.".into(), ..Email::default() };
        assert_eq!(forwarded(&mut bare), None);
    }

    #[tokio::test]
    async fn mail_goes_to_its_project_its_conversation_or_the_inbox() {
        let root = std::env::temp_dir().join(format!("nd-mail-{}", uuid::Uuid::now_v7()));
        std::fs::create_dir_all(&root).unwrap();
        let hub = Hub::open(root.clone()).await.unwrap();
        hub.open_library().await.unwrap();
        let pool = hub.pool().unwrap();
        for (id, name, identifier, status, archived) in [("p1", "Site", "SITE", "active", None), ("p2", "Old", "OLD", "active", Some("2026-12-01T00:00:00Z")), ("p3", "Other", "OTH", "active", None)] {
            sqlx::query("INSERT INTO project (id, name, status) VALUES (?, ?, ?)").bind(id).bind(name).bind(status).execute(&pool).await.unwrap();
            sqlx::query("INSERT INTO pm_project (project_id, identifier, archived_at) VALUES (?, ?, ?)").bind(id).bind(identifier).bind(archived).execute(&pool).await.unwrap();
        }
        let mail = |id: &str, subject: &str, to: &str| Email { subject: subject.into(), sender: "lan@example.com".into(), message_id: id.into(), body: "Text.".into(), delivered_to: to.into(), ..Email::default() };
        let project_of = |id: &'static str| {
            let pool = pool.clone();
            async move { sqlx::query_as::<_, (Option<String>, String)>("SELECT project_id, note FROM email_item WHERE message_id = ?").bind(id).fetch_one(&pool).await.unwrap() }
        };
        let mailbox = "box@gmail.com";
        // By its address.
        assert!(file(&pool, mailbox, mail("m1", "Handover", "box+site@gmail.com")).await.unwrap());
        assert_eq!(project_of("m1").await.0.as_deref(), Some("p1"));
        // Kept once.
        assert!(!file(&pool, mailbox, mail("m1", "Handover", "box+site@gmail.com")).await.unwrap());
        // A reply in that conversation follows it.
        assert!(file(&pool, mailbox, mail("m2", "RE: Handover", "box@gmail.com")).await.unwrap());
        assert_eq!(project_of("m2").await.0.as_deref(), Some("p1"));
        // Nothing to go by: the Inbox.
        assert!(file(&pool, mailbox, mail("m3", "Lunch", "box@gmail.com")).await.unwrap());
        assert_eq!(project_of("m3").await, (None, String::new()));
        // An archived project takes nothing; the Inbox says why.
        assert!(file(&pool, mailbox, mail("m4", "Closing", "box+old@gmail.com")).await.unwrap());
        let (project, note) = project_of("m4").await;
        assert!(project.is_none() && note.contains("OLD"), "{note}");
        // Filing one files its conversation; its later emails follow.
        let (m3,): (String,) = sqlx::query_as("SELECT id FROM email_item WHERE message_id = 'm3'").fetch_one(&pool).await.unwrap();
        file_conversation(&pool, &m3, Some("p1")).await.unwrap();
        assert!(file(&pool, mailbox, mail("m5", "Re: lunch", "box@gmail.com")).await.unwrap());
        assert_eq!(project_of("m5").await.0.as_deref(), Some("p1"));
        // Out of the project: the conversation goes back to the Inbox.
        file_conversation(&pool, &m3, None).await.unwrap();
        assert_eq!(project_of("m5").await.0, None);
        // Another project's emails with the same subject stay where they are.
        assert!(file(&pool, mailbox, mail("m6", "Weekly report", "box@gmail.com")).await.unwrap());
        assert!(file(&pool, mailbox, mail("m7", "Weekly report", "box+oth@gmail.com")).await.unwrap());
        let (m6,): (String,) = sqlx::query_as("SELECT id FROM email_item WHERE message_id = 'm6'").fetch_one(&pool).await.unwrap();
        file_conversation(&pool, &m6, Some("p1")).await.unwrap();
        assert_eq!(project_of("m6").await.0.as_deref(), Some("p1"));
        assert_eq!(project_of("m7").await.0.as_deref(), Some("p3"));
        // A project deleted takes its emails.
        crate::modules::projects::delete(&pool, "p1").await.unwrap();
        let (left,): (i64,) = sqlx::query_as("SELECT count(*) FROM email_item").fetch_one(&pool).await.unwrap();
        assert_eq!(left, 4, "m3, m4, m5 and m7 stay; m1, m2 and m6 went with the project");
        let _ = std::fs::remove_dir_all(&root);
    }
}
