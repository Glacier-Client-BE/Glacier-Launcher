# Glacier Launcher 2.1: master plan

Written 2026-12-23. Work happens on the local branch `update/2.1`.

**Goal:** a launcher that works on a clean PC first time, never loses data, looks finished on every screen, and covers
Bedrock, Java and Horizon better than any of the eight competitors does its own half.

## 0. Progress

**Phase 1 done (2026-12-23), on the local branch `update/2.1`.** Both copies are merged. Rust compiles, lint is clean, all Rust
tests pass, and the UI has 0 type errors.

Reachability baseline at 1280×800 and 720×480 (`scripts/reachability.mjs`): Java 22 of 23, Bedrock 19 of 24, Horizon 11 of 14.
At 720×480 the script itself reached 21 in Java: it missed "Import from another launcher" twice, which opens fine when clicked by hand.
The script needs that fixed before it can serve as a pass/fail gate in Phase 3.
Still unreachable: Pack tools (Bedrock, Java), Profile, Play stats and Logs (Bedrock, Horizon), LeviLamina mods (Bedrock).
A pass here means "reachable by some visible route", not "easy to find": the other rows of section 3b still stand.

Fixed along the way:
- Home's **More menu was cut off and unusable in every edition**; so was the client picker beside it.
- Bedrock's "MC Versions" tab and link opened client versions instead of game versions.
- The "follow Windows" theme only worked while Theme Studio was open.
- The doctor ran its administrator script from a temp file another program could swap, did not check the signature of the runtime
  it installs, offered to exclude the whole launcher folder from Defender, and reported GameInput as missing when it was installed.

- The version is now 2.1.0. At 2.0.0, a release build of this branch would have replaced itself with the published 2.0.1.

Not proven yet:
- No game was launched after the merge, although the Java and Bedrock launch, playtime, tray and injection-delay code changed.
- The doctor's administrator repair was rewritten but never run.
- Client update checks showed "Couldn't check": GitHub's hourly limit was used up during testing. Recheck in Phase 3.

Left out of the merge because the redesign replaces them (all recoverable from commit `19794c4`): the old Home widgets, the flat
front/back skin preview, and virtual scrolling in Java mods and screenshots. `VirtualList.svelte` is kept for Phase 6, unused for now.

Found in the screen pass, to be scheduled:
- **Phase 3:** Settings › Java shows only Horizon options while Bedrock is selected. Utilities › System shows a developer note
  instead of the graphics card.
- **Phase 4:** the search box overlaps its icon; "All panels" cards cut their titles short; the doctor is cramped inside "Get started".

**Phase 2 (2026-12-23), same branch.**

| # | Now |
|---|---|
| S1 | Modpacks with an unsafe path or a plain-http address are refused whole; overrides go through one checked function. Files from Modrinth and CurseForge are checked against their published SHA-512/SHA-1. File names from the network are checked before use |
| S2 | Support bundles use an allowlist: switches, numbers and a few named texts. Settings exports and saved profiles hold no account data |
| S3 | The window sends only changed keys and the backend merges them under one lock. There is no command left that can overwrite all settings. A corrupt file is replaced by the last good copy |
| S4 | Stop only stops the game its console shows |
| S5 | Updates need GitHub's SHA-256, checked after the download and again before running. The window can no longer name a file to run. An installer that is already there is reused. **Still open:** a signature, which needs your private key |
| S6 | Sign-out clears the refresh tokens. Reset and import keep accounts, keys and servers, and can be undone. Refreshed tokens also reach the saved-accounts list |
| S7 | Everything Windows could refuse is checked before the installed game is removed, worlds are backed up first, Preview stays when the release is switched, and a build Glacier had registered is put back on failure. **Not tested on a real install** |

**Speed.** Measured with `scripts/bench.mjs` on the optimised build, same Celeron N5100, before and after:

