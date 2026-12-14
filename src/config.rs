use serde::{Deserialize, Serialize};
use std::{fs, io, path::PathBuf};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Crosshair {
    pub color: [u8; 4], // RGBA, A = opacity
    pub thickness: u32,
    pub length: u32,
    pub gap: u32,
    pub t_style: bool,
    pub dot: bool,
    pub dot_size: u32,
    pub circle: bool,
    pub circle_radius: u32,
    pub outline: u32, // px, 0 = off
    pub outline_color: [u8; 4],
    pub offset_x: i32,
    pub offset_y: i32,
}

impl Default for Crosshair {
    fn default() -> Self {
        Self {
            color: [0, 255, 0, 255],
            thickness: 2,
            length: 8,
            gap: 3,
            t_style: false,
            dot: false,
            dot_size: 2,
            circle: false,
            circle_radius: 10,
            outline: 1,
            outline_color: [0, 0, 0, 255],
            offset_x: 0,
            offset_y: 0,
        }
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    pub crosshair: Crosshair,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Hotkey {
    pub vk: u32, // Windows virtual-key code
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub name: String,
}

impl Hotkey {
    pub fn label(&self) -> String {
        let mut s = String::new();
        for (on, m) in [(self.ctrl, "Ctrl+"), (self.alt, "Alt+"), (self.shift, "Shift+")] {
            if on {
                s += m;
            }
        }
        s + &self.name
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub presets: Vec<Preset>,
    pub active: usize,
    pub visible: bool,
    /// Only show the crosshair while one of these programs (exe names) is the active window.
    pub only_in_game: bool,
    pub games: Vec<String>,
    // All hotkeys start unset.
    pub key_toggle: Option<Hotkey>,
    pub key_next: Option<Hotkey>,
    pub key_prev: Option<Hotkey>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            presets: vec![Preset { name: "Default".into(), crosshair: Crosshair::default() }],
            active: 0,
            visible: true,
            only_in_game: true,
            games: vec!["RustClient.exe".into()],
            key_toggle: None,
            key_next: None,
            key_prev: None,
        }
    }
}

impl Config {
    pub fn path() -> PathBuf {
        PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default())
            .join("Xhair")
            .join("config.json")
    }

    /// Missing or broken file -> defaults.
    pub fn load() -> Self {
        let mut c: Self = fs::read(Self::path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        if c.presets.is_empty() {
            c.presets = Self::default().presets;
        }
        c.active = c.active.min(c.presets.len() - 1);
        c
    }

    /// Write to a temp file then rename, so the other process never reads half a file.
    pub fn save(&self) -> io::Result<()> {
        let p = Self::path();
        fs::create_dir_all(p.parent().unwrap())?;
        let tmp = p.with_extension("tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(tmp, p)
    }

    pub fn current(&self) -> &Crosshair {
        &self.presets[self.active].crosshair
    }
}
