use tauri::Manager;
use tauri_specta::{Builder, collect_commands, collect_events};
use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

use error::AppError;
use kernel::hub::Hub;

mod error;
mod events;

mod kernel {
    pub mod bot;
    pub mod ai {
        pub mod cloud;
        pub mod days;
        pub mod live;
        pub mod log;
        pub mod models;
        pub mod ollama;
        pub mod queue;
        pub mod resources;
        pub mod speakers;
        pub mod translate;
        pub mod whisper;
    }
    pub mod export {
        pub mod model;
        pub mod pdf;
    }
    pub mod backup;
    pub mod calendar;
    pub mod mail;
    pub mod brand {
        pub mod brands;
        pub mod logo;
        pub mod tokens;
    }
    pub mod glass;
    pub mod hub;
    pub mod menu;
    pub mod notify;
    pub mod owner_file;
    pub mod permissions;
    pub mod profile;
    pub mod csv;
    pub mod formats;
    pub mod records;
    pub mod text;
    pub mod registry;
    pub mod storage;
    pub mod tray;
    pub mod upgrade;
    pub mod windows;
}

mod modules {
    pub mod agents;
    pub mod cockpit;
    pub mod crm;
    pub mod crm_agent;
    pub mod eml;
    pub mod feedback;
    pub mod inbox;
    pub mod mailbox;
    pub mod mail_track;
    pub mod api;
    pub mod assistant;
    pub mod workflows;
    pub mod lessons;
    pub mod meetings;
    pub mod meeting_people;
    pub mod memory;
    pub mod model_check;
    pub mod owner_voice;
    pub mod people;
    pub mod pm;
    pub mod projects;
    pub mod entities;
    pub mod switches;
    pub mod tasks;
    pub mod vocabulary;
}

mod recorder {
    pub mod mic;
    pub mod mixer;
    pub mod saver;
    pub mod session;
    pub mod system_tap;
    pub mod voice_sample;
}

mod commands {
    pub mod agents;
    pub mod entities;
    pub mod upgrade;
    pub mod backup;
    pub mod brands;
    pub mod calendar;
    pub mod cockpit;
    pub mod crm;
    pub mod datamodel;
    pub mod files;
    pub mod glass;
    pub mod inbox;
    pub mod mailbox;
    pub mod api;
    pub mod assistant;
    pub mod workflows;
    pub mod layouts;
    pub mod meetings;
    pub mod minutes;
    pub mod models;
    pub mod navigation;
    pub mod dashboards;
    pub mod transfer;
    pub mod onboarding;
    pub mod people;
    pub mod speakers;
    pub mod profile;
    pub mod pm;
    pub mod projects;
    pub mod switches;
    pub mod views;
    pub mod recorder;
    pub mod records;
    pub mod storage;
    pub mod summary;
    pub mod tasks;
    pub mod templates;
    pub mod vocabulary;
    pub mod window;
}

// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
#[tauri::command]
#[specta::specta]
fn greet(name: &str) -> Result<String, AppError> {
    Ok(format!("Hello, {}! You've been greeted from Rust!", name))
}