| | Before | After |
|---|---|---|
| Opening a screen from Home, same conditions | 50-1,737 ms, freezes of 1.3 s and 1.0 s (2 s each when cold) | 45-92 ms, no freeze |
| First hover over the Home character | - | one hitch of about 0.4 s: the 3D cost moved here |
| Start until the window exists, 3 runs in turns | 2,310 / 913 / 989 ms | 1,823 / 860 / 881 ms |
| "Is Minecraft installed?" (Home, every Bedrock launch) | 1,228-2,125 ms through PowerShell | 8 ms from the registry |
| Backend calls to open Bedrock Instances | 832 | 5 |
| Dragging a slider 50 steps (UI test) | 50 full settings writes | 2 |
| System check | 4.5 s | 1.8 s |

Also fixed: every visit to Home contacted Discord, and every update check bypassed its own cache and used up GitHub's hourly limit.
Rule from now on: measure the optimised build. The developer build runs with optimisation switched off.

**Not tested for real:** downloading and running a launcher update (S5), Bedrock version switching (S7). The support bundle was checked with real settings but without game logs; removing tokens from logs is covered by unit tests only.

Left for later: tokens are still readable in `settings.json`; encrypting them with Windows' own key store fits Phase 6. Settings files exported before Phase 2 (`Glacier Launcher/exports`) still hold tokens; deleting them is the user's decision. The reachability script sometimes misses "Import from another launcher", which works by hand; fix that before Phase 3 uses it as a gate.

**Phase 3 (2026-12-23), same branch.** Not pushed.

| # | Now |
|---|---|
| B1 | Java is chosen in one place. A wrong version is never used; the right one is downloaded (40-60 MB runtime instead of the 107-205 MB kit), checked by SHA-256 and only then put in place. A real Java 8 download was tested. Stop cancels it |
| B2 | Discord presence follows its switch, starts with the launcher, waits for Discord to open, names the client from its file, and returns to the other game when one of two closes. Covers Bedrock, Java, Horizon and Lunar started directly. Turning it on no longer fails when Discord is closed |
| B3 | The LeviLamina catalog works again (133 client mods). LeviLamina itself was downloading its **debug** build; fixed. **See the open question below** |
| B4 | Done in Phase 2 |
| B5 | Builds we cannot unpack show the reason and are hidden by default |
| B6 | Joining a server uses Quick Play on Minecraft 1.20 and newer, the old arguments before that. Worlds are supported by the backend, but no button uses it yet |
| B7 | Each Horizon build names its own Minecraft version, used everywhere. Sounds are added (about 380 MB, once per build) |
| B8 | Horizon servers: no reload loop, errors stay, settings are saved only to the server they were loaded from |
| B9 | Home shows the notes of the version that runs, or calls them "Latest release" |
| B10 | Only the newest mod search may show results. Half-finished Java installs count as missing and are repaired at launch. Fabric and Quilt libraries are downloaded |
| B11 | Three switches that did nothing are removed: "Store game files in .minecraft", "Show recently launched", "Clear recent history" |
| B12 | Needs you (section 7) |
| New | **Installing or updating a mod ignored the instance's Minecraft version** (Modrinth and CurseForge), also in the automatic update before each launch. Every route now takes only files that fit the version and loader, dependencies included |
| New | Stop could close another Java game than the one shown, or a Java game while Bedrock was shown |

Navigation (3b): Java has one strip (Browse, Installed, Modpacks, Tweaks) and an always visible section list; the account button opens Profile;
Home > More holds Pack tools, Profile, Play stats and Logs; Versions and Mods are buttons on the client cards; Java has its own server list;
modpack filters open on narrow windows; Ctrl+1 to 5 and Ctrl+Tab work, dead shortcuts are gone; the rail lights up for every screen.
Also: Utilities shows the graphics card, its Developer Mode button works, and Settings > Java is there in every edition.

Reachability gate: Bedrock 24/24, Java 23/23, Horizon 14/14, at 1280x800 and 720x480. The script used to miss screens that opened late; that is fixed.
Discord was tested against a stand-in for its local connection: it connects by itself, shows the card and follows the switch.

**Open question, LeviLamina (Phase 5):** the client itself may not work in the game, not only its mods. Its package needs PreLoader and a
patched game file, and the launcher only unpacks LeviLamina. PreLoader's source is not public, so this needs a test in the real game. Both
screens say "Experimental" until then.

