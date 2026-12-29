//! The computer that a report names (commands.md 6.8): its operating system, read where the system writes its version, and the
//! folder of the user, which a report writes `~`.

use labcraft_engine::bug_report::Machine;

/// This computer. A version that does not read leaves the name of the system alone.
pub fn machine() -> Machine {
    let home = std::env::home_dir().map(|home| home.display().to_string());
    Machine { system: system().unwrap_or_else(|| std::env::consts::OS.to_owned()), home }
}

#[cfg(windows)]
fn system() -> Option<String> {
    use winreg::RegKey;
    use winreg::enums::HKEY_LOCAL_MACHINE;
    let key = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion").ok()?;
    let build: String = key.get_value("CurrentBuildNumber").ok()?;
    Some(windows(&key.get_value::<String, _>("ProductName").unwrap_or_default(), &build))
}

#[cfg(target_os = "macos")]
fn system() -> Option<String> {
    macos(&std::fs::read_to_string("/System/Library/CoreServices/SystemVersion.plist").ok()?)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn system() -> Option<String> {
    linux(&std::fs::read_to_string("/etc/os-release").ok()?)
}

/// Windows 11 keeps the product name of Windows 10: its first build is 22000.
#[cfg(any(windows, test))]
fn windows(product: &str, build: &str) -> String {
    let eleven = build.parse::<u32>().is_ok_and(|build| build >= 22_000) && !product.contains("Server");
    let name = if eleven { "Windows 11" } else { product };
    format!("{} (10.0.{build})", if name.is_empty() { "Windows" } else { name })
}

/// `PRETTY_NAME` of `os-release`.
#[cfg(any(not(any(windows, target_os = "macos")), test))]
fn linux(release: &str) -> Option<String> {
    let name = release.lines().find_map(|line| line.strip_prefix("PRETTY_NAME="))?.trim().trim_matches(['"', '\'']);
    (!name.is_empty()).then(|| name.to_owned())
}

/// `ProductVersion` of `SystemVersion.plist`.
#[cfg(any(target_os = "macos", test))]
fn macos(plist: &str) -> Option<String> {
    let after = plist.split_once("<key>ProductVersion</key>")?.1;
    let version = after.split_once("<string>")?.1.split_once("</string>")?.0;
    Some(format!("macOS {}", version.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_system_is_named_with_its_version() {
        assert_eq!(windows("Windows 10 Pro", "22631"), "Windows 11 (10.0.22631)");
        assert_eq!(windows("Windows 10 Pro", "19045"), "Windows 10 Pro (10.0.19045)");
        assert_eq!(windows("Windows Server 2025 Standard", "26100"), "Windows Server 2025 Standard (10.0.26100)");
        assert_eq!(windows("", "x"), "Windows (10.0.x)");
        assert_eq!(linux("NAME=\"Ubuntu\"\nPRETTY_NAME=\"Ubuntu 24.04.1 LTS\"\n").as_deref(), Some("Ubuntu 24.04.1 LTS"));
        assert_eq!(linux("NAME=x\n"), None);
        assert_eq!(macos("<dict><key>ProductVersion</key>\n\t<string>15.2</string></dict>").as_deref(), Some("macOS 15.2"));
        assert_eq!(macos("<dict/>"), None);
        assert!(!machine().system.is_empty());
    }
}
