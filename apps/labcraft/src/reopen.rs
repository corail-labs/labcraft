//! LabCraft opens again after `Install now` (ide.md 2, #1289). The MSI replaces the installed program, so a copy of it, in
//! the folder of the download, starts `msiexec`, waits for its end, then starts the installed LabCraft on the same
//! project: the new version, or the one that was there when the installer was cancelled or failed. The copy has the
//! rights of the window that started it, never those of `msiexec`; a window that runs as an administrator starts none.
//! It stays in that folder, which the download of another version empties (`install`).

use std::ffi::OsString;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use kit_i18n::says;

use crate::args::{self, Asked, Options};
use crate::install;

/// The first argument of the copy that waits: then the process of the window, the MSI, the installed program, and the
/// options to open it again with. LabCraft alone gives it.
pub const FINISH: &str = "--finish-update";
/// How long the copy waits for Windows Installer *(proposed)*: past it, it starts nothing.
const INSTALLER_BOUND: Duration = Duration::from_secs(30 * 60);
/// How long the copy waits for the window to end *(proposed)*: past it, it starts nothing.
const WINDOW_BOUND: Duration = Duration::from_secs(60);
/// What the copy writes on its standard output once `msiexec` runs; any other line is why it does not.
const STARTED: &str = "started";
/// `ERROR_SHARING_VIOLATION`: the copy is there and runs, waiting for an installer.
const SHARING_VIOLATION: i32 = 32;

/// The copy, as its command line says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finish {
    /// The process of the window that closes.
    pub window: u32,
    pub msi: PathBuf,
    /// The installed program, as it was before the installation.
    pub exe: PathBuf,
    /// What the window opens again with.
    pub options: Options,
}

impl Finish {
    fn command_line(&self) -> Vec<OsString> {
        let mut line = vec![FINISH.into(), self.window.to_string().into(), self.msi.clone().into(), self.exe.clone().into()];
        line.extend(self.options.command_line());
        line
    }

    /// Reads [`Finish::command_line`]; none for another command line, or one cut short.
    pub fn read(line: &[OsString]) -> Option<Finish> {
        let [flag, window, msi, exe, options @ ..] = line else { return None };
        if flag != FINISH {
            return None;
        }
        let Ok(Asked::Open(options)) = args::parse(options.iter().cloned()) else { return None };
        Some(Finish { window: window.to_str()?.parse().ok()?, msi: msi.into(), exe: exe.into(), options })
    }
}

/// Starts `msiexec` on `msi`: done once it runs, so that the window may close. A copy of this program, beside `msi`, starts
/// it, waits for its end, then opens LabCraft again with `options`; but for a window that runs as an administrator, whose
/// rights that copy would have: it starts `msiexec` itself, and nothing opens again. So it does where the copy cannot be
/// written or started, as under a policy that refuses the programs of the temporary folder: the update counts more. It blocks: off the thread of the window.
pub fn hand_over(msi: &Path, options: Options) -> Result<(), kit_i18n::Said> {
    if is_administrator() {
        return installer(msi).map(drop);
    }
    let exe = std::env::current_exe().map_err(|error| says!("this program is not found ({error})", error = error.to_string()))?;
    let folder = msi.parent().ok_or_else(|| says!("the installer is in no folder"))?;
    let copy = folder.join(exe.file_name().ok_or_else(|| says!("this program has no name"))?);
    match std::fs::copy(&exe, &copy) {
        Ok(_) => {}
        Err(error) if error.raw_os_error() == Some(SHARING_VIOLATION) => {
            return Err(says!("another window of LabCraft is installing this update"));
        }
        Err(_) => return installer(msi).map(drop),
    }
    let finish = Finish { window: std::process::id(), msi: msi.to_path_buf(), exe, options };
    let mut command = Command::new(&copy);
    // Not in the installed folder, which the installer replaces.
    command.args(finish.command_line()).current_dir(folder).stdin(Stdio::null()).stdout(Stdio::piped());
    match command.spawn() {
        Ok(copy) => started(copy),
        Err(_) => installer(msi).map(drop),
    }
}

/// Reads the line that the copy says.
fn started(mut copy: Child) -> Result<(), kit_i18n::Said> {
    let mut line = String::new();
    if let Some(output) = copy.stdout.take() {
        let _ = std::io::BufReader::new(output).read_line(&mut line);
    }
    match line.trim() {
        STARTED => Ok(()),
        "" => Err(says!("the program that waits for the installer stopped")),
        why => Err(kit_i18n::Said::message(why.to_owned())),
    }
}

/// Starts `msiexec` on `msi`.
fn installer(msi: &Path) -> Result<Child, kit_i18n::Said> {
    let mut command = install::msiexec(msi);
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    command.spawn().map_err(|error| says!("the Windows Installer cannot start ({error})", error = error.to_string()))
}

