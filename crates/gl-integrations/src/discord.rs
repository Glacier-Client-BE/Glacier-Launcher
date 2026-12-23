//! Discord Rich Presence integration.
//!
//! Ported from `Services/DiscordRpcService.cs`. Uses a local IPC connection
//! (named pipe on Windows, unix socket elsewhere) to the running Discord
//! client via the `discord-rich-presence` crate rather than hand-rolling the
//! Discord IPC protocol.
//!
//! The service is "enabled" once the user turns RPC on, and stays enabled
//! even when Discord isn't running. Every presence update reconnects on demand,
//! so Discord can be opened or restarted after the launcher without the
//! user toggling RPC again.

use std::time::{SystemTime, UNIX_EPOCH};

use discord_rich_presence::activity::{Activity, Assets, Timestamps};
use discord_rich_presence::{DiscordIpc, DiscordIpcClient};
use tracing::warn;

const APPLICATION_ID: &str = "1482726422094024779";

/// Manages a connection to the local Discord client and pushes Rich Presence
/// updates for the launcher's various states (idle, in-game Bedrock, in-game
/// Java).
pub struct DiscordRpcService {
    client: Option<DiscordIpcClient>,
    /// User wants RPC on. Stays true while Discord is closed so we can connect later.
    enabled: bool,
}

impl Default for DiscordRpcService {
    fn default() -> Self {
        Self::new()
    }
}

impl DiscordRpcService {
    pub fn new() -> Self {
        Self {
            client: None,
            enabled: false,
        }
    }

    /// True while an IPC connection to Discord is open.
    pub fn is_running(&self) -> bool {
        self.client.is_some()
    }

    /// Enables RPC and connects to the local Discord client, then sets the idle
    /// presence. Returns an error when Discord isn't reachable, so the UI can
    /// tell the user why nothing shows. RPC stays enabled either way and
    /// reconnects on the next presence update.
    pub fn start(&mut self) -> Result<(), String> {
        self.enabled = true;
        if self.client.is_some() {
            return Ok(());
        }
        self.connect()?;
        self.set_idle_presence();
        Ok(())
    }

    /// Clears the presence, closes the IPC connection and disables RPC.
    pub fn stop(&mut self) {
        self.enabled = false;
        if let Some(mut client) = self.client.take() {
            let _ = client.clear_activity();
            let _ = client.close();
        }
    }

    /// Sets the "In the Launcher / Selecting a version" idle presence.
    pub fn set_idle_presence(&mut self) {
        let activity = Activity::new()
            .details("In the Launcher")
            .state("Selecting a version")
            .assets(
                Assets::new()
                    .large_image("glacier_logo")
                    .large_text("Glacier Launcher"),
            )
            .timestamps(Timestamps::new().start(now_unix()));
        self.push(activity);
    }

    /// Sets the "Playing Minecraft Bedrock" presence.
    ///
    /// `client_name` mirrors the C# switch over the Bedrock client variant
    /// (Flarial, OderSo, Custom DLL, Vanilla, default = Latite).
    pub fn set_in_game_presence(&mut self, version_tag: &str, client_name: Option<&str>) {
        let state = match client_name {
            Some("Flarial Client") => "Using Flarial".to_string(),
            Some("OderSo Client") => {
                if version_tag.is_empty() {
                    "Using OderSo".to_string()
                } else {
                    format!("Using OderSo · {version_tag}")
                }
            }
            Some("Custom DLL") => {
                if version_tag.is_empty() {
                    "Using a custom DLL".to_string()
                } else {
                    format!("Using {version_tag}")
                }
            }
            Some("Vanilla") => "Playing Vanilla".to_string(),
            _ => {
                if version_tag.is_empty() {
                    "Using Latite".to_string()
                } else {
                    format!("Using Latite · {version_tag}")
                }
            }
        };

        let activity = Activity::new()
            .details("Playing Minecraft Bedrock")
            .state(&state)
            .assets(
                Assets::new()
                    .large_image("minecraft_icon")
                    .large_text("Minecraft Bedrock")
                    .small_image("glacier_logo")
                    .small_text("Glacier Launcher"),
            )
            .timestamps(Timestamps::new().start(now_unix()));
        self.push(activity);
    }

    /// Sets the "Playing Minecraft Java" presence.
    ///
    /// `variant` mirrors the C# switch over Lunar / Badlion / default.
    pub fn set_java_in_game_presence(&mut self, version_id: &str, variant: Option<&str>) {
        let state = match variant {
            Some("Lunar") => {
                if version_id.is_empty() {
                    "Using Lunar Client".to_string()
                } else {
                    format!("Lunar · {version_id}")
                }
            }
            Some("Badlion") => {
                if version_id.is_empty() {
                    "Using Badlion".to_string()
                } else {
                    format!("Badlion · {version_id}")
                }
            }
            _ => {
                if version_id.is_empty() {
                    "In the menu".to_string()
                } else {
                    format!("Playing {version_id}")
                }
            }
        };

        let large_text = format!("Minecraft Java {version_id}");
        let large_text = large_text.trim_end();

        let activity = Activity::new()
            .details("Playing Minecraft Java")
            .state(&state)
            .assets(
                Assets::new()
                    .large_image("minecraft_java")
                    .large_text(large_text)
                    .small_image("glacier_logo")
                    .small_text("Glacier Launcher"),
            )
            .timestamps(Timestamps::new().start(now_unix()));
        self.push(activity);
    }

    /// Opens the IPC connection if RPC is enabled and Discord is reachable.
    fn connect(&mut self) -> Result<(), String> {
        let mut client = DiscordIpcClient::new(APPLICATION_ID)
            .map_err(|e| format!("failed to construct Discord client: {e}"))?;
        client
            .connect()
            .map_err(|e| format!("Discord isn't running or refused the connection ({e})"))?;
        self.client = Some(client);
        Ok(())
    }

    /// Sends one activity. Does nothing when RPC is off. Connects on demand, so
    /// Discord opened after the launcher still gets the presence. If the send
    /// fails (Discord closed or restarted), the connection is dropped and the
    /// next update reconnects.
    fn push(&mut self, activity: Activity) {
        if !self.enabled {
            return;
        }
        if self.client.is_none() {
            if let Err(err) = self.connect() {
                warn!("[Discord RPC] {err}");
                return;
            }
        }
        let Some(client) = self.client.as_mut() else {
            return;
        };
        if let Err(err) = client.set_activity(activity) {
            warn!("[Discord RPC] failed to set presence, will reconnect: {err}");
            self.client = None;
        }
    }
}

impl Drop for DiscordRpcService {
    fn drop(&mut self) {
        self.stop();
    }
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
