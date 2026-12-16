use anyhow::Context;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Hemisphere {
    #[default]
    North,
    South,
}

impl std::fmt::Display for Hemisphere {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::North => write!(f, "north"),
            Self::South => write!(f, "south"),
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Mood {
    #[default]
    Auto,
    Dark,
    Bright,
    Any,
}

impl std::fmt::Display for Mood {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Auto => write!(f, "auto"),
            Self::Dark => write!(f, "dark"),
            Self::Bright => write!(f, "bright"),
            Self::Any => write!(f, "any"),
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct AppData {
    pub config: Config,
    pub state: State,
    #[serde(default)]
    pub history: Vec<Wallpaper>,
    #[serde(default)]
    pub blocked_ids: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    pub unsplash_access_key: String,
    pub collections: Vec<String>,
    pub custom_collections: Vec<(String, String)>,
    pub interval_minutes: u64,
    pub retention_days: Option<u64>,
    pub lockscreen_enabled: bool,
    pub lockscreen_collections: Vec<String>,
    pub seasonal_enabled: bool,
    pub hemisphere: Hemisphere,
    pub seasonal_ratio: u8,
    pub mood: Mood,
    pub min_width: u32,
}

impl Config {}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct State {
    pub is_running: bool,
    pub next_run_at: String, // ISO-8601
    pub last_run_at: String, // ISO-8601
    pub current_wallpaper_id: Option<String>,
    pub current_history_index: usize,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub window_sizes: std::collections::BTreeMap<String, [f32; 2]>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Wallpaper {
    pub id: String,
    pub filename: String,
    pub applied_at: String, // ISO-8601
    pub title: Option<String>,
    pub author: Option<String>,
    pub url: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            unsplash_access_key: String::new(),
            collections: vec![
                "1065976".to_string(),
                "3330448".to_string(),
                "894".to_string(),
            ],
            custom_collections: Vec::new(),
            interval_minutes: 1440,
            retention_days: Some(7),
            lockscreen_enabled: true,
            lockscreen_collections: Vec::new(),
            seasonal_enabled: true,
            hemisphere: Hemisphere::North,
            seasonal_ratio: 70,
            mood: Mood::Auto,
            min_width: 1920,
        }
    }
}

impl Default for State {
    fn default() -> Self {
        Self {
            is_running: true,
            next_run_at: chrono::Utc::now().to_rfc3339(),
            last_run_at: chrono::Utc::now().to_rfc3339(),
            current_wallpaper_id: None,
            current_history_index: 0,
            window_sizes: std::collections::BTreeMap::new(),
        }
    }
}

impl AppData {
    /// Get the data directory for wallpapers and other app data
    /// - Linux: ~/.local/share/wallp/
    /// - Windows: %LOCALAPPDATA%\wallp\
    ///
    /// # Errors
    ///
    /// Returns an error if `BaseDirs` cannot be determined.
    pub fn get_data_dir() -> anyhow::Result<PathBuf> {
        let base_dirs =
            directories::BaseDirs::new().context("Could not determine base directories")?;
        #[cfg(target_os = "windows")]
        {
            Ok(base_dirs.data_local_dir().join("wallp"))
        }
        #[cfg(not(target_os = "windows"))]
        {
            Ok(base_dirs.data_dir().join("wallp"))
        }
    }

    /// Get the config directory
    /// - Linux: ~/.config/wallp/
    /// - Windows: %LOCALAPPDATA%\wallp\
    ///
    /// # Errors
    ///
    /// Returns an error if `BaseDirs` cannot be determined.
    pub fn get_config_dir() -> anyhow::Result<PathBuf> {
        let base_dirs =
            directories::BaseDirs::new().context("Could not determine base directories")?;
        #[cfg(target_os = "linux")]
        {
            Ok(base_dirs.config_dir().join("wallp"))
        }
        #[cfg(target_os = "windows")]
        {
            Ok(base_dirs.data_local_dir().join("wallp"))
        }
        #[cfg(target_os = "macos")]
        {
            Ok(base_dirs.data_dir().join("wallp"))
        }
    }

    /// Get the config file path
    ///
    /// # Errors
    ///
    /// Returns an error if the config directory cannot be determined.
    pub fn get_config_path() -> anyhow::Result<PathBuf> {
        Ok(Self::get_config_dir()?.join("wallp.json"))
    }

