use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};
use std::{env, fs, io};

/// `daw_path_relative` lets the DAW be found again when the app and the DAW
/// share a drive that is mounted somewhere else.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    daw_path: PathBuf,
    daw_path_relative: PathBuf,
    pub output_device: Option<String>,
}

impl Config {
    pub fn load(base: &Path) -> Result<Self, String> {
        let path = config_path(base);
        match fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    pub fn save(&self, base: &Path) -> io::Result<()> {
        let path = config_path(base);
        fs::create_dir_all(base.join("configs"))?;
        fs::write(path, serde_json::to_string_pretty(self)?)
    }

    pub fn set_daw(&mut self, base: &Path, path: PathBuf) {
        self.daw_path_relative = relative_to(base, &path);
        self.daw_path = path;
    }

    pub fn daw(&self, base: &Path) -> Option<PathBuf> {
        if self.daw_path.as_os_str().is_empty() {
            return None;
        }
        if !self.daw_path.exists() && !self.daw_path_relative.as_os_str().is_empty() {
            if let Ok(path) = base.join(&self.daw_path_relative).canonicalize() {
                return Some(path);
            }
        }
        Some(self.daw_path.clone())
    }
}

fn config_path(base: &Path) -> PathBuf {
    base.join("configs/bridge_config.json")
}

/// The nearest folder at or above the executable that contains `configs`,
/// so both `./atmos-bridge` and `target/release/atmos-bridge` share settings.
pub fn base_dir() -> PathBuf {
    let exe = env::current_exe().unwrap_or_default();
    let exe_dir = exe.parent().unwrap_or(Path::new("."));
    exe_dir
        .ancestors()
        .find(|dir| dir.join("configs").is_dir())
        .unwrap_or(exe_dir)
        .to_path_buf()
}

fn relative_to(base: &Path, path: &Path) -> PathBuf {
    let shared = base
        .components()
        .zip(path.components())
        .take_while(|(a, b)| a == b)
        .count();
    base.components()
        .skip(shared)
        .map(|_| Component::ParentDir)
        .chain(path.components().skip(shared))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_daw_after_drive_is_remounted() {
        let root = env::temp_dir().join(format!("atmos-bridge-test-{}", std::process::id()));
        let (old, new) = (root.join("old"), root.join("new"));
        fs::create_dir_all(old.join("bridge")).unwrap();
        fs::create_dir_all(old.join("Ableton")).unwrap();
        fs::write(old.join("Ableton/Live.exe"), "").unwrap();

        let mut config = Config::default();
        config.set_daw(&old.join("bridge"), old.join("Ableton/Live.exe"));
        config.save(&old.join("bridge")).unwrap();
        fs::rename(&old, &new).unwrap();

        let base = new.join("bridge");
        let found = Config::load(&base).unwrap().daw(&base).unwrap();
        assert_eq!(found, new.join("Ableton/Live.exe").canonicalize().unwrap());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn reads_config_written_by_the_python_version() {
        let text = r#"{"prefix": "~/.wine", "res": "1920x1080", "daw_path": "/x/Live.exe"}"#;
        let config: Config = serde_json::from_str(text).unwrap();
        assert_eq!(
            config.daw(Path::new("/b")),
            Some(PathBuf::from("/x/Live.exe"))
        );
    }
}
