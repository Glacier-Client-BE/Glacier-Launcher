//! Automatic updates for Bedrock clients and Java mods.
//!
//! Everything here is gated by settings, so switching a toggle off really
//! stops the matching updates:
//!   * `check_updates_on_startup`  master switch (nothing runs when off)
//!   * `auto_update_clients`       Flarial, OderSo, LeviLamina, web custom clients
//!   * `auto_update_mods`          mods of an instance, just before it launches
//!
//! The launcher's own update is handled by the frontend (download in the
//! background, then offer a restart), because installing it must close the app.
//!
//! Every step is best-effort: a failed check or download never blocks the
//! launch or the startup, it is logged and reported instead.

use std::time::Duration;
use tauri::{AppHandle, Manager, State};

use crate::commands::{clients, java_mods, utilities};
use crate::state::AppState;

/// Display names used by the client selector, which is also what the
/// pre-launch call filters on.
const FLARIAL: &str = "Flarial Client";
const ODERSO: &str = "OderSo Client";
const LEVILAMINA: &str = "LeviLamina Client";

/// Brings the Bedrock clients up to date and returns the names of those that
/// were updated. `only` limits the work to one client (the one about to be
/// launched); `None` checks them all (startup).
#[tauri::command]
pub async fn run_client_auto_updates(
    state: State<'_, AppState>,
    only: Option<String>,
) -> Result<Vec<String>, String> {
    let settings = gl_settings::load().map_err(|e| e.to_string())?;
    if !settings.check_updates_on_startup || !settings.auto_update_clients {
        return Ok(Vec::new());
    }
    let wants = |name: &str| only.as_deref().map_or(true, |o| o == name);
    let mut updated = Vec::new();

    if wants(FLARIAL) && clients::flarial_client_installed(state.clone()) {
        if let Ok(path) = clients::flarial_client_path(state.clone()).await {
            // A failed check counts as "up to date": never re-download on a flaky network.
            let current = clients::check_flarial_dll_up_to_date(state.clone(), path)
                .await
                .unwrap_or(true);
            if !current
                && clients::download_flarial_client(state.clone())
                    .await
                    .is_ok()
            {
                updated.push(FLARIAL.to_string());
            }
        }
    }

    if wants(ODERSO) && clients::oderso_client_installed(state.clone()) {
        let current = clients::check_oderso_up_to_date(state.clone())
            .await
            .unwrap_or(true);
        if !current && clients::download_oderso_client(state.clone()).await.is_ok() {
            updated.push(ODERSO.to_string());
        }
    }

    if wants(LEVILAMINA) && clients::levilamina_client_installed(state.clone()) {
        // This check fails closed (a network error reads as "not up to date"),
        // so confirm the release can be fetched before re-downloading.
        let current = clients::check_levilamina_up_to_date(state.clone())
            .await
            .unwrap_or(true);
        if !current
            && clients::fetch_levilamina_release(state.clone())
                .await
                .is_ok()
            && clients::download_levilamina_client(state.clone())
                .await
                .is_ok()
        {
            updated.push(LEVILAMINA.to_string());
        }
    }

    if only.is_none() {
        updated.extend(utilities::auto_update_custom_clients(&state).await);
    }
    Ok(updated)
}

/// Updates the mods of one instance to their newest compatible versions.
/// Called from the launch path, before the game starts. Returns how many
/// mods changed, or `None` when auto-update is off or nothing applied.
pub async fn update_instance_mods(app: &AppHandle, instance_id: &str) -> Option<usize> {
    let settings = gl_settings::load().ok()?;
    if !settings.check_updates_on_startup || !settings.auto_update_mods {
        return None;
    }
    let state = app.state::<AppState>();
    let (loaders, game_versions) = {
        let svc = state.java_instances.lock().ok()?;
        let inst = svc
            .instances()
            .iter()
            .find(|i| i.id == instance_id)
            .cloned()?;
        let loader = inst
            .loader
            .filter(|l| *l != gl_java::models::ModLoaderKind::Vanilla)?;
        (
            vec![loader.as_str().to_string()],
            vec![inst.version_id.clone()],
        )
    };

    // A slow Modrinth must never hold up the game for long.
    let work = async {
        let updates = java_mods::check_java_mod_updates(
            state.clone(),
            instance_id.to_string(),
            loaders,
            game_versions,
        )
        .await
        .ok()?;
        if updates.is_empty() {
            return None;
        }
        crate::commands::console::push(
            app,
            "info",
            format!("Updating {} mod(s)...", updates.len()),
        );
        let pending = updates
            .into_iter()
            .map(|u| java_mods::PendingModUpdate {
                old_file_name: u.file_name,
                version: u.available,
            })
            .collect::<Vec<_>>();
        let done = java_mods::update_all_java_mods(state.clone(), instance_id.to_string(), pending)
            .await
            .ok()?;
        Some(done.len())
    };
    tokio::time::timeout(Duration::from_secs(45), work)
        .await
        .ok()
        .flatten()
}
