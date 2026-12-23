//! System doctor: checks what Minecraft and the launcher need on this PC and
//! describes the repair for each failing check.
//!
//! This module is a pure model. It never touches the registry, PowerShell or
//! the network. Detection goes through [`SystemProbe`], so tests can mock it,
//! and the Windows implementation lives in the Tauri crate. Nothing here
//! changes the system. Applying a [`FixPlan`] is a separate step that the UI
//! must confirm first.

use serde::{Deserialize, Serialize};

/// Official Microsoft link for the VC++ 2015-2022 x64 redistributable.
pub const VC_REDIST_X64_URL: &str = "https://aka.ms/vs/17/release/vc_redist.x64.exe";
/// Microsoft Store search for Gaming Services. A search URI avoids hard-coding a product ID.
pub const STORE_GAMING_SERVICES_URI: &str =
    "ms-windowsstore://search/?query=Microsoft%20Gaming%20Services";
/// Microsoft Store search for GameInput.
pub const STORE_GAMEINPUT_URI: &str = "ms-windowsstore://search/?query=Microsoft%20GameInput";
/// WebView2 evergreen runtime download page (opened in the browser, not run).
pub const WEBVIEW2_URL: &str = "https://developer.microsoft.com/microsoft-edge/webview2/";
/// Settings page for the Developer Mode toggle.
pub const DEVELOPER_SETTINGS_URI: &str = "ms-settings:developers";

/// Appx package names used for detection.
pub const PKG_GAMING_SERVICES: &str = "Microsoft.GamingServices";
pub const PKG_GAMEINPUT: &str = "Microsoft.GameInput";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckId {
    VcRuntime,
    GamingServices,
    GameInput,
    WebView2,
    DeveloperMode,
    Elevation,
    DefenderExclusions,
}

