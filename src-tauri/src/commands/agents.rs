use std::path::Path;

use tauri::{AppHandle, State};

use crate::error::AppError;
use crate::kernel::hub::Hub;
use crate::modules::agents::{self, Agent, AgentGuide};
use crate::modules::lessons;

#[tauri::command]
#[specta::specta]
pub async fn list_agents(
    hub: State<'_, Hub>,
) -> Result<Vec<AgentGuide>, AppError> {
    let library = hub.folder();
    Ok(agents::list(&hub.pool()?, Path::new(&library)).await?)
}

/// Saves the library's own guide for an agent; empty text restores the default.
#[tauri::command]
#[specta::specta]
pub async fn set_agent_guide(
    hub: State<'_, Hub>,
    agent: Agent,
    text: String,
) -> Result<Vec<AgentGuide>, AppError> {
    let library = hub.folder();
    let folder = Path::new(&library);
    agents::set_guide(folder, agent, &text)?;
    Ok(agents::list(&hub.pool()?, folder).await?)
}

/// Chooses the model an agent runs on (None = the app's selected model).
#[tauri::command]
#[specta::specta]
pub async fn set_agent_model(
    hub: State<'_, Hub>,
    agent: Agent,
    model: Option<String>,
) -> Result<Vec<AgentGuide>, AppError> {
    let library = hub.folder();
    let pool = hub.pool()?;
    agents::set_model(&pool, agent, model.as_deref()).await?;
    Ok(agents::list(&pool, Path::new(&library)).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn reset_agent_guide(
    hub: State<'_, Hub>,
    agent: Agent,
) -> Result<Vec<AgentGuide>, AppError> {
    let library = hub.folder();
    let folder = Path::new(&library);
    agents::reset(folder, agent)?;
    Ok(agents::list(&hub.pool()?, folder).await?)
}

/// "Check now": reads the owner's newest decisions about the agent's work without waiting for a
/// free Mac (D-052). Returns how many lines it proposes.
#[tauri::command]
#[specta::specta]
pub async fn learn_now(app: AppHandle, agent: Agent) -> Result<u32, AppError> {
    Ok(lessons::run(&app, agent, true).await?)
}

/// Approve: the proposed line is added to the agent's guide.
#[tauri::command]
#[specta::specta]
pub async fn approve_lesson(
    hub: State<'_, Hub>,
    id: String,
) -> Result<Vec<AgentGuide>, AppError> {
    let library = hub.folder();
    let (pool, folder) = (hub.pool()?, Path::new(&library));
    lessons::approve(&pool, folder, &id).await?;
    Ok(agents::list(&pool, folder).await?)
}

/// Dismiss: the proposed line is set aside and not proposed again.
#[tauri::command]
#[specta::specta]
pub async fn dismiss_lesson(
    hub: State<'_, Hub>,
    id: String,
) -> Result<Vec<AgentGuide>, AppError> {
    let library = hub.folder();
    let pool = hub.pool()?;
    lessons::dismiss(&pool, &id).await?;
    Ok(agents::list(&pool, Path::new(&library)).await?)
}

/// Stops using a line approved from "What I learned"; it isn't proposed again.
#[tauri::command]
#[specta::specta]
pub async fn forget_learned(
    hub: State<'_, Hub>,
    agent: Agent,
    line: String,
) -> Result<Vec<AgentGuide>, AppError> {
    let library = hub.folder();
    let (pool, folder) = (hub.pool()?, Path::new(&library));
    lessons::forget(&pool, folder, agent, &line).await?;
    Ok(agents::list(&pool, folder).await?)
}
