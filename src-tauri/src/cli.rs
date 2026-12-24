//! Command-line mode (Tier 3.1).
//!
//! `main.rs` calls [`run_headless`] before any window is created. Commands
//! (`instance list`, `backup`, `world export`, `doctor`) run here and exit with
//! a code. `play` and opening a pack file are not run headless: they become a
//! `glacier://` deep link, which the existing single-instance /
//! pending-deep-link path hands to a running GUI, or to a freshly started one
//! (see [`deep_link_from_args`]).
//!
//! Exit codes: 0 success, 1 the command failed (for `doctor`: something needs
//! repair), 2 usage error.

use std::io::Write;
use std::path::{Path, PathBuf};

use gl_bedrock::BedrockWorldService;
use gl_java::worlds;
use gl_java::InstanceService;
use gl_launch::doctor::{CheckResult, CheckStatus};

pub const EXIT_OK: i32 = 0;
pub const EXIT_FAILED: i32 = 1;
pub const EXIT_USAGE: i32 = 2;

/// File types the window can be asked to open.
const OPEN_EXTENSIONS: [&str; 5] = ["mcpack", "mcworld", "mcaddon", "mctemplate", "mrpack"];

const HELP: &str = "Glacier Launcher command line

  play <instance-id>                         Open the window and play an instance
  instance list [--json]                     List Java instances
  backup --instance <id> --world <path> [--json]
                                             Back up a Java world
  backup --bedrock [--json]                  Back up the Bedrock game data
  world export --world <path> [--to <folder>] [--json]
                                             Export a Bedrock world as .mcworld
  doctor [--json]                            Check what the launcher needs
  help, --help                               Show this text
  <file>                                     Open a .mcpack, .mcworld, .mcaddon,
                                             .mctemplate or .mrpack file";

#[derive(Debug, PartialEq)]
pub enum Cli {
    /// No CLI subcommand: start the GUI as usual.
    Gui,
    Help,
    /// Open the GUI with a pack or world file (forwarded as a deep link).
    OpenFile {
        path: PathBuf,
    },
    /// Open the GUI and play an instance (forwarded as a deep link).
    Play {
        instance: String,
    },
    InstanceList {
        json: bool,
    },
    Backup {
        instance: String,
        world: String,
        json: bool,
    },
    BackupBedrock {
        json: bool,
    },
    WorldExport {
        world: String,
        /// Target folder; the current folder when not given.
        to: Option<String>,
        json: bool,
    },
    Doctor {
        fix: bool,
        json: bool,
    },
}

/// Parses the arguments after the program name.
pub fn parse(args: &[String]) -> Result<Cli, String> {
    parse_in(args, &current_dir())
}

/// [`parse`], with relative file paths taken from `cwd`.
fn parse_in(args: &[String], cwd: &Path) -> Result<Cli, String> {
    let json = args.iter().any(|a| a == "--json");
    let rest: Vec<&str> = args
        .iter()
        .map(|s| s.as_str())
        .filter(|a| *a != "--json")
        .collect();

    let Some(&cmd) = rest.first() else {
        return Ok(Cli::Gui);
    };
    if cmd.starts_with("glacier://") {
        return Ok(Cli::Gui);
    }
    if cmd == "--help" || cmd == "-h" {
        return Ok(Cli::Help);
    }
    // Other stray flags (for example from the OS or installer) start the GUI.
    if cmd.starts_with('-') {
        return Ok(Cli::Gui);
    }
    let known = matches!(cmd, "play" | "instance" | "backup" | "world" | "doctor");
    if known && rest.iter().any(|a| *a == "--help" || *a == "-h") {
        return Ok(Cli::Help);
    }

    match cmd {
        "play" => {
            let instance = positional(&rest, 1, "instance id")?;
            if !valid_id(&instance) {
                return Err(format!("invalid instance id '{instance}'"));
            }
            Ok(Cli::Play { instance })
        }
        "instance" => match rest.get(1).copied() {
            Some("list") => Ok(Cli::InstanceList { json }),
            _ => Err("usage: instance list [--json]".into()),
        },
        "backup" if rest.contains(&"--bedrock") => {
            if rest.contains(&"--instance") || rest.contains(&"--world") {
                return Err("--bedrock can't be used with --instance or --world".into());
            }
            Ok(Cli::BackupBedrock { json })
        }
        "backup" => Ok(Cli::Backup {
            instance: flag_value(&rest, "--instance")?,
            world: flag_value(&rest, "--world")?,
            json,
        }),
        "world" => match rest.get(1).copied() {
            Some("export") => Ok(Cli::WorldExport {
                world: flag_value(&rest, "--world")?,
                to: if rest.contains(&"--to") {
                    Some(flag_value(&rest, "--to")?)
                } else {
                    None
                },
                json,
            }),
            _ => Err("usage: world export --world <path> [--to <folder>] [--json]".into()),
        },
        "doctor" => Ok(Cli::Doctor {
            fix: rest.contains(&"--fix"),
            json,
        }),
        "help" => Ok(Cli::Help),
        other => parse_file(other, cwd),
    }
}