/// Every command the UI can call. Debug builds regenerate `src/bindings.ts` from this list.
fn specta_builder() -> Builder<tauri::Wry> {
    Builder::<tauri::Wry>::new()
        .commands(collect_commands![
            greet,
            commands::glass::glass_status,
            commands::window::open_settings,
            commands::models::list_models,
            commands::models::cloud_settings,
            commands::models::save_cloud_key,
            commands::models::choose_ai_provider,
            commands::models::start_model_download,
            commands::models::cancel_model_download,
            commands::models::delete_model,
            commands::models::reveal_models_folder,
            commands::models::get_whisper_idle_unload,
            commands::models::set_whisper_idle_unload,
            commands::models::get_speech_choices,
            commands::models::set_speech_model,
            commands::models::ai_activity,
            commands::models::get_ai_policy,
            commands::models::set_ai_policy,
            commands::models::run_ai_job_now,
            commands::models::list_model_checks,
            commands::models::start_model_check,
            commands::models::cancel_model_check,
            commands::models::pick_model_check,
            commands::models::list_references,
            commands::models::set_meeting_reference,
            commands::meetings::list_meeting_types,
            commands::meetings::search_meetings,
            commands::meetings::search_by_meaning,
            commands::summary::get_summary,
            commands::summary::summarise_meeting,
            commands::summary::cancel_summary,
            commands::summary::confirm_names,
            commands::summary::rewrite_email,
            commands::summary::get_summary_translation,
            commands::summary::translate_summary,
            commands::summary::apply_corrections,
            commands::summary::dismiss_names,
            commands::summary::update_summary_section,
            commands::summary::copy_summary_email,
            commands::summary::open_summary_in_mail,
            commands::summary::ollama_status,
            commands::summary::open_ollama_app,
            commands::summary::pull_ollama_model,
            commands::summary::remove_ollama_model,
            commands::summary::select_ollama_model,
            commands::summary::unload_ollama_model,
            commands::templates::list_meeting_type_templates,
            commands::templates::create_meeting_type,
            commands::templates::update_meeting_type,
            commands::templates::set_default_meeting_type,
            commands::templates::delete_meeting_type,
            commands::templates::list_summary_templates,
            commands::templates::set_meeting_type_template,
            commands::templates::translate_template_titles,
            commands::meetings::set_meeting_type,
            commands::storage::get_storage_report,
            commands::storage::set_retention_days,
            commands::storage::compress_recordings,
            commands::storage::trash_old_recordings,
            commands::summary::update_attendees,
            commands::tasks::list_tasks,
            commands::tasks::add_task,
            commands::tasks::update_task,
            commands::tasks::delete_task,
            commands::tasks::add_action_item_to_tasks,
            commands::tasks::open_task_count,
            commands::agents::list_agents,
            commands::agents::set_agent_guide,
            commands::agents::reset_agent_guide,
            commands::agents::set_agent_model,
            commands::agents::learn_now,
            commands::agents::approve_lesson,
            commands::agents::dismiss_lesson,
            commands::agents::forget_learned,
            commands::projects::list_projects,
            commands::projects::get_project,
            commands::projects::update_project,
            commands::projects::delete_project,
            commands::projects::apply_project_update,
            commands::projects::dismiss_project_update,
            commands::projects::find_project_updates,
            commands::pm::list_pm_projects,
            commands::pm::get_pm_project,
            commands::pm::create_pm_project,
            commands::pm::update_pm_project,
            commands::pm::archive_pm_project,
            commands::pm::list_pm_states,
            commands::pm::create_pm_state,
            commands::pm::update_pm_state,
            commands::pm::set_default_pm_state,
            commands::pm::delete_pm_state,
            commands::pm::move_pm_state,
            commands::pm::list_pm_labels,
            commands::pm::create_pm_label,
            commands::pm::update_pm_label,
            commands::pm::delete_pm_label,
            commands::pm::list_pm_estimates,
            commands::pm::create_pm_estimate,
            commands::pm::update_pm_estimate,
            commands::pm::disable_pm_estimates,
            commands::pm::list_pm_items,
            commands::pm::get_pm_item,
            commands::pm::list_pm_sub_items,
            commands::pm::create_pm_item,
            commands::pm::update_pm_item,
            commands::pm::archive_pm_item,
            commands::pm::delete_pm_item,
            commands::pm::copy_pm_item,
            commands::pm::subscribe_pm_item,
            commands::pm::list_pm_activity,
            commands::pm::list_pm_versions,
            commands::pm::restore_pm_version,
            commands::pm::list_pm_comments,
            commands::pm::add_pm_comment,
            commands::pm::edit_pm_comment,
            commands::pm::delete_pm_comment,
            commands::pm::toggle_pm_reaction,
            commands::pm::list_pm_item_reactions,
            commands::pm::list_pm_drafts,
            commands::pm::save_pm_draft,
            commands::pm::copy_pm_draft,
            commands::pm::delete_pm_draft,
            commands::pm::publish_pm_draft,
            commands::pm::add_pm_item_file,
            commands::pm::add_pm_item_file_bytes,
            commands::pm::open_pm_item_window,
            commands::pm::list_pm_relations,
            commands::pm::add_pm_relation,
            commands::pm::remove_pm_relation,
            commands::pm::search_pm_items,
            commands::pm::list_pm_links,
            commands::pm::add_pm_link,
            commands::pm::edit_pm_link,
            commands::pm::remove_pm_link,
            commands::pm::list_pm_attachments,
            commands::pm::add_pm_attachments,
            commands::pm::remove_pm_attachment,
            commands::pm::vote_pm_item,
            commands::pm::bulk_update_pm_items,
            commands::pm::bulk_pm_items,
            commands::pm::copy_pm_items,
            commands::pm::list_notices,
            commands::pm::notice_counts,
            commands::pm::mark_notice,
            commands::pm::mark_all_notices,
            commands::pm::snooze_notice,
            commands::pm::archive_notice,
            commands::pm::get_pm_prefs,
            commands::pm::set_pm_prefs,
            commands::pm::get_pm_display,
            commands::pm::set_pm_display,
            commands::pm::query_pm_items,
            commands::pm::list_pm_views,
            commands::pm::create_pm_view,
            commands::pm::update_pm_view,
            commands::pm::duplicate_pm_view,
            commands::pm::delete_pm_view,
            commands::pm::favorite_pm_view,
            commands::pm::list_pm_cycles,
            commands::pm::list_active_pm_cycles,
            commands::pm::create_pm_cycle,
            commands::pm::update_pm_cycle,
            commands::pm::start_pm_cycle,
            commands::pm::complete_pm_cycle,
            commands::pm::add_pm_cycle_items,
            commands::pm::transfer_pm_cycle,
            commands::pm::archive_pm_cycle,
            commands::pm::delete_pm_cycle,
            commands::pm::pm_cycle_details,
            commands::pm::list_pm_modules,
            commands::pm::create_pm_module,
            commands::pm::update_pm_module,
            commands::pm::favorite_pm_module,
            commands::pm::add_pm_module_items,
            commands::pm::archive_pm_module,
            commands::pm::delete_pm_module,
            commands::pm::pm_module_details,
            commands::pm::add_pm_module_link,
            commands::pm::remove_pm_module_link,
            commands::pm::list_pm_pages,
            commands::pm::get_pm_page,
            commands::pm::create_pm_page,
            commands::pm::update_pm_page,
            commands::pm::archive_pm_page,
            commands::pm::delete_pm_page,
            commands::pm::favorite_pm_page,
            commands::pm::duplicate_pm_page,
            commands::pm::list_pm_page_versions,
            commands::pm::restore_pm_page_version,
            commands::pm::add_pm_page_file,
            commands::pm::add_pm_page_file_bytes,
            commands::pm::export_pm_page_markdown,
            commands::pm::print_window,
            commands::pm::list_pm_intake,
            commands::pm::pm_intake_count,
            commands::pm::create_pm_intake,
            commands::pm::accept_pm_intake,
            commands::pm::decline_pm_intake,
            commands::pm::snooze_pm_intake,
            commands::pm::duplicate_pm_intake,
            commands::pm::delete_pm_intake,
            commands::pm::list_pm_stickies,
            commands::pm::add_pm_sticky,
            commands::pm::update_pm_sticky,
            commands::pm::delete_pm_sticky,
            commands::pm::list_pm_quick_links,
            commands::pm::add_pm_quick_link,
            commands::pm::delete_pm_quick_link,
            commands::pm::pm_home_widgets,
            commands::pm::set_pm_home_widgets,
            commands::pm::pm_hidden_navigation,
            commands::pm::set_pm_navigation,
            commands::pm::visit_pm,
            commands::pm::list_pm_recents,
            commands::pm::pm_archives,
            commands::pm::pm_my_activity,
            commands::pm::search_pm,
            commands::pm::pm_overview,
            commands::pm::pm_created_vs_resolved,
            commands::pm::pm_insights,
            commands::pm::export_pm_items,
            commands::pm::preview_pm_import,
            commands::pm::import_pm_items,
            commands::crm::list_people_cards,
            commands::crm::list_waiting_commitments,
            commands::crm::get_person,
            commands::crm::set_commitment_status,
            commands::crm::set_person_notes,
            commands::crm::collect_commitments,
            commands::crm::list_unlinked_commitments,
            commands::crm::list_dismissed_commitments,
            commands::crm::list_crm_proposals,
            commands::crm::apply_crm_proposal,
            commands::crm::dismiss_crm_proposal,
            commands::crm::find_crm_proposals,
            commands::inbox::list_emails,
            commands::inbox::read_email_file,
            commands::inbox::read_mail_selection,
            commands::inbox::forget_email,
            commands::inbox::add_email_task,
            commands::inbox::dismiss_email_task,
            commands::inbox::project_emails,
            commands::inbox::open_email,
            commands::inbox::read_email_with_ai,
            commands::inbox::file_email,
            commands::inbox::add_project_emails,
            commands::inbox::mailbox_status,
            commands::inbox::set_mailbox,
            commands::inbox::remove_mailbox,
            commands::inbox::refresh_mailbox,
            commands::mailbox::list_email_threads,
            commands::mailbox::list_email_messages,
            commands::mailbox::mail_settings,
            commands::mailbox::set_mail_settings,
            commands::mailbox::list_blocklist,
            commands::mailbox::block_handle,
            commands::mailbox::unblock_handle,
            commands::mailbox::add_person_from_email,
            commands::mailbox::calendar_events,
            commands::mailbox::mail_running,
            commands::cockpit::cockpit_today,
            commands::switches::get_modules,
            commands::switches::set_modules,
            commands::records::list_objects,
            commands::records::get_object,
            commands::records::list_records,
            commands::records::get_record,
            commands::records::create_record,
            commands::records::update_record,
            commands::records::delete_record,
            commands::records::restore_record,
            commands::records::destroy_record,
            commands::records::search_records,
            commands::views::list_views,
            commands::views::get_view,
            commands::views::view_query,
            commands::views::create_view,
            commands::views::update_view,
            commands::views::delete_view,
            commands::views::duplicate_view,
            commands::views::reorder_views,
            commands::views::save_view,
            commands::views::set_view_fields,
            commands::views::set_view_filters,
            commands::views::set_view_sorts,
            commands::views::set_view_groups,
            commands::views::aggregate_records,
            commands::views::group_counts,
            commands::layouts::get_record_layout,
            commands::layouts::save_record_layout,
            commands::layouts::reset_record_layout,
            commands::layouts::list_timeline,
            commands::layouts::record_neighbours,
            commands::layouts::list_linked,
            commands::layouts::add_linked,
            commands::layouts::list_attachments,
            commands::datamodel::create_object,
            commands::datamodel::update_object,
            commands::datamodel::set_object_active,
            commands::datamodel::delete_object,
            commands::datamodel::create_field,
            commands::datamodel::update_field,
            commands::datamodel::set_field_active,
            commands::datamodel::delete_field,
            commands::files::add_attachment,
            commands::files::add_attachment_bytes,
            commands::files::save_attachment,
            commands::files::attachment_path,
            commands::files::delete_attachment,
            commands::navigation::list_favorites,
            commands::navigation::add_favorite,
            commands::navigation::remove_favorite,
            commands::navigation::move_favorite,
            commands::navigation::create_favorite_folder,
            commands::navigation::rename_favorite_folder,
            commands::navigation::delete_favorite_folder,
            commands::navigation::list_navigation,
            commands::navigation::set_navigation,
            commands::navigation::list_all_views,
            commands::navigation::note_visit,
            commands::navigation::list_recents,
            commands::transfer::read_import_file,
            commands::transfer::validate_import,
            commands::transfer::run_import,
            commands::transfer::export_view,
            commands::transfer::list_transfer_jobs,
            commands::dashboards::dashboard_layout,
            commands::dashboards::save_dashboard_layout,
            commands::dashboards::duplicate_dashboard,
            commands::dashboards::chart_data,
            commands::workflows::list_workflow_versions,
            commands::workflows::workflow_draft,
            commands::workflows::save_workflow_draft,
            commands::workflows::activate_workflow_version,
            commands::workflows::deactivate_workflow_version,
            commands::workflows::discard_workflow_draft,
            commands::workflows::use_workflow_version_as_draft,
            commands::workflows::run_workflow,
            commands::workflows::workflow_run_detail,
            commands::workflows::answer_workflow_form,
            commands::workflows::retry_workflow_run,
            commands::workflows::cancel_workflow_run,
            commands::workflows::list_manual_workflows,
            commands::workflows::pending_workflow_code,
            commands::workflows::answer_workflow_code,
            commands::assistant::list_assistant_agents,
            commands::assistant::save_assistant_agent,
            commands::assistant::delete_assistant_agent,
            commands::assistant::list_chat_threads,
            commands::assistant::new_chat_thread,
            commands::assistant::delete_chat_thread,
            commands::assistant::chat_messages,
            commands::assistant::ask_assistant,
            commands::assistant::apply_chat_proposal,
            commands::assistant::dismiss_chat_proposal,
            commands::api::api_status,
            commands::api::set_api_enabled,
            commands::api::list_api_keys,
            commands::api::create_api_key,
            commands::api::revoke_api_key,
            commands::api::list_webhooks,
            commands::api::save_webhook,
            commands::api::regenerate_webhook_secret,
            commands::api::delete_webhook,
            commands::api::webhook_deliveries,
            commands::people::list_people,
            commands::speakers::list_meeting_speakers,
            commands::speakers::find_meeting_speakers,
            commands::speakers::merge_meeting_speakers,
            commands::speakers::new_line_speaker,
            commands::speakers::name_meeting_speaker,
            commands::speakers::set_line_speaker,
            commands::speakers::list_voice_memory,
            commands::speakers::forget_voice,
            commands::vocabulary::list_vocabulary,
            commands::vocabulary::save_vocabulary_term,
            commands::vocabulary::delete_vocabulary_term,
            commands::vocabulary::whisper_prompt_preview,
            commands::vocabulary::restore_transcript_segment,
            commands::people::save_person,
            commands::people::delete_person,
            commands::people::merge_people,
            commands::backup::get_backup_status,
            commands::backup::set_backup_folder,
            commands::backup::backup_now,
            commands::brands::list_brands,
            commands::brands::save_brand,
            commands::brands::pick_brand_logo,
            commands::brands::pick_brand_font,
            commands::brands::brand_font_css,
            commands::calendar::calendar_accounts,
            commands::calendar::add_calendar,
            commands::calendar::replace_calendar_link,
            commands::calendar::set_calendar_entities,
            commands::calendar::remove_calendar,
            commands::calendar::upcoming_meetings,
            commands::calendar::refresh_calendars,
            commands::entities::list_entities,
            commands::entities::create_entity,
            commands::entities::update_entity,
            commands::entities::merge_entities,
            commands::entities::copy_entity_brand,
            commands::entities::open_entity,
            commands::entities::set_meeting_entity,
            commands::entities::set_project_entity,
            commands::upgrade::upgrade_status,
            commands::upgrade::run_upgrade,
            commands::upgrade::upgrade_report,
            commands::onboarding::get_onboarding_done,
            commands::onboarding::set_onboarding_done,
            commands::profile::get_profile,
            commands::profile::set_profile,
            commands::profile::get_formats,
            commands::profile::set_formats,
            commands::profile::get_owner_voice,
            commands::profile::start_owner_voice,
            commands::profile::stop_owner_voice,
            commands::profile::forget_owner_voice,
            commands::onboarding::test_notification,
            commands::minutes::export_minutes_pdf,
            commands::minutes::list_minutes_exports,
            commands::minutes::open_minutes_file,
            commands::minutes::delete_minutes_export,
            commands::minutes::get_minutes,
            commands::minutes::save_minutes,
            commands::minutes::regenerate_minutes,
            commands::minutes::set_minutes_brand,
            commands::minutes::list_minutes_versions,
            commands::minutes::restore_minutes_version,
            commands::meetings::update_transcript_segment,
            commands::meetings::set_meeting_notes,
            commands::meetings::rename_meeting,
            commands::meetings::delete_meeting,
            commands::recorder::recorder_status,
            commands::recorder::start_recording,
            commands::recorder::set_recording_paused,
            commands::recorder::stop_recording,
            commands::recorder::show_notetaker,
            commands::recorder::live_lines,
            commands::recorder::copy_live_text,
            commands::recorder::last_quick,
            commands::recorder::microphone_permission,
            commands::recorder::request_microphone_permission,
            commands::recorder::open_privacy_settings,
            commands::meetings::list_meetings,
            commands::meetings::get_meeting,
            commands::meetings::get_transcript,
            commands::meetings::get_waveform,
            commands::meetings::set_meeting_format,
            commands::meetings::set_minutes_sent,
            commands::meetings::minutes_to_send,
            commands::meetings::set_meeting_project,
            commands::meetings::import_audio,
            commands::meetings::transcribe_meeting,
            commands::meetings::cancel_transcription,
        ])
        .events(collect_events![
            events::ProfileChanged,
            events::MenuAction,
            events::OpenSettingsTab,
            events::OpenEntity,
            events::ModelDownloadProgress,
            events::ModelDownloadFinished,
            events::TranscriptionProgress,
            events::TranscriptionFinished,
            events::VoicesFound,
            events::RecorderStatusChanged,
            events::RecorderLevel,
            events::SummaryProgress,
            events::OllamaPullProgress,
            events::OllamaPullFinished,
            events::UpgradeProgress,
            events::FormatsChanged,
            events::SummaryFinished,
            events::CalendarChanged,
            events::EmailsChanged,
        ])
}

