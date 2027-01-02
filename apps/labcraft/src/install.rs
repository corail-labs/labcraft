//! `Install now` (ide.md 2, "A newer version"; decisions of the owner, 2026-12-12, #331): on Windows, in the copy that
//! the MSI installed, the app downloads `labcraft-windows-x64.msi` of the newer release into the temporary folder,
//! checks it against the line of `SHA256SUMS` of the same release and against its size, then `reopen`
//! starts `msiexec` on it, and the window closes. The requests and the check of the download are those of `craft-update`; a download that does not match is
//! deleted. A copy from the zip, and Linux and macOS, never install: they keep the release page.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};

use craft_update::Stop;
use craft_update::http::Transfer;
use kit_i18n::{Said, says};

/// The installer of a release, under a name that does not change with the version (architecture 8).
pub const MSI: &str = "labcraft-windows-x64.msi";
/// The checksums of a release, one line for each file.
pub const SUMS: &str = "SHA256SUMS";
/// The folder of the downloads, in the temporary folder.
pub const FOLDER: &str = "labcraft-update";
/// `ERROR_SHARING_VIOLATION`: another program holds the file.
pub const SHARING_VIOLATION: i32 = 32;
/// The most that `SHA256SUMS` holds: a line for each file of a release.
const MAX_SUMS: usize = 64 * 1024;

/// Why an update waits: `msiexec` of another window holds the MSI (`reopen`).
pub fn busy() -> Said {
    says!("another window of LabCraft is installing this update")
}

/// An MSI downloaded, which matched its SHA-256 then: `reopen` checks it again as `msiexec` starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Downloaded {
    pub msi: PathBuf,
    /// Its line of `SHA256SUMS`: 64 hexadecimal digits.
    pub sha256: String,
}

/// What the installation says, as it goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// The bytes of the MSI on the disk, and all of them when known.
    Downloading(u64, Option<u64>),
    /// The MSI is there and matches.
    Ready(Downloaded),
    /// Why it stopped, in English.
    Failed(Said),
}

/// The requests of the installation (blocking: they run on its thread). Tests give their own.
pub trait Fetch: Send + Sync {
    /// The text at `url`, none for a 404.
    fn text(&self, url: &str) -> Result<Option<String>, String>;
    /// Downloads `url` to `dest`, checked against `sha256` and `size`; `stop` cancels it.
    fn download(&self, url: &str, dest: &Path, size: u64, sha256: &str, stop: &Stop, progress: &mut dyn FnMut(Transfer)) -> Result<(), String>;
}

/// The requests of `craft-update`, with the User-Agent of the checks.
pub struct GitHub(craft_update::Http);

impl GitHub {
    pub fn new() -> Result<GitHub, String> {
        craft_update::Http::new(crate::updates::USER_AGENT).map(GitHub)
    }
}

impl Fetch for GitHub {
    fn text(&self, url: &str) -> Result<Option<String>, String> {
        self.0.get_text(url)
    }

    fn download(&self, url: &str, dest: &Path, size: u64, sha256: &str, stop: &Stop, progress: &mut dyn FnMut(Transfer)) -> Result<(), String> {
        self.0.download(url, dest, size, sha256, stop, progress)
    }
}

/// An installation on its way.
pub struct Installer {
    receiver: Receiver<Step>,
    stop: Arc<Stop>,
    thread: std::thread::JoinHandle<()>,
}

impl Installer {
    /// Starts the download of the MSI of `release` into `folder`, on a thread of its own; `wake` is called at each step, so
    /// that the window draws it.
    pub fn start(
        release: craft_update::Release,
        folder: PathBuf,
        fetch: Arc<dyn Fetch>,
        wake: impl Fn() + Send + 'static,
    ) -> Result<Installer, Said> {
        let (sender, receiver) = std::sync::mpsc::channel();
        let stop = Arc::new(Stop::default());
        let stopped = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("labcraft-install".to_owned())
            .spawn(move || {
                let step = match download(&release, &folder, fetch.as_ref(), &stopped, &mut |step| {
                    let _ = sender.send(step);
                    wake();
                }) {
                    Ok(downloaded) => Step::Ready(downloaded),
                    Err(why) => Step::Failed(why),
                };
                let _ = sender.send(step);
                wake();
            })
            .map_err(|error| says!("the download cannot start ({error})", error = error.to_string()))?;
        Ok(Installer { receiver, stop, thread })
    }

    /// Whether its thread has ended: a download cancelled no longer touches its files.
    pub fn ended(&self) -> bool {
        self.thread.is_finished()
    }