**Tested for real, in temporary folders:** a Java 8 download that runs, all libraries of a Fabric 1.21.11 version, mod and dependency choice on
Modrinth, and Horizon's sound step (4,962 files, 377 MB).

**Not tested for real: no game has been started in any phase**, although the launch code changed in all three. Also untested: joining a server,
installing a LeviLamina mod, and the real Discord app (it was not running here).

**After Phase 3 you started all three games from the launcher, and all three ran.**

**Phase 4 (2026-12-23), same branch.** Not pushed.

Design: nine new boards on the *Glacier Launcher Revamp* canvas, on their own page "2.1". The older boards are untouched.

| Board | State |
|---|---|
| Home, Mods browser, Skins, Servers, System check | Built |
| Crash fix, Repair, Storage, Discord settings | Designed only. They need backend work, so they are built in Phase 5 |

Shared causes, fixed once instead of per screen:
- **Faint text:** one late rule set the body text colour to a darker grey than the captions. Contrast on a card went from about 3:1 to 8:1 or better.
- **Navy header:** the wallpaper showed through on every screen. It now belongs to Home only.
- **Blue leftovers in other themes:** hover, pressed, link and accent text colours follow the accent now. Red, green and orange each have a text shade that stays readable, also in the light theme.
- One slim scrollbar and one header button size everywhere.
- The Home character was hidden on purpose in low windows, for a layout that no longer exists.

Found while looking for the causes of blank pictures and buttons:
- **Skins were blank and previewed as Steve** because the backend still gave out addresses of the old Windows app.
- **Two of the system check's repairs never worked:** they opened a Store link type that Windows does not have.
- **The Store buttons under Bedrock versions were switched off for good.** They now open Minecraft's page in the Store app.
- Tweak pictures were requested all at once, so the site dropped most of them. They come four at a time now.
- "Clear finished" also threw away downloads that were still waiting.
- CurseForge search ignored the instance; it now lists only mods for its version and loader, like Modrinth.

Merged or moved: "Browse Mods" is gone, its filters live in Mods > Browse. System check has its own screen (Home > More, Utilities, search) and Home names missing parts from the last check without running one.

Every row of section 3 is done, except: card heights on Clients still vary with the text.

Checked: 597 Rust tests, lint, UI types and tests; text contrast of every screen in Forest, Dark and Light at 1280x800; sideways overflow at
1280x800 (Forest) and 720x480 (Light); reachability Bedrock 25/25, Java 23/23, Horizon 15/15 at both sizes.
Known: a custom theme with a light background built on a dark preset still has weak contrast on accent buttons and green or orange text.
Not checked: Logs at 720x480 after its last change, the Store pages were not opened, a CurseForge search needs your API key, and wearing a skin was not tried.

**Phase 5 (2026-12-24), same branch.** Not pushed.

