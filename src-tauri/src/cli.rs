//! Command-line mode (Tier 3.1).
//!
//! `main.rs` calls [`run_headless`] before any window is created. Commands that
//! only need the crates (`instance list`, `backup`) run here and exit with a
//! code. `play` is not run headless: it becomes a `glacier://play/<id>` deep
//! link, which the existing single-instance / pending-deep-link path hands to a
//! running GUI, or to a freshly started one (see [`deep_link_from_args`]).
//!
//! Exit codes: 0 success, 1 the command failed, 2 usage error, 3 the command is
//! not wired to the CLI yet.

use std::io::Write;
use std::path::Path;

use gl_java::worlds;
use gl_java::InstanceService;

pub const EXIT_OK: i32 = 0;
pub const EXIT_FAILED: i32 = 1;
pub const EXIT_USAGE: i32 = 2;
pub const EXIT_UNSUPPORTED: i32 = 3;

#[derive(Debug, PartialEq)]
pub enum Cli {
    /// No CLI subcommand: start the GUI as usual.
    Gui,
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
    WorldExport {
        world: String,
        json: bool,
    },
    Doctor {
        fix: bool,
        json: bool,
    },
}

/// Parses the arguments after the program name.
pub fn parse(args: &[String]) -> Result<Cli, String> {
    let json = args.iter().any(|a| a == "--json");
    let rest: Vec<&str> = args
        .iter()
        .map(|s| s.as_str())
        .filter(|a| *a != "--json")
        .collect();

    let Some(&cmd) = rest.first() else {
        return Ok(Cli::Gui);
    };
    // Deep links and stray flags (for example from the OS or installer) start the GUI.
    if cmd.starts_with("glacier://") || cmd.starts_with('-') {
        return Ok(Cli::Gui);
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
        "backup" => Ok(Cli::Backup {
            instance: flag_value(&rest, "--instance")?,
            world: flag_value(&rest, "--world")?,
            json,
        }),
        "world" => match rest.get(1).copied() {
            Some("export") => Ok(Cli::WorldExport {
                world: flag_value(&rest, "--world")?,
                json,
            }),
            _ => Err("usage: world export --world <path> [--json]".into()),
        },
        "doctor" => Ok(Cli::Doctor {
            fix: rest.contains(&"--fix"),
            json,
        }),
        other => Err(format!("unknown command '{other}'")),
    }
}

/// The `glacier://` URL a launch should carry, if any. `args` excludes the
/// program name. A raw deep link wins; otherwise `play <id>` maps to
/// `glacier://play/<id>`. Used by both the single-instance handler (running GUI)
/// and setup (cold start).
pub fn deep_link_from_args(args: &[String]) -> Option<String> {
    if let Some(url) = args.iter().find(|a| a.starts_with("glacier://")) {
        return Some(url.clone());
    }
    match parse(args) {
        Ok(Cli::Play { instance }) => Some(format!("glacier://play/{instance}")),
        _ => None,
    }
}

/// Runs a CLI command. Returns `None` when the GUI should start instead.
pub fn run_headless(args: &[String]) -> Option<i32> {
    let cli = match parse(args) {
        Ok(Cli::Gui) | Ok(Cli::Play { .. }) => return None,
        Ok(cli) => cli,
        Err(msg) => {
            attach_console();
            err_line(&format!("error: {msg}"));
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
        Cli::WorldExport { json, .. } => unsupported("world export", json),
        Cli::Doctor { json, .. } => unsupported("doctor", json),
        Cli::Gui | Cli::Play { .. } => EXIT_OK,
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
        Ok(path) => {
            let p = path.to_string_lossy().into_owned();
            if json {
                out_line(&serde_json::json!({ "ok": true, "path": p }).to_string());
            } else {
                out_line(&p);
            }
            EXIT_OK
        }
        Err(e) => fail(json, "backup", &e.to_string(), EXIT_FAILED),
    }
}

fn unsupported(what: &str, json: bool) -> i32 {
    fail(
        json,
        what,
        "not available from the command line yet",
        EXIT_UNSUPPORTED,
    )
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
    }
}
