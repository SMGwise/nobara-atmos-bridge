use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};

pub fn launch_daw(exe: &Path) -> io::Result<Child> {
    let mut command = Command::new("wine");
    command.arg(exe);
    if let Some(prefix) = wine_prefix(exe) {
        command.env("WINEPREFIX", prefix);
    }
    command.spawn()
}

/// The Wine prefix a program is installed in, if it is inside one.
fn wine_prefix(exe: &Path) -> Option<PathBuf> {
    exe.ancestors()
        .find(|dir| dir.file_name().is_some_and(|name| name == "drive_c"))
        .and_then(Path::parent)
        .map(Path::to_path_buf)
}

/// PipeWire runs as a user service, so its dropouts are in the user journal.
pub fn recent_dropouts(seconds: u64) -> usize {
    Command::new("journalctl")
        .args([
            "--user",
            "-u",
            "pipewire",
            "-u",
            "pipewire-pulse",
            "-o",
            "cat",
        ])
        .arg(format!("--since=-{seconds}s"))
        .output()
        .map(|out| {
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .filter(|line| line.to_lowercase().contains("xrun"))
                .count()
        })
        .unwrap_or(0)
}

pub fn set_cpu_performance_mode() -> Result<(), String> {
    let script = "for f in /sys/devices/system/cpu/cpu*/cpufreq/scaling_governor; do \
                  echo performance > \"$f\" || exit 1; done";
    let output = Command::new("pkexec")
        .args(["sh", "-c", script])
        .output()
        .map_err(|e| format!("could not run pkexec: {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_wine_prefix() {
        let inside = Path::new("/media/usb/wine/drive_c/Program Files/Ableton/Live.exe");
        assert_eq!(wine_prefix(inside), Some(PathBuf::from("/media/usb/wine")));
        assert_eq!(wine_prefix(Path::new("/home/me/ABLETON/Live.exe")), None);
    }
}