| Part | Now |
|---|---|
| Crash fix | A Java game that ends by itself with an error is explained from its own output, also when no crash report exists (Fabric's "incompatible mods"). A mod is blamed only when the log names it. Fixes: install the version that fits, install a missing mod, download a damaged one again, turn it off, more memory, automatic Java. The old state is kept and can be undone on the instance page. A Stop never counts as a crash |
| Repair | Instance page > Check files. Every game, library, sound and loader file is compared with its published hash; only damaged ones are downloaded. Files only a Forge installer can make are reported |
| Storage | Settings > Storage: what uses space, safe clean-up, unused versions to the Recycle Bin. `exports` is never offered |
| Discord 2.0 | Settings > Discord: three privacy levels, separate switches for version, server, time and the "Get Glacier" button, own text, preview made by the code that sends it. Server names are off by default |
| Injection | Waits until Bedrock says its menu is loaded (a lock file it deletes), then your own delay. The window decides when there is no such sign |
| Client warning | Flarial and LeviLamina publish which Minecraft they work with; launching with another version asks first. OderSo and Latite publish nothing, so nothing is claimed |
| Playtime | Bedrock, Horizon and Lunar sessions are recorded too |
| Links and files | "Open with > Glacier Launcher" for .mcpack, .mcworld, .mcaddon, .mctemplate, .mrpack (never the default app). `glacier://install/modrinth/<project>` opens the project page. Shortcuts for Java and Bedrock instances. Everything asks before it acts |
| Bedrock | Copy worlds and packs between instances, duplicate an instance, delete many packs, three video presets |
| Java | Resource packs, shaders and datapacks install from the mods browser. Mods made for another version are marked. Memory is recommended, never changed by itself |
| LeviLamina | Choose a version (an older one stays), import a mod from a file |
| Other | Deleted worlds, instances, packs, mods, skins, screenshots and backups go to the Recycle Bin. Command line: `doctor`, `world export`, `backup --bedrock`, `help`. PNGs can be dropped on Skins, .mrpack and .zip on the window. Horizon: "Check a Java mod" |

Bugs found on the way and fixed:
- **Playing with Latite or LeviLamina selected started plain Minecraft.** Home knew neither the Latite file nor the name the Clients page saves.
- **Switching Bedrock instances ignored packs** when they lie under another account folder than the worlds, as on this PC.
- **Packs that are .mcpack files were not listed**; only unpacked folders were.
- The Bedrock quick settings used wrong keys: the FPS limit and render distance would not have worked.
- Downloads stopped after five minutes per try, too short for a game version on a slow line.
- `glacier://play/...` and the `play` command only opened the window.
- Downloaded Java, shaders and custom clients did not follow a moved data folder.
- Sharing a log with non-English letters could crash the launcher's log cleaner.
- Switches that are off were nearly invisible on dark cards.

Not built, with the reason:
- **MSIXVC installs.** Windows can install these packages itself, but that replaces the Minecraft on this PC, so it can't be tried without your OK and a backup. Until then those versions stay hidden.
- **Signed Horizon list.** Horizon publishes no signature for its list; the files in it are already checked.
- **"Fastest address" for Bedrock.** Built and tested, but today only MSIXVC versions have more than one address.

Checked: 685 Rust tests, lint, UI types and tests; a real repair of a library in a temporary folder; the real Recycle Bin; the new pages and dialogs at
1280x800 and 720x480 in Forest, and in Light. Reachability: Java 23/23 and Horizon 15/15 at both sizes, Bedrock 24/25: the script misses Credits
there, which opens by hand (Settings > About > View).

**Not tested for real: no game was started in this phase.** That covers crash detection on a real crash, the menu signal with a real client, playtime, Discord with the real app, LeviLamina in the game, switching or duplicating real Bedrock instances, "Open with" (needs the installer to run) and installing a shader in the game.

### Glacier Games: done, 2026-12-25

A fourth side next to Bedrock, Java and Horizon, for games by Glacier Productions. Contract: `docs/LAUNCHER_PLAN.md` in the game's repository.

- **Where:** the grid (Lost in the Forest, More games coming soon) opens the game's page. Versions, Mods, Texture packs and Saves and settings are in the rail.
- **How:** `crates/gl-games` (no UI) and `src-tauri/src/commands/games.rs`. A new game is an entry in `crates/gl-games/assets/catalog.json` plus its pictures in `frontend/public/games/<id>/`. No code asks for a game's id.
- **Checked in the running app with a stand-in game:** install by zip, folder and drop, update, go back, check files, uninstall, play, stop, crash, backup and restore, settings, packs (import, order, variant, editor), mods (import, order, remove), unsafe zips, 1280x800, 720x480, Light, music. All 8 screens reachable. The turning panorama costs about 25% of one core here, none when it stands still.
- **Fixed on the way for every side:** dropdown arrows, slider tracks and the "All panels" title in Light, and Horizon playtime counted twice after Stop in the footer. All panels stayed on top of a page chosen in the rail. Without a Microsoft account no button led to Statistics.
- **Not checked:** a real Lost in the Forest build, a real download, the Discord card.
- **Needs the game:** `--info` has to print `mod_api` and `pack_format`; the launcher runs it only when both words are in the program. Until the game reads packs and mods, the launcher keeps them and says so.
- **Needs you:** a public place for the downloads. The game's repository is private, and a launcher must not carry a token.

### Phase 6: 2026-12-25, same branch, not pushed

- **Languages:** the whole interface in all ten. Screens keep plain English text; `frontend/i18n-plugin.mjs` wraps it when the app is built and `frontend/src/lib/i18n/<language>.json` holds the translations (2,099 texts). `node scripts/i18n.mjs` lists what is missing after a text changed; a missing one shows in English. Still English: error messages from the backend, release notes, descriptions from Modrinth and CurseForge. Written by Claude, not read by native speakers.
- **Modpacks:** an instance from a modpack offers the newer version. Everything is downloaded and checked first, then swapped, and undone if that fails. Own mods and worlds stay.
- **Tokens** in `settings.json` are encrypted by Windows for this user. Existing files are converted on the first start. An older launcher then asks for a new sign-in.
- **Dialogs** keep the keyboard focus inside and give it back. Resetting the skin asks first.
- **Glacier Games:** mods with scripts show their rights and start switched off; packs use `ui/more.css`, as the game now wants it.
- **Clean-up:** 24 backend commands without a caller removed. Signed out, the home card has no empty column any more.
- **Measured:** 400 mods show in under a second and scroll smoothly, so no list needed more work.
- **Left out:** an account per Java instance (the launch ignores the choice so far), editing a sync pack, undoing a sync conflict choice.

## 1. Where things stand (before Phase 1)

There are two diverged copies of the launcher, and neither is complete:

| Copy | Has | Lacks |
|---|---|---|
| `rust-tauri-cutover` (main checkout) | The UI revamp from the design canvas, Horizon, pack tools, uncommitted skin/cape work | Everything in the row below |
| `integration` worktree | Tier 0-1, committed: system doctor, backup retention, mod/client update checks, safe instance switching, virtual lists, thumbnails. Tier 2-4, **uncommitted**: CLI, crash-fix buttons, LeviLamina enable/disable, download history, playtime, tray recents, world mirroring, system theme, home widgets | The UI revamp. Its `App.svelte` is the old one |

- The 21 other plan/agent worktrees hold nothing important that `integration` lacks (92-100% of their added lines are there; the rest looks like reworded lines).
- **Tier 2-4 code is unverified.** Nothing shows it was compiled. The CLI's `doctor` and `world export` only print "unsupported", and the FPS-cap key name is marked as a guess.
- Every finding below was checked against `integration`. Work it already contains is not scheduled again.

## 2. What is broken

Evidence: **R** = reproduced in the running app, **C** = confirmed in source by me, **A** = reported by an audit agent, to be confirmed before fixing.

### Security and data loss
| # | Problem | Ev. |
|---|---|---|
| S1 | A malicious modpack can write files anywhere (for example the Startup folder). Pack paths are joined unchecked at three places in `commands/modpack.rs`; Modrinth hashes are skipped too | C |
| S2 | "Support bundle" zip contains live account tokens. Only two are removed; Java, Discord refresh, multi-account tokens and API keys stay | C |
| S3 | The UI saves the whole settings object, so an old or partial copy overwrites newer data. This is how settings were wiped before; it can also undo a Discord login | C |
| S4 | Stopping a Java game also force-kills a running Bedrock game | C |
| S5 | Launcher self-update runs the downloaded installer with no hash or signature check | A |
| S6 | Sign-out keeps refresh tokens; "reset settings" drops the accounts it says it keeps; a wiped settings file becomes the newest backup | A |
| S7 | Switching Bedrock version removes the installed game before the new one is registered, so a failure leaves no game | A |

### Core features that do not work
| # | Problem | Ev. |
|---|---|---|
| B1 | **Java Play never downloads Java.** It looks in a different folder from the loader installer, then takes any Java on the PC, even the wrong version | C |
| B2 | **Discord presence never starts by itself.** The setting is on by default but nothing starts it; it needs switching off and on each session. Vanilla can show as "Using Latite". Horizon, Lunar and Badlion show nothing | C / A |
| B3 | **LeviLamina mods list is dead.** The registry address returns 404. The live one (`levimc.org/api/v5`, 269 projects) uses a different format, so the parser needs rewriting | R |
| B4 | **Home says "Not installed" while Minecraft is installed.** The footer starts at "not installed" and the PowerShell lookup takes about 2.1 s every visit | R |
| B5 | Bedrock GDK builds listed only in the community DB are a format we cannot unpack. Today they fail after a ~1 GB download; `integration` refuses them, but still lists them | A |
| B6 | Joining a server or world uses the old `--server` argument. `quick_play` is stored but never passed to the game | C / A |
| B7 | Horizon is hardcoded to 26.3. Upstream's main branch is on 26.4.1, so an upcoming nightly will probably break us. Our prepare step also skips sounds, so games may be silent | C / A |
| B8 | Horizon Servers: likely endless reload loop on Settings/Backups, errors erased as soon as they appear, and one server's settings can be saved onto another | A |
| B9 | "What's new in v2.0.0" lists v2.0.1 changes that are not installed | R |
| B10 | Mod search: a slow old search can replace newer results. An interrupted Java install is treated as complete | A |
| B11 | Settings with no effect: "Store game files in .minecraft", and "Show recently launched" (the revamp dropped it) | A |
| B12 | Glacier Client card and changelog: `cdn.glacierclient.xyz/versions.json` returns 404 | R |

## 3. What looks wrong, screen by screen

I captured 42 views at 1280×800 and 12 at the 720×480 minimum. No console errors, off-screen buttons or broken images were detected, but looking at them shows:

| Screen | Defects |
|---|---|
| All screens | Header stays navy when the theme is not blue. Dim text is too faint. Header button sizes vary. Wrong rail icon lights up for News, Tweaks, Launchers and Import |
| Home | Bottom third empty; worlds list has no card; "39 weeks ago" is cut off; the skin sometimes does not draw at minimum size |
| Clients | Subtitles cut mid-word; card heights waste space |
| Bedrock instances | A blank black box beside "Current version" |
| Bedrock versions | The Store "Release" button is blank: dark text on dark |
| Browse Mods | White system scrollbar, a third of the width unused, and it duplicates Mods › Browse. Merge into one |
| Modpacks | Every icon is a placeholder |
| Skin Library | Tiles overlap and overflow the card, thumbnails are blank, and a selected skin previews as Steve |
| Servers | Repeats the Worlds screen above the servers; blank menu buttons |
| Screenshots | Grid touches the divider; titles are raw file IDs |
| Utilities | V-Sync appears twice; menu icons differ from Backups/Photos, which share the same menu |
| Java versions | Mixed text sizes in Details; "1 versions" |
| Java backups | "Worlds ()" with no number |
| Horizon versions | Patch notes overflow; the available row is cramped |
| Horizon instances | "Create instance" is squashed flat |
| Horizon servers | Tailscale row has lost its padding |
| Import | Says "a custom folder below", but there is none below |
| Logs | Uses a different font; starts with an empty pane instead of the newest log |

**Not seen yet:** Settings pages other than General, Theme Studio, a filled instance page, a filled level.dat editor, dialogs, onboarding, the console window, and the Java and Horizon homes. The first screen pass in Phase 1 covers them.

## 3b. Every screen must be reachable

**Rule:** in every edition where a screen makes sense, it can be opened with visible buttons in at most three clicks from
Home, at 1280×800 and at 720×480. Search and "All panels" are extras and do not count.

I traced all 43 views in the redesigned UI. Every one has code that shows it, and none is completely orphaned.
These break the rule:

| Screen | Today | Fix |
|---|---|---|
| **Java: Installed mods, Modpacks** | The tabs exist, but `revamp.css:2159` hides them. Installed mods are left behind a "Sections" dropdown | One header strip: Browse, Installed, Modpacks, Tweaks |
| **Java: Loaders, Assets, Datapacks** | Same dropdown only, while browsing | Always-visible section list |
| **Pack tools** | Search / All panels only | Add to Mods & content in Bedrock and Java |
| **Profile** (Bedrock, Horizon) | Search / All panels only; the account button in the header does nothing | Account button opens Profile in every edition |
| **Play stats, Logs** (Bedrock, Horizon) | Only inside Profile, so also hidden | Add to Home › More; Logs also in Utilities |
| **LeviLamina mods** | In a "..." menu that appears only after LeviLamina is downloaded | Button on the LeviLamina card; before download the page explains what to install |
| **Client versions** (Latite, OderSo) | Only in a "..." menu | "Versions" button on the card |
| **Sync packs, Import, Browse mods** | Under "Import" on Java Instances; Sync and Import are missing from search | Sync packs moves to Mods & content; Import stays; both added to search |
| **Modpack filters** | Disappear below 900 px | Filter button that opens them |
| **Servers** (Java) | Java home's "See all" opens the Bedrock server screen | Java server list, using the same screen with Java data |

Also:
- **Shortcuts:** search advertises Ctrl+5 for Servers, but the app ignores it, along with Ctrl+3, Ctrl+4, Ctrl+Tab and several Ctrl+Shift ones. Each gets connected or removed.
- **Rail highlight:** every screen lights up the rail item it belongs to.
- **Screens that need context** (instance page, level.dat editor) keep opening from their instance or world, and show a way back if opened without one.
- **New screens** (Doctor, Repair, Storage, Discord settings) get their visible entry on the design board before they are built.

**Permanent check:** a script starts at Home in each edition, clicks only visible navigation, and fails if any view is not reached
in three clicks or has no way back. It runs at both window sizes, at the end of every phase. A second test in CI fails when a view is added without a navigation entry.

## 3c. Backend work that has no button yet

The merge brought in features whose backend is done but which nothing in the UI calls. Each gets a control in Phase 3 or 5, or is deleted:
bulk pack delete, world mirroring between Bedrock instances, Bedrock quick settings (its FPS key is unverified),
"keep running in the tray while playing", CLI `doctor` and `world export` (still answer "unsupported").

## 4. New features, taken from the competition

Ideas only. All eight projects are GPL, LGPL or custom-licensed and Glacier has no licence, so **no code is copied**.

| Feature | Idea from | Value |
|---|---|---|
| **Discord presence 2.0**: client, version, server or world; elapsed time that survives view changes; correct when two games run; "Get Glacier" button; privacy levels (full, game only, off); optional custom text | NoRisk, Jiayi | High |
| **One-click crash fix with undo**, finishing `integration`'s version: disable the mod, change its version, raise memory, switch Java | NoRisk | High |
| **Repair instance**: check every file, download again only what is damaged | NoRisk | High |
| **Client compatibility warning** before injecting into an unsupported Minecraft version (the table exists but is empty) | Flarial | High |
| **Better injection readiness**: wait for the game's own loading signal, not only its window | Flarial | High |
| **Bedrock playtime** in Stats and Home (today only Java counts) | CopperGolem | Medium |
| **Install links and file types**: `glacier://install/...`, double-click `.mcpack`, `.mcworld`, `.mcaddon`, `.mrpack` | LeviLauncher | Medium |
| **Copy worlds and packs between instances**, duplicate a Bedrock instance | LeviLauncher | Medium |
| **LeviLamina versions**: choose a version, import a local mod | LeviLauncher | Medium |
| **Desktop shortcut for any instance** (today Horizon only) | LeviLauncher | Medium |
| **Storage manager**: what uses space, safe cleanup | CopperGolem | Medium |
| **Recycle Bin deletes** instead of permanent ones | NoRisk | Medium |
| **Smart Java memory/GC defaults** by version, RAM and loader | NoRisk | Medium |
| **Download mirrors**: try all addresses, use the fastest, resume, verify | Flarial, Levi | Medium |
| **Horizon**: moved data folders, signed registry list, "does this Java mod work?" check | Horizon | Medium |
| **CLI finished**: `play`, `doctor`, `backup`, `world export` | LeviLauncher | Medium |
| **MSIXVC installs**, so every listed Bedrock version installs. Research spike first | Flarial, Levi | High, risky |

Left out on purpose: friends/chat (needs a server you would run and moderate), game clips, temporary profiles, native `preload-native` mods.

## 5. Phases

Each phase ends with one build, the tests, a full screen pass, the reachability check (must pass from Phase 3 on) and one commit. No phase starts on a red gate.

### Phase 1: one codebase
1. Snapshot-commit `integration` as it is, including new files, without `graphify-out` noise. Commit the skin/cape work separately.
2. Merge both on this branch. **Backend:** keep both sides. **UI:** the revamp wins, and `integration`'s UI features are re-attached to it. The committed part alone conflicts in 9 files; the uncommitted part adds more.
3. Compile, fix, run all tests; complete the screen pass, including everything not seen yet.

4. Write the reachability script from section 3b and record its first result.

Gate: `cargo check`, `cargo test`, `svelte-check`, all views open, `settings.json` unchanged by the merge test.

### Phase 2: safe
S1-S7. Order matters: **S3 (settings patches merged by the backend, with a change event) lands first**, because every later screen saves settings.
S1 includes a sweep of every place that unpacks an archive. S2 becomes an allowlist, so future secrets are excluded by default. Each fix gets a test that fails before it.

### Phase 3: works
B1-B11 and every row of section 3b, starting with the hidden Java mods tabs, B1 (Java), B4 (Home), B2 (Discord), B3 (LeviLamina) and B7 (Horizon, time-sensitive).
For B5, builds we cannot install are hidden or labelled until the MSIXVC spike succeeds.

### Phase 4: looks finished
1. **Claude Design first**, on your existing *Glacier Launcher Revamp* canvas. New boards: System doctor, Crash fix, Repair, Storage manager, Discord settings with live preview, merged Mods browser. Revised boards: Home, Skin Library, Servers.
2. Then code: shared causes first (header, contrast, scrollbars, rail, empty states), then the table in section 3.
3. Rules: transform/opacity motion only (Celeron N5100), your colours stay, everything works at 720×480.

### Phase 5: most complete
Start with the four boards that are designed but not built (crash fix, repair, storage, Discord settings).
Also from Phase 4: install resource packs and shaders straight from the mods browser (no command exists yet), tell the user when an installed
mod is made for another Minecraft version, and accept a dropped PNG on the Skins screen.
Done, see section 0. Section 4 in value order. Discord 2.0, crash fix, repair, compatibility warning and injection readiness come first; the MSIXVC spike runs last and is dropped if unsafe.

### Phase 6: release 2.1.0
- Translate hardcoded English (Horizon, console, mod browser, dialogs) into all 10 languages.
- Keyboard focus in dialogs, confirmation on destructive actions.
- Long lists virtualised, start-up measured on this laptop.
- Unused code removed: 37 backend commands are never called by the UI, so each is wired up or deleted.
- Clean-profile test: first run, install, play, crash, update, uninstall.

## 6. Who does what

| Model | Work |
|---|---|
| **Opus (me)** | The merge, settings contract, security fixes, Discord state design, MSIXVC spike, design boards, reviewing every diff, builds and screen passes |
| **Sonnet** | Most coding: Java runtime, quick play, LeviLamina, Horizon, crash fix, repair, storage, deep links, screen rebuilds |
| **Haiku** | Exact small jobs: plurals, labels, padding, icon swaps, translation keys, dead-file removal |

- Workers get separate files. `App.svelte`, `app.css`, `revamp.css`, `lib.rs`, `i18n.ts` and `settings.ts` have one owner at a time: me.
- At most three workers at once, and only I run cargo: this laptop cannot take parallel builds.
- A worker's "done" counts only after I have read the diff and run the check.

## 7. Needs you (nothing here blocks Phases 1-3)

1. **Glacier Client feed:** what should `cdn.glacierclient.xyz/versions.json` contain, or should the card be hidden?
2. **Update signing key:** signing needs a private key only you hold. Until then I add hash checks.
3. **Discord images:** new artwork for Horizon and clients is uploaded in your Discord developer portal.
4. **Real Bedrock version switching** removes the installed game first, so I will not test it on your install without asking and backing up.
5. **Licence:** the Credits screen says Glacier is open source, but the repository has no licence file.

## 8. Limits of this audit

- Agents read many screens only in part. Not opened by them: Clients, Client Library, Pack Tools, several Horizon wrappers and small components.
- No game was launched and nothing was installed, so launch, injection and install findings come from code.
- Horizon's current launch arguments and newest mod formats were not fully compared.