/// An argument that is not a command: a file to open, or a mistake.
fn parse_file(arg: &str, cwd: &Path) -> Result<Cli, String> {
    let path = absolute_in(cwd, arg);
    let openable = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .is_some_and(|e| OPEN_EXTENSIONS.contains(&e.as_str()));
    match (openable, path.is_file()) {
        (true, true) => Ok(Cli::OpenFile { path }),
        (true, false) => Err(format!("file not found: {arg}")),
        (false, true) => Err(format!("Glacier can't open this kind of file: {arg}")),
        (false, false) => Err(format!("unknown command '{arg}'")),
    }
}

fn current_dir() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// `path` made absolute against `cwd`, without the `\\?\` prefix canonicalize adds.
fn absolute_in(cwd: &Path, path: &str) -> PathBuf {
    let joined = cwd.join(path);
    std::path::absolute(&joined).unwrap_or(joined)
}

pub(crate) fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The `glacier://` URL a launch should carry, if any. `args` excludes the
/// program name. A raw deep link wins; otherwise `play <id>` maps to
/// `glacier://play/<id>` and a pack file to `glacier://open-file?path=...`.
/// Used by both the single-instance handler (running GUI) and setup (cold
/// start). Any web page can send these links, so the window must check the
/// path again and ask before it imports anything.
pub fn deep_link_from_args(args: &[String]) -> Option<String> {
    deep_link_from_args_in(args, &current_dir())
}

/// Any website can open a `glacier://` link. Opening a file is only for files
/// the player opened in Windows, which arrive as a path.
pub fn may_come_from_outside(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|u| {
        !u.host_str()
            .is_some_and(|h| h.eq_ignore_ascii_case("open-file"))
    })
}

/// [`deep_link_from_args`] for a second launch, whose relative paths start at
/// that launch's folder, not this process's.
pub fn deep_link_from_args_in(args: &[String], cwd: &Path) -> Option<String> {
    if let Some(url) = args.iter().find(|a| a.starts_with("glacier://")) {
        return may_come_from_outside(url).then(|| url.clone());
    }
    match parse_in(args, cwd) {
        Ok(Cli::Play { instance }) => Some(format!("glacier://play/{instance}")),
        Ok(Cli::OpenFile { path }) => Some(format!(
            "glacier://open-file?path={}",
            percent_encode(&path.to_string_lossy())
        )),
        _ => None,
    }
}

/// Runs a CLI command. Returns `None` when the GUI should start instead.
pub fn run_headless(args: &[String]) -> Option<i32> {
    let cli = match parse(args) {
        Ok(Cli::Gui) | Ok(Cli::Play { .. }) | Ok(Cli::OpenFile { .. }) => return None,
        Ok(cli) => cli,
        Err(msg) => {
            attach_console();
            err_line(&format!("error: {msg}"));
            if msg.starts_with("unknown command") {
                err_line(HELP);
            }
            return Some(EXIT_USAGE);
        }
    };

    attach_console();
    Some(match cli {
        Cli::InstanceList { json } => instance_list(json),
        Cli::Backup {
            instance,
            world,
            json,
        } => backup(&instance, &world, json),
        Cli::BackupBedrock { json } => backup_bedrock(json),
        Cli::WorldExport { world, to, json } => world_export(&world, to.as_deref(), json),
        Cli::Doctor { fix, json } => doctor(fix, json),
        Cli::Help => {
            out_line(HELP);
            EXIT_OK
        }
        Cli::Gui | Cli::Play { .. } | Cli::OpenFile { .. } => EXIT_OK,
    })
}

