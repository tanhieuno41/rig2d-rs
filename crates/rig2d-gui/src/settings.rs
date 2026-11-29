//! Editor preferences that outlive a session: last project, image folder, window
//! size, view toggles. A plain JSON file, no new dependency for it.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub last_project: Option<String>,
    pub image_dir: Option<String>,
    pub last_animation: Option<String>,
    /// The atlas that was open last: a skeleton JSON does not carry one, so the
    /// editor remembers the file itself.
    pub last_atlas: Option<String>,
    pub recent: Vec<String>,
    pub window: Option<[f32; 2]>,
    pub show_bones: bool,
    pub show_mesh: bool,
    pub show_images: bool,
    pub show_weights: bool,
    pub show_ghost: bool,
    pub looped: bool,
    pub autokey: bool,
    pub simulate_physics: bool,
    pub speed: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            last_project: None,
            image_dir: None,
            last_animation: None,
            last_atlas: None,
            recent: Vec::new(),
            window: None,
            show_bones: true,
            show_mesh: true,
            show_images: true,
            show_weights: false,
            show_ghost: false,
            looped: true,
            autokey: false,
            simulate_physics: true,
            speed: 1.0,
        }
    }
}

impl Settings {
    /// `%APPDATA%\rig2d\settings.json` on Windows, next to the executable elsewhere.
    pub fn path() -> PathBuf {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("rig2d").join("settings.json");
        }
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join("rig2d-settings.json")))
            .unwrap_or_else(|| PathBuf::from("rig2d-settings.json"))
    }

    /// Missing or unreadable settings fall back to defaults: a corrupt preferences
    /// file must never stop the editor from starting.
    pub fn load() -> Self {
        Self::load_from(&Self::path())
    }

    pub fn load_from(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            // A file written by another tool may start with a UTF-8 BOM, which
            // serde_json refuses; strip it rather than lose the preferences.
            .map(|text| text.trim_start_matches('\u{feff}').to_string())
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        self.save_to(&Self::path())
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(self).unwrap_or_default())
    }

    /// Remember a project, most recent first, without duplicates.
    pub fn remember(&mut self, project: &str) {
        self.recent.retain(|p| p != project);
        self.recent.insert(0, project.to_string());
        self.recent.truncate(8);
        self.last_project = Some(project.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_and_survive_damage() {
        let dir = std::env::temp_dir().join("rig2d-settings-test");
        let path = dir.join("settings.json");
        let _ = std::fs::remove_file(&path);

        let mut settings = Settings { image_dir: Some("E:/Spine/images".into()), window: Some([1200.0, 800.0]), ..Default::default() };
        settings.remember("E:/Spine/hero/hero.spine");
        settings.remember("E:/Spine/villain/villain.spine");
        settings.remember("E:/Spine/hero/hero.spine");
        assert_eq!(settings.recent, vec!["E:/Spine/hero/hero.spine", "E:/Spine/villain/villain.spine"]);
        settings.save_to(&path).unwrap();

        let loaded = Settings::load_from(&path);
        assert_eq!(loaded, settings, "what was saved is what comes back");
        assert_eq!(loaded.last_project.as_deref(), Some("E:/Spine/hero/hero.spine"));

        // A UTF-8 BOM (PowerShell's Set-Content, Notepad) must not lose the file.
        let mut bom = String::from("\u{feff}");
        bom.push_str(&std::fs::read_to_string(&path).unwrap_or_default());
        std::fs::write(&path, bom).unwrap();
        assert_eq!(Settings::load_from(&path), settings, "a BOM is not corruption");

        // Missing file, garbage file, and a partial file all fall back to defaults.
        assert_eq!(Settings::load_from(&dir.join("missing.json")), Settings::default());
        std::fs::write(&path, "{not json").unwrap();
        assert_eq!(Settings::load_from(&path), Settings::default());
        std::fs::write(&path, r#"{"show_bones":false}"#).unwrap();
        let partial = Settings::load_from(&path);
        assert!(!partial.show_bones);
        assert!(partial.show_images, "unmentioned fields keep their default");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn recent_list_is_bounded() {
        let mut settings = Settings::default();
        for i in 0..12 {
            settings.remember(&format!("project{i}"));
        }
        assert_eq!(settings.recent.len(), 8);
        assert_eq!(settings.recent[0], "project11");
    }
}
