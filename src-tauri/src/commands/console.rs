//! The game console's session buffer.
//!
//! Every launch (Java or Bedrock) writes its lines, status and exit code into
//! one in-memory session here; the console window never receives lines as
//! individual events. It asks for "everything after sequence N" through
//! [`console_snapshot`], and is nudged to do so by a coalesced
//! `game-console://dirty` event (at most one every [`FLUSH_MS`]).
//!
//! That shape fixes the two faults of the previous per-line event stream:
//!   * the window is created at launch time, so its webview finished loading
//!     only after the first lines (and, on Bedrock, *all* lines) had already
//!     been emitted to nobody: the window stayed empty on "Starting…";
//!   * a chatty Java process produced one IPC message per line.
//!
//! Bedrock is a packaged app with no stdout to pipe, so its game output is
//! read from the files it does write: the content log plus the injected
//! client's own log (see [`spawn_bedrock_tail`]).

use serde::Serialize;
use std::collections::{HashMap, VecDeque};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

pub const WINDOW_LABEL: &str = "game-console";
const DIRTY_EVENT: &str = "game-console://dirty";
/// Oldest lines are dropped past this; the window reports how many.
const MAX_LINES: usize = 20_000;
/// Upper bound per snapshot so one reply never carries the whole buffer.
const MAX_BATCH: usize = 4_000;
const FLUSH_MS: u64 = 80;

#[derive(Clone, Serialize)]
pub struct ConsoleLine {
    pub seq: u64,
    /// Milliseconds since the Unix epoch, stamped when the line arrived.
    pub ts: u64,
    /// `stdout` | `stderr` | `info` | `warn` | `error` | `game` | `client`
    pub stream: String,
    pub line: String,
}

struct Session {
    id: u64,
    title: String,
    edition: String,
    /// `idle` | `starting` | `running` | `exited` | `failed`
    status: String,
    message: Option<String>,
    pid: Option<u32>,
    exit_code: Option<i32>,
    lines: VecDeque<ConsoleLine>,
    next_seq: u64,
    log_dir: Option<String>,
    /// The user asked for the game to be closed, so a non-zero exit code
    /// that follows is the kill, not a crash.
    stop_requested: bool,
}

static SESSION: LazyLock<Mutex<Session>> = LazyLock::new(|| {
    Mutex::new(Session {
        id: 0,
        title: String::new(),
        edition: String::new(),
        status: "idle".into(),
        message: None,
        pid: None,
        exit_code: None,
        lines: VecDeque::new(),
        next_seq: 1,
        log_dir: None,
        stop_requested: false,
    })
});

static FLUSH_PENDING: AtomicBool = AtomicBool::new(false);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Tells the console window there is something new, at most once per
/// [`FLUSH_MS`] however many lines arrive in between.
fn notify(app: &AppHandle) {
    if FLUSH_PENDING.swap(true, Ordering::AcqRel) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(FLUSH_MS)).await;
        FLUSH_PENDING.store(false, Ordering::Release);
        let _ = app.emit_to(WINDOW_LABEL, DIRTY_EVENT, ());
    });
}

/// Starts a new console session, discarding the previous one's lines.
/// Returns the session id, which exit/tail tasks pass back so a stale task
/// from an earlier launch can never write into a newer session.
pub fn begin(app: &AppHandle, title: &str, edition: &str, log_dir: Option<String>) -> u64 {
    let id = {
        let Ok(mut s) = SESSION.lock() else { return 0 };
        s.id += 1;
        s.title = title.to_string();
        s.edition = edition.to_string();
        s.status = "starting".into();
        s.message = None;
        s.pid = None;
        s.exit_code = None;
        s.lines.clear();
        s.log_dir = log_dir;
        s.stop_requested = false;
        s.id
    };
    notify(app);
    id
}

/// The edition the console currently follows: "java", "bedrock", ...
pub fn current_edition() -> String {
    SESSION
        .lock()
        .map(|s| s.edition.clone())
        .unwrap_or_default()
}