    /// The steps that came since the last frame, the progress only as far as it is now; the last one may end it.
    pub fn steps(&self) -> Vec<Step> {
        let mut steps: Vec<Step> = Vec::new();
        loop {
            match self.receiver.try_recv() {
                Ok(step) => {
                    if matches!((&step, steps.last()), (Step::Downloading(..), Some(Step::Downloading(..)))) {
                        steps.pop();
                    }
                    steps.push(step);
                }
                Err(TryRecvError::Empty) => return steps,
                Err(TryRecvError::Disconnected) => {
                    if !steps.iter().any(|step| matches!(step, Step::Ready(_) | Step::Failed(_))) {
                        steps.push(Step::Failed(says!("the download stopped (a bug of LabCraft)")));
                    }
                    return steps;
                }
            }
        }
    }

    /// `Cancel`: the download stops, and its partial file goes.
    pub fn cancel(&self) {
        self.stop.cancel();
    }

    /// Waits for the end of the installation (tests).
    #[cfg(test)]
    fn wait(&self) -> Vec<Step> {
        let mut steps = Vec::new();
        while let Ok(step) = self.receiver.recv_timeout(std::time::Duration::from_secs(10)) {
            let end = matches!(step, Step::Ready(_) | Step::Failed(_));
            steps.push(step);
            if end {
                break;
            }
        }
        steps
    }
}

/// The MSI of `release`, downloaded into `folder` and checked: its line of `SHA256SUMS` and its size. A download that does
/// not match is deleted.
fn download(release: &craft_update::Release, folder: &Path, fetch: &dyn Fetch, stop: &Stop, say: &mut dyn FnMut(Step)) -> Result<Downloaded, Said> {
    let repo = crate::updates::repo();
    let msi = release.assets.iter().find(|asset| asset.name == MSI).ok_or_else(|| says!("the release has no {file}", file = MSI))?;
    let dest = folder.join(release.version_label()).join(MSI);
    // Before the download, which could not take its place.
    let writes = std::fs::File::options().write(true).open(&dest);
    if cfg!(windows) && writes.is_err_and(|error| error.raw_os_error() == Some(SHARING_VIOLATION)) {
        return Err(busy());
    }
    let sums_url = craft_update::release::expected_download_url(repo, &release.tag, SUMS)
        .ok_or_else(|| says!("the release {tag} names no {file}", tag = &release.tag, file = SUMS))?;
    let sums = fetch.text(&sums_url).map_err(Said::message)?.ok_or_else(|| says!("the release has no {file}", file = SUMS))?;
    if sums.len() > MAX_SUMS {
        return Err(says!("{file} is larger than {limit} bytes", file = SUMS, limit = MAX_SUMS));
    }
    let sha256 = sum_of(&sums, MSI).ok_or_else(|| says!("{sums} has no line for {file}, or two that differ", sums = SUMS, file = MSI))?;
    forget_others(folder, &release.version_label());
    // A step for each hundredth of the file at most: the window draws each one.
    let mut said = None;
    let downloaded = fetch.download(&msi.url, &dest, msi.size, &sha256, stop, &mut |transfer| {
        let (Transfer::Bytes { done, total } | Transfer::Reconnecting { done, total }) = transfer;
        let hundredth = done.saturating_mul(100).checked_div(total).unwrap_or(done >> 20);
        if said != Some(hundredth) {
            said = Some(hundredth);
            say(Step::Downloading(done, (total > 0).then_some(total)));
        }
    });
    match downloaded {
        Ok(()) => Ok(Downloaded { msi: dest, sha256 }),
        // A download that the connection paused keeps what it has, for the next one.
        Err(why) if why == craft_update::protocol::PAUSED => Err(says!("the connection was lost")),
        // What does not match, or was cancelled, goes.
        Err(why) => {
            craft_update::http::discard(&dest, msi.size);
            Err(Said::message(why))
        }
    }
}

/// Takes out the folders of the other versions, and what they hold (an MSI installed, its log, a part of a download): only
/// the version being installed stays.
fn forget_others(folder: &Path, version: &str) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        if entry.file_name() != version && entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// The SHA-256 that `SHA256SUMS` gives `name`, as `craft-update` reads the file: a line `HEX  NAME` (or `HEX *NAME`, in
/// binary mode); a name listed twice with two checksums has none.
pub fn sum_of(sums: &str, name: &str) -> Option<String> {
    craft_update::release::parse_sha256sums(sums).into_iter().find(|(_, file)| file == name).map(|(hex, _)| hex)
}

