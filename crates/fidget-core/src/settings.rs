//! The settings file. One TOML file; unknown top-level keys are kept when it
//! is written back, so a newer version's settings survive a downgrade.

use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::duration::{SessionLength, serde_duration};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Classic,
    Personified,
    #[default]
    Virtual,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Classic, Mode::Personified, Mode::Virtual];

    pub fn name(self) -> &'static str {
        match self {
            Mode::Classic => "Classic",
            Mode::Personified => "Personified",
            Mode::Virtual => "Virtual",
        }
    }

    /// Classic and Personified move the pointer; Virtual doesn't.
    pub fn moves_pointer(self) -> bool {
        self != Mode::Virtual
    }
}

impl std::str::FromStr for Mode {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "classic" => Ok(Mode::Classic),
            "personified" | "human" => Ok(Mode::Personified),
            "virtual" => Ok(Mode::Virtual),
            _ => Err(format!(
                "unknown mode: {s} (classic, personified or virtual)"
            )),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    #[default]
    Horizontal,
    Vertical,
    Square,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Activity {
    Calm,
    #[default]
    Medium,
    Busy,
}

impl Activity {
    /// Median gap between moves.
    pub fn median_gap(self) -> Duration {
        Duration::from_secs(match self {
            Activity::Calm => 90,
            Activity::Medium => 40,
            Activity::Busy => 15,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Area {
    #[default]
    Near,
    Screen,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AfterWake {
    #[default]
    StayOff,
    TurnBackOn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum OnLock {
    #[default]
    Pause,
    TurnOff,
    KeepGoing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DotShow {
    Always,
    #[default]
    OnMove,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    #[default]
    BottomRight,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Classic {
    pub distance: u32,
    #[serde(with = "serde_duration")]
    pub interval: Duration,
    pub direction: Direction,
    pub hide_movement: bool,
}

impl Default for Classic {
    fn default() -> Self {
        Classic {
            distance: 4,
            interval: Duration::from_secs(60),
            direction: Direction::Horizontal,
            hide_movement: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Personified {
    pub activity: Activity,
    pub area: Area,
    pub return_home: bool,
}

impl Default for Personified {
    fn default() -> Self {
        Personified {
            activity: Activity::Medium,
            area: Area::Near,
            return_home: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Virtual {
    pub display_sleep: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Power {
    pub after_wake: AfterWake,
    pub on_lock: OnLock,
    /// Percent; 0 turns the check off.
    pub battery_floor: u8,
    pub lid_closed_awake: bool,
}

impl Default for Power {
    fn default() -> Self {
        Power {
            after_wake: AfterWake::StayOff,
            on_lock: OnLock::Pause,
            battery_floor: 20,
            lid_closed_awake: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Dot {
    pub enabled: bool,
    pub show: DotShow,
    pub size: u32,
    pub corner: Corner,
    pub color_on: String,
    pub color_paused: String,
    pub hide_while_typing: bool,
    pub hide_fullscreen: bool,
    pub hide_from_capture: bool,
}

impl Default for Dot {
    fn default() -> Self {
        Dot {
            enabled: false,
            show: DotShow::OnMove,
            size: 9,
            corner: Corner::BottomRight,
            color_on: "#1FB894".into(),
            color_paused: "#F5A524".into(),
            hide_while_typing: true,
            hide_fullscreen: true,
            hide_from_capture: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Updates {
    pub check: bool,
}

impl Default for Updates {
    fn default() -> Self {
        Updates { check: true }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub mode: Mode,
    pub default_duration: SessionLength,
    pub start_at_login: bool,
    pub start_on_launch: bool,
    pub shortcut: String,
    pub show_time_in_menu_bar: bool,
    pub notifications: bool,
    /// Set once the first-run window has been shown.
    pub welcomed: bool,
    pub classic: Classic,
    pub personified: Personified,
    #[serde(rename = "virtual")]
    pub virtual_mode: Virtual,
    pub power: Power,
    pub dot: Dot,
    pub updates: Updates,
    #[serde(flatten)]
    pub extra: toml::Table,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            mode: Mode::Virtual,
            default_duration: SessionLength::Indefinite,
            start_at_login: false,
            start_on_launch: false,
            shortcut: default_shortcut().into(),
            show_time_in_menu_bar: false,
            notifications: false,
            welcomed: false,
            classic: Classic::default(),
            personified: Personified::default(),
            virtual_mode: Virtual::default(),
            power: Power::default(),
            dot: Dot::default(),
            updates: Updates::default(),
            extra: toml::Table::new(),
        }
    }
}

pub fn default_shortcut() -> &'static str {
    if cfg!(target_os = "macos") {
        "Alt+Super+J"
    } else {
        "Ctrl+Alt+J"
    }
}

impl Settings {
    /// Reads the file. A missing file gives the defaults; a broken one gives
    /// the defaults and the error, so the app still starts.
    pub fn load(path: &Path) -> (Settings, Option<String>) {
        match std::fs::read_to_string(path) {
            Ok(text) => match toml::from_str::<Settings>(&text) {
                Ok(s) => (s.normalized(), None),
                Err(e) => (
                    Settings::default(),
                    Some(format!("{}: {e}", path.display())),
                ),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Settings::default(), None),
            Err(e) => (
                Settings::default(),
                Some(format!("{}: {e}", path.display())),
            ),
        }
    }

    /// Writes the file atomically (temp file, then rename).
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = toml::to_string_pretty(self).map_err(|e| e.to_string())?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Clamps values to the ranges the UI allows.
    pub fn normalized(mut self) -> Settings {
        self.classic.distance = self.classic.distance.clamp(1, 50);
        self.classic.interval = self
            .classic
            .interval
            .clamp(Duration::from_secs(5), Duration::from_secs(600));
        if self.power.battery_floor != 0 {
            self.power.battery_floor = self.power.battery_floor.clamp(5, 50);
        }
        self.dot.size = self.dot.size.clamp(6, 16);
        if self.shortcut.trim().is_empty() {
            self.shortcut = default_shortcut().into();
        }
        self
    }

    /// Whether the display should be kept on in the current mode.
    pub fn keeps_display_on(&self) -> bool {
        self.mode.moves_pointer() || !self.virtual_mode.display_sleep
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_round_trip() {
        let s = Settings::default();
        let text = toml::to_string_pretty(&s).unwrap();
        let back: Settings = toml::from_str(&text).unwrap();
        assert_eq!(s, back);
    }

    #[test]
    fn partial_file_fills_defaults() {
        let s: Settings =
            toml::from_str("mode = \"classic\"\n[classic]\ninterval = \"30s\"\n").unwrap();
        assert_eq!(s.mode, Mode::Classic);
        assert_eq!(s.classic.interval, Duration::from_secs(30));
        assert_eq!(s.classic.distance, 4);
        assert_eq!(s.power.battery_floor, 20);
    }

    #[test]
    fn keeps_unknown_keys() {
        let s: Settings = toml::from_str("mode = \"virtual\"\nfuture_thing = 3\n").unwrap();
        let text = toml::to_string_pretty(&s).unwrap();
        assert!(text.contains("future_thing = 3"), "{text}");
    }

    #[test]
    fn clamps() {
        let mut s = Settings::default();
        s.classic.distance = 500;
        s.classic.interval = Duration::from_secs(1);
        s.power.battery_floor = 99;
        let s = s.normalized();
        assert_eq!(s.classic.distance, 50);
        assert_eq!(s.classic.interval, Duration::from_secs(5));
        assert_eq!(s.power.battery_floor, 50);
    }

    #[test]
    fn save_and_load() {
        let dir = std::env::temp_dir().join(format!("fidget-settings-{}", std::process::id()));
        let path = dir.join("settings.toml");
        let s = Settings {
            mode: Mode::Personified,
            ..Settings::default()
        };
        s.save(&path).unwrap();
        let (back, err) = Settings::load(&path);
        assert!(err.is_none());
        assert_eq!(back.mode, Mode::Personified);
        std::fs::write(&path, "mode = [").unwrap();
        let (back, err) = Settings::load(&path);
        assert!(err.is_some());
        assert_eq!(back.mode, Mode::Virtual);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