pub fn current_session() -> u64 {
    SESSION.lock().map(|s| s.id).unwrap_or(0)
}

pub fn push(app: &AppHandle, stream: &str, line: impl Into<String>) {
    {
        let Ok(mut s) = SESSION.lock() else { return };
        let seq = s.next_seq;
        s.next_seq += 1;
        s.lines.push_back(ConsoleLine {
            seq,
            ts: now_ms(),
            stream: stream.to_string(),
            line: line.into(),
        });
        while s.lines.len() > MAX_LINES {
            s.lines.pop_front();
        }
    }
    notify(app);
}

/// Like [`push`], but dropped when `session` is no longer the current one.
pub fn push_for(app: &AppHandle, session: u64, stream: &str, line: impl Into<String>) {
    if current_session() == session {
        push(app, stream, line);
    }
}

pub fn set_status(app: &AppHandle, status: &str, pid: Option<u32>, message: Option<String>) {
    {
        let Ok(mut s) = SESSION.lock() else { return };
        s.status = status.to_string();
        if pid.is_some() {
            s.pid = pid;
        }
        s.message = message.clone();
    }
    if status == "failed" {
        push(
            app,
            "error",
            format!(
                "Launch failed: {}",
                message.unwrap_or_else(|| "unknown error".into())
            ),
        );
    } else {
        notify(app);
    }
}

/// Called whenever the launcher itself kills the game (Stop in the console,
/// on an instance, or cancelling a launch).
pub fn note_stop_requested() {
    if let Ok(mut s) = SESSION.lock() {
        s.stop_requested = true;
    }
}

pub fn mark_exited(app: &AppHandle, session: u64, code: Option<i32>) {
    let stopped;
    {
        let Ok(mut s) = SESSION.lock() else { return };
        if s.id != session || s.status == "exited" {
            return;
        }
        stopped = s.stop_requested;
        s.status = "exited".into();
        s.exit_code = if stopped { None } else { code };
    }
    if stopped {
        push(app, "info", "Game stopped.");
        return;
    }
    push(
        app,
        if matches!(code, Some(c) if c != 0) {
            "error"
        } else {
            "info"
        },
        match code {
            Some(c) => format!("Game exited with code {c}."),
            None => "Game closed.".to_string(),
        },
    );
}

/// Opens (or focuses) the console window. Content comes from the session
/// buffer, so it is safe to call before, during or long after a launch.
pub fn open_window(app: &AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(WINDOW_LABEL) {
        #[cfg(desktop)]
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        notify(app);
        return Ok(());
    }
    WebviewWindowBuilder::new(app, WINDOW_LABEL, WebviewUrl::App("console.html".into()))
        .title("Game Console")
        .inner_size(960.0, 600.0)
        .min_inner_size(560.0, 320.0)
        .build()
        .map(|_| ())
        .map_err(|e| format!("failed to open console window: {e}"))
}

// Must stay `async`: a synchronous command runs on the main thread, and
// creating a WebView2 window from there deadlocks the whole app on Windows.
#[tauri::command]
pub async fn open_game_console(app: AppHandle) -> Result<(), String> {
    open_window(&app)
}

#[derive(Serialize)]
pub struct ConsoleSnapshot {
    session: u64,
    title: String,
    edition: String,
    status: String,
    message: Option<String>,
    pid: Option<u32>,
    exit_code: Option<i32>,
    log_dir: Option<String>,
    /// Lines with `seq > after` (all buffered lines when the session changed).
    lines: Vec<ConsoleLine>,
    /// More lines are waiting; ask again with the last `seq` received.
    more: bool,
    /// Sequence of the oldest line still buffered, so the window can tell
    /// how many lines scrolled out of the buffer.
    first_seq: u64,
}