    /// Get the binary directory (Linux only)
    /// - Linux: ~/.local/bin/
    /// - Windows/macOS: returns error (not applicable)
    ///
    /// # Errors
    ///
    /// Returns an error if `BaseDirs` cannot be determined.
    #[cfg(target_os = "linux")]
    pub fn get_binary_dir() -> anyhow::Result<PathBuf> {
        let base_dirs =
            directories::BaseDirs::new().context("Could not determine base directories")?;
        base_dirs
            .executable_dir()
            .map(std::path::Path::to_path_buf)
            .context("Could not determine executable directory")
    }

    #[cfg(not(target_os = "linux"))]
    #[allow(dead_code, clippy::missing_errors_doc)]
    pub fn get_binary_dir() -> anyhow::Result<PathBuf> {
        anyhow::bail!("Binary directory only applicable on Linux")
    }

    /// Load configuration from the default config path.
    ///
    /// # Errors
    ///
    /// Returns an error if the config file cannot be read or parsed.
    pub fn load() -> anyhow::Result<Self> {
        let path = Self::get_config_path()?;
        Self::load_from(&path)
    }

    /// Load configuration from a specific path, returning defaults if the file does not exist.
    ///
    /// # Errors
    ///
    /// Returns an error if the file exists but cannot be read or parsed.
    pub fn load_from(path: &std::path::Path) -> anyhow::Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }

        let content = fs::read_to_string(path).context("Failed to read wallp.json")?;
        let clean = content.strip_prefix('\u{feff}').unwrap_or(&content);

        let data: Self = serde_json::from_str(clean).context("Failed to parse wallp.json")?;

