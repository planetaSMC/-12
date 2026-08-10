#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod auth;
mod launch;
mod minecraft;
mod profiles;

use auth::MinecraftAccount;
use profiles::Profile;
use std::sync::Mutex;
use tauri::State;

struct AppState {
    account: Mutex<Option<MinecraftAccount>>,
}

#[tauri::command]
fn get_profiles() -> Vec<Profile> {
    profiles::default_profiles()
}

#[tauri::command]
async fn login_start() -> Result<serde_json::Value, String> {
    let (device_code, user_code, verification_uri, interval) =
        auth::start_device_code().await.map_err(|e| e.to_string())?;

    // Se devuelve todo al frontend: el user_code y la url se muestran al
    // usuario, y device_code+interval se usan internamente para el polling.
    Ok(serde_json::json!({
        "device_code": device_code,
        "user_code": user_code,
        "verification_uri": verification_uri,
        "interval": interval
    }))
}

#[tauri::command]
async fn login_poll(
    state: State<'_, AppState>,
    device_code: String,
    interval: u64,
) -> Result<MinecraftAccount, String> {
    let account = auth::poll_and_login(device_code, interval)
        .await
        .map_err(|e| e.to_string())?;

    *state.account.lock().unwrap() = Some(account.clone());
    Ok(account)
}

#[tauri::command]
async fn launch_profile(state: State<'_, AppState>, profile_id: String) -> Result<(), String> {
    let account = state
        .account
        .lock()
        .unwrap()
        .clone()
        .ok_or("No hay sesión iniciada")?;

    let profile = profiles::default_profiles()
        .into_iter()
        .find(|p| p.id == profile_id)
        .ok_or("Perfil no encontrado")?;

    launch::prepare_and_launch(&profile, &account)
        .await
        .map_err(|e| e.to_string())
}

fn main() {
    tauri::Builder::default()
        .manage(AppState {
            account: Mutex::new(None),
        })
        .invoke_handler(tauri::generate_handler![
            get_profiles,
            login_start,
            login_poll,
            launch_profile
        ])
        .run(tauri::generate_context!())
        .expect("error al iniciar la app");
}