#[tauri::command]
pub fn console_snapshot(session: u64, after: u64) -> ConsoleSnapshot {
    let s = match SESSION.lock() {
        Ok(s) => s,
        Err(p) => p.into_inner(),
    };
    let after = if session == s.id { after } else { 0 };
    // `lines` is ordered by `seq`, so the first wanted line is a binary search away.
    let start = s.lines.partition_point(|l| l.seq <= after);
    let total = s.lines.len() - start;
    let lines: Vec<ConsoleLine> = s
        .lines
        .iter()
        .skip(start)
        .take(MAX_BATCH)
        .cloned()
        .collect();
    ConsoleSnapshot {
        session: s.id,
        title: s.title.clone(),
        edition: s.edition.clone(),
        status: s.status.clone(),
        message: s.message.clone(),
        pid: s.pid,
        exit_code: s.exit_code,
        log_dir: s.log_dir.clone(),
        more: total > lines.len(),
        first_seq: s.lines.front().map(|l| l.seq).unwrap_or(s.next_seq),
        lines,
    }
}

// ---------------------------------------------------------------------------
// Bedrock: follow the log files the game and its client write.
// ---------------------------------------------------------------------------

/// Where the GDK build of Bedrock writes `ContentLog*.txt`.
pub fn bedrock_content_log_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("Minecraft Bedrock").join("logs"))
}

/// Every place Bedrock or a supported client writes logs, paired with the
/// label shown in front of the file's lines.
fn bedrock_log_sources() -> Vec<(PathBuf, &'static str, &'static str)> {
    let mut out = Vec::new();
    if let Some(dir) = bedrock_content_log_dir() {
        out.push((dir, "game", ""));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        for pkg in [
            "Microsoft.MinecraftUWP_8wekyb3d8bbwe",
            "Microsoft.MinecraftWindowsBeta_8wekyb3d8bbwe",
        ] {
            out.push((
                local
                    .join("Packages")
                    .join(pkg)
                    .join("LocalState")
                    .join("logs"),
                "game",
                "",
            ));
        }
        out.push((
            local.join("Flarial").join("Client").join("logs"),
            "client",
            "Flarial",
        ));
        out.push((local.join("Latite").join("Logs"), "client", "Latite"));
    }
    if let Some(roaming) = std::env::var_os("APPDATA").map(PathBuf::from) {
        out.push((roaming.join("Glacier"), "client", "Glacier"));
    }
    out
}

/// Log folders the Logs panel should list for Bedrock (existing ones only).
#[tauri::command(async)]
pub fn bedrock_log_dirs() -> Vec<String> {
    bedrock_log_sources()
        .into_iter()
        .map(|(dir, _, _)| dir)
        .filter(|d| d.is_dir())
        .map(|d| d.to_string_lossy().into_owned())
        .collect()
}

fn is_log_file(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref(),
        Some("log" | "txt")
    )
}

fn list_log_files(dir: &Path) -> Vec<(PathBuf, u64)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let meta = e.metadata().ok()?;
            let is_log = meta.is_file() && is_log_file(&path);
            is_log.then_some((path, meta.len()))
        })
        .collect()
}

struct Tail {
    offset: u64,
    /// Bytes of an unfinished last line, held until its newline arrives.
    partial: Vec<u8>,
}

/// Reads whatever was appended to `path` since the last call and returns the
/// complete lines. A file that shrank (rotated/truncated) restarts from 0.
fn read_appended(path: &Path, len: u64, tail: &mut Tail) -> Vec<String> {
    if len < tail.offset {
        tail.offset = 0;
        tail.partial.clear();
    }
    if len == tail.offset {
        return Vec::new();
    }
    // Opened with full sharing by std on Windows, so the game keeps writing.
    let Ok(mut file) = std::fs::File::open(path) else {
        return Vec::new();
    };
    if file.seek(SeekFrom::Start(tail.offset)).is_err() {
        return Vec::new();
    }
    // Bounded read: a log that grew by megabytes between ticks is caught up
    // over several ticks instead of in one allocation.
    let mut buf = Vec::new();
    let _ = file.take(512 * 1024).read_to_end(&mut buf);
    tail.offset += buf.len() as u64;
    tail.partial.extend_from_slice(&buf);

    let mut lines = Vec::new();
    while let Some(pos) = tail.partial.iter().position(|b| *b == b'\n') {
        let raw: Vec<u8> = tail.partial.drain(..=pos).collect();
        let text = String::from_utf8_lossy(&raw);
        let text = text.trim_end_matches(['\r', '\n']);
        if !text.trim().is_empty() {
            lines.push(text.to_string());
        }
    }
    lines
}

