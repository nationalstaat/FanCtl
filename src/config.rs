//! Configuration persistante : modes, consignes manuelles, courbes, intervalle.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    Auto,
    Manual,
    Curve,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Curve {
    /// Nom du capteur de temperature pilote (ex. "CPU Package").
    pub temp: String,
    /// Points [temperature °C, duty %] tries par temperature croissante.
    pub points: Vec<[f32; 2]>,
}

impl Default for Curve {
    fn default() -> Self {
        Self {
            // Capteur vide = automatique (le plus chaud a chaque cycle).
            temp: String::new(),
            points: vec![
                [30.0, 22.0],
                [45.0, 32.0],
                [60.0, 52.0],
                [75.0, 78.0],
                [85.0, 100.0],
            ],
        }
    }
}

impl Curve {
    pub fn sanitize(&mut self) {
        self.points.retain(|p| p[0].is_finite() && p[1].is_finite());
        if self.points.len() < 2 {
            *self = Curve::default();
            return;
        }
        for p in &mut self.points {
            p[0] = p[0].clamp(20.0, 100.0);
            p[1] = p[1].clamp(0.0, 100.0);
        }
        self.points.sort_by(|a, b| a[0].partial_cmp(&b[0]).unwrap_or(std::cmp::Ordering::Equal));
        if self.points.len() > 8 {
            self.points.truncate(8);
        }
    }

    /// Interpolation lineaire, bornee a [0, 100].
    pub fn eval(&self, temp_c: f32) -> f32 {
        let pts = &self.points;
        if pts.is_empty() {
            return 50.0;
        }
        if temp_c <= pts[0][0] {
            return pts[0][1].clamp(0.0, 100.0);
        }
        let last = pts.len() - 1;
        if temp_c >= pts[last][0] {
            return pts[last][1].clamp(0.0, 100.0);
        }
        for i in 1..pts.len() {
            if temp_c <= pts[i][0] {
                let span = (pts[i][0] - pts[i - 1][0]).max(0.001);
                let t = (temp_c - pts[i - 1][0]) / span;
                return (pts[i - 1][1] + t * (pts[i][1] - pts[i - 1][1])).clamp(0.0, 100.0);
            }
        }
        pts[last][1].clamp(0.0, 100.0)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FanConfig {
    pub mode: Mode,
    pub manual_pct: f32,
    pub curve: Curve,
}

impl Default for FanConfig {
    fn default() -> Self {
        Self {
            mode: Mode::Auto,
            manual_pct: 50.0,
            curve: Curve::default(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    #[serde(default = "default_poll_ms")]
    pub poll_ms: u64,
    #[serde(default)]
    pub fans: BTreeMap<String, FanConfig>,
}

fn default_poll_ms() -> u64 {
    100
}

impl Default for Config {
    fn default() -> Self {
        Self {
            poll_ms: default_poll_ms(),
            fans: BTreeMap::new(),
        }
    }
}

impl Config {
    pub fn path() -> PathBuf {
        if let Some(dir) = config_dir() {
            let _ = std::fs::create_dir_all(&dir);
            return dir.join("config.json");
        }
        PathBuf::from("fanctl-config.json")
    }

    pub fn load() -> Config {
        let path = Self::path();
        match std::fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<Config>(&text) {
                Ok(mut cfg) => {
                    cfg.poll_ms = cfg.poll_ms.clamp(25, 2000);
                    for fan in cfg.fans.values_mut() {
                        fan.manual_pct = fan.manual_pct.clamp(0.0, 100.0);
                        fan.curve.sanitize();
                    }
                    cfg
                }
                Err(_) => Config::default(),
            },
            Err(_) => Config::default(),
        }
    }

    pub fn save(&self) {
        let path = Self::path();
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, text).is_ok() {
                let _ = std::fs::rename(&tmp, &path);
            }
        }
    }
}

/// Dossier de configuration : `FANCTL_CONFIG_DIR` prioritaire (tests, portable), sinon
/// `%APPDATA%\FanCtl` sous Windows et `$XDG_CONFIG_HOME/fanctl` (ou `~/.config/fanctl`) sous Linux.
fn config_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("FANCTL_CONFIG_DIR") {
        if !dir.is_empty() {
            return Some(PathBuf::from(dir));
        }
    }
    platform_config_dir()
}

#[cfg(target_os = "windows")]
fn platform_config_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .filter(|v| !v.is_empty())
        .map(|appdata| PathBuf::from(appdata).join("FanCtl"))
}

#[cfg(target_os = "linux")]
fn platform_config_dir() -> Option<PathBuf> {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(xdg).join("fanctl"));
    }
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(|home| PathBuf::from(home).join(".config").join("fanctl"))
}
