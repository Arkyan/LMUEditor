//! Updates: at start-up the latest GitHub release is compared with this version. When it is
//! newer, a card at the bottom right offers it; the update downloads the file of the release
//! that matches how this copy was installed (`.github/workflows/release.yml` builds them):
//!
//! - Windows setup: the new `-setup.exe` runs silently when LMUEditor closes, over the same
//!   installation (for the current user, or for everyone if it was installed so);
//! - a folder unzipped (Windows `.zip`, Linux `.tar.gz`): its files are replaced;
//! - macOS: the `.app` bundle is replaced by the one of the `.zip`;
//! - Linux `.deb`: apt installs it, the administrator password asked by `pkexec`;
//! - Linux AppImage: the file is replaced.
//!
//! Files are replaced while LMUEditor runs (a running program can be renamed, also on Windows):
//! the new version starts at the next launch, or at once with "Redémarrer". A copy that is none
//! of these (a development build) is only pointed at the release's page.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use eframe::egui::{self, RichText};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::{texts, theme, widgets};

/// This copy's version.
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
const LATEST_API: &str = "https://api.github.com/repos/Arkyan/LMUEditor/releases/latest";
pub const RELEASES_PAGE: &str = "https://github.com/Arkyan/LMUEditor/releases/latest";
/// Set on the copy started after an update: the one closing may still hold the MCP port.
pub const RESTARTED_ENV: &str = "LMUEDITOR_UPDATED";
/// Set to anything: no check at start-up (the "Fichier" menu still checks).
const NO_CHECK_ENV: &str = "LMUEDITOR_NO_UPDATE_CHECK";

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize, Clone, Debug)]
struct Asset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
    /// `sha256:<hex>`, given by GitHub for the files of a release.
    #[serde(default)]
    digest: Option<String>,
}

/// The latest release.
#[derive(Clone, Debug)]
pub struct Release {
    /// Without the tag's `v`.
    pub version: String,
    /// Its page on GitHub.
    pub page: String,
    assets: Vec<Asset>,
}

impl Release {
    fn asset(&self, install: &Install) -> Option<&Asset> {
        self.assets.iter().find(|a| install.takes(&a.name))
    }
}

/// How this copy was installed: what an update replaces.
#[derive(Clone, Debug, PartialEq)]
pub enum Install {
    /// By the Windows setup (`unins000.exe` next to the program). `all_users`: in Program
    /// Files, for everyone.
    WindowsSetup { all_users: bool },
    /// A folder of the Windows `.zip` or the Linux `.tar.gz`: its files are replaced.
    Folder { dir: PathBuf },
    /// macOS: this `.app`.
    MacApp { bundle: PathBuf },
    /// Linux `.deb`, in `/usr/bin`.
    Deb,
    /// Linux AppImage: this file.
    AppImage { path: PathBuf },
}

impl Install {
    /// How the running program was installed (`None`: a development build, or unknown).
    pub fn detect() -> Option<Install> {
        let exe = std::env::current_exe().ok()?;
        // Not on Windows: `\\?\` paths would not compare with %ProgramFiles%.
        let exe = if cfg!(windows) {
            exe
        } else {
            exe.canonicalize().unwrap_or(exe)
        };
        let program_files: Vec<PathBuf> = ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"]
            .iter()
            .filter_map(std::env::var_os)
            .map(PathBuf::from)
            .collect();
        detect_from(
            std::env::consts::OS,
            &exe,
            std::env::var_os("APPIMAGE").map(PathBuf::from),
            &program_files,
        )
    }

    /// The release's file for this installation.
    fn takes(&self, name: &str) -> bool {
        match self {
            Install::WindowsSetup { .. } => name.ends_with("-windows-x64-setup.exe"),
            Install::Folder { .. } if cfg!(windows) => name.ends_with("-windows-x64.zip"),
            Install::Folder { .. } => name.ends_with("-linux-x64.tar.gz"),
            Install::MacApp { .. } => name.ends_with("-macos-universal.zip"),
            Install::Deb => name.starts_with("lmueditor_") && name.ends_with("_amd64.deb"),
            Install::AppImage { .. } => name.ends_with("-x86_64.AppImage"),
        }
    }
}