/// `msiexec /i MSI /passive REBOOT=ReallySuppress /l*v LOG`: the progress of Windows Installer and no question, no
/// restart of the computer, and its log beside the MSI, the only place where an error of the installer is explained;
/// Windows asks for the rights of an administrator, the MSI being for every account.
pub fn msiexec(msi: &Path) -> Command {
    let system = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    let mut command = Command::new(system.join("System32").join("msiexec.exe"));
    command.arg("/i").arg(msi).arg("/passive").arg("REBOOT=ReallySuppress").arg("/l*v").arg(msi.with_extension("log"));
    command
}

/// Whether this copy is the one that the MSI installed: `App Paths\labcraft.exe` of `HKLM`, which the MSI writes,
/// names this program. Never outside Windows.
pub fn installed_by_the_msi() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    registered_exe().is_some_and(|registered| same_file(&registered, &exe))
}

/// The program that the MSI installed, as `App Paths` names it.
#[cfg(windows)]
pub fn registered_exe() -> Option<PathBuf> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY};
    let key = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\labcraft.exe", KEY_READ | KEY_WOW64_64KEY)
        .ok()?;
    let value: String = key.get_value("").ok()?;
    Some(PathBuf::from(value.trim().trim_matches('"')))
}

#[cfg(not(windows))]
pub fn registered_exe() -> Option<PathBuf> {
    None
}

