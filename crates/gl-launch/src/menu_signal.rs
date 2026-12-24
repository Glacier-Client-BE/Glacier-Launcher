//! Knows when Bedrock has finished loading: while it loads its main menu the
//! game keeps a `*menu_load_lock` file in its data folder and deletes it when
//! the menu is up. A client put in before that can crash the game.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use notify::{EventKind, RecursiveMode, Watcher};

const LOCK: &str = "menu_load_lock";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    LockCreated,
    LockDeleted,
}

/// Watches from before the game starts, so no signal is missed.
pub struct MenuWatch {
    events: Receiver<Signal>,
    _watcher: notify::RecommendedWatcher,
}

/// Where Bedrock keeps its data: the newer desktop builds, then the older
/// Store ones.
pub fn data_folders() -> Vec<PathBuf> {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
    [
        var("APPDATA").map(|p| p.join("Minecraft Bedrock")),
        var("LOCALAPPDATA").map(|p| {
            p.join("Packages")
                .join("Microsoft.MinecraftUWP_8wekyb3d8bbwe")
                .join("LocalState")
        }),
    ]
    .into_iter()
    .flatten()
    .filter(|p| p.is_dir())
    .collect()
}

impl MenuWatch {
    /// `None` when nothing can be watched; the caller then goes by the window.
    pub fn start(folders: &[PathBuf]) -> Option<Self> {
        let (tx, events) = mpsc::channel();
        let mut watcher =
            notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                let Ok(event) = event else { return };
                let is_lock = |p: &PathBuf| {
                    p.file_name()
                        .is_some_and(|n| n.to_string_lossy().ends_with(LOCK))
                };
                if !event.paths.iter().any(is_lock) {
                    return;
                }
                let signal = match event.kind {
                    EventKind::Create(_) => Signal::LockCreated,
                    EventKind::Remove(_) => Signal::LockDeleted,
                    _ => return,
                };
                let _ = tx.send(signal);
            })
            .ok()?;
        let watched = folders
            .iter()
            .filter(|f: &&PathBuf| watch(&mut watcher, f))
            .count();
        (watched > 0).then_some(Self {
            events,
            _watcher: watcher,
        })
    }
}

fn watch(watcher: &mut notify::RecommendedWatcher, folder: &Path) -> bool {
    watcher.watch(folder, RecursiveMode::Recursive).is_ok()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ready {
    /// The game said its menu is loaded.
    Menu,
    /// The window is there and the game never gave a sign.
    Window,
    /// The game closed.
    Gone,
    /// Neither happened in time.
    TimedOut,
}

/// How long after the window appears a sign may still start.
const SIGN_GRACE: Duration = Duration::from_secs(3);

/// Blocks until the game is ready for a client. `window` and `alive` look at
/// the game's window and process.
pub fn wait_until_ready(
    watch: Option<&MenuWatch>,
    timeout: Duration,
    poll: Duration,
    mut window: impl FnMut() -> bool,
    mut alive: impl FnMut() -> bool,
) -> Ready {
    let deadline = Instant::now() + timeout;
    let mut loading = false;
    let mut window_since: Option<Instant> = None;
    loop {
        match watch.map(|w| w.events.recv_timeout(poll)) {
            Some(Ok(Signal::LockDeleted)) => return Ready::Menu,
            Some(Ok(Signal::LockCreated)) => {
                loading = true;
                continue;
            }
            Some(Err(RecvTimeoutError::Timeout)) => {}
            Some(Err(RecvTimeoutError::Disconnected)) | None => std::thread::sleep(poll),
        }
        if !alive() {
            return Ready::Gone;
        }
        if window_since.is_none() && window() {
            window_since = Some(Instant::now());
        }
        let grace = if watch.is_some() {
            SIGN_GRACE
        } else {
            Duration::ZERO
        };
        if !loading && window_since.is_some_and(|at| at.elapsed() >= grace) {
            return Ready::Window;
        }
        if Instant::now() >= deadline {
            return Ready::TimedOut;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const POLL: Duration = Duration::from_millis(20);
    const LONG: Duration = Duration::from_secs(20);

    #[test]
    fn waits_for_the_lock_to_go_even_when_the_window_is_there() {
        let tmp = tempfile::tempdir().unwrap();
        let deep = tmp.path().join("Users/1/games/com.mojang/minecraftpe");
        std::fs::create_dir_all(&deep).unwrap();
        let watch = MenuWatch::start(&[tmp.path().to_path_buf()]).unwrap();
        let lock = deep.join("menu_load_lock");
        std::fs::write(&lock, "").unwrap();
        let remover = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            std::fs::remove_file(lock).unwrap();
        });
        let started = Instant::now();
        let ready = wait_until_ready(Some(&watch), LONG, POLL, || true, || true);
        assert_eq!(ready, Ready::Menu);
        assert!(started.elapsed() >= Duration::from_millis(350));
        remover.join().unwrap();
    }

    #[test]
    fn without_a_sign_the_window_decides() {
        assert_eq!(
            wait_until_ready(None, LONG, POLL, || true, || true),
            Ready::Window
        );
        let tmp = tempfile::tempdir().unwrap();
        let watch = MenuWatch::start(&[tmp.path().to_path_buf()]).unwrap();
        // Other files don't count.
        std::fs::write(tmp.path().join("options.txt"), "").unwrap();
        assert_eq!(
            wait_until_ready(Some(&watch), LONG, POLL, || true, || true),
            Ready::Window
        );
    }

    #[test]
    fn a_closed_or_stuck_game_ends_the_wait() {
        assert_eq!(
            wait_until_ready(None, LONG, POLL, || false, || false),
            Ready::Gone
        );
        let short = Duration::from_millis(100);
        assert_eq!(
            wait_until_ready(None, short, POLL, || false, || true),
            Ready::TimedOut
        );
    }
}
