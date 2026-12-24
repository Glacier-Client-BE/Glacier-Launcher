//! Reads why a Java game stopped out of its log, and which mod is to blame.
//!
//! A flat list of checks, most certain first. A mod is only blamed when the
//! log says so by id or file: crash reports list every installed mod and the
//! graphics library in their system details, so a plain mention means nothing.

use serde::Serialize;

use crate::mod_analyzer::{ModInfo, ModReport};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    OutOfMemory,
    WrongJava,
    /// A mod is made for another Minecraft version.
    WrongGameVersion,
    /// A mod needs another mod.
    MissingMod,
    /// Two mods don't work together, or a mod breaks while starting.
    ModFailed,
    DamagedFile,
    Graphics,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Diagnosis {
    pub cause: Cause,
    pub title: String,
    pub message: String,
    /// File name in the mods folder of the mod to blame.
    pub mod_file: Option<String>,
    pub mod_name: Option<String>,
    /// Id of the mod that has to be installed ([`Cause::MissingMod`]).
    pub needs: Option<String>,
    /// The lines the answer was read from.
    pub evidence: String,
}

impl Diagnosis {
    fn new(cause: Cause, title: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            cause,
            title: title.into(),
            message: message.into(),
            mod_file: None,
            mod_name: None,
            needs: None,
            evidence: String::new(),
        }
    }

    fn blame(mut self, m: &ModInfo) -> Self {
        self.mod_file = Some(m.file_name.clone());
        self.mod_name = Some(m.name.clone());
        self
    }

    fn seen_in(mut self, line: &str) -> Self {
        self.evidence = line.trim().chars().take(400).collect();
        self
    }
}

/// `game` is the instance's Minecraft version.
pub fn diagnose(log: &str, mods: &ModReport, game: &str) -> Diagnosis {
    let log = Log { log, mods, game };
    [
        Log::out_of_memory,
        Log::wrong_java,
        Log::damaged_file,
        Log::loader_refused,
        Log::entrypoint_or_mixin,
        Log::missing_class,
        Log::graphics,
        Log::misfit_without_words,
    ]
    .iter()
    .find_map(|check| check(&log))
    .unwrap_or_else(|| {
        Diagnosis::new(
            Cause::Unknown,
            "The game stopped",
            "The log doesn't say why in a way Glacier knows. Open the log for the details, or share it when you ask for help.",
        )
        .seen_in(log.first_error())
    })
}

struct Log<'a> {
    log: &'a str,
    mods: &'a ModReport,
    game: &'a str,
}