        Ok(data)
    }

    ///
    /// # Errors
    ///
    /// Returns an error if the config directory cannot be created, serialized, or written.
    pub fn save(&self) -> anyhow::Result<()> {
        let path = Self::get_config_path()?;
        self.save_to(&path)
    }

    /// Atomically write configuration to a specific path via a sibling temporary file.
    ///
    /// # Errors
    ///
    /// Returns an error if the parent directory cannot be created, serialized, or written.
    pub fn save_to(&self, path: &std::path::Path) -> anyhow::Result<()> {
        let dir = path.parent().context("Config path has no parent")?;

        fs::create_dir_all(dir).context("Failed to create config directory")?;

        let content = serde_json::to_string_pretty(self).context("Failed to serialize config")?;

        let tmp_name = format!("wallp.json.tmp.{}", std::process::id());
        let tmp_path = dir.join(tmp_name);

        fs::write(&tmp_path, &content).context("Failed to write temporary config file")?;

        if let Err(rename_err) = fs::rename(&tmp_path, path) {
            // Fallback for filesystems where rename over an existing file is not supported
            let write_res = fs::write(path, &content);
            let _ = fs::remove_file(&tmp_path);
            write_res.with_context(|| {
                format!("Failed to write wallp.json after rename failed: {rename_err}")
            })?;
        }

        Ok(())
    }

    /// Clean up old wallpapers that exceed `retention_days`
    ///
    /// # Errors
    /// Returns an error if removing old wallpapers fails or the data directory cannot be fetched.
    pub fn cleanup_old_wallpapers(&mut self) -> anyhow::Result<u32> {
        let data_dir = Self::get_data_dir()?;
        Ok(self.cleanup_old_wallpapers_in(&data_dir))
    }

    /// Internal logic for cleaning up old wallpapers. Exposed for testing.
    ///
    /// # Errors
    /// Returns an error if removing old wallpapers fails.
    pub fn cleanup_old_wallpapers_in(&mut self, data_dir: &std::path::Path) -> u32 {
        let Some(retention) = self.config.retention_days else {
            return 0; // Keep forever
        };
        let wallpapers_dir = data_dir.join("wallpapers");
        let mut removed_count = 0;

        if retention == 0 {
            // Delete all but the most recent wallpaper
            if self.history.len() > 1 {
                let to_remove: Vec<_> = self.history.drain(0..self.history.len() - 1).collect();
                for wallpaper in to_remove {
                    let file_path = wallpapers_dir.join(&wallpaper.filename);
                    if file_path.exists() {
                        if let Err(e) = fs::remove_file(&file_path) {
                            eprintln!(
                                "Warning: Failed to delete old wallpaper file {}: {}",
                                wallpaper.filename, e
                            );
                        } else {
                            removed_count += 1;
                        }
                    }
                }
            }
        } else {
            #[allow(clippy::cast_possible_wrap)]
            let cutoff_date = chrono::Utc::now() - chrono::Duration::days(retention as i64);

            self.history.retain(|wallpaper| {
                if let Ok(applied_at) = chrono::DateTime::parse_from_rfc3339(&wallpaper.applied_at)
                    && applied_at < cutoff_date
                {
                    let file_path = wallpapers_dir.join(&wallpaper.filename);
                    if file_path.exists() {
                        if let Err(e) = fs::remove_file(&file_path) {
                            eprintln!(
                                "Warning: Failed to delete old wallpaper file {}: {}",
                                wallpaper.filename, e
                            );
                        } else {
                            removed_count += 1;
                        }
                    }
                    return false; // Remove from history
                }
                true // Keep in history
            });
        }

        // Re-sync current_history_index with current_wallpaper_id if possible
        if let Some(current_id) = &self.state.current_wallpaper_id
            && let Some(pos) = self.history.iter().position(|w| &w.id == current_id)
        {
            self.state.current_history_index = pos;
        } else if self.state.current_history_index >= self.history.len() {
            self.state.current_history_index = self.history.len().saturating_sub(1);
        }

        removed_count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_config_default() {
        let config = Config::default();
        assert_eq!(config.unsplash_access_key, "");
        assert_eq!(config.collections.len(), 3);
        assert_eq!(config.interval_minutes, 1440);
        assert_eq!(config.retention_days, Some(7));
        assert!(config.lockscreen_enabled);
        assert_eq!(config.lockscreen_collections, Vec::<String>::new());
    }

    #[test]
    fn test_state_default() {
        let state = State::default();
        assert!(state.is_running);
        assert!(state.next_run_at.contains('T'));
        assert!(state.last_run_at.contains('T'));
        assert!(state.current_wallpaper_id.is_none());
        assert_eq!(state.current_history_index, 0);
    }

    #[test]
    fn test_app_data_default() {
        let app_data = AppData::default();
        assert_eq!(app_data.history.len(), 0);
    }

    #[test]
    fn test_config_serialization() -> anyhow::Result<()> {
        let config = Config::default();
        let serialized = serde_json::to_string(&config)?;
        let deserialized: Config = serde_json::from_str(&serialized)?;
        assert_eq!(config.unsplash_access_key, deserialized.unsplash_access_key);
        assert_eq!(config.collections, deserialized.collections);
        Ok(())
    }

    #[test]
    fn test_wallpaper_serialization() -> anyhow::Result<()> {
        let wallpaper = Wallpaper {
            id: "test_id".to_string(),
            filename: "test.jpg".to_string(),
            applied_at: "2024-01-01T00:00:00Z".to_string(),
            title: Some("Test Title".to_string()),
            author: Some("Test Author".to_string()),
            url: Some("https://example.com".to_string()),
        };
        let serialized = serde_json::to_string(&wallpaper)?;
        let deserialized: Wallpaper = serde_json::from_str(&serialized)?;
        assert_eq!(wallpaper.id, deserialized.id);
        assert_eq!(wallpaper.filename, deserialized.filename);
        assert_eq!(wallpaper.title, deserialized.title);
        Ok(())
    }

    #[test]
    fn test_app_data_serialization() -> anyhow::Result<()> {
        let app_data = AppData::default();
        let serialized = serde_json::to_string(&app_data)?;
        let deserialized: AppData = serde_json::from_str(&serialized)?;
        assert_eq!(
            app_data.config.unsplash_access_key,
            deserialized.config.unsplash_access_key
        );
        Ok(())
    }

    #[test]
    fn test_cleanup_old_wallpapers_keep_forever() -> anyhow::Result<()> {
        let temp_dir = tempfile::TempDir::new()?;
        let mut app_data = AppData::default();
        app_data.config.retention_days = None;
        app_data.history.push(Wallpaper {
            id: "1".to_string(),
            filename: "1.jpg".to_string(),
            applied_at: "2010-01-01T00:00:00Z".to_string(), // very old
            title: None,
            author: None,
            url: None,
        });

        let removed = app_data.cleanup_old_wallpapers_in(temp_dir.path());
        assert_eq!(removed, 0);
        assert_eq!(app_data.history.len(), 1);
        Ok(())
    }

    #[test]
    fn test_cleanup_old_wallpapers_zero_retention() -> anyhow::Result<()> {
        let temp_dir = tempfile::TempDir::new()?;
        let wallpapers_dir = temp_dir.path().join("wallpapers");
        std::fs::create_dir_all(&wallpapers_dir)?;

        let mut app_data = AppData::default();
        app_data.config.retention_days = Some(0);

        for i in 1..=3 {
            let filename = format!("{i}.jpg");
            std::fs::write(wallpapers_dir.join(&filename), "data")?;
            app_data.history.push(Wallpaper {
                id: i.to_string(),
                filename,
                applied_at: chrono::Utc::now().to_rfc3339(),
                title: None,
                author: None,
                url: None,
            });
        }

        let removed = app_data.cleanup_old_wallpapers_in(temp_dir.path());
        assert_eq!(removed, 2);
        assert_eq!(app_data.history.len(), 1);
        assert_eq!(app_data.history[0].id, "3");

        assert!(!wallpapers_dir.join("1.jpg").exists());
        assert!(!wallpapers_dir.join("2.jpg").exists());
        assert!(wallpapers_dir.join("3.jpg").exists());
        Ok(())
    }

    #[test]
    fn test_cleanup_old_wallpapers_standard_retention() -> anyhow::Result<()> {
        let temp_dir = tempfile::TempDir::new()?;
        let wallpapers_dir = temp_dir.path().join("wallpapers");
        std::fs::create_dir_all(&wallpapers_dir)?;

        let mut app_data = AppData::default();
        app_data.config.retention_days = Some(3);

        let now = chrono::Utc::now();
        let old_time = now - chrono::Duration::days(5);
        let recent_time = now - chrono::Duration::days(1);

        std::fs::write(wallpapers_dir.join("old.jpg"), "data")?;
        app_data.history.push(Wallpaper {
            id: "old".to_string(),
            filename: "old.jpg".to_string(),
            applied_at: old_time.to_rfc3339(),
            title: None,
            author: None,
            url: None,
        });

        std::fs::write(wallpapers_dir.join("recent.jpg"), "data")?;
        app_data.history.push(Wallpaper {
            id: "recent".to_string(),
            filename: "recent.jpg".to_string(),
            applied_at: recent_time.to_rfc3339(),
            title: None,
            author: None,
            url: None,
        });

        let removed = app_data.cleanup_old_wallpapers_in(temp_dir.path());

        assert_eq!(removed, 1);
        assert_eq!(app_data.history.len(), 1);
        assert_eq!(app_data.history[0].id, "recent");

        assert!(!wallpapers_dir.join("old.jpg").exists());
        assert!(wallpapers_dir.join("recent.jpg").exists());
        Ok(())
    }

    #[test]
    fn test_save_to_atomic_roundtrip() -> anyhow::Result<()> {
        let temp_dir = tempfile::TempDir::new()?;
        let config_path = temp_dir.path().join("wallp.json");

        let mut app_data = AppData::default();
        app_data.config.unsplash_access_key = "secret_key_1234".to_string();
        app_data.save_to(&config_path)?;
        // Overwrite existing file atomically
        app_data.config.interval_minutes = 60;
        app_data.save_to(&config_path)?;

        let loaded: AppData = serde_json::from_str(&std::fs::read_to_string(&config_path)?)?;
        assert_eq!(loaded.config.interval_minutes, 60);
        assert_eq!(loaded.config.unsplash_access_key, "secret_key_1234");
        Ok(())
    }

    #[test]
    fn test_cleanup_resyncs_current_history_index() -> anyhow::Result<()> {
        let temp_dir = tempfile::TempDir::new()?;
        let wallpapers_dir = temp_dir.path().join("wallpapers");
        std::fs::create_dir_all(&wallpapers_dir)?;

        let mut app_data = AppData::default();
        app_data.config.retention_days = Some(3);

        let now = chrono::Utc::now();
        let old_time = (now - chrono::Duration::days(10)).to_rfc3339();
        let recent_time = (now - chrono::Duration::days(1)).to_rfc3339();

        for (id, applied_at) in [
            ("old1", &old_time),
            ("old2", &old_time),
            ("current", &recent_time),
            ("newer", &recent_time),
        ] {
            let filename = format!("{id}.jpg");
            std::fs::write(wallpapers_dir.join(&filename), "data")?;
            app_data.history.push(Wallpaper {
                id: id.to_string(),
                filename,
                applied_at: applied_at.clone(),
                title: None,
                author: None,
                url: None,
            });
        }

        app_data.state.current_history_index = 2;
        app_data.state.current_wallpaper_id = Some("current".to_string());

        let removed = app_data.cleanup_old_wallpapers_in(temp_dir.path());
        assert_eq!(removed, 2);
        assert_eq!(app_data.history.len(), 2);
        assert_eq!(app_data.state.current_history_index, 0);
        assert_eq!(
            app_data.history[app_data.state.current_history_index].id,
            "current"
        );
        Ok(())
    }
}
