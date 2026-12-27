//! Tauri's updater plugin as upstream's page uses it (`check`, `downloadAndInstall`), for the
//! releases of this fork: its list (`latest.json`, made by packaging/latest-json.mjs) and its key
//! (`update.pub`) in the place of upstream's. The plugin itself downloads, checks the signature and
//! replaces an AppImage; the packages are given to the distribution's package manager here, through
//! `pkexec`, which asks for the password.

use std::path::Path;
use std::process::{Command, Stdio};

use lazypoe2_platform::log;
use real::{Config, Update, UpdaterExt};
use serde::Serialize;
use tauri::ipc::{Channel, Invoke};
use tauri::plugin::{Plugin, TauriPlugin};
use tauri::{AppHandle, Manager, ResourceId, RunEvent, Webview, Wry};

const PUBLIC_KEY: &str = include_str!("../update.pub");
/// Another list can be built in, to try an update before there is one.
const LIST: &str = match option_env!("LAZYPOE2_UPDATE_LIST") {
    Some(list) => list,
    None => "https://github.com/phillipo6/LazyPoe2/releases/latest/download/latest.json",
};
/// Our own count for a version of upstream's (the 2 of linux-v0.3.46-2), from packaging/package.sh.
/// Not there in a program built by hand.
const RELEASE: Option<&str> = option_env!("LAZYPOE2_RELEASE");

#[derive(Default)]
pub struct Builder;

impl Builder {
    pub fn new() -> Self {
        Self
    }

    pub fn build(self) -> LinuxPlugin {
        LinuxPlugin(real::Builder::new().build())
    }
}

pub struct LinuxPlugin(TauriPlugin<Wry, Config>);

impl Plugin<Wry> for LinuxPlugin {
    fn name(&self) -> &'static str {
        "updater"
    }

    /// Upstream's configuration is for its Windows installers: none of it is used.
    fn initialize(&mut self, app: &AppHandle, _: serde_json::Value) -> Result<(), Box<dyn std::error::Error>> {
        self.0.initialize(app, config())
    }

    fn on_event(&mut self, app: &AppHandle, event: &RunEvent) {
        self.0.on_event(app, event);
    }

    fn extend_api(&mut self, invoke: Invoke<Wry>) -> bool {
        let handler: fn(Invoke<Wry>) -> bool = tauri::generate_handler![check, download_and_install];
        handler(invoke)
    }
}

fn config() -> serde_json::Value {
    serde_json::json!({
        "endpoints": [LIST],
        "pubkey": PUBLIC_KEY.trim(),
        // The list isn't signed: without this, a false one could pass an old release off as new.
        "requireSignedVersion": true,
        "dangerousInsecureTransportProtocol": LIST.starts_with("http://"),
    })
}

/// What the page's `Update` is made from.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Found {
    rid: ResourceId,
    current_version: String,
    version: String,
    date: Option<String>,
    body: Option<String>,
    raw_json: serde_json::Value,
}

#[derive(Clone, Serialize)]
#[serde(tag = "event", content = "data")]
enum Progress {
    #[serde(rename_all = "camelCase")]
    Started {
        content_length: Option<u64>,
    },
    #[serde(rename_all = "camelCase")]
    Progress {
        chunk_length: usize,
    },
    Finished,
}

#[tauri::command]
async fn check(webview: Webview) -> Result<Option<Found>, String> {
    let kind = kind(&webview).await?;
    let release = RELEASE.and_then(|r| r.parse().ok()).ok_or("this program wasn't built for a release")?;
    let update = webview
        .updater_builder()
        .target(kind.target())
        .version_comparator(move |current, listed| {
            let ours = (current.major, current.minor, current.patch, release);
            let v = &listed.version;
            (v.major, v.minor, v.patch, count(v.build.as_str())) > ours
        })
        .build()
        .map_err(text)?
        .check()
        .await
        .map_err(text)?;
    Ok(update.map(|update| Found {
        current_version: update.current_version.clone(),
        version: shown(&update.version),
        date: None,
        body: update.body.clone(),
        raw_json: update.raw_json.clone(),
        rid: webview.resources_table().add(update),
    }))
}

#[tauri::command]
async fn download_and_install(webview: Webview, rid: ResourceId, on_event: Channel<Progress>) -> Result<(), String> {
    let kind = kind(&webview).await?;
    let update = webview.resources_table().get::<Update>(rid).map_err(text)?;
    let mut started = false;
    let bytes = update
        .download(
            |chunk_length, content_length| {
                if !started {
                    started = true;
                    let _ = on_event.send(Progress::Started { content_length });
                }
                let _ = on_event.send(Progress::Progress { chunk_length });
            },
            || {
                let _ = on_event.send(Progress::Finished);
            },
        )
        .await
        .map_err(text)?;
    log::line(format!("update {}: downloaded, its signature is right; installing it ({kind:?})", update.version));
    tauri::async_runtime::spawn_blocking(move || match kind {
        Kind::AppImage => update.install(&bytes).map_err(text),
        package => install(package, &bytes),
    })
    .await
    .map_err(text)?
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// The list writes our count as semver's build metadata: 0.3.46+2.
fn count(build: &str) -> u64 {
    build.parse().unwrap_or(1)
}

/// The version as the page shows it: upstream's for our first release of it, else as in our tags.
fn shown(version: &str) -> String {
    match version.split_once('+') {
        Some((version, "1")) => version.into(),
        Some((version, count)) => format!("{version}-{count}"),
        None => version.into(),
    }
}

/// How this program was installed.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    AppImage,
    Deb,
    Rpm,
    Pacman,
}