impl Log<'_> {
    fn line_with(&self, needle: &str) -> Option<&str> {
        self.log.lines().find(|l| l.contains(needle))
    }

    fn first_error(&self) -> &str {
        self.log
            .lines()
            .find(|l| {
                l.starts_with("Description:")
                    || l.contains("Exception in thread")
                    || l.contains("/ERROR]")
                    || l.contains("/FATAL]")
            })
            .unwrap_or_default()
    }

    /// The enabled mod with this id. Parts of Fabric API have ids of their
    /// own inside the one jar.
    fn mod_by_id(&self, id: &str) -> Option<&ModInfo> {
        let find = |id: &str| {
            self.mods.mods.iter().find(|m| {
                !m.disabled
                    && (m.mod_id.eq_ignore_ascii_case(id)
                        || m.provides.iter().any(|p| p.eq_ignore_ascii_case(id)))
            })
        };
        find(id).or_else(|| {
            (id.starts_with("fabric-") && id != "fabric-api")
                .then(|| find("fabric-api"))
                .flatten()
        })
    }

    fn out_of_memory(&self) -> Option<Diagnosis> {
        let line = self
            .log
            .lines()
            .find(|l| l.contains("OutOfMemoryError") && !l.contains("native thread"))?;
        Some(
            Diagnosis::new(
                Cause::OutOfMemory,
                "The game ran out of memory",
                "It needed more memory than this instance may use.",
            )
            .seen_in(line),
        )
    }

    fn wrong_java(&self) -> Option<Diagnosis> {
        // Fabric: "Replace 'OpenJDK 64-Bit Server VM' (java) 17 with version 21 or later."
        let line = self.line_with("UnsupportedClassVersionError").or_else(|| {
            self.log
                .lines()
                .find(|l| l.contains("(java)") && l.contains("version"))
        })?;
        let needed = self
            .log
            .split("class file version ")
            .nth(1)
            .and_then(leading_number)
            .and_then(|class| class.checked_sub(44))
            .or_else(|| line.split("version ").nth(1).and_then(leading_number));
        Some(
            Diagnosis::new(
                Cause::WrongJava,
                match needed {
                    Some(major) => format!("The game needs Java {major}"),
                    None => "The game needs another Java".to_string(),
                },
                "The Java chosen for this instance is too old for this version or one of its mods.",
            )
            .seen_in(line),
        )
    }

    fn damaged_file(&self) -> Option<Diagnosis> {
        const SIGNS: [&str; 4] = [
            "zip END header not found",
            "Invalid CEN header",
            "error in opening zip file",
            "zip file is empty",
        ];
        let lines: Vec<&str> = self.log.lines().collect();
        let at = lines
            .iter()
            .position(|l| SIGNS.iter().any(|s| l.contains(s)))?;
        // The file is named on the same line or close to it.
        let near = lines[at.saturating_sub(3)..(at + 6).min(lines.len())].join("\n");
        let damaged = self
            .mods
            .mods
            .iter()
            .find(|m| !m.disabled && near.contains(&m.file_name));
        let d = match damaged {
            Some(m) => Diagnosis::new(
                Cause::DamagedFile,
                format!("{} is damaged", m.name),
                "The file is incomplete, so the game can't open it.",
            )
            .blame(m),
            None => Diagnosis::new(
                Cause::DamagedFile,
                "A game file is damaged",
                "One of the files is incomplete, so the game can't open it.",
            ),
        };
        Some(d.seen_in(lines[at]))
    }

    /// The loader's own list of what doesn't fit, printed before the game runs.
    fn loader_refused(&self) -> Option<Diagnosis> {
        self.log.lines().find_map(|line| {
            self.fabric_line(line)
                .or_else(|| self.forge_line(line))
                .map(|d| d.seen_in(line))
        })
    }

    /// `- Mod 'Fabric API' (fabric-api) 0.165.1 requires version 26.4 of
    /// 'Minecraft' (minecraft), but only the wrong version is present: 1.21.11!`
    fn fabric_line(&self, line: &str) -> Option<Diagnosis> {
        let text = line.trim_start().strip_prefix("- ")?;
        let rest = text.strip_prefix("Mod '")?;
        let (name, rest) = rest.split_once("' (")?;
        let (id, rest) = rest.split_once(") ")?;
        let who = self.mod_by_id(id);
        let blame = |d: Diagnosis| match who {
            Some(m) => d.blame(m),
            None => d,
        };
        if let Some((_, wants)) = rest.split_once(" requires ") {
            let target = in_brackets(wants).or_else(|| {
                wants
                    .split_once(" of ")
                    .map(|(_, t)| t.split([',', ' ']).next().unwrap_or_default().to_string())
            })?;
            if target == "minecraft" {
                return Some(blame(self.wrong_version(name, who)));
            }
            if target == "java" {
                return None;
            }
            return Some(blame(self.needs_mod(
                name,
                &target,
                wants.contains("missing"),
            )));
        }
        rest.contains(" is incompatible with ").then(|| {
            let other = rest
                .split_once("incompatible with ")
                .and_then(|(_, o)| in_quotes(o));
            blame(Diagnosis::new(
                Cause::ModFailed,
                match other {
                    Some(other) => format!("{name} does not work with {other}"),
                    None => format!("{name} does not work with another mod"),
                },
                "Only one of the two can be on at the same time.",
            ))
        })
    }

    /// `Mod ID: 'create', Requested by: 'addon', Expected range: '[0.5,)', Actual version: '[MISSING]'`
    fn forge_line(&self, line: &str) -> Option<Diagnosis> {
        let field = |key: &str| {
            line.split_once(key)
                .and_then(|(_, r)| in_quotes(r))
                .map(str::to_string)
        };
        let target = field("Mod ID: ")?;
        let by = field("Requested by: ")?;
        let who = self.mod_by_id(&by);
        let name = who.map_or(by.as_str(), |m| m.name.as_str());
        let d = if target == "minecraft" {
            self.wrong_version(name, who)
        } else {
            self.needs_mod(name, &target, line.contains("[MISSING]"))
        };
        Some(match who {
            Some(m) => d.blame(m),
            None => d,
        })
    }

    fn wrong_version(&self, name: &str, who: Option<&ModInfo>) -> Diagnosis {
        let made_for = who
            .map(|m| crate::mod_fit::describe(&m.minecraft))
            .filter(|v| !v.is_empty());
        Diagnosis::new(
            Cause::WrongGameVersion,
            format!("{name} stopped the game"),
            match made_for {
                Some(v) => format!(
                    "It is made for Minecraft {v}. This instance runs {}.",
                    self.game
                ),
                None => format!(
                    "It is made for another Minecraft version. This instance runs {}.",
                    self.game
                ),
            },
        )
    }

    fn needs_mod(&self, name: &str, target: &str, missing: bool) -> Diagnosis {
        let mut d = Diagnosis::new(
            Cause::MissingMod,
            format!("{name} stopped the game"),
            if missing {
                format!("It needs the mod \"{target}\", which isn't installed.")
            } else {
                format!("It needs another version of the mod \"{target}\".")
            },
        );
        d.needs = Some(target.to_string());
        d
    }

    fn entrypoint_or_mixin(&self) -> Option<Diagnosis> {
        // The id sits right after these words, up to a quote, space or bracket.
        const SIGNS: [&str; 4] = [
            "due to errors, provided by '",
            "Mixin apply for mod ",
            "Failed to create mod instance. ModID: ",
            "Mod loading has failed for mod ",
        ];
        for line in self.log.lines() {
            for sign in SIGNS {
                let Some((_, after)) = line.split_once(sign) else {
                    continue;
                };
                let id: String = after
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
                    .collect();
                if let Some(m) = self.mod_by_id(&id) {
                    return Some(self.mod_failed(m).seen_in(line));
                }
            }
        }
        // "Mixin apply failed sodium.mixins.json:..." names only the config.
        let line = self
            .line_with("Mixin apply failed ")
            .or_else(|| self.line_with("mixins.json:"))?;
        let config = line
            .split(|c: char| c.is_whitespace() || matches!(c, '[' | '('))
            .find(|w| w.contains(".json"))?;
        let who = config
            .split(['.', '/'])
            .find_map(|part| self.mod_by_id(part.trim_start_matches("mixins")))?;
        Some(self.mod_failed(who).seen_in(line))
    }

    fn mod_failed(&self, m: &ModInfo) -> Diagnosis {
        if crate::mod_fit::fits(&m.minecraft, self.game) == Some(false) {
            return self.wrong_version(&m.name, Some(m)).blame(m);
        }
        Diagnosis::new(
            Cause::ModFailed,
            format!("{} stopped the game", m.name),
            "It broke while the game was starting. Another version of it may work.",
        )
        .blame(m)
    }

    /// A class is missing. Blamed on the mod whose code asked for it, when the
    /// stack trace names one.
    fn missing_class(&self) -> Option<Diagnosis> {
        let line = self
            .line_with("NoClassDefFoundError")
            .or_else(|| self.line_with("ClassNotFoundException"))
            .or_else(|| self.line_with("NoSuchMethodError"))?;
        // Knot marks frames with the jar: "at a.b.C.d(C.java:1) ~[sodium-0.5.jar:?]".
        let who = self
            .log
            .lines()
            .skip_while(|l| *l != line)
            .take(60)
            .filter(|l| l.trim_start().starts_with("at "))
            .find_map(|frame| {
                self.mods.mods.iter().find(|m| {
                    !m.disabled && !m.file_name.is_empty() && frame.contains(&m.file_name)
                })
            })?;
        Some(self.mod_failed(who).seen_in(line))
    }

    fn graphics(&self) -> Option<Diagnosis> {
        const SIGNS: [&str; 8] = [
            "Pixel format not accelerated",
            "GLFW error 65542",
            "GLFW error 65543",
            "does not appear to support OpenGL",
            // The JVM names the driver file it died in on a "# C  [...]" line.
            "# C  [nvoglv",
            "# C  [atio",
            "# C  [ig",
            "# C  [amdvlk",
        ];
        let line = self
            .log
            .lines()
            .find(|l| SIGNS.iter().any(|s| l.contains(s)))?;
        Some(
            Diagnosis::new(
                Cause::Graphics,
                "The graphics driver stopped the game",
                "Install the newest driver from the maker of your graphics card, then start the game again.",
            )
            .seen_in(line),
        )
    }

    /// Nothing in the log helped, but a mod is plainly for another version.
    fn misfit_without_words(&self) -> Option<Diagnosis> {
        let m = self.mods.mods.iter().find(|m| {
            !m.disabled && crate::mod_fit::fits(&m.minecraft, self.game) == Some(false)
        })?;
        let mut d = self.wrong_version(&m.name, Some(m)).blame(m);
        d.title = format!("{} may have stopped the game", m.name);
        Some(d.seen_in(self.first_error()))
    }
}