/// The same file, as Windows names it: case aside, and through links when both resolve.
fn same_file(a: &Path, b: &Path) -> bool {
    let canonical = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    canonical(a).to_string_lossy().to_lowercase() == canonical(b).to_string_lossy().to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    const SHA: &str = "d7771d8d1425d957545b0d312cb1729fb47dc48bd5f347337f89c9108eec1511";

    /// A release of LabCraft with the MSI, or without it.
    fn release(with_msi: bool) -> craft_update::Release {
        let assets = if with_msi {
            vec![craft_update::Asset {
                name: MSI.to_owned(),
                size: 4,
                url: format!("https://github.com/corail-labs/labcraft/releases/download/v0.8.0/{MSI}"),
                sha256: None,
            }]
        } else {
            Vec::new()
        };
        craft_update::Release { tag: "v0.8.0".to_owned(), version: craft_update::parse_version("0.8.0"), assets, ..craft_update::Release::default() }
    }

    /// What the test says GitHub gives: `SHA256SUMS`, and whether the download matches. It writes the file it downloads,
    /// as `craft-update` does before it checks it.
    struct Given {
        sums: Option<String>,
        matches: bool,
        asked: Mutex<Vec<String>>,
    }

    impl Fetch for Given {
        fn text(&self, url: &str) -> Result<Option<String>, String> {
            self.asked.lock().map_err(|_| "poisoned")?.push(url.to_owned());
            Ok(self.sums.clone())
        }

        fn download(&self, url: &str, dest: &Path, size: u64, sha256: &str, _: &Stop, progress: &mut dyn FnMut(Transfer)) -> Result<(), String> {
            self.asked.lock().map_err(|_| "poisoned")?.push(format!("{url} {sha256}"));
            std::fs::create_dir_all(dest.parent().ok_or("no folder")?).map_err(|e| e.to_string())?;
            std::fs::write(dest, b"msi!").map_err(|e| e.to_string())?;
            progress(Transfer::Bytes { done: size, total: size });
            if self.matches { Ok(()) } else { Err("the download does not match its published SHA-256".to_owned()) }
        }
    }

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("labcraft-install-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        folder
    }

    fn sums() -> String {
        format!("0216903079fe7acce8dad2b6b3564c9d795ce713a1449384801abee2d6fa3083  labcraft-0.8.0-linux-x64.tar.gz\n{SHA}  {MSI}\n")
    }

    fn install(given: Given, name: &str) -> (Vec<Step>, Arc<Given>, PathBuf) {
        install_in(given, folder(name))
    }

    fn install_in(given: Given, folder: PathBuf) -> (Vec<Step>, Arc<Given>, PathBuf) {
        let given = Arc::new(given);
        let installer = Installer::start(release(true), folder.clone(), given.clone(), || {}).unwrap();
        (installer.wait(), given, folder)
    }

    #[test]
    fn a_download_that_matches_its_line_of_sha256sums_is_ready() {
        let given = Given { sums: Some(sums()), matches: true, asked: Mutex::new(Vec::new()) };
        let older = folder("matches").join("0.7.0");
        std::fs::create_dir_all(&older).unwrap();
        std::fs::write(older.join(MSI), b"old").unwrap();
        let (steps, given, folder) = install_in(given, older.parent().unwrap().to_path_buf());
        assert!(!older.exists(), "the folder of an older version goes");
        let msi = folder.join("0.8.0").join(MSI);
        assert_eq!(steps, [Step::Downloading(4, Some(4)), Step::Ready(Downloaded { msi: msi.clone(), sha256: SHA.to_owned() })]);
        assert!(msi.is_file());
        let asked = given.asked.lock().unwrap().clone();
        assert_eq!(
            asked,
            [
                "https://github.com/corail-labs/labcraft/releases/download/v0.8.0/SHA256SUMS".to_owned(),
                format!("https://github.com/corail-labs/labcraft/releases/download/v0.8.0/{MSI} {SHA}"),
            ]
        );
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn a_download_that_does_not_match_is_deleted_and_said() {
        let given = Given { sums: Some(sums()), matches: false, asked: Mutex::new(Vec::new()) };
        let (steps, _, folder) = install(given, "mismatch");
        let said = "the download does not match its published SHA-256";
        assert!(matches!(steps.last(), Some(Step::Failed(why)) if why.english() == said), "{steps:?}");
        assert!(!folder.join("0.8.0").join(MSI).exists(), "deleted");
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn no_sha256sums_or_no_line_downloads_nothing() {
        for (sums, said) in [
            (None, "the release has no SHA256SUMS"),
            (Some("abc  other\n".to_owned()), "SHA256SUMS has no line for labcraft-windows-x64.msi, or two that differ"),
        ] {
            let given = Given { sums, matches: true, asked: Mutex::new(Vec::new()) };
            let (steps, given, folder) = install(given, "nosums");
            assert!(matches!(steps.as_slice(), [Step::Failed(why)] if why.english() == said), "{steps:?}");
            assert_eq!(given.asked.lock().unwrap().len(), 1, "only SHA256SUMS was asked");
            let _ = std::fs::remove_dir_all(folder);
        }
    }

    /// The MSI held as `reopen` holds it while an installer runs.
    #[cfg(windows)]
    #[test]
    fn an_msi_being_installed_is_not_downloaded_again() {
        use std::os::windows::fs::OpenOptionsExt;
        let folder = folder("busy");
        let msi = folder.join("0.8.0").join(MSI);
        std::fs::create_dir_all(msi.parent().unwrap()).unwrap();
        std::fs::write(&msi, b"msi!").unwrap();
        let held = std::fs::File::options().read(true).share_mode(1).open(&msi).unwrap();
        let (steps, given, folder) = install_in(Given { sums: Some(sums()), matches: true, asked: Mutex::new(Vec::new()) }, folder);
        assert_eq!(steps, [Step::Failed(busy())]);
        assert!(given.asked.lock().unwrap().is_empty(), "nothing was asked");
        drop(held);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn a_release_without_the_msi_asks_nothing() {
        let given = Arc::new(Given { sums: Some(sums()), matches: true, asked: Mutex::new(Vec::new()) });
        let installer = Installer::start(release(false), folder("nomsi"), given.clone(), || {}).unwrap();
        let (steps, said) = (installer.wait(), format!("the release has no {MSI}"));
        assert!(matches!(steps.as_slice(), [Step::Failed(why)] if why.english() == said), "{steps:?}");
        assert!(given.asked.lock().unwrap().is_empty());
    }

    #[test]
    fn the_line_of_a_file_is_read_in_text_and_binary_mode() {
        assert_eq!(sum_of(&sums(), MSI), Some(SHA.to_owned()));
        assert_eq!(sum_of(&format!("{}  *{MSI}\n", SHA.to_uppercase()), MSI), Some(SHA.to_owned()));
        assert_eq!(sum_of(&format!("{SHA}  {MSI}.old\n"), MSI), None);
        let other = SHA.replace('d', "e");
        assert_eq!(sum_of(&format!("{SHA}  {MSI}\n{other}  {MSI}\n"), MSI), None, "two checksums for one file: none");
        assert_eq!(sum_of(&format!("{}  {MSI}\n", SHA.trim_end_matches("1511")), MSI), None, "not 64 hexadecimal digits");
    }

    #[test]
    fn msiexec_installs_with_its_progress_and_no_restart() {
        let command = msiexec(Path::new(r"C:\t\labcraft-windows-x64.msi"));
        let args: Vec<_> = command.get_args().map(|arg| arg.to_string_lossy().into_owned()).collect();
        assert_eq!(args, ["/i", r"C:\t\labcraft-windows-x64.msi", "/passive", "REBOOT=ReallySuppress", "/l*v", r"C:\t\labcraft-windows-x64.log"]);
        assert!(command.get_program().to_string_lossy().to_lowercase().ends_with("msiexec.exe"));
    }
}