fn instance_list(json: bool) -> i32 {
    let svc = match open_java_instances() {
        Ok(s) => s,
        Err(e) => return fail(json, "instance list", &e, EXIT_FAILED),
    };
    let instances = svc.instances();
    if json {
        let rows: Vec<serde_json::Value> = instances
            .iter()
            .map(|i| {
                serde_json::json!({
                    "id": i.id,
                    "name": i.name,
                    "versionId": i.version_id,
                    "directory": i.directory,
                })
            })
            .collect();
        out_line(&serde_json::Value::Array(rows).to_string());
    } else {
        for i in &instances {
            out_line(&format!("{}\t{}\t{}", i.id, i.name, i.version_id));
        }
    }
    EXIT_OK
}

fn backup(instance_id: &str, world: &str, json: bool) -> i32 {
    let svc = match open_java_instances() {
        Ok(s) => s,
        Err(e) => return fail(json, "backup", &e, EXIT_FAILED),
    };
    let Some(inst) = svc.get(instance_id) else {
        let msg = format!("no Java instance with id '{instance_id}'");
        return fail(json, "backup", &msg, EXIT_FAILED);
    };
    let stamp = crate::commands::java_worlds::utc_timestamp();
    match worlds::backup_world(Path::new(&inst.directory), Path::new(world), &stamp) {
        Ok(path) => created(json, &path.to_string_lossy()),
        Err(e) => fail(json, "backup", &e.to_string(), EXIT_FAILED),
    }
}

fn backup_bedrock(json: bool) -> i32 {
    // An empty instance folder means the live game.
    let made = tauri::async_runtime::block_on(crate::commands::bedrock::create_bedrock_backup(
        String::new(),
        None,
    ));
    match made {
        Ok(path) => created(json, &path),
        Err(e) => fail(json, "backup", &e, EXIT_FAILED),
    }
}

fn world_export(world: &str, to: Option<&str>, json: bool) -> i32 {
    match export_world(&current_dir(), world, to) {
        Ok(path) => created(json, &path.to_string_lossy()),
        Err(e) => fail(json, "world export", &e, EXIT_FAILED),
    }
}

fn export_world(cwd: &Path, world: &str, to: Option<&str>) -> Result<PathBuf, String> {
    let world = absolute_in(cwd, world);
    if !world.join("level.dat").is_file() {
        return Err(format!(
            "{} is not a Bedrock world: it has no level.dat.",
            world.display()
        ));
    }
    let target = to.map_or_else(|| cwd.to_path_buf(), |t| absolute_in(cwd, t));
    // The archive is created before the world is read, so it would zip itself.
    if resolved(&target).starts_with(resolved(&world)) {
        return Err("Choose a target folder outside the world folder.".into());
    }
    let worlds_dir = world.parent().unwrap_or(&world).to_path_buf();
    BedrockWorldService::new(worlds_dir)
        .export_world(&world, &target)
        .map_err(|e| format!("Couldn't export the world: {e}"))
}

/// The real location of `path` for comparing: links followed in the part that
/// exists, and lower-cased on Windows.
fn resolved(path: &Path) -> PathBuf {
    let mut rest = Vec::new();
    let mut existing = path;
    let real = loop {
        if let Ok(real) = std::fs::canonicalize(existing) {
            break real;
        }
        match (existing.parent(), existing.file_name()) {
            (Some(parent), Some(name)) => {
                rest.push(name);
                existing = parent;
            }
            _ => break existing.to_path_buf(),
        }
    };
    let full = rest.iter().rev().fold(real, |p, name| p.join(name));
    if cfg!(windows) {
        PathBuf::from(full.to_string_lossy().to_lowercase())
    } else {
        full
    }
}

fn doctor(fix: bool, json: bool) -> i32 {
    if fix {
        return fail(json, "doctor", "Open the launcher to repair", EXIT_USAGE);
    }
    match tauri::async_runtime::block_on(crate::commands::system::run_system_doctor()) {
        Ok(checks) => {
            let code = doctor_exit(&checks);
            if json {
                out_line(
                    &serde_json::json!({ "ok": code == EXIT_OK, "checks": checks }).to_string(),
                );
            } else {
                for check in &checks {
                    out_line(&doctor_line(check));
                }
            }
            code
        }
        Err(e) => fail(json, "doctor", &e, EXIT_FAILED),
    }
}

/// Warnings don't fail the run: "not running as administrator" is normal in a terminal.
fn doctor_exit(checks: &[CheckResult]) -> i32 {
    if checks.iter().any(|c| c.status == CheckStatus::FixAvailable) {
        EXIT_FAILED
    } else {
        EXIT_OK
    }
}