/// Makes the library from the workspaces (each step told by `UpgradeProgress`), opens it and picks
/// up what a quit interrupted, as a launch does (D-100).
pub(crate) async fn upgrade_and_open(app: &tauri::AppHandle) -> anyhow::Result<kernel::upgrade::UpgradeReport> {
    use tauri::Manager;
    use tauri_specta::Event;
    let hub = app.state::<Hub>();
    let report = kernel::upgrade::run(hub.root(), hub.registry(), |step| {
        let _ = events::UpgradeProgress { step: step.to_owned() }.emit(app);
    })
    .await?;
    hub.open_library().await?;
    let interrupted = recover_library(&hub).await;
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        modules::meetings::resume_interrupted(&handle, interrupted).await;
    });
    Ok(report)
}

/// Jobs a quit interrupted (recordings, model checks, transcriptions and summaries), found once the
/// library is open (D-048): at launch, and after the upgrade made it. A failure is logged; the app
/// still starts.
pub(crate) async fn recover_library(hub: &Hub) -> Vec<modules::meetings::Interrupted> {
    let recovered = async {
        let pool = hub.pool()?;
        recorder::session::recover(&pool).await?;
        modules::model_check::recover(&pool).await?;
        modules::meetings::recover_interrupted(&pool).await
    }
    .await;
    match recovered {
        Ok(jobs) => jobs,
        Err(err) => {
            tracing::warn!("recovery skipped for the library: {err:#}");
            Vec::new()
        }
    }
}