impl Kind {
    /// Its name in the list.
    fn target(self) -> &'static str {
        match self {
            Kind::AppImage => "linux-x86_64-appimage",
            Kind::Deb => "linux-x86_64-deb",
            Kind::Rpm => "linux-x86_64-rpm",
            Kind::Pacman => "linux-x86_64-pacman",
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Kind::AppImage => "AppImage",
            Kind::Deb => "deb",
            Kind::Rpm => "rpm",
            Kind::Pacman => "pkg.tar.zst",
        }
    }
}

async fn kind(webview: &Webview) -> Result<Kind, String> {
    if webview.env().appimage.is_some() {
        return Ok(Kind::AppImage);
    }
    tauri::async_runtime::spawn_blocking(|| {
        let program = std::env::current_exe().map_err(text)?;
        packaged(&program).ok_or(format!("{} isn't from one of our packages", program.display()))
    })
    .await
    .map_err(text)?
}

/// The package manager whose package of ours the program is from. In this order: on Debian,
/// `pacman` is a game.
fn packaged(program: &Path) -> Option<Kind> {
    let owner = |command: &str, args: &[&str]| {
        let output = Command::new(command).args(args).arg(program).stdin(Stdio::null()).output().ok()?;
        output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
    };
    if owner("dpkg", &["-S"]).is_some_and(|o| o.starts_with("lazypoe2:")) {
        Some(Kind::Deb)
    } else if owner("rpm", &["-qf", "--qf", "%{NAME}"]).is_some_and(|o| o == "lazypoe2") {
        Some(Kind::Rpm)
    } else if owner("pacman", &["-Qqo"]).is_some_and(|o| o.trim() == "lazypoe2-bin") {
        Some(Kind::Pacman)
    } else {
        None
    }
}

/// The command that installs a package file, given after it. It must not ask anything: it has no
/// terminal. The packages have no signature of the distribution's kind, ours was checked before.
fn installer(kind: Kind, has: impl Fn(&str) -> bool) -> &'static [&'static str] {
    match kind {
        Kind::Pacman => &["pacman", "-U", "--noconfirm"],
        Kind::Deb => &["apt-get", "install", "-y"],
        Kind::Rpm if has("dnf") => &["dnf", "install", "-y", "--nogpgcheck"],
        Kind::Rpm if has("zypper") => {
            &["zypper", "--non-interactive", "--no-gpg-checks", "install", "--allow-unsigned-rpm"]
        }
        Kind::Rpm => &["rpm", "-U"],
        Kind::AppImage => unreachable!("an AppImage replaces itself"),
    }
}

fn install(kind: Kind, bytes: &[u8]) -> Result<(), String> {
    // Only this user can open the folder (and root).
    let folder = tempfile::Builder::new().prefix("lazypoe2-update").tempdir().map_err(text)?;
    let file = folder.path().join(format!("lazypoe2.{}", kind.extension()));
    std::fs::write(&file, bytes).map_err(text)?;
    let has = |name: &str| {
        std::env::var_os("PATH").is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(name).is_file()))
    };
    let output = Command::new("pkexec")
        .args(installer(kind, has))
        .arg(&file)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("pkexec: {e}"))?;
    match output.status.code() {
        Some(0) => Ok(()),
        Some(126) => Err("the password dialog was closed".into()),
        code => {
            let said = String::from_utf8_lossy(&output.stderr);
            Err(format!("the package manager failed ({code:?}): {}", said.trim()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_configuration_is_one_the_plugin_takes() {
        let config: Config = serde_json::from_value(config()).unwrap();
        assert!(config.require_signed_version);
        assert_eq!(config.endpoints.len(), 1);
    }

    #[test]
    fn our_own_count_is_read_and_shown() {
        assert_eq!((count("2"), count("")), (2, 1));
        assert_eq!(shown("0.3.46+1"), "0.3.46");
        assert_eq!(shown("0.3.46+2"), "0.3.46-2");
        assert_eq!(shown("0.3.46"), "0.3.46");
    }

    #[test]
    fn a_program_built_by_hand_is_from_no_package() {
        assert_eq!(packaged(&std::env::current_exe().unwrap()), None);
    }

    #[test]
    fn rpms_go_to_the_distribution_s_package_manager() {
        assert_eq!(installer(Kind::Rpm, |name| name == "dnf")[0], "dnf");
        assert_eq!(installer(Kind::Rpm, |name| name == "zypper")[0], "zypper");
        assert_eq!(installer(Kind::Rpm, |_| false)[0], "rpm");
    }
}