fn doctor_line(check: &CheckResult) -> String {
    let mark = match check.status {
        CheckStatus::Ok => "ok",
        CheckStatus::Warn => "warning",
        CheckStatus::FixAvailable => "broken",
    };
    format!("{mark}\t{}: {}", check.title, check.detail)
}

fn created(json: bool, path: &str) -> i32 {
    if json {
        out_line(&serde_json::json!({ "ok": true, "path": path }).to_string());
    } else {
        out_line(path);
    }
    EXIT_OK
}

fn open_java_instances() -> Result<InstanceService, String> {
    InstanceService::new(gl_settings::launcher_root().join("java"))
        .map_err(|e| format!("failed to open Java instances: {e}"))
}

fn fail(json: bool, what: &str, msg: &str, code: i32) -> i32 {
    if json {
        out_line(&serde_json::json!({ "ok": false, "command": what, "error": msg }).to_string());
    } else {
        err_line(&format!("error: {what}: {msg}"));
    }
    code
}

fn positional(rest: &[&str], idx: usize, what: &str) -> Result<String, String> {
    rest.get(idx)
        .map(|s| s.to_string())
        .ok_or_else(|| format!("missing {what}"))
}

fn flag_value(rest: &[&str], flag: &str) -> Result<String, String> {
    rest.iter()
        .position(|a| *a == flag)
        .and_then(|i| rest.get(i + 1))
        .map(|s| s.to_string())
        .ok_or_else(|| format!("missing {flag} <value>"))
}

fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
}

// The release binary is a Windows GUI-subsystem app, so it has no console of
// its own. Attaching to the parent console makes stdout/stderr visible when
// run from a terminal. Writes ignore errors: with no console at all, a plain
// `println!` would panic.
fn out_line(s: &str) {
    let _ = writeln!(std::io::stdout(), "{s}");
}

fn err_line(s: &str) {
    let _ = writeln!(std::io::stderr(), "{s}");
}