/// The work of the copy: whether it did all of it.
pub fn finish(finish: &Finish) -> bool {
    let mut out = std::io::stdout();
    let mut installer = match installer(&finish.msi) {
        Ok(installer) => installer,
        Err(why) => {
            let _ = writeln!(out, "{}", why.english());
            return false;
        }
    };
    let _ = writeln!(out, "{STARTED}");
    let _ = out.flush();
    // The window first, which closes now: once it is gone, Windows may give its number to another process.
    if !exited(finish.window, WINDOW_BOUND) {
        return false;
    }
    let Some(code) = ended(&mut installer, INSTALLER_BOUND) else { return false };
    let shown = |folder: &Path| std::fs::canonicalize(folder).is_ok_and(|root| labcraft_cli::attach::is_shown(&root));
    let Some(mut command) = again(finish, code, install::registered_exe(), shown) else { return true };
    command.spawn().is_ok()
}

/// The exit code of the installer, once it has ended; none past `bound`, or when it cannot be read.
fn ended(installer: &mut Child, bound: Duration) -> Option<i32> {
    if !exited(installer.id(), bound) {
        return None;
    }
    installer.try_wait().ok().flatten()?.code()
}

/// How LabCraft starts again after the installer ended with `code`: the program that the MSI `registered`, else the one
/// that was there. None when neither is on the disk, or when a window shows the project already (`shown`): the user
/// opened it meanwhile.
fn again(finish: &Finish, code: i32, registered: Option<PathBuf>, shown: impl Fn(&Path) -> bool) -> Option<Command> {
    let exe = registered.into_iter().chain([finish.exe.clone()]).find(|exe| exe.is_file())?;
    if finish.options.folder.as_deref().is_some_and(shown) {
        return None;
    }
    let mut command = Command::new(&exe);
    command.args(Options { after_update: (code != 0).then_some(code), ..finish.options.clone() }.command_line());
    // As the shortcut of the Start menu starts it, and not in the folder of the download.
    if let Some(folder) = exe.parent() {
        command.current_dir(folder);
    }
    // The other end of its standard output closed with the window.
    command.stdout(Stdio::null());
    Some(command)
}

/// Whether `process` ended within `bound`.
#[cfg(windows)]
fn exited(process: u32, bound: Duration) -> bool {
    craft_update::process::wait_for_exit(process, bound)
}

/// Never outside Windows, where no copy is started.
#[cfg(not(windows))]
fn exited(_: u32, _: Duration) -> bool {
    false
}

/// What the window says when it opens again after an installer that did not end with 0.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    /// A line of the window: nothing went wrong.
    Line(kit_i18n::Said),
    /// Why the update stopped, for its dialog.
    Stopped(kit_i18n::Said),
}

/// What the exit `code` of Windows Installer says to the user of `version`, the one that opened again; `logs`: the folder
/// of the downloads, where its log is.
pub fn said(code: i32, version: &str, logs: &Path) -> Option<Said> {
    match code {
        0 => None,
        1602 => Some(Said::Line(says!("The update was cancelled: this is still LabCraft {version}", version))),
        // Installed, but a file in use is replaced when the computer restarts.
        1641 | 3010 => Some(Said::Line(says!("Restart the computer to finish the update of LabCraft"))),
        1618 => Some(Said::Stopped(says!("Windows is installing another program: wait for its end, then try again"))),
        code => Some(Said::Stopped(says!(
            "the Windows Installer ended with the error {code}, and this is still LabCraft {version}; its log is under {logs}",
            code,
            version,
            logs = logs.display(),
        ))),
    }
}

/// Whether this process has the rights of an administrator: only then does Windows not refuse it the settings of the
/// account `LocalService` (`S-1-5-19`). What it starts would have them too, so LabCraft does not open again.
#[cfg(windows)]
pub fn is_administrator() -> bool {
    use winreg::RegKey;
    use winreg::enums::{HKEY_USERS, KEY_READ};
    let read = RegKey::predef(HKEY_USERS).open_subkey_with_flags("S-1-5-19", KEY_READ);
    // Any other error proves nothing: LabCraft would rather not open again than open with those rights.
    !read.is_err_and(|error| error.kind() == std::io::ErrorKind::PermissionDenied)
}