/// Follows Bedrock's content log and the clients' logs until `pid` exits,
/// feeding new lines into console session `session`.
///
/// Files that already exist when the game starts are followed from their
/// current end (so an old session's content isn't replayed); files created
/// afterwards are read from the top.
pub fn spawn_bedrock_tail(app: AppHandle, session: u64, pid: u32) {
    let sources = bedrock_log_sources();
    let mut tails: HashMap<PathBuf, Tail> = HashMap::new();
    for (dir, _, _) in &sources {
        for (path, len) in list_log_files(dir) {
            tails.insert(
                path,
                Tail {
                    offset: len,
                    partial: Vec::new(),
                },
            );
        }
    }

    let alive = std::sync::Arc::new(AtomicBool::new(true));
    {
        let alive = alive.clone();
        tauri::async_runtime::spawn_blocking(move || {
            gl_injection::wait_for_process_exit(pid);
            alive.store(false, Ordering::Release);
        });
    }

    std::thread::spawn(move || {
        let mut announced: HashMap<PathBuf, bool> = HashMap::new();
        let mut saw_game_log = false;
        let mut ticks: u32 = 0;
        loop {
            let running = alive.load(Ordering::Acquire);
            if current_session() != session {
                return;
            }
            for (dir, stream, label) in &sources {
                for (path, len) in list_log_files(dir) {
                    let tail = tails.entry(path.clone()).or_insert(Tail {
                        offset: 0,
                        partial: Vec::new(),
                    });
                    let lines = read_appended(&path, len, tail);
                    if lines.is_empty() {
                        continue;
                    }
                    if *stream == "game" {
                        saw_game_log = true;
                    }
                    if announced.insert(path.clone(), true).is_none() {
                        let name = path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        push_for(&app, session, "info", format!("Following {name}"));
                    }
                    for line in lines {
                        let text = if label.is_empty() {
                            line
                        } else {
                            format!("[{label}] {line}")
                        };
                        push_for(&app, session, stream, text);
                    }
                }
            }
            ticks += 1;
            // ~20 s in with nothing from the game: say why, once, instead of
            // leaving an empty window that looks broken.
            if ticks == 40 && !saw_game_log && running {
                push_for(
                    &app,
                    session,
                    "info",
                    "No game output yet. Bedrock only writes a content log when Settings > Creator > \"Enable Content Log File\" is on.",
                );
            }
            if !running {
                return;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_appended_returns_only_complete_new_lines() {
        let dir = std::env::temp_dir().join(format!("gl-console-test-{}", now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ContentLog.txt");
        std::fs::write(&path, "old line\n").unwrap();
        let mut tail = Tail {
            offset: 9,
            partial: Vec::new(),
        };

        std::fs::write(&path, "old line\nfirst\r\n\r\nsecond half").unwrap();
        let len = std::fs::metadata(&path).unwrap().len();
        assert_eq!(
            read_appended(&path, len, &mut tail),
            vec!["first".to_string()]
        );

        std::fs::write(&path, "old line\nfirst\r\n\r\nsecond half done\n").unwrap();
        let len = std::fs::metadata(&path).unwrap().len();
        assert_eq!(
            read_appended(&path, len, &mut tail),
            vec!["second half done".to_string()]
        );

        // Truncated file (new session reusing the name) restarts from the top.
        std::fs::write(&path, "fresh\n").unwrap();
        let len = std::fs::metadata(&path).unwrap().len();
        assert_eq!(
            read_appended(&path, len, &mut tail),
            vec!["fresh".to_string()]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