fn detect_from(
    os: &str,
    exe: &Path,
    appimage: Option<PathBuf>,
    program_files: &[PathBuf],
) -> Option<Install> {
    let dir = exe.parent()?;
    let has = |name: &str| dir.join(name).is_file();
    match os {
        "windows" => {
            let uninstaller = std::fs::read_dir(dir).ok()?.flatten().any(|e| {
                let name = e.file_name().to_string_lossy().to_ascii_lowercase();
                name.starts_with("unins") && name.ends_with(".exe")
            });
            if uninstaller {
                let lower = |p: &Path| p.to_string_lossy().to_ascii_lowercase();
                let exe = lower(exe);
                let all_users = program_files
                    .iter()
                    .any(|p| !p.as_os_str().is_empty() && exe.starts_with(&lower(p)));
                Some(Install::WindowsSetup { all_users })
            } else if has("lmueditor-mcp.exe") && has("README.md") {
                Some(Install::Folder {
                    dir: dir.to_path_buf(),
                })
            } else {
                None
            }
        }
        "macos" => {
            let contents = dir.parent()?;
            let bundle = contents.parent()?;
            let is_app = dir.file_name()? == "MacOS"
                && contents.file_name()? == "Contents"
                && bundle.extension().is_some_and(|e| e == "app");
            is_app.then(|| Install::MacApp {
                bundle: bundle.to_path_buf(),
            })
        }
        "linux" => {
            if let Some(path) = appimage.filter(|p| !p.as_os_str().is_empty()) {
                Some(Install::AppImage { path })
            } else if exe == Path::new("/usr/bin/LMUEditor") {
                Some(Install::Deb)
            } else if has("lmueditor-mcp") && has("README.md") {
                Some(Install::Folder {
                    dir: dir.to_path_buf(),
                })
            } else {
                None
            }
        }
        _ => None,
    }
}

/// `0.1.10` as `[0, 1, 10]`; a pre-release or build suffix is left out.
fn parse_version(v: &str) -> Option<[u64; 3]> {
    let v = v.trim().trim_start_matches('v');
    let core = v.split(['-', '+']).next()?;
    let mut out = [0; 3];
    for (i, part) in core.split('.').enumerate() {
        *out.get_mut(i)? = part.parse().ok()?;
    }
    Some(out)
}

/// `latest` is a newer version than `current`.
pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

// ring rather than aws-lc-rs: nothing more than a C compiler to build. Its lack of post-quantum
// key exchange does not matter for downloading public files.
#[allow(deprecated)]
fn agent(timeout: Duration) -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::Rustls)
        // The system's certificates: also those of a proxy the PC trusts.
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .user_agent(concat!("LMUEditor/", env!("CARGO_PKG_VERSION")))
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(timeout))
        .build()
        .into()
}

/// The latest release published on GitHub.
fn latest() -> Result<Release, String> {
    let mut resp = agent(Duration::from_secs(20))
        .get(LATEST_API)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| match e {
            ureq::Error::StatusCode(404) => texts::UPDATE_NO_RELEASE.to_owned(),
            e => e.to_string(),
        })?;
    let r: GhRelease = resp.body_mut().read_json().map_err(|e| e.to_string())?;
    Ok(Release {
        version: r.tag_name.trim_start_matches('v').to_owned(),
        page: r.html_url,
        assets: r.assets,
    })
}