fn export_bindings(builder: &Builder<tauri::Wry>) {
    builder
        .export(
            specta_typescript::Typescript::default(),
            "../src/bindings.ts",
        )
        .expect("failed to export src/bindings.ts");
}

/// Logs to the terminal and to daily files in `~/Library/Logs/co.majorisdigital.newdawn/` (`.dev` in a debug build)
/// (7 kept) — a released app has no terminal, so the file is how problems get diagnosed.
/// The guard flushes the file writer; keep it alive for the whole run.
fn init_logging() -> Option<WorkerGuard> {
    let filter = || EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let file = std::env::var_os("HOME").and_then(|home| {
        RollingFileAppender::builder()
            .rotation(Rotation::DAILY)
            .filename_prefix("new-dawn")
            .filename_suffix("log")
            .max_log_files(7)
            .build(kernel::storage::log_dir(std::path::Path::new(&home)))
            .ok()
    });
    let Some(file) = file else {
        tracing_subscriber::fmt().with_env_filter(filter()).init();
        return None;
    };
    let (writer, guard) = tracing_appender::non_blocking(file);
    tracing_subscriber::registry()
        .with(filter())
        .with(tracing_subscriber::fmt::layer())
        .with(
            tracing_subscriber::fmt::layer()
                .with_ansi(false)
                .with_writer(writer),
        )
        .init();
    Some(guard)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let log_guard = init_logging();

    let builder = specta_builder();
    #[cfg(debug_assertions)]
    export_bindings(&builder);

    let app = tauri::Builder::default()
        // macOS kills a WKWebView content process under memory pressure (Whisper, Qwen and the
        // webview share the RAM); WebKit respawns an empty one and the window stays grey (D-034).
        .on_web_content_process_terminate(|webview| {
            tracing::warn!(
                "web content process of window '{}' was terminated; reloading",
                webview.label()
            );
            if let Err(err) = webview.reload() {
                tracing::error!("could not reload '{}': {err}", webview.label());
            }
        })
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        // OTA updates (D-031): the only non-localhost traffic besides model downloads, and only
        // when the user (or the daily check they can switch off) asks for it.
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init());
    // Position and size only: restoring VISIBLE would reopen the app with a hidden main window.
    // Not in a debug build: the plugin's file sits in the installed app's data folder (D-044).
    #[cfg(not(debug_assertions))]
    let app = app.plugin(
        tauri_plugin_window_state::Builder::new()
            .with_state_flags(
                tauri_plugin_window_state::StateFlags::POSITION
                    | tauri_plugin_window_state::StateFlags::SIZE,
            )
            .build(),
    );
    app.menu(kernel::menu::build)
        .on_menu_event(kernel::menu::on_event)
        .invoke_handler(builder.invoke_handler())
        .on_window_event(|window, event| {
            // Closing the main window hides it; the app (and its tray item) keeps running until Quit.
            if window.label() == kernel::windows::MAIN_LABEL {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .setup(move |app| {
            // Dropped at Exit (the run loop ends the process without unwinding): flushes the log.
            app.manage(std::sync::Mutex::new(log_guard));
            builder.mount_events(app);
            kernel::tray::build(app.handle())?;

            if let Some(window) = app.get_webview_window("main") {
                let target = window.clone();
                window.run_on_main_thread(move || kernel::glass::apply_shell_glass(&target))?;
            }

            let root = kernel::storage::data_dir(app.handle())?;
            // tauri.conf.json's `$APPDATA` scope is the installed app's folder; a debug build
            // keeps its own (D-044), so its recordings and logos are allowed here.
            #[cfg(debug_assertions)]
            app.asset_protocol_scope()
                .allow_directory(root.join("workspaces"), true)?;
            #[cfg(debug_assertions)]
            app.asset_protocol_scope()
                .allow_directory(root.join(kernel::upgrade::LIBRARY_DIR), true)?;
            // The owner's voice recordings, to listen to (D-095); the folder's own files only.
            app.asset_protocol_scope().allow_directory(root.join("voice"), false)?;
            // The library opens before the window paints (plan v6); on a Mac that still has
            // workspaces it stays closed until the upgrade screen has made it.
            let hub = tauri::async_runtime::block_on(async {
                let hub = Hub::open(root).await?;
                let interrupted = if hub.open_library().await? {
                    recover_library(&hub).await
                } else {
                    Vec::new()
                };
                if let Some(model) = hub.app_setting(kernel::ai::ollama::MODEL_SETTING).await? {
                    kernel::ai::ollama::use_model(&model);
                }
                kernel::ai::cloud::load(
                    hub.app_setting(kernel::ai::cloud::PROVIDER_SETTING).await?.as_deref(),
                    hub.app_setting(kernel::ai::cloud::CLAUDE_MODEL_SETTING).await?.as_deref(),
                );
                let idle = hub
                    .app_setting(kernel::ai::whisper::IDLE_UNLOAD_SETTING)
                    .await?;
                anyhow::Ok((hub, idle.and_then(|v| v.parse().ok()), interrupted))
            })?;
            let (hub, idle_unload_secs, interrupted) = hub;
            app.manage(hub);
            app.manage(kernel::ai::models::ModelStore::new(
                kernel::storage::data_dir(app.handle())?.join("models"),
            )?);
            app.manage(kernel::ai::queue::AiQueue::default());
            app.manage(kernel::ai::whisper::WhisperEngine::new(
                idle_unload_secs.unwrap_or(kernel::ai::whisper::DEFAULT_IDLE_UNLOAD_SECS),
            ));
            app.manage(modules::meetings::transcribe::TranscriptionJobs::default());
            app.manage(recorder::session::Recorder::default());
            app.manage(kernel::ai::live::LiveLines::default());
            app.manage(modules::owner_voice::Sampling::default());
            app.manage(modules::meetings::summarise::SummaryJobs::default());
            app.manage(modules::model_check::ModelChecks::default());
            // The calendars are read when the window loads (it asks), on Refresh and when the Mac
            // wakes — never on a timer (D-104).
            app.manage(kernel::calendar::Calendars::default());
            kernel::calendar::watch_wake(app.handle());
            // New Dawn's mailbox (D-110): 60 s after launch, then every 15 minutes.
            kernel::mail::start(app.handle());
            // Catch-up work waits for a recording to end (D-050).
            let watched = app.handle().clone();
            app.state::<kernel::ai::queue::AiQueue>()
                .set_recording_check(move || {
                    watched
                        .state::<recorder::session::Recorder>()
                        .status()
                        .phase
                        != recorder::session::RecorderPhase::Idle
                });
            kernel::backup::spawn_scheduler(app.handle());
            modules::workflows::triggers::spawn(app.handle());
            // Plane's project automations, once a day (D-075).
            modules::pm::automations::spawn(app.handle());
            modules::api::spawn(app.handle());
            kernel::storage::spawn_scheduler(app.handle());
            modules::lessons::spawn(app.handle());
            modules::memory::spawn(app.handle());
            // Who spoke in the meetings that don't say yet (D-094).
            modules::meetings::speakers::spawn_rescan(app.handle());
            modules::meetings::speakers::spawn_names_timer(app.handle());
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                modules::meetings::resume_interrupted(&handle, interrupted).await;
            });
            #[cfg(debug_assertions)]
            if let Err(err) = kernel::windows::dev_open(app.handle()) {
                tracing::warn!("NEWDAWN_DEV_OPEN ignored: {err:#}");
            }
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    tokio::time::sleep(std::time::Duration::from_secs(30)).await;
                    // Not while an AI job holds the queue: a live session keeps Whisper loaded
                    // through its silences (D-041).
                    let queue = handle.state::<kernel::ai::queue::AiQueue>();
                    if let Some(_turn) = queue.inner().try_acquire(
                        kernel::ai::queue::Lane::Background,
                        kernel::ai::queue::Task::new("Freeing memory"),
                    ) {
                        handle
                            .state::<kernel::ai::whisper::WhisperEngine>()
                            .unload_if_idle();
                    }
                }
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            match event {
                tauri::RunEvent::Exit => {
                    if let Some(recorder) = app.try_state::<recorder::session::Recorder>() {
                        recorder.shutdown(); // finalise the WAV before the databases close
                    }
                    if let Some(hub) = app.try_state::<Hub>() {
                        tauri::async_runtime::block_on(hub.close_all());
                    }
                    if let Some(guard) = app.try_state::<std::sync::Mutex<Option<WorkerGuard>>>() {
                        guard
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner)
                            .take();
                    }
                }
                // Dock icon clicked while the main window is hidden.
                tauri::RunEvent::Reopen { .. } => kernel::windows::show_main(app),
                _ => {}
            }
        });
}

#[cfg(test)]
mod tests {
    /// `cargo test export_bindings` regenerates src/bindings.ts without launching the app.
    #[test]
    fn export_bindings() {
        super::export_bindings(&super::specta_builder());
    }
}