#[cfg(windows)]
fn attach_console() {
    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
    }
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    // SAFETY: plain Win32 call with no pointers; failure just means no console.
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(not(windows))]
fn attach_console() {}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_website_cannot_open_files() {
        for bad in [
            "glacier://open-file?path=C%3A%5Cx.mcpack",
            "GLACIER://Open-File/?path=x",
            "glacier://x@open-file?path=x",
            "glacier://open-file:1/?path=x",
            "not a link",
        ] {
            assert!(!may_come_from_outside(bad), "{bad}");
        }
        assert!(may_come_from_outside("glacier://play/default"));
        assert!(may_come_from_outside("glacier://install/modrinth/sodium"));
    }

    #[test]
    fn no_args_starts_gui() {
        assert_eq!(parse(&args(&[])), Ok(Cli::Gui));
        assert_eq!(parse(&args(&["glacier://open/home"])), Ok(Cli::Gui));
    }

    #[test]
    fn parses_play_and_maps_to_deep_link() {
        let a = args(&["play", "abc-1"]);
        assert_eq!(
            parse(&a),
            Ok(Cli::Play {
                instance: "abc-1".into()
            })
        );
        assert_eq!(deep_link_from_args(&a), Some("glacier://play/abc-1".into()));
    }

    #[test]
    fn parses_backup_with_json() {
        let a = args(&["backup", "--instance", "x", "--world", "C:/w", "--json"]);
        assert_eq!(
            parse(&a),
            Ok(Cli::Backup {
                instance: "x".into(),
                world: "C:/w".into(),
                json: true
            })
        );
    }

    #[test]
    fn rejects_unknown_and_missing() {
        assert!(parse(&args(&["nope"])).is_err());
        assert!(parse(&args(&["backup", "--instance", "x"])).is_err());
        assert!(parse(&args(&["play", "bad/id"])).is_err());
        assert!(parse(&args(&["instance"])).is_err());
        assert!(parse(&args(&["world"])).is_err());
        assert!(parse(&args(&["world", "export"])).is_err());
        assert!(parse(&args(&["world", "export", "--world", "w", "--to"])).is_err());
    }

    #[test]
    fn parses_help_and_leaves_other_flags_to_the_gui() {
        for a in [
            &["help"][..],
            &["--help"],
            &["-h"],
            &["doctor", "--help"],
            &["world", "export", "-h"],
        ] {
            assert_eq!(parse(&args(a)), Ok(Cli::Help), "{a:?}");
        }
        assert_eq!(parse(&args(&["--minimized"])), Ok(Cli::Gui));
    }

    #[test]
    fn parses_the_other_commands() {
        assert_eq!(
            parse(&args(&["instance", "list", "--json"])),
            Ok(Cli::InstanceList { json: true })
        );
        assert_eq!(
            parse(&args(&["backup", "--bedrock"])),
            Ok(Cli::BackupBedrock { json: false })
        );
        assert!(parse(&args(&["backup", "--bedrock", "--world", "w"])).is_err());
        assert_eq!(
            parse(&args(&["world", "export", "--world", "w"])),
            Ok(Cli::WorldExport {
                world: "w".into(),
                to: None,
                json: false
            })
        );
        assert_eq!(
            parse(&args(&[
                "world", "export", "--world", "w", "--to", "out", "--json"
            ])),
            Ok(Cli::WorldExport {
                world: "w".into(),
                to: Some("out".into()),
                json: true
            })
        );
        assert_eq!(
            parse(&args(&["doctor", "--fix", "--json"])),
            Ok(Cli::Doctor {
                fix: true,
                json: true
            })
        );
    }

    #[test]
    fn opens_only_existing_files_of_the_five_types() {
        let dir = tempfile::tempdir().unwrap();
        for ext in OPEN_EXTENSIONS {
            let name = format!("a.{}", ext.to_uppercase());
            std::fs::write(dir.path().join(&name), b"x").unwrap();
            assert_eq!(
                parse_in(&args(&[&name]), dir.path()),
                Ok(Cli::OpenFile {
                    path: absolute_in(dir.path(), &name)
                })
            );
        }
        std::fs::write(dir.path().join("a.txt"), b"x").unwrap();
        std::fs::create_dir(dir.path().join("folder.mcpack")).unwrap();
        for name in ["a.txt", "missing.mcpack", "folder.mcpack"] {
            let err = parse_in(&args(&[name]), dir.path()).unwrap_err();
            assert!(!err.starts_with("unknown command"), "{name}: {err}");
            assert_eq!(deep_link_from_args_in(&args(&[name]), dir.path()), None);
        }
    }

    #[test]
    fn open_file_link_carries_the_encoded_absolute_path() {
        let dir = tempfile::tempdir().unwrap();
        let name = "My #1 & 100% \u{e9}.mcworld";
        std::fs::write(dir.path().join(name), b"x").unwrap();
        let link = deep_link_from_args_in(&args(&[name]), dir.path()).unwrap();
        let encoded = link.strip_prefix("glacier://open-file?path=").unwrap();
        assert!(
            encoded.ends_with("My%20%231%20%26%20100%25%20%C3%A9.mcworld"),
            "{encoded}"
        );
        assert!(!encoded.contains([' ', '#', '&', '\\', '/']));
    }

    #[test]
    fn world_export_needs_level_dat_and_an_outside_target() {
        let dir = tempfile::tempdir().unwrap();
        let world = dir.path().join("w");
        std::fs::create_dir(&world).unwrap();
        assert!(export_world(dir.path(), "w", None)
            .unwrap_err()
            .contains("level.dat"));
        std::fs::write(world.join("level.dat"), b"x").unwrap();
        assert!(export_world(dir.path(), "w", Some("w")).is_err());
        assert!(export_world(dir.path(), "w", Some("w/out")).is_err());
        assert!(export_world(&world, ".", None).is_err());
        let made = export_world(dir.path(), "w", Some("out")).unwrap();
        assert!(made.is_file());
        assert_eq!(made.extension().unwrap(), "mcworld");
    }

    #[test]
    fn doctor_fails_only_when_something_is_broken() {
        let check = |status| CheckResult {
            id: gl_launch::doctor::CheckId::Elevation,
            title: "T".into(),
            status,
            detail: "d".into(),
            fix: None,
        };
        assert_eq!(
            doctor_exit(&[check(CheckStatus::Ok), check(CheckStatus::Warn)]),
            EXIT_OK
        );
        assert_eq!(
            doctor_exit(&[check(CheckStatus::FixAvailable)]),
            EXIT_FAILED
        );
        assert_eq!(doctor_line(&check(CheckStatus::Warn)), "warning\tT: d");
    }
}