/// Downloads `asset` to `dest`, counting the bytes in `done`, and checks its SHA-256.
fn download(asset: &Asset, dest: &Path, done: &AtomicU64) -> Result<(), String> {
    let mut resp = agent(Duration::from_secs(30 * 60))
        .get(&asset.browser_download_url)
        .call()
        .map_err(|e| e.to_string())?;
    let mut reader = resp.body_mut().with_config().limit(u64::MAX).reader();
    let mut file = std::fs::File::create(dest).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0; 256 * 1024];
    let mut total = 0u64;
    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        hasher.update(&buf[..n]);
        total += n as u64;
        done.store(total, Ordering::Relaxed);
    }
    file.sync_all().map_err(|e| e.to_string())?;
    if asset.size > 0 && total != asset.size {
        return Err(texts::UPDATE_TRUNCATED.to_owned());
    }
    if let Some(expected) = asset
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"))
    {
        let got: String = hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if !got.eq_ignore_ascii_case(expected) {
            return Err(texts::UPDATE_BAD_CHECKSUM.to_owned());
        }
    }
    Ok(())
}

/// A downloaded update, ready.
#[derive(Debug)]
enum Prepared {
    /// A setup to run once LMUEditor has closed.
    AtExit { program: PathBuf, args: Vec<String> },
    /// The files are in place: this program starts the new version.
    Installed { relaunch: PathBuf },
}

fn run(cmd: &mut Command) -> Result<(), String> {
    let name = cmd.get_program().to_string_lossy().into_owned();
    match cmd.status() {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(format!("{name} : {s}")),
        Err(e) => Err(format!("{name} : {e}")),
    }
}

/// The one folder an archive was extracted to.
fn only_dir(dir: &Path) -> Result<PathBuf, String> {
    std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.is_dir())
        .ok_or_else(|| texts::UPDATE_BAD_ARCHIVE.to_owned())
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

/// Puts `src` at `dest`; a `dest` in use (the running program) is renamed `.old` first.
fn replace_file(src: &Path, dest: &Path) -> std::io::Result<()> {
    let old = with_suffix(dest, ".old");
    let _ = std::fs::remove_file(&old);
    let moved = dest.exists();
    if moved {
        std::fs::rename(dest, &old)?;
    }
    if let Err(e) = std::fs::copy(src, dest) {
        if moved {
            let _ = std::fs::rename(&old, dest);
        }
        return Err(e);
    }
    // Still running on Windows: removed at the next start.
    let _ = std::fs::remove_file(&old);
    Ok(())
}