#[cfg(not(windows))]
pub fn is_administrator() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("labcraft-reopen-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn finish_of(exe: &Path) -> Finish {
        let options = Options { lib_paths: vec![r"D:\mes libs".into()], folder: Some(r"D:\Équipe A\banc d'essai".into()), ..Options::default() };
        Finish { window: 4321, msi: r"C:\Temp\labcraft-update\0.10.0\labcraft-windows-x64.msi".into(), exe: exe.to_path_buf(), options }
    }

    fn line(command: &Command) -> Vec<String> {
        command.get_args().map(|arg| arg.to_string_lossy().into_owned()).collect()
    }

    #[test]
    fn the_command_line_of_the_copy_reads_back() {
        let finish = finish_of(Path::new(r"C:\Program Files\LabCraft\labcraft.exe"));
        let written = finish.command_line();
        assert_eq!(written.first().unwrap(), "--finish-update");
        assert_eq!(Finish::read(&written), Some(finish));
        assert_eq!(Finish::read(&written[..3]), None, "cut short");
        assert_eq!(Finish::read(&["--".into(), "1".into(), "a".into(), "b".into()]), None);
        assert_eq!(Finish::read(&[FINISH.into(), "x".into(), "a".into(), "b".into()]), None, "no process");
    }

    #[test]
    fn the_project_opens_again_in_the_program_that_the_msi_registered() {
        let folder = scratch("again");
        let (old, new) = (folder.join("old.exe"), folder.join("new.exe"));
        std::fs::write(&old, "").unwrap();
        std::fs::write(&new, "").unwrap();
        let finish = finish_of(&old);
        let nobody = |_: &Path| false;
        let project = ["--lib-path", r"D:\mes libs", "--", r"D:\Équipe A\banc d'essai"];

        let command = again(&finish, 0, Some(new.clone()), nobody).unwrap();
        assert_eq!((command.get_program(), line(&command)), (new.as_os_str(), project.map(str::to_owned).to_vec()));
        assert_eq!(command.get_current_dir(), Some(folder.as_path()));

        // Cancelled: the version that was there, which is told how the installer ended.
        let command = again(&finish, 1602, Some(old.clone()), nobody).unwrap();
        assert_eq!(command.get_program(), old.as_os_str());
        assert_eq!(line(&command), ["--lib-path", r"D:\mes libs", "--after-update", "1602", "--", r"D:\Équipe A\banc d'essai"]);

        // Nothing registered, or a program that is gone: the one that was there.
        assert_eq!(again(&finish, 0, None, nobody).unwrap().get_program(), old.as_os_str());
        assert_eq!(again(&finish, 0, Some(folder.join("gone.exe")), nobody).unwrap().get_program(), old.as_os_str());
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(again(&finish, 1603, Some(new), nobody).is_none(), "no program is left");
    }

    #[test]
    fn a_project_opened_by_hand_meanwhile_does_not_open_twice() {
        let folder = scratch("twice");
        let exe = folder.join("labcraft.exe");
        std::fs::write(&exe, "").unwrap();
        let mut finish = finish_of(&exe);
        let shown = |folder: &Path| folder == Path::new(r"D:\Équipe A\banc d'essai");
        assert!(again(&finish, 0, None, shown).is_none());
        // The start page has no project to look for.
        finish.options.folder = None;
        assert!(again(&finish, 0, None, |_| true).is_some());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// Which of the two is said, and its English.
    fn english(said: Option<Said>) -> Option<(&'static str, String)> {
        said.map(|said| match said {
            Said::Line(line) => ("line", line.english()),
            Said::Stopped(why) => ("stopped", why.english()),
        })
    }

    /// The codes are those of Windows Installer (learn.microsoft.com, "MsiExec.exe and InstMsi.exe error messages").
    #[test]
    fn the_end_of_the_installer_is_said_unless_it_installed() {
        let logs = Path::new("LOGS");
        assert_eq!(said(0, "0.9.0", logs), None);
        assert_eq!(english(said(1602, "0.9.0", logs)), Some(("line", "The update was cancelled: this is still LabCraft 0.9.0".to_owned())));
        let restart = Some(("line", "Restart the computer to finish the update of LabCraft".to_owned()));
        assert_eq!((english(said(3010, "0.9.0", logs)), english(said(1641, "0.9.0", logs))), (restart.clone(), restart));
        let busy = "Windows is installing another program: wait for its end, then try again";
        assert_eq!(english(said(1618, "0.9.0", logs)), Some(("stopped", busy.to_owned())));
        let failed = "the Windows Installer ended with the error 1603, and this is still LabCraft 0.9.0; its log is under LOGS";
        assert_eq!(english(said(1603, "0.9.0", logs)), Some(("stopped", failed.to_owned())));
    }

    #[cfg(windows)]
    fn shell(script: &str) -> Command {
        let mut command = Command::new("cmd");
        command.args(["/D", "/C", script]).stdin(Stdio::null()).stdout(Stdio::piped());
        command
    }

    /// `cmd` plays the installer: it installs, is cancelled, fails, then never ends.
    #[cfg(windows)]
    #[test]
    fn the_copy_waits_for_the_end_of_the_installer_and_no_longer_than_its_bound() {
        for code in [0, 1602, 1603] {
            let mut installer = shell(&format!("exit {code}")).spawn().unwrap();
            assert_eq!(ended(&mut installer, Duration::from_secs(60)), Some(code));
        }
        let mut installer = shell("pause").stdin(Stdio::piped()).spawn().unwrap();
        assert_eq!(ended(&mut installer, Duration::from_millis(300)), None);
        installer.kill().unwrap();
        installer.wait().unwrap();
    }

    /// `cmd` plays the copy.
    #[cfg(windows)]
    #[test]
    fn the_window_closes_only_when_the_copy_says_that_the_installer_runs() {
        let started = |script: &str| super::started(shell(script).spawn().unwrap()).map_err(|why| why.english());
        assert_eq!(started("echo started"), Ok(()));
        assert_eq!(started("echo the Windows Installer cannot start"), Err("the Windows Installer cannot start".to_owned()));
        assert_eq!(started("exit 1"), Err("the program that waits for the installer stopped".to_owned()));
    }
}
