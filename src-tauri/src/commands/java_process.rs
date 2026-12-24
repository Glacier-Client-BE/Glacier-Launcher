//! The Java games that run right now (`gl_launch::ProcessRegistry`, fed by
//! `commands::launch::stream_child_output`): list, stop, read their output.

use gl_launch::RunningProcess;
use tauri::State;

use crate::state::AppState;

/// Every Java instance the process registry currently considers running.
/// Mirrors `commands::downloads::list_downloads`'s "just serialize shared
/// state" shape.
#[tauri::command]
pub fn list_running_instances(state: State<'_, AppState>) -> Vec<RunningProcess> {
    state.java_processes.list()
}

/// Force-kills a tracked instance's process tree (same `taskkill /T /F` /
/// `kill -9` approach `commands::launch::cancel_launch` already uses for the
/// single "last launched" PID) and removes it from the registry.
#[tauri::command]
pub async fn kill_instance(state: State<'_, AppState>, instance_id: String) -> Result<(), String> {
    crate::commands::console::note_stop_requested();
    if let Some(finished) = state.java_processes.kill(&instance_id)? {
        // Horizon and our own games count their time themselves.
        if instance_id == gl_clients::horizon::PROCESS_KEY || instance_id.starts_with("game:") {
            return Ok(());
        }
        super::launch::record_instance_playtime(&state, &instance_id, finished);
    }
    Ok(())
}

/// The buffered tail (up to `gl_launch::process_state::LOG_BUFFER_CAP` lines)
/// of a currently- (or just-)running instance's stdout/stderr. Returns an
/// empty list if the instance isn't tracked.
#[tauri::command]
pub fn get_instance_log_buffer(state: State<'_, AppState>, instance_id: String) -> Vec<String> {
    state.java_processes.get_log_buffer(&instance_id)
}