/// Removes what an update left behind (the old program, still running when it was replaced).
pub fn clean_up() {
    match Install::detect() {
        Some(Install::Folder { dir }) => {
            for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                if e.file_name().to_string_lossy().ends_with(".old") {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        Some(Install::MacApp { bundle }) => {
            let _ = std::fs::remove_dir_all(with_suffix(&bundle, ".old"));
        }
        _ => {}
    }
}

/// Downloads the update and puts it in place (except a setup, run when LMUEditor closes).
fn prepare(install: &Install, asset: &Asset, done: &AtomicU64) -> Result<Prepared, String> {
    let work = std::env::temp_dir().join("LMUEditor-update");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let file = work.join(&asset.name);
    download(asset, &file, done)?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let io = |e: std::io::Error| e.to_string();
    match install {
        Install::WindowsSetup { all_users } => {
            let scope = if *all_users {
                "/ALLUSERS"
            } else {
                "/CURRENTUSER"
            };
            let args = ["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/SP-"]
                .iter()
                .chain([&"/CLOSEAPPLICATIONS", &scope])
                .map(|s| s.to_string())
                .collect();
            Ok(Prepared::AtExit {
                program: file,
                args,
            })
        }
        Install::Folder { dir } => {
            let out = work.join("extracted");
            std::fs::create_dir_all(&out).map_err(io)?;
            // tar reads zips too on Windows 10 and 11.
            let flags = if cfg!(windows) { "-xf" } else { "-xzf" };
            run(Command::new("tar")
                .arg(flags)
                .arg(&file)
                .arg("-C")
                .arg(&out))?;
            let new = only_dir(&out)?;
            for e in std::fs::read_dir(&new).map_err(io)?.flatten() {
                if e.path().is_file() {
                    replace_file(&e.path(), &dir.join(e.file_name())).map_err(io)?;
                }
            }
            Ok(Prepared::Installed { relaunch: exe })
        }
        Install::MacApp { bundle } => {
            let out = work.join("extracted");
            run(Command::new("ditto")
                .args(["-x", "-k"])
                .arg(&file)
                .arg(&out))?;
            let app = only_dir(&out)?.join("LMUEditor.app");
            if !app.is_dir() {
                return Err(texts::UPDATE_BAD_ARCHIVE.to_owned());
            }
            // Copied next to the bundle first: then swapped by two renames on one disk.
            let staged = with_suffix(bundle, ".new");
            let old = with_suffix(bundle, ".old");
            let _ = std::fs::remove_dir_all(&staged);
            let _ = std::fs::remove_dir_all(&old);
            run(Command::new("ditto").arg(&app).arg(&staged))?;
            std::fs::rename(bundle, &old).map_err(io)?;
            if let Err(e) = std::fs::rename(&staged, bundle) {
                let _ = std::fs::rename(&old, bundle);
                return Err(e.to_string());
            }
            let _ = std::fs::remove_dir_all(&old);
            Ok(Prepared::Installed {
                relaunch: bundle.join("Contents/MacOS/LMUEditor"),
            })
        }
        Install::Deb => {
            // pkexec asks for the administrator password in a window.
            let installed = run(Command::new("pkexec")
                .args(["apt-get", "install", "-y", "--allow-downgrades"])
                .arg(&file));
            installed.map_err(|e| format!("{e}. {}", texts::deb_manual(&file)))?;
            Ok(Prepared::Installed {
                relaunch: PathBuf::from("/usr/bin/LMUEditor"),
            })
        }
        Install::AppImage { path } => {
            let staged = with_suffix(path, ".new");
            std::fs::copy(&file, &staged).map_err(io)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755))
                    .map_err(io)?;
            }
            std::fs::rename(&staged, path).map_err(io)?;
            Ok(Prepared::Installed {
                relaunch: path.clone(),
            })
        }
    }
}

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Checking {
        rx: Receiver<Result<Release, String>>,
        /// Asked from the menu: "up to date" and errors are shown too.
        manual: bool,
    },
    Available {
        release: Release,
        /// The file for this installation (`None`: only the release's page is offered).
        asset: Option<Asset>,
    },
    Working {
        rx: Receiver<Result<Prepared, String>>,
        done: Arc<AtomicU64>,
        size: u64,
        version: String,
    },
    /// Installed (or to install at exit), the new version not running yet.
    Ready {
        version: String,
        at_exit: bool,
    },
    UpToDate,
    Failed {
        message: String,
        page: String,
    },
}

/// What the card asks the app to do.
pub enum UpdateAction {
    None,
    /// Not offer this version again.
    Skip(String),
    /// Close (saving), and start the new version.
    Restart,
}

/// The update check and its card.
#[derive(Default)]
pub struct Updater {
    state: State,
    install: Option<Install>,
    /// The version the user chose not to install (not offered by the start-up check).
    skipped: Option<String>,
    /// To do when LMUEditor closes.
    at_exit: Option<Prepared>,
    restart: bool,
    /// The card is not shown again for this session (after "Plus tard").
    hidden: bool,
}

impl Updater {
    /// The start-up check: release builds only, unless turned off.
    pub fn check_at_start(&mut self, skipped: Option<String>) {
        if cfg!(debug_assertions) || std::env::var_os(NO_CHECK_ENV).is_some() {
            return;
        }
        self.skipped = skipped;
        self.check(false);
    }