impl CheckId {
    pub const ALL: [CheckId; 7] = [
        CheckId::VcRuntime,
        CheckId::GamingServices,
        CheckId::GameInput,
        CheckId::WebView2,
        CheckId::DeveloperMode,
        CheckId::Elevation,
        CheckId::DefenderExclusions,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckStatus {
    /// Requirement met.
    Ok,
    /// Problem with no automatic repair (the user has to act themselves).
    Warn,
    /// Problem with a repair the user can confirm and apply.
    FixAvailable,
}

/// What a confirmed repair does. The Rust side builds these from the fixed
/// constants above, never from frontend input.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FixAction {
    /// Download the official VC++ redistributable and run it silently (elevated).
    InstallVcRuntime { url: String },
    /// Open a Microsoft Store URI (`ms-windowsstore:`).
    OpenStore { uri: String },
    /// Open an https page in the browser.
    OpenUrl { url: String },
    /// Open a Windows Settings page (`ms-settings:`).
    OpenSettings { uri: String },
    /// Add Microsoft Defender path exclusions (elevated).
    AddDefenderExclusions { paths: Vec<String> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FixPlan {
    /// Human-readable description, shown in the confirm dialog before anything runs.
    pub description: String,
    pub action: FixAction,
    /// Whether the repair triggers a UAC prompt.
    pub needs_elevation: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckResult {
    pub id: CheckId,
    pub title: String,
    pub status: CheckStatus,
    pub detail: String,
    pub fix: Option<FixPlan>,
}

/// Detection boundary. The Windows implementation lives in `src-tauri`.
pub trait SystemProbe {
    /// VC++ 2015-2022 x64 runtime is installed.
    fn vc_runtime_x64_installed(&self) -> bool;
    /// An appx/MSIX package is registered for the current user.
    fn appx_installed(&self, package_name: &str) -> bool;
    /// WebView2 evergreen runtime is installed (machine or user scope).
    fn webview2_installed(&self) -> bool;
    /// Windows Developer Mode is on (sideloading without a dev license).
    fn developer_mode_enabled(&self) -> bool;
    /// The launcher runs elevated.
    fn is_elevated(&self) -> bool;
    /// Current Defender exclusion paths. `Err` when Defender can't be queried.
    fn defender_exclusion_paths(&self) -> Result<Vec<String>, String>;
}

/// Context the checks need beyond the probe.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DoctorContext {
    /// Folders that hold client DLLs and should be excluded from Defender.
    pub client_dll_dirs: Vec<String>,
}

/// Runs every check against the probe. Pure: same inputs, same output.
pub fn run_checks(probe: &dyn SystemProbe, ctx: &DoctorContext) -> Vec<CheckResult> {
    CheckId::ALL
        .iter()
        .map(|id| check_one(*id, probe, ctx))
        .collect()
}

/// Returns the repair plan for one check, or `None` when there is no
/// automatic repair. This is what the apply step runs, after a fresh probe.
pub fn plan_fix(id: CheckId, probe: &dyn SystemProbe, ctx: &DoctorContext) -> Option<FixPlan> {
    check_one(id, probe, ctx).fix
}

fn check_one(id: CheckId, probe: &dyn SystemProbe, ctx: &DoctorContext) -> CheckResult {
    match id {
        CheckId::VcRuntime => {
            let title = "Visual C++ 2015-2022 runtime (x64)".to_string();
            if probe.vc_runtime_x64_installed() {
                ok(id, title, "Installed")
            } else {
                fix_available(
                    id,
                    title,
                    "Not installed. Minecraft and the launcher's native code need it.",
                    FixPlan {
                        description: "Download the Microsoft VC++ x64 runtime from microsoft.com and install it silently.".into(),
                        action: FixAction::InstallVcRuntime { url: VC_REDIST_X64_URL.into() },
                        needs_elevation: true,
                    },
                )
            }
        }
        CheckId::GamingServices => {
            let title = "Microsoft Gaming Services".to_string();
            if probe.appx_installed(PKG_GAMING_SERVICES) {
                ok(id, title, "Installed")
            } else {
                fix_available(
                    id,
                    title,
                    "Not installed. Store installs of Bedrock need it.",
                    FixPlan {
                        description: "Open the Microsoft Store page for Gaming Services so you can install it.".into(),
                        action: FixAction::OpenStore { uri: STORE_GAMING_SERVICES_URI.into() },
                        needs_elevation: false,
                    },
                )
            }
        }
        CheckId::GameInput => {
            let title = "Microsoft GameInput".to_string();
            if probe.appx_installed(PKG_GAMEINPUT) {
                ok(id, title, "Installed")
            } else {
                fix_available(
                    id,
                    title,
                    "Not installed. Bedrock uses it for input.",
                    FixPlan {
                        description:
                            "Open the Microsoft Store page for GameInput so you can install it."
                                .into(),
                        action: FixAction::OpenStore {
                            uri: STORE_GAMEINPUT_URI.into(),
                        },
                        needs_elevation: false,
                    },
                )
            }
        }
        CheckId::WebView2 => {
            let title = "WebView2 runtime".to_string();
            if probe.webview2_installed() {
                ok(id, title, "Installed")
            } else {
                fix_available(
                    id,
                    title,
                    "Not installed. The launcher UI needs it.",
                    FixPlan {
                        description: "Open the Microsoft WebView2 download page in your browser."
                            .into(),
                        action: FixAction::OpenUrl {
                            url: WEBVIEW2_URL.into(),
                        },
                        needs_elevation: false,
                    },
                )
            }
        }
        CheckId::DeveloperMode => {
            let title = "Windows Developer Mode".to_string();
            if probe.developer_mode_enabled() {
                ok(id, title, "On")
            } else {
                fix_available(
                    id,
                    title,
                    "Off. Required to install Bedrock UWP sideloads.",
                    FixPlan {
                        description: "Open Windows Developer settings. You switch Developer Mode on yourself.".into(),
                        action: FixAction::OpenSettings { uri: DEVELOPER_SETTINGS_URI.into() },
                        needs_elevation: false,
                    },
                )
            }
        }
        CheckId::Elevation => {
            let title = "Administrator rights for DLL injection".to_string();
            if probe.is_elevated() {
                ok(id, title, "Running as administrator")
            } else {
                warn(
                    id,
                    title,
                    "The launcher is not running as administrator. Client DLL injection will fail. Restart the launcher with 'Run as administrator' to fix this. The doctor cannot do it for you.",
                )
            }
        }
        CheckId::DefenderExclusions => {
            let title = "Defender exclusions for client DLLs".to_string();
            if ctx.client_dll_dirs.is_empty() {
                return ok(id, title, "No client folders to check");
            }
            match probe.defender_exclusion_paths() {
                Err(e) => warn(
                    id,
                    title,
                    &format!("Could not read Defender settings ({e}). Check them manually if injection is blocked."),
                ),
                Ok(current) => {
                    let missing: Vec<String> = ctx
                        .client_dll_dirs
                        .iter()
                        .filter(|d| !current.iter().any(|c| same_path(c, d)))
                        .cloned()
                        .collect();
                    if missing.is_empty() {
                        ok(id, title, "All client folders are excluded")
                    } else {
                        let list = missing.join(", ");
                        fix_available(
                            id,
                            title,
                            &format!("Client folders are not excluded from Defender: {list}. Defender may quarantine client DLLs."),
                            FixPlan {
                                description: format!("Add these Defender exclusions (needs administrator approval): {list}"),
                                action: FixAction::AddDefenderExclusions { paths: missing },
                                needs_elevation: true,
                            },
                        )
                    }
                }
            }
        }
    }
}

fn same_path(a: &str, b: &str) -> bool {
    let norm = |s: &str| s.trim().trim_end_matches(['\\', '/']).to_ascii_lowercase();
    norm(a) == norm(b)
}

fn ok(id: CheckId, title: String, detail: &str) -> CheckResult {
    CheckResult {
        id,
        title,
        status: CheckStatus::Ok,
        detail: detail.into(),
        fix: None,
    }
}

fn warn(id: CheckId, title: String, detail: &str) -> CheckResult {
    CheckResult {
        id,
        title,
        status: CheckStatus::Warn,
        detail: detail.into(),
        fix: None,
    }
}

fn fix_available(id: CheckId, title: String, detail: &str, fix: FixPlan) -> CheckResult {
    CheckResult {
        id,
        title,
        status: CheckStatus::FixAvailable,
        detail: detail.into(),
        fix: Some(fix),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct MockProbe {
        vc: bool,
        appx: Vec<String>,
        webview2: bool,
        dev_mode: bool,
        elevated: bool,
        defender: RefCell<Option<Result<Vec<String>, String>>>,
    }

    impl SystemProbe for MockProbe {
        fn vc_runtime_x64_installed(&self) -> bool {
            self.vc
        }
        fn appx_installed(&self, name: &str) -> bool {
            self.appx.iter().any(|p| p == name)
        }
        fn webview2_installed(&self) -> bool {
            self.webview2
        }
        fn developer_mode_enabled(&self) -> bool {
            self.dev_mode
        }
        fn is_elevated(&self) -> bool {
            self.elevated
        }
        fn defender_exclusion_paths(&self) -> Result<Vec<String>, String> {
            self.defender.borrow().clone().unwrap_or(Ok(vec![]))
        }
    }

    fn healthy() -> MockProbe {
        MockProbe {
            vc: true,
            appx: vec![PKG_GAMING_SERVICES.into(), PKG_GAMEINPUT.into()],
            webview2: true,
            dev_mode: true,
            elevated: true,
            defender: RefCell::new(Some(Ok(vec!["C:\\Games\\Clients".into()]))),
        }
    }

    fn ctx() -> DoctorContext {
        DoctorContext {
            client_dll_dirs: vec!["C:\\Games\\Clients".into()],
        }
    }

    fn find(results: &[CheckResult], id: CheckId) -> &CheckResult {
        results.iter().find(|r| r.id == id).unwrap()
    }

    #[test]
    fn healthy_pc_has_no_fixes() {
        let results = run_checks(&healthy(), &ctx());
        assert_eq!(results.len(), CheckId::ALL.len());
        assert!(results.iter().all(|r| r.status == CheckStatus::Ok));
        assert!(results.iter().all(|r| r.fix.is_none()));
    }

    #[test]
    fn missing_vc_runtime_offers_official_install() {
        let mut p = healthy();
        p.vc = false;
        let r = find(&run_checks(&p, &ctx()), CheckId::VcRuntime).clone();
        assert_eq!(r.status, CheckStatus::FixAvailable);
        let fix = r.fix.unwrap();
        assert!(fix.needs_elevation);
        assert_eq!(
            fix.action,
            FixAction::InstallVcRuntime {
                url: VC_REDIST_X64_URL.into()
            }
        );
    }

    #[test]
    fn missing_store_packages_open_store_without_elevation() {
        let mut p = healthy();
        p.appx.clear();
        let results = run_checks(&p, &ctx());
        for id in [CheckId::GamingServices, CheckId::GameInput] {
            let fix = find(&results, id).fix.clone().unwrap();
            assert!(!fix.needs_elevation);
            assert!(matches!(fix.action, FixAction::OpenStore { .. }));
        }
    }

    #[test]
    fn webview2_missing_opens_download_page() {
        let mut p = healthy();
        p.webview2 = false;
        let fix = find(&run_checks(&p, &ctx()), CheckId::WebView2)
            .fix
            .clone()
            .unwrap();
        assert_eq!(
            fix.action,
            FixAction::OpenUrl {
                url: WEBVIEW2_URL.into()
            }
        );
    }

    #[test]
    fn developer_mode_off_opens_settings_only() {
        let mut p = healthy();
        p.dev_mode = false;
        let fix = find(&run_checks(&p, &ctx()), CheckId::DeveloperMode)
            .fix
            .clone()
            .unwrap();
        assert_eq!(
            fix.action,
            FixAction::OpenSettings {
                uri: DEVELOPER_SETTINGS_URI.into()
            }
        );
        assert!(!fix.needs_elevation);
    }

    #[test]
    fn not_elevated_is_warn_with_no_automatic_fix() {
        let mut p = healthy();
        p.elevated = false;
        let r = find(&run_checks(&p, &ctx()), CheckId::Elevation).clone();
        assert_eq!(r.status, CheckStatus::Warn);
        assert!(r.fix.is_none());
    }

    #[test]
    fn defender_only_lists_missing_folders() {
        let mut p = healthy();
        *p.defender.borrow_mut() = Some(Ok(vec!["c:\\games\\clients\\".into()]));
        let c = DoctorContext {
            client_dll_dirs: vec!["C:\\Games\\Clients".into(), "C:\\Games\\Other".into()],
        };
        let fix = find(&run_checks(&p, &c), CheckId::DefenderExclusions)
            .fix
            .clone()
            .unwrap();
        assert_eq!(
            fix.action,
            FixAction::AddDefenderExclusions {
                paths: vec!["C:\\Games\\Other".into()]
            }
        );
        assert!(fix.needs_elevation);
    }

    #[test]
    fn defender_query_failure_is_warn_not_fix() {
        let mut p = healthy();
        *p.defender.borrow_mut() = Some(Err("Get-MpPreference unavailable".into()));
        let r = find(&run_checks(&p, &ctx()), CheckId::DefenderExclusions).clone();
        assert_eq!(r.status, CheckStatus::Warn);
        assert!(r.fix.is_none());
    }

    #[test]
    fn plan_fix_matches_check_and_is_none_when_ok() {
        let mut p = healthy();
        p.vc = false;
        assert!(plan_fix(CheckId::VcRuntime, &p, &ctx()).is_some());
        assert!(plan_fix(CheckId::GameInput, &p, &ctx()).is_none());
    }

    #[test]
    fn check_ids_round_trip_as_snake_case() {
        let json = serde_json::to_string(&CheckId::DefenderExclusions).unwrap();
        assert_eq!(json, "\"defender_exclusions\"");
        let back: CheckId = serde_json::from_str("\"vc_runtime\"").unwrap();
        assert_eq!(back, CheckId::VcRuntime);
    }
}