fn leading_number(text: &str) -> Option<u32> {
    let digits: String = text.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// The text in the first `'...'`.
fn in_quotes(text: &str) -> Option<&str> {
    text.split('\'').nth(1).filter(|t| !t.is_empty())
}

/// The id in `'Minecraft' (minecraft)`.
fn in_brackets(text: &str) -> Option<String> {
    let (_, rest) = text.split_once("' (")?;
    rest.split_once(')').map(|(id, _)| id.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn installed(list: &[(&str, &str, &str, &str)]) -> ModReport {
        ModReport {
            mods: list
                .iter()
                .map(|(file, id, name, wants)| ModInfo {
                    file_name: file.to_string(),
                    mod_id: id.to_string(),
                    name: name.to_string(),
                    minecraft: vec![wants.to_string()],
                    ..Default::default()
                })
                .collect(),
            warnings: vec![],
        }
    }

    fn some_mods() -> ModReport {
        installed(&[
            ("aaa-lib.jar", "aaalib", "AAA Lib", "*"),
            ("fabric-api-0.165.1.jar", "fabric-api", "Fabric API", "26.4"),
            ("sodium-0.6.jar", "sodium", "Sodium", ">=1.21"),
        ])
    }

    /// What every crash report holds, whatever went wrong.
    const DETAILS: &str = "\n-- System Details --\nBackend library: LWJGL version 3.3.3\nBackend API: OpenGL 4.6\nGL debug messages: \nMod List:\n\taaa-lib.jar |AAA Lib\n\tsodium-0.6.jar |Sodium\n";

    #[test]
    fn fabric_says_which_mod_is_for_another_version() {
        let log = "net.fabricmc.loader.impl.FormattedException: Some of your mods are incompatible with the game or each other!\n\
            A potential solution has been determined, this may resolve your problem:\n\
            \t - Replace mod 'Fabric API' (fabric-api) 0.165.1 with any version that is compatible with:\n\
            More details:\n\
            \t - Mod 'Fabric API' (fabric-api) 0.165.1 requires version 26.4 of 'Minecraft' (minecraft), but only the wrong version is present: 1.21.11!";
        let d = diagnose(log, &some_mods(), "1.21.11");
        assert_eq!(d.cause, Cause::WrongGameVersion);
        assert_eq!(d.title, "Fabric API stopped the game");
        assert_eq!(
            d.message,
            "It is made for Minecraft 26.4. This instance runs 1.21.11."
        );
        assert_eq!(d.mod_file.as_deref(), Some("fabric-api-0.165.1.jar"));
    }

    #[test]
    fn a_missing_mod_is_named() {
        let log = "\t - Mod 'Sodium' (sodium) 0.6 requires any version of cloth-config, which is missing!";
        let d = diagnose(log, &some_mods(), "1.21.11");
        assert_eq!(d.cause, Cause::MissingMod);
        assert_eq!(d.needs.as_deref(), Some("cloth-config"));
        assert_eq!(d.mod_file.as_deref(), Some("sodium-0.6.jar"));

        let log = "Missing or unsupported mandatory dependencies:\n\tMod ID: 'geckolib', Requested by: 'sodium', Expected range: '[4.0,)', Actual version: '[MISSING]'";
        let d = diagnose(log, &some_mods(), "1.21.11");
        assert_eq!(d.needs.as_deref(), Some("geckolib"));
        assert_eq!(d.mod_name.as_deref(), Some("Sodium"));
    }

    #[test]
    fn a_failing_mod_is_found_by_entrypoint_mixin_or_stack_trace() {
        for log in [
            "java.lang.RuntimeException: Could not execute entrypoint stage 'client' due to errors, provided by 'sodium'!",
            "MixinApplyError: Mixin apply for mod sodium failed sodium.mixins.json:Foo from mod sodium -> net.minecraft.Foo",
            "Mixin apply failed sodium.mixins.json:MyMixin -> net.minecraft.Foo",
            "java.lang.NoSuchMethodError: 'void a.b()'\n\tat java.base/x.y(Z.java)\n\tat me.sodium.Main.go(Main.java:1) ~[sodium-0.6.jar:?]",
        ] {
            let d = diagnose(&format!("{log}{DETAILS}"), &some_mods(), "1.21.11");
            assert_eq!(d.cause, Cause::ModFailed, "{log}");
            assert_eq!(d.mod_file.as_deref(), Some("sodium-0.6.jar"), "{log}");
        }
    }

    #[test]
    fn a_mod_that_is_only_listed_is_never_blamed() {
        let only_fitting = installed(&[("aaa-lib.jar", "aaalib", "AAA Lib", "*")]);
        let d = diagnose(
            &format!("java.lang.NoClassDefFoundError: a/B\n\tat x.y(Z.java:1){DETAILS}"),
            &only_fitting,
            "1.21.11",
        );
        assert_eq!((d.cause, d.mod_file), (Cause::Unknown, None));
    }

    #[test]
    fn system_details_are_not_a_graphics_problem() {
        let d = diagnose(DETAILS, &ModReport::default(), "1.21");
        assert_eq!(d.cause, Cause::Unknown);
        let d = diagnose(
            "org.lwjgl.LWJGLException: Pixel format not accelerated",
            &ModReport::default(),
            "1.21",
        );
        assert_eq!(d.cause, Cause::Graphics);
    }

    #[test]
    fn damaged_files_memory_and_java() {
        let mods = some_mods();
        let d = diagnose(
            "java.util.zip.ZipException: zip END header not found\n\tat a.b: mods/sodium-0.6.jar é",
            &mods,
            "1.21",
        );
        assert_eq!(d.title, "Sodium is damaged");
        let d = diagnose(
            "Exception: java.lang.OutOfMemoryError: Java heap space",
            &mods,
            "1.21",
        );
        assert_eq!(d.cause, Cause::OutOfMemory);
        let d = diagnose("UnsupportedClassVersionError: x has been compiled (class file version 65.0), up to 61.0", &mods, "1.21");
        assert_eq!(d.title, "The game needs Java 21");
        let d = diagnose(
            " - Replace 'OpenJDK 64-Bit Server VM' (java) 17 with version 21 or later.",
            &mods,
            "1.21",
        );
        assert_eq!(d.title, "The game needs Java 21");
    }

    #[test]
    fn a_silent_crash_points_at_a_mod_for_another_version() {
        let d = diagnose("nothing useful", &some_mods(), "1.21.11");
        assert_eq!(d.title, "Fabric API may have stopped the game");
    }
}