    /// Asks GitHub for the latest release, in the background.
    pub fn check(&mut self, manual: bool) {
        if matches!(self.state, State::Checking { .. } | State::Working { .. })
            || matches!(self.state, State::Ready { .. })
        {
            self.hidden = false;
            return;
        }
        self.install = Install::detect();
        let (tx, rx) = channel();
        std::thread::Builder::new()
            .name("update-check".into())
            .spawn(move || {
                let _ = tx.send(latest());
            })
            .ok();
        self.hidden = !manual;
        self.state = State::Checking { rx, manual };
    }

    pub fn busy(&self) -> bool {
        matches!(self.state, State::Checking { .. } | State::Working { .. })
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        match &mut self.state {
            State::Checking { rx, manual } => {
                let manual = *manual;
                let Ok(result) = rx.try_recv() else {
                    ctx.request_repaint_after(Duration::from_millis(200));
                    return;
                };
                self.state = match result {
                    Ok(release) if is_newer(&release.version, CURRENT) => {
                        let skipped = !manual && self.skipped.as_ref() == Some(&release.version);
                        if skipped {
                            State::Idle
                        } else {
                            self.hidden = false;
                            let asset = self
                                .install
                                .as_ref()
                                .and_then(|i| release.asset(i))
                                .cloned();
                            State::Available { release, asset }
                        }
                    }
                    Ok(_) if manual => State::UpToDate,
                    Err(message) if manual => State::Failed {
                        message: texts::update_check_failed(&message),
                        page: RELEASES_PAGE.to_owned(),
                    },
                    Ok(_) => State::Idle,
                    Err(e) => {
                        tracing::info!(error = %e, "update check failed");
                        State::Idle
                    }
                };
            }
            State::Working { rx, version, .. } => {
                let Ok(result) = rx.try_recv() else {
                    ctx.request_repaint_after(Duration::from_millis(100));
                    return;
                };
                let version = version.clone();
                self.state = match result {
                    Ok(prepared) => {
                        let at_exit = matches!(prepared, Prepared::AtExit { .. });
                        self.at_exit = Some(prepared);
                        State::Ready { version, at_exit }
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "update failed");
                        State::Failed {
                            message: e,
                            page: RELEASES_PAGE.to_owned(),
                        }
                    }
                };
                self.hidden = false;
            }
            _ => {}
        }
    }

    fn start(&mut self, release: &Release, asset: Asset) {
        let Some(install) = self.install.clone() else {
            return;
        };
        let done = Arc::new(AtomicU64::new(0));
        let (tx, rx) = channel();
        let counter = done.clone();
        let size = asset.size;
        std::thread::Builder::new()
            .name("update".into())
            .spawn(move || {
                let _ = tx.send(prepare(&install, &asset, &counter));
            })
            .ok();
        self.state = State::Working {
            rx,
            done,
            size,
            version: release.version.clone(),
        };
    }

    /// The card at the bottom right, while there is something to show.
    pub fn ui(&mut self, ctx: &egui::Context) -> UpdateAction {
        let mut action = UpdateAction::None;
        let checking_shown = matches!(self.state, State::Checking { manual: true, .. });
        let shown = match self.state {
            State::Idle => false,
            State::Checking { .. } => checking_shown,
            _ => true,
        };
        if !shown || self.hidden {
            return action;
        }
        let mut close = false;
        let mut start = None;
        egui::Window::new("update")
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .anchor(egui::Align2::RIGHT_BOTTOM, [-14.0, -38.0])
            .frame(theme::popup_frame().inner_margin(egui::Margin::same(14)))
            .show(ctx, |ui| {
                ui.set_width(320.0);
                let title = |ui: &mut egui::Ui, text: &str| {
                    ui.label(RichText::new(text).font(theme::semibold(14.0)));
                };
                let weak = |ui: &mut egui::Ui, text: &str| {
                    ui.label(RichText::new(text).size(12.0).color(theme::TEXT_WEAK));
                };
                match &self.state {
                    State::Idle => {}
                    State::Checking { .. } => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            weak(ui, texts::UPDATE_CHECKING);
                        });
                    }
                    State::Available { release, asset } => {
                        title(ui, &texts::update_available(&release.version));
                        weak(ui, &texts::update_installed(CURRENT));
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if let Some(asset) = asset {
                                if widgets::button(ui, None, texts::UPDATE_INSTALL, true).clicked()
                                {
                                    start = Some((release.clone(), asset.clone()));
                                }
                            } else if widgets::button(ui, None, texts::UPDATE_DOWNLOAD, true)
                                .clicked()
                            {
                                ctx.open_url(egui::OpenUrl::new_tab(&release.page));
                                close = true;
                            }
                            if widgets::button(ui, None, texts::UPDATE_NOTES, false).clicked() {
                                ctx.open_url(egui::OpenUrl::new_tab(&release.page));
                            }
                            if widgets::button(ui, None, texts::UPDATE_LATER, false).clicked() {
                                close = true;
                            }
                        });
                        ui.add_space(4.0);
                        let skip = egui::Button::new(
                            RichText::new(texts::UPDATE_SKIP)
                                .size(11.5)
                                .color(theme::TEXT_FAINT),
                        )
                        .frame(false);
                        if ui.add(skip).clicked() {
                            action = UpdateAction::Skip(release.version.clone());
                            close = true;
                        }
                    }
                    State::Working {
                        done,
                        size,
                        version,
                        ..
                    } => {
                        title(ui, &texts::update_available(version));
                        let done = done.load(Ordering::Relaxed);
                        if *size > 0 && done < *size {
                            weak(ui, texts::UPDATE_DOWNLOADING);
                            ui.add(
                                egui::ProgressBar::new(done as f32 / *size as f32)
                                    .show_percentage(),
                            );
                        } else {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                weak(ui, texts::UPDATE_INSTALLING);
                            });
                        }
                    }
                    State::Ready { version, at_exit } => {
                        title(ui, &texts::update_ready(version));
                        weak(
                            ui,
                            if *at_exit {
                                texts::UPDATE_AT_EXIT
                            } else {
                                texts::UPDATE_AT_RESTART
                            },
                        );
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if widgets::button(ui, None, texts::UPDATE_RESTART, true).clicked() {
                                action = UpdateAction::Restart;
                            }
                            if widgets::button(ui, None, texts::UPDATE_LATER, false).clicked() {
                                self.hidden = true;
                            }
                        });
                    }
                    State::UpToDate => {
                        title(ui, &texts::up_to_date(CURRENT));
                        ui.add_space(8.0);
                        if widgets::button(ui, None, texts::OK, true).clicked() {
                            close = true;
                        }
                    }
                    State::Failed { message, page } => {
                        ui.horizontal(|ui| {
                            ui.label(widgets::icon(theme::icon::WARNING, 14.0, theme::DANGER));
                            title(ui, texts::UPDATE_FAILED);
                        });
                        weak(ui, message);
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if widgets::button(ui, None, texts::UPDATE_OPEN_PAGE, false).clicked() {
                                ctx.open_url(egui::OpenUrl::new_tab(page));
                            }
                            if widgets::button(ui, None, texts::CLOSE, false).clicked() {
                                close = true;
                            }
                        });
                    }
                }
            });
        if let Some((release, asset)) = start {
            self.start(&release, asset);
        } else if close {
            self.state = State::Idle;
        }
        if matches!(action, UpdateAction::Restart) {
            self.restart = true;
        }
        action
    }

    /// When LMUEditor closes: runs the setup waiting for it, starts the new version if asked.
    pub fn on_exit(&mut self) {
        match self.at_exit.take() {
            Some(Prepared::AtExit { program, mut args }) => {
                // The setup starts LMUEditor again (packaging/windows/LMUEditor.iss).
                if self.restart {
                    args.push("/RELAUNCH".to_owned());
                }
                if let Err(e) = Command::new(&program).args(&args).spawn() {
                    tracing::warn!(error = %e, "update setup not started");
                }
            }
            Some(Prepared::Installed { relaunch }) if self.restart => {
                if let Err(e) = Command::new(&relaunch).env(RESTARTED_ENV, "1").spawn() {
                    tracing::warn!(error = %e, "new version not started");
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(is_newer("0.1.2", "0.1.1"));
        assert!(is_newer("v0.2.0", "0.1.9"));
        assert!(is_newer("0.1.10", "0.1.9"));
        assert!(is_newer("1.0", "0.9.9"));
        assert!(!is_newer("0.1.1", "0.1.1"));
        assert!(!is_newer("0.1.0", "0.1.1"));
        assert!(!is_newer("0.2.0-beta.1", "0.2.0"));
        assert!(!is_newer("nightly", "0.1.1"));
        assert!(!is_newer("1.2.3.4", "0.1.1"));
    }

    fn release() -> Release {
        let names = [
            "LMUEditor-0.2.0-windows-x64-setup.exe",
            "LMUEditor-0.2.0-windows-x64.zip",
            "LMUEditor-0.2.0-macos-universal.dmg",
            "LMUEditor-0.2.0-macos-universal.zip",
            "LMUEditor-0.2.0-linux-x64.tar.gz",
            "lmueditor_0.2.0_amd64.deb",
            "LMUEditor-0.2.0-x86_64.AppImage",
        ];
        Release {
            version: "0.2.0".into(),
            page: String::new(),
            assets: names
                .iter()
                .map(|n| Asset {
                    name: n.to_string(),
                    browser_download_url: String::new(),
                    size: 1,
                    digest: None,
                })
                .collect(),
        }
    }

    #[test]
    fn each_installation_takes_its_file() {
        let r = release();
        let name = |i: Install| r.asset(&i).map(|a| a.name.clone());
        assert_eq!(
            name(Install::WindowsSetup { all_users: false }).as_deref(),
            Some("LMUEditor-0.2.0-windows-x64-setup.exe")
        );
        assert_eq!(
            name(Install::MacApp {
                bundle: PathBuf::new()
            })
            .as_deref(),
            Some("LMUEditor-0.2.0-macos-universal.zip")
        );
        assert_eq!(
            name(Install::Deb).as_deref(),
            Some("lmueditor_0.2.0_amd64.deb")
        );
        assert_eq!(
            name(Install::AppImage {
                path: PathBuf::new()
            })
            .as_deref(),
            Some("LMUEditor-0.2.0-x86_64.AppImage")
        );
        let folder = name(Install::Folder {
            dir: PathBuf::new(),
        })
        .unwrap();
        assert_eq!(
            folder,
            if cfg!(windows) {
                "LMUEditor-0.2.0-windows-x64.zip"
            } else {
                "LMUEditor-0.2.0-linux-x64.tar.gz"
            }
        );
    }

    #[test]
    fn detects_installations() {
        let root = std::env::temp_dir().join(format!("lmu-update-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let touch = |p: &Path| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"").unwrap();
        };

        // Windows: the setup's uninstaller, in Program Files or the user's folder.
        let pf = root.join("Program Files");
        let exe = pf.join("LMUEditor/LMUEditor.exe");
        touch(&exe);
        touch(&pf.join("LMUEditor/unins000.exe"));
        assert_eq!(
            detect_from("windows", &exe, None, std::slice::from_ref(&pf)),
            Some(Install::WindowsSetup { all_users: true })
        );
        let user = root.join("AppData/Local/Programs/LMUEditor");
        touch(&user.join("LMUEditor.exe"));
        touch(&user.join("unins000.exe"));
        assert_eq!(
            detect_from("windows", &user.join("LMUEditor.exe"), None, &[pf]),
            Some(Install::WindowsSetup { all_users: false })
        );
        // The zip, unzipped; a build folder is none.
        let zip = root.join("LMUEditor-0.1.1-windows-x64");
        for f in ["LMUEditor.exe", "lmueditor-mcp.exe", "README.md"] {
            touch(&zip.join(f));
        }
        assert_eq!(
            detect_from("windows", &zip.join("LMUEditor.exe"), None, &[]),
            Some(Install::Folder { dir: zip.clone() })
        );
        let build = root.join("target/release");
        touch(&build.join("LMUEditor.exe"));
        touch(&build.join("lmueditor-mcp.exe"));
        assert_eq!(
            detect_from("windows", &build.join("LMUEditor.exe"), None, &[]),
            None
        );

        // macOS: inside a bundle only.
        let bundle = root.join("Applications/LMUEditor.app");
        let mac_exe = bundle.join("Contents/MacOS/LMUEditor");
        touch(&mac_exe);
        assert_eq!(
            detect_from("macos", &mac_exe, None, &[]),
            Some(Install::MacApp {
                bundle: bundle.clone()
            })
        );
        assert_eq!(
            detect_from("macos", &build.join("LMUEditor.exe"), None, &[]),
            None
        );

        // Linux.
        let image = root.join("LMUEditor.AppImage");
        assert_eq!(
            detect_from(
                "linux",
                Path::new("/tmp/.mount_x/usr/bin/LMUEditor"),
                Some(image.clone()),
                &[]
            ),
            Some(Install::AppImage { path: image })
        );
        assert_eq!(
            detect_from("linux", Path::new("/usr/bin/LMUEditor"), None, &[]),
            Some(Install::Deb)
        );
        let tar = root.join("LMUEditor-0.1.1-linux-x64");
        for f in ["LMUEditor", "lmueditor-mcp", "README.md"] {
            touch(&tar.join(f));
        }
        assert_eq!(
            detect_from("linux", &tar.join("LMUEditor"), None, &[]),
            Some(Install::Folder { dir: tar })
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn replaces_a_file_in_use() {
        let root = std::env::temp_dir().join(format!("lmu-replace-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let (src, dest) = (root.join("new"), root.join("LMUEditor"));
        std::fs::write(&src, b"new").unwrap();
        std::fs::write(&dest, b"old").unwrap();
        replace_file(&src, &dest).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"new");
        assert!(!with_suffix(&dest, ".old").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The real GitHub release: `cargo test -p lmueditor-app latest_release -- --ignored`.
    #[test]
    #[ignore = "network"]
    fn latest_release() {
        let r = latest().unwrap();
        assert!(parse_version(&r.version).is_some(), "{}", r.version);
        for install in [
            Install::WindowsSetup { all_users: false },
            Install::MacApp {
                bundle: PathBuf::new(),
            },
            Install::Deb,
            Install::AppImage {
                path: PathBuf::new(),
            },
            Install::Folder {
                dir: PathBuf::new(),
            },
        ] {
            assert!(r.asset(&install).is_some(), "{install:?}");
        }
    }

    /// Downloads the real release and updates a folder with it (the `.tar.gz` on Linux and
    /// macOS, the `.zip` on Windows): `cargo test -p lmueditor-app updates_a_folder -- --ignored`.
    #[test]
    #[ignore = "network"]
    fn updates_a_folder() {
        let dir = std::env::temp_dir().join(format!("lmu-folder-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mcp = dir.join(if cfg!(windows) {
            "lmueditor-mcp.exe"
        } else {
            "lmueditor-mcp"
        });
        std::fs::write(&mcp, b"old").unwrap();
        let install = Install::Folder { dir: dir.clone() };
        let r = latest().unwrap();
        let asset = r.asset(&install).unwrap().clone();
        assert!(asset.digest.is_some(), "GitHub gives the SHA-256");
        let done = AtomicU64::new(0);
        let prepared = prepare(&install, &asset, &done).unwrap();
        assert!(matches!(prepared, Prepared::Installed { .. }));
        assert_eq!(done.load(Ordering::Relaxed), asset.size);
        assert!(std::fs::metadata(&mcp).unwrap().len() > 1000);
        assert!(dir.join("README.md").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
