use std::sync::Arc;

use sv_core::{
    Action, ConnectParams, Error, Result, Session, Supervisor, SupervisorConfig,
    supervisor::{ConfigFile, Detected, Snapshot},
};
use tauri::{AppHandle, Manager, State};
use tokio::sync::RwLock;

#[derive(Default)]
struct AppState {
    sup: RwLock<Option<Arc<Supervisor>>>,
}

impl AppState {
    async fn get(&self) -> Result<Arc<Supervisor>> {
        self.sup.read().await.clone().ok_or(Error::NotConnected)
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ConnectInfo {
    label: String,
    detected: Detected,
}

#[tauri::command]
fn ssh_hosts() -> Vec<String> {
    sv_core::list_ssh_config_hosts()
}

#[tauri::command]
async fn connect(state: State<'_, AppState>, mut params: ConnectParams) -> Result<ConnectInfo> {
    if let Some(old) = state.sup.write().await.take() {
        old.session().disconnect().await;
    }
    let sess = Session::connect(&params).await;
    params.scrub(); // las credenciales no deben sobrevivir al intento de conexión
    let sess = sess?;
    let label = sess.label.clone();
    let sup = Arc::new(Supervisor::new(sess));
    let detected = sup.detect().await?;
    *state.sup.write().await = Some(sup);
    Ok(ConnectInfo { label, detected })
}

#[tauri::command]
async fn disconnect(state: State<'_, AppState>) -> Result<()> {
    if let Some(s) = state.sup.write().await.take() {
        s.session().disconnect().await;
    }
    Ok(())
}

#[tauri::command]
async fn get_config(state: State<'_, AppState>) -> Result<SupervisorConfig> {
    Ok(state.get().await?.config())
}

#[tauri::command]
async fn set_config(state: State<'_, AppState>, config: SupervisorConfig) -> Result<()> {
    state.get().await?.set_config(config)
}

#[tauri::command]
async fn snapshot(state: State<'_, AppState>) -> Result<Snapshot> {
    let s = state.get().await?;
    if s.session().is_closed() {
        return Err(Error::NotConnected);
    }
    s.snapshot().await
}

#[tauri::command]
async fn process_action(
    state: State<'_, AppState>,
    name: String,
    action: Action,
) -> Result<String> {
    state.get().await?.action(&name, action).await
}

#[tauri::command]
async fn tail(
    state: State<'_, AppState>,
    name: String,
    stderr: bool,
    bytes: u32,
) -> Result<String> {
    state.get().await?.tail(&name, stderr, bytes).await
}

#[tauri::command]
async fn main_log(state: State<'_, AppState>, bytes: u32) -> Result<String> {
    state.get().await?.main_log(bytes).await
}

#[tauri::command]
async fn list_configs(state: State<'_, AppState>) -> Result<Vec<ConfigFile>> {
    state.get().await?.list_configs().await
}

#[tauri::command]
async fn save_config(
    state: State<'_, AppState>,
    path: String,
    content: String,
    create: bool,
) -> Result<String> {
    state
        .get()
        .await?
        .save_config(&path, &content, create)
        .await
}

#[tauri::command]
async fn create_worker(state: State<'_, AppState>, name: String, body: String) -> Result<String> {
    state.get().await?.create_worker(&name, &body).await
}

#[tauri::command]
async fn delete_worker(state: State<'_, AppState>, name: String) -> Result<String> {
    state.get().await?.delete_worker(&name).await
}

#[tauri::command]
async fn rename_worker(state: State<'_, AppState>, old: String, new: String) -> Result<String> {
    state.get().await?.rename_worker(&old, &new).await
}

#[tauri::command]
async fn reload_supervisor(state: State<'_, AppState>) -> Result<String> {
    state.get().await?.reload().await
}

#[tauri::command]
async fn restart_service(state: State<'_, AppState>) -> Result<String> {
    state.get().await?.restart_service().await
}

// ── perfiles guardados (sin contraseñas) ──

fn profiles_path(app: &AppHandle) -> Result<std::path::PathBuf> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|e| Error::Other(e.to_string()))?;
    std::fs::create_dir_all(&dir)?;
    Ok(dir.join("profiles.json"))
}

#[tauri::command]
fn load_profiles(app: AppHandle) -> Result<serde_json::Value> {
    let p = profiles_path(&app)?;
    Ok(std::fs::read_to_string(p)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_else(|| serde_json::json!([])))
}

#[tauri::command]
fn save_profiles(app: AppHandle, profiles: serde_json::Value) -> Result<()> {
    let p = profiles_path(&app)?;
    std::fs::write(
        p,
        serde_json::to_vec_pretty(&profiles).map_err(|e| Error::Other(e.to_string()))?,
    )?;
    Ok(())
}

pub fn run() {
    tauri::Builder::default()
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            ssh_hosts,
            connect,
            disconnect,
            get_config,
            set_config,
            snapshot,
            process_action,
            tail,
            main_log,
            list_configs,
            save_config,
            create_worker,
            delete_worker,
            rename_worker,
            reload_supervisor,
            restart_service,
            load_profiles,
            save_profiles,
        ])
        .run(tauri::generate_context!())
        .expect("error al iniciar la aplicación");
}
