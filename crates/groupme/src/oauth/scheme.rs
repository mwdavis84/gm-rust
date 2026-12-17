//! Make the OS open `crabme://` links with this executable.
//!
//! - Windows: a per-user registration under `HKCU\Software\Classes\crabme`,
//!   refreshed at each sign-in so it follows the executable that is signing in.
//! - Linux: the packaged desktop entry declares `x-scheme-handler/crabme`.
//!   Run `xdg-mime default CrabMe.desktop x-scheme-handler/crabme` once.
//! - macOS: delivers links as Apple Events rather than arguments, which the
//!   app does not handle yet, so browser sign-in is unavailable there.

/// Best effort: sign-in still opens the browser if this fails, and the relay
/// page then says to return to CrabMe.
#[cfg(windows)]
pub(super) fn register() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let _ = write(&exe.to_string_lossy());
}

#[cfg(windows)]
fn write(exe: &str) -> std::io::Result<()> {
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};
    let classes = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(r"Software\Classes", winreg::enums::KEY_CREATE_SUB_KEY)?;
    let (key, _) = classes.create_subkey("crabme")?;
    key.set_value("", &"URL:CrabMe")?;
    key.set_value("URL Protocol", &"")?;
    let (command, _) = key.create_subkey(r"shell\open\command")?;
    command.set_value("", &command_line(exe))
}

/// The command Windows runs for a link: the quoted executable and URL.
#[cfg(windows)]
fn command_line(exe: &str) -> String {
    format!("\"{exe}\" \"%1\"")
}

#[cfg(not(windows))]
pub(super) fn register() {}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn command_quotes_the_executable_and_link() {
        assert_eq!(
            super::command_line(r"C:\Program Files\CrabMe\CrabMe.exe"),
            r#""C:\Program Files\CrabMe\CrabMe.exe" "%1""#
        );
    }
}
