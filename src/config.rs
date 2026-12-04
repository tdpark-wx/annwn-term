use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Window height as a percentage of the monitor height.
    pub height_percent: u32,
    /// Window width as a percentage of the monitor width.
    pub width_percent: u32,
    /// Shell to run; empty means $SHELL (or /bin/sh).
    pub shell: String,
    /// Pango font description, e.g. "Monospace 12"; empty means system default.
    pub font: String,
    pub scrollback: u32,
    /// Background opacity from 0.0 (transparent) to 1.0 (opaque); text stays opaque.
    pub opacity: f64,
    /// Size in pixels of standalone/detached windows.
    pub window_width: u32,
    pub window_height: u32,
    /// "standard": Shift-Ctrl-C/V copy/paste. "smart": Ctrl-C copies when text is
    /// selected (else SIGINT), Ctrl-V pastes. "swap": Ctrl-C/V copy/paste and
    /// Shift-Ctrl-C/V send ^C/^V.
    pub copy_paste: String,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            height_percent: 40,
            width_percent: 100,
            shell: String::new(),
            font: String::new(),
            scrollback: 10000,
            opacity: 1.0,
            window_width: 1000,
            window_height: 600,
            copy_paste: "standard".into(),
        }
    }
}

impl Config {
    pub fn path() -> PathBuf {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("annwn").join("config.yaml")
    }

    pub fn parse(text: &str) -> Result<Config, serde_yaml::Error> {
        let mut c: Config = serde_yaml::from_str(text)?;
        c.height_percent = c.height_percent.clamp(5, 100);
        c.width_percent = c.width_percent.clamp(5, 100);
        c.window_width = c.window_width.max(200);
        c.window_height = c.window_height.max(100);
        c.opacity = if c.opacity.is_finite() { c.opacity.clamp(0.0, 1.0) } else { 1.0 };
        if !["standard", "smart", "swap"].contains(&c.copy_paste.as_str()) {
            c.copy_paste = "standard".into();
        }
        Ok(c)
    }

    /// Loads the config, writing defaults if the file is missing.
    pub fn load() -> Config {
        let path = Self::path();
        match std::fs::read_to_string(&path) {
            Ok(text) => Self::parse(&text).unwrap_or_else(|e| {
                eprintln!("annwn: invalid {}: {e}; using defaults", path.display());
                Config::default()
            }),
            Err(_) => {
                let c = Config::default();
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                if let Ok(text) = serde_yaml::to_string(&c) {
                    let _ = std::fs::write(&path, text);
                }
                c
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_yaml_uses_defaults() {
        let c = Config::parse("height_percent: 55\n").unwrap();
        assert_eq!(c.height_percent, 55);
        assert_eq!(c.width_percent, 100);
        assert_eq!(c.scrollback, 10000);
        assert_eq!((c.window_width, c.window_height), (1000, 600));
    }

    #[test]
    fn opacity_is_clamped() {
        assert_eq!(Config::parse("opacity: 0.8\n").unwrap().opacity, 0.8);
        assert_eq!(Config::parse("opacity: 3\n").unwrap().opacity, 1.0);
        assert_eq!(Config::parse("opacity: -1\n").unwrap().opacity, 0.0);
        assert_eq!(Config::default().opacity, 1.0);
    }

    #[test]
    fn percent_is_clamped() {
        let c = Config::parse("height_percent: 500\nwidth_percent: 0\n").unwrap();
        assert_eq!(c.height_percent, 100);
        assert_eq!(c.width_percent, 5);
    }
}
