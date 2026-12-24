//! Backend Linux : lecture/ecriture des canaux PWM via `/sys/class/hwmon`,
//! sauvegarde/restauration de l'etat d'origine et repli sur une simulation integree.

use super::{
    RawChip, RawFan, RawSnapshot, RawTemp, FB_API_VERSION, FB_BACKEND_HWMON, FB_BACKEND_SIM, FB_CAP_CONTROL,
    FB_CAP_READONLY, FB_CAP_RPM, FB_MODE_AUTO, FB_MODE_MANUAL, FB_STATUS_NEED_ADMIN, FB_STATUS_NEED_DRIVER,
    FB_STATUS_NOT_INIT, FB_STATUS_OK, FB_TEMP_BOARD, FB_TEMP_CPU, FB_TEMP_GPU,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

const HWMON_ROOT: &str = "/sys/class/hwmon";
const MAX_PWM_CHANNELS: u32 = 16;
const MAX_TEMP_SENSORS: u32 = 32;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Hwmon,
    Sim,
}

struct ChipInfo {
    index: i32,
    name: String,
    driver: String,
}

struct Channel {
    id: i32,
    chip_index: i32,
    name: String,
    pwm_path: PathBuf,
    enable_path: Option<PathBuf>,
    rpm_path: Option<PathBuf>,
    writable: bool,
    original_enable: Option<String>,
    original_pwm: Option<String>,
    mode: u8,
    pwm_set: f32,
}

struct TempSensor {
    id: i32,
    chip_index: i32,
    name: String,
    path: PathBuf,
    kind: u8,
}

struct State {
    mode: Mode,
    status: i32,
    report: String,
    sim: SimState,
    channels: Vec<Channel>,
    temps: Vec<TempSensor>,
    chips: Vec<ChipInfo>,
}

/// Tout l'etat du pont est serialise par ce mutex (thread d'interface + thread de scrutation).
static STATE: Mutex<Option<State>> = Mutex::new(None);

fn read_trim(path: &Path) -> Option<String> {
    fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn read_i64(path: &Path) -> Option<i64> {
    read_trim(path)?.parse().ok()
}

fn read_pwm_pct(path: &Path) -> Option<f32> {
    read_i64(path).map(|v| (v as f32 * 100.0 / 255.0).clamp(0.0, 100.0))
}

fn read_temp_c(path: &Path) -> Option<f32> {
    read_i64(path).map(|v| v as f32 / 1000.0)
}

fn read_rpm(path: &Path) -> Option<f32> {
    read_i64(path).map(|v| v as f32)
}

/// Un ouvert en ecriture sur un attribut sysfs suffit a tester le droit reel
/// (root ou groupe autorise par la regle udev), sans modifier la valeur.
fn is_writable(path: &Path) -> bool {
    fs::OpenOptions::new().write(true).open(path).is_ok()
}

fn write_attr(path: &Path, value: &str) -> Result<(), String> {
    fs::write(path, value.as_bytes()).map_err(|e| format!("{}: {e}", path.display()))
}

fn classify_temp(chip: &str, label: &str) -> u8 {
    let c = chip.to_ascii_lowercase();
    let l = label.to_ascii_lowercase();
    if c.contains("coretemp")
        || c.contains("k10temp")
        || c.contains("zenpower")
        || c.contains("cpu")
        || l.contains("cpu")
        || l.contains("package")
        || l.contains("tctl")
        || l.contains("tdie")
    {
        FB_TEMP_CPU
    } else if c.contains("amdgpu")
        || c.contains("nouveau")
        || c.contains("radeon")
        || c.contains("nvidia")
        || c.contains("gpu")
        || l.contains("gpu")
    {
        FB_TEMP_GPU
    } else {
        FB_TEMP_BOARD
    }
}

struct Scan {
    chips: Vec<ChipInfo>,
    channels: Vec<Channel>,
    temps: Vec<TempSensor>,
    /// Tous les hwmon rencontres, meme sans canal retenu (utile au rapport).
    probe: Vec<String>,
}

fn scan_hwmon() -> Scan {
    let mut scan = Scan {
        chips: Vec::new(),
        channels: Vec::new(),
        temps: Vec::new(),
        probe: Vec::new(),
    };
    let Ok(entries) = fs::read_dir(HWMON_ROOT) else {
        return scan;
    };
    let mut dirs: Vec<(u32, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let fname = entry.file_name();
        let fname = fname.to_string_lossy();
        let Some(num) = fname.strip_prefix("hwmon").and_then(|n| n.parse::<u32>().ok()) else {
            continue;
        };
        dirs.push((num, entry.path()));
    }
    dirs.sort_by_key(|(n, _)| *n);

    let mut next_fan_id = 0i32;
    let mut next_temp_id = 0i32;
    for (num, dir) in dirs {
        let chip_name = read_trim(&dir.join("name")).unwrap_or_else(|| format!("hwmon{num}"));
        let driver = format!("hwmon{num}");
        scan.probe.push(format!("{driver}: {chip_name}"));

        let mut local_channels = Vec::new();
        for n in 0..=MAX_PWM_CHANNELS {
            let pwm_path = dir.join(format!("pwm{n}"));
            if !pwm_path.is_file() {
                continue;
            }
            let enable_path = dir.join(format!("pwm{n}_enable"));
            let enable_path = enable_path.is_file().then_some(enable_path);
            let rpm_path = dir.join(format!("fan{n}_input"));
            let rpm_path = rpm_path.is_file().then_some(rpm_path);
            let writable =
                is_writable(&pwm_path) && enable_path.as_ref().map_or(true, |p| is_writable(p));
            local_channels.push(Channel {
                id: 0,
                chip_index: 0,
                name: format!("Fan {n}"),
                original_enable: enable_path.as_ref().and_then(|p| read_trim(p)),
                original_pwm: read_trim(&pwm_path),
                pwm_path,
                enable_path,
                rpm_path,
                writable,
                mode: FB_MODE_AUTO,
                pwm_set: -1.0,
            });
        }

        let mut local_temps = Vec::new();
        for n in 1..=MAX_TEMP_SENSORS {
            let path = dir.join(format!("temp{n}_input"));
            if !path.is_file() {
                continue;
            }
            let Some(celsius) = read_temp_c(&path) else {
                continue;
            };
            if !(-50.0..=150.0).contains(&celsius) {
                continue;
            }
            let label = read_trim(&dir.join(format!("temp{n}_label")))
                .unwrap_or_else(|| format!("Temp {n}"));
            let kind = classify_temp(&chip_name, &label);
            local_temps.push(TempSensor {
                id: 0,
                chip_index: 0,
                name: format!("{chip_name} · {label}"),
                path,
                kind,
            });
        }

        if local_channels.is_empty() && local_temps.is_empty() {
            continue;
        }
        let chip_index = scan.chips.len() as i32;
        scan.chips.push(ChipInfo {
            index: chip_index,
            name: chip_name,
            driver,
        });
        for mut c in local_channels {
            c.id = next_fan_id;
            next_fan_id += 1;
            c.chip_index = chip_index;
            scan.channels.push(c);
        }
        for mut t in local_temps {
            t.id = next_temp_id;
            next_temp_id += 1;
            t.chip_index = chip_index;
            scan.temps.push(t);
        }
    }
    scan
}

fn sim_curve_eval(temp: f32) -> f32 {
    const XS: [f32; 5] = [30.0, 45.0, 60.0, 75.0, 85.0];
    const YS: [f32; 5] = [22.0, 32.0, 52.0, 78.0, 100.0];
    if temp <= XS[0] {
        return YS[0];
    }
    let last = XS.len() - 1;
    if temp >= XS[last] {
        return YS[last];
    }
    for i in 1..XS.len() {
        if temp <= XS[i] {
            let t = (temp - XS[i - 1]) / (XS[i] - XS[i - 1]);
            return YS[i - 1] + t * (YS[i] - YS[i - 1]);
        }
    }
    YS[last]
}

/// Simulation integree : 4 ventilateurs, 4 capteurs, profil de charge dynamique
/// (memes equations que cpp/sim.cpp : vagues lentes + bouffee periodique).
struct SimState {
    started: Instant,
    last: Instant,
    temps: [f32; 4],
    pwm: [f32; 4],
    rpm: [f32; 4],
    mode: [u8; 4],
    pwm_set: [f32; 4],
}

impl SimState {
    fn new() -> Self {
        let now = Instant::now();
        Self {
            started: now,
            last: now,
            temps: [44.0, 41.0, 32.0, 38.0],
            pwm: [35.0; 4],
            rpm: [800.0, 860.0, 920.0, 980.0],
            mode: [FB_MODE_AUTO; 4],
            pwm_set: [-1.0; 4],
        }
    }

    fn poll(&mut self, admin: bool) -> RawSnapshot {
        let started = Instant::now();
        let now = started;
        let dt = now.duration_since(self.last).as_secs_f32().clamp(0.0, 0.5);
        self.last = now;
        let t = now.duration_since(self.started).as_secs_f32();

        let wave = 0.5 + 0.5 * (t * 0.17).sin();
        let burst = (t * 0.071 + 1.3).sin().max(0.0).powf(6.0);
        let load = (0.25 + 0.45 * wave + 0.5 * burst).clamp(0.0, 1.0);
        let gpu_load = (0.2 + 0.5 * (0.5 + 0.5 * (t * 0.11 + 2.1).sin()) + 0.3 * burst).clamp(0.0, 1.0);

        let starve = if self.pwm[0] < 30.0 {
            (30.0 - self.pwm[0]) * 0.35
        } else {
            0.0
        };
        let cpu_target = 38.0 + 44.0 * load + starve;
        let gpu_target = 36.0 + 34.0 * gpu_load;
        let board_target = 29.0 + 10.0 * load + 0.08 * starve;
        let vrm_target = 33.0 + 22.0 * load + 0.12 * starve;
        let approach = |cur: f32, target: f32, rate: f32| {
            cur + (target - cur) * (dt * rate).clamp(0.0, 1.0)
        };
        self.temps[0] = approach(self.temps[0], cpu_target, 0.35);
        self.temps[1] = approach(self.temps[1], gpu_target, 0.30);
        self.temps[2] = approach(self.temps[2], board_target, 0.15);
        self.temps[3] = approach(self.temps[3], vrm_target, 0.25);

        let auto_cpu = sim_curve_eval(self.temps[0]);
        let auto_sys = sim_curve_eval(self.temps[1].max(self.temps[3] * 0.9));

        for i in 0..4 {
            if self.mode[i] == FB_MODE_AUTO {
                self.pwm[i] = if i == 0 { auto_cpu } else { auto_sys };
                self.pwm_set[i] = -1.0;
            } else {
                self.pwm[i] = if self.pwm_set[i] >= 0.0 {
                    self.pwm_set[i]
                } else {
                    0.0
                };
            }
            let target_rpm = if self.pwm[i] < 8.0 {
                0.0
            } else if i == 0 {
                420.0 + self.pwm[i] * 21.0
            } else {
                380.0 + self.pwm[i] * 15.0
            };
            let rate = if target_rpm > self.rpm[i] { 1.6 } else { 0.7 };
            self.rpm[i] += (target_rpm - self.rpm[i]) * (dt * rate).clamp(0.0, 1.0);
            if self.rpm[i] < 1.0 {
                self.rpm[i] = 0.0;
            }
        }

        let poll_us = started.elapsed().as_micros().max(1) as u32;
        let fans = (0..4)
            .map(|i| RawFan {
                id: i as i32,
                chip_index: 0,
                capabilities: FB_CAP_CONTROL | FB_CAP_RPM,
                rpm: self.rpm[i],
                pwm: self.pwm[i],
                pwm_set: self.pwm_set[i],
                mode: self.mode[i],
                name: if i == 0 {
                    "CPU Fan".to_string()
                } else {
                    format!("System Fan {i}")
                },
            })
            .collect();
        let specs = [
            ("CPU Package", FB_TEMP_CPU),
            ("GPU", FB_TEMP_GPU),
            ("Moteur", FB_TEMP_BOARD),
            ("VRM", FB_TEMP_BOARD),
        ];
        let temps = specs
            .iter()
            .enumerate()
            .map(|(i, (name, kind))| RawTemp {
                id: i as i32,
                chip_index: 0,
                celsius: self.temps[i],
                kind: *kind,
                name: (*name).to_string(),
            })
            .collect();
        RawSnapshot {
            backend: FB_BACKEND_SIM,
            admin,
            poll_us,
            chips: vec![RawChip {
                index: 0,
                name: "Simulation".into(),
                driver: "Simulateur intégré".into(),
            }],
            fans,
            temps,
        }
    }

    fn set_pwm(&mut self, fan_id: i32, percent: f32) -> i32 {
        if !(0..4).contains(&fan_id) {
            return -1;
        }
        let i = fan_id as usize;
        let pct = if percent.is_finite() { percent.clamp(0.0, 100.0) } else { 0.0 };
        self.mode[i] = FB_MODE_MANUAL;
        self.pwm_set[i] = pct;
        self.pwm[i] = pct;
        0
    }

    fn set_auto(&mut self, fan_id: i32) -> i32 {
        if !(0..4).contains(&fan_id) {
            return -1;
        }
        let i = fan_id as usize;
        self.mode[i] = FB_MODE_AUTO;
        self.pwm_set[i] = -1.0;
        0
    }
}

fn build_report(scan: &Scan, mode: Mode, status: i32, forced: bool) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let writable = scan.channels.iter().filter(|c| c.writable).count();
    let backend = if mode == Mode::Hwmon { "hwmon" } else { "simulation" };
    let _ = writeln!(out, "FanCtl {} - backend {backend}", env!("CARGO_PKG_VERSION"));
    let _ = writeln!(out, "Source : {HWMON_ROOT}");
    match status {
        FB_STATUS_OK if forced => {
            let _ = writeln!(out, "Statut 0 (OK) : simulation forcée par FANCTL_FORCE_SIM.");
        }
        FB_STATUS_OK => {
            let _ = writeln!(
                out,
                "Statut 0 (OK) : {writable}/{} canaux PWM modifiables.",
                scan.channels.len()
            );
        }
        FB_STATUS_NEED_ADMIN => {
            let _ = writeln!(
                out,
                "Statut 1 (NEED_ADMIN) : {} canaux PWM détectés, aucun modifiable par l'utilisateur.",
                scan.channels.len()
            );
            let _ = writeln!(out, "Mode simulation actif. Pour autoriser l'accès PWM :");
            let _ = writeln!(out, "  - bouton « Autoriser l'accès PWM » dans FanCtl (pkexec), ou");
            let _ = writeln!(
                out,
                "  - sudo install -Dm644 packaging/linux/70-fanctl.rules /etc/udev/rules.d/70-fanctl.rules"
            );
            let _ = writeln!(out, "    sudo udevadm control --reload-rules");
            let _ = writeln!(out, "    sudo udevadm trigger --subsystem-match=hwmon --action=change");
            let _ = writeln!(out, "    sudo udevadm settle --timeout=5");
            let _ = writeln!(out, "  L'utilisateur doit appartenir au groupe wheel (défaut sur Arch/Omarchy).");
        }
        FB_STATUS_NEED_DRIVER => {
            let _ = writeln!(out, "Statut 2 (NEED_DRIVER) : aucun canal PWM exposé par hwmon.");
            let _ = writeln!(out, "Mode simulation actif. Vérifiez les modules noyau du contrôleur :");
            let _ = writeln!(out, "  ls /sys/class/hwmon/*/name");
            let _ = writeln!(
                out,
                "  modules usuels : nct6775, nct6683, it87, asus-ec-sensors, asus-nb-wmi, dell-smm-hwmon, thinkpad_acpi (fan_control=1)"
            );
        }
        _ => {
            let _ = writeln!(out, "Statut {status}.");
        }
    }

    let _ = writeln!(out, "\n--- hwmon détectés ({}) ---", scan.probe.len());
    for p in &scan.probe {
        let _ = writeln!(out, "  {p}");
    }
    let _ = writeln!(out, "\n--- chips retenus ({}) ---", scan.chips.len());
    for c in &scan.chips {
        let _ = writeln!(out, "Chip {}: {} ({})", c.index, c.name, c.driver);
        for ch in scan.channels.iter().filter(|ch| ch.chip_index == c.index) {
            let raw = read_trim(&ch.pwm_path).unwrap_or_else(|| "?".into());
            let pct = read_pwm_pct(&ch.pwm_path)
                .map(|p| format!("{p:.0}"))
                .unwrap_or_else(|| "?".into());
            let enable = ch
                .enable_path
                .as_ref()
                .and_then(|p| read_trim(p))
                .unwrap_or_else(|| "-".into());
            let rpm = ch
                .rpm_path
                .as_ref()
                .and_then(|p| read_i64(p))
                .map(|v| v.to_string())
                .unwrap_or_else(|| "-".into());
            let orig_en = ch.original_enable.clone().unwrap_or_else(|| "-".into());
            let _ = writeln!(
                out,
                "  {} [id {}] : pwm={pct} % (brut {raw}), enable={enable} (origine {orig_en}), rpm={rpm}, {}",
                ch.name,
                ch.id,
                if ch.writable { "modifiable" } else { "lecture seule" }
            );
        }
        for t in scan.temps.iter().filter(|t| t.chip_index == c.index) {
            let celsius = read_temp_c(&t.path).unwrap_or(-1.0);
            let _ = writeln!(out, "  {} [id {}] : {celsius:.1} C", t.name, t.id);
        }
    }
    out
}

fn poll_hwmon(state: &State) -> RawSnapshot {
    let started = Instant::now();
    let mut fans = Vec::with_capacity(state.channels.len());
    for c in &state.channels {
        let pwm = read_pwm_pct(&c.pwm_path).unwrap_or(-1.0);
        let rpm = c.rpm_path.as_ref().and_then(|p| read_rpm(p)).unwrap_or(-1.0);
        let mut capabilities = FB_CAP_RPM;
        if c.writable {
            capabilities |= FB_CAP_CONTROL;
        } else {
            capabilities |= FB_CAP_READONLY;
        }
        fans.push(RawFan {
            id: c.id,
            chip_index: c.chip_index,
            capabilities,
            rpm,
            pwm,
            pwm_set: if c.mode == FB_MODE_MANUAL { c.pwm_set } else { -1.0 },
            mode: c.mode,
            name: c.name.clone(),
        });
    }
    let temps = state
        .temps
        .iter()
        .map(|t| RawTemp {
            id: t.id,
            chip_index: t.chip_index,
            celsius: read_temp_c(&t.path).unwrap_or(-1.0),
            kind: t.kind,
            name: t.name.clone(),
        })
        .collect();
    let chips = state
        .chips
        .iter()
        .map(|c| RawChip {
            index: c.index,
            name: c.name.clone(),
            driver: c.driver.clone(),
        })
        .collect();
    let poll_us = started.elapsed().as_micros().max(1) as u32;
    RawSnapshot {
        backend: FB_BACKEND_HWMON,
        admin: state.status == FB_STATUS_OK,
        poll_us,
        chips,
        fans,
        temps,
    }
}

/// Remet le canal dans son etat d'origine : duty d'origine puis valeur d'enable d'origine.
fn restore_channel(c: &mut Channel) -> Result<(), String> {
    if !c.writable {
        c.mode = FB_MODE_AUTO;
        c.pwm_set = -1.0;
        return Ok(());
    }
    let mut result = Ok(());
    if let Some(orig_pwm) = &c.original_pwm {
        if let Err(e) = write_attr(&c.pwm_path, orig_pwm) {
            result = Err(e);
        }
    }
    if let (Some(ep), Some(orig)) = (&c.enable_path, &c.original_enable) {
        if let Err(e) = write_attr(ep, orig) {
            if result.is_ok() {
                result = Err(e);
            }
        }
    }
    // L'etat logique ne change qu'une fois la restauration confirmee : un echec reste retentable.
    if result.is_ok() {
        c.mode = FB_MODE_AUTO;
        c.pwm_set = -1.0;
    }
    result
}

fn backend_init() -> u8 {
    let scan = scan_hwmon();
    let forced = std::env::var("FANCTL_FORCE_SIM")
        .map(|v| {
            let v = v.trim().to_ascii_lowercase();
            !v.is_empty() && v != "0" && v != "false" && v != "no"
        })
        .unwrap_or(false);
    let writable = scan.channels.iter().filter(|c| c.writable).count();
    let (mode, status) = if forced {
        (Mode::Sim, FB_STATUS_OK)
    } else if scan.channels.is_empty() {
        (Mode::Sim, FB_STATUS_NEED_DRIVER)
    } else if writable == 0 {
        (Mode::Sim, FB_STATUS_NEED_ADMIN)
    } else {
        (Mode::Hwmon, FB_STATUS_OK)
    };
    let report = build_report(&scan, mode, status, forced);
    let state = State {
        mode,
        status,
        report,
        sim: SimState::new(),
        channels: scan.channels,
        temps: scan.temps,
        chips: scan.chips,
    };
    if let Ok(mut guard) = STATE.lock() {
        *guard = Some(state);
    }
    match mode {
        Mode::Hwmon => FB_BACKEND_HWMON,
        Mode::Sim => FB_BACKEND_SIM,
    }
}

fn backend_status() -> i32 {
    STATE
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|s| s.status))
        .unwrap_or(FB_STATUS_NOT_INIT)
}

fn backend_poll() -> Option<RawSnapshot> {
    let mut guard = STATE.lock().ok()?;
    let state = guard.as_mut()?;
    match state.mode {
        Mode::Hwmon => Some(poll_hwmon(state)),
        Mode::Sim => {
            let admin = state.status == FB_STATUS_OK;
            Some(state.sim.poll(admin))
        }
    }
}

fn backend_set_pwm(fan_id: i32, percent: f32) -> i32 {
    let Ok(mut guard) = STATE.lock() else {
        return -1;
    };
    let Some(state) = guard.as_mut() else {
        return -1;
    };
    match state.mode {
        Mode::Sim => state.sim.set_pwm(fan_id, percent),
        Mode::Hwmon => {
            let Some(c) = state.channels.iter_mut().find(|c| c.id == fan_id) else {
                return -1;
            };
            if !c.writable {
                return -2;
            }
            let pct = if percent.is_finite() { percent.clamp(0.0, 100.0) } else { 0.0 };
            let duty = (pct * 255.0 / 100.0).round().clamp(0.0, 255.0) as u32;
            if let Some(ep) = &c.enable_path {
                if write_attr(ep, "1").is_err() {
                    return -3;
                }
            }
            if write_attr(&c.pwm_path, &duty.to_string()).is_err() {
                // Ne jamais laisser un canal en manuel apres un echec d'ecriture.
                if let (Some(ep), Some(orig)) = (&c.enable_path, &c.original_enable) {
                    let _ = write_attr(ep, orig);
                }
                return -4;
            }
            c.mode = FB_MODE_MANUAL;
            c.pwm_set = pct;
            0
        }
    }
}

fn backend_set_auto(fan_id: i32) -> i32 {
    let Ok(mut guard) = STATE.lock() else {
        return -1;
    };
    let Some(state) = guard.as_mut() else {
        return -1;
    };
    match state.mode {
        Mode::Sim => state.sim.set_auto(fan_id),
        Mode::Hwmon => {
            let Some(c) = state.channels.iter_mut().find(|c| c.id == fan_id) else {
                return -1;
            };
            if !c.writable {
                return -2;
            }
            match restore_channel(c) {
                Ok(()) => 0,
                Err(_) => -5,
            }
        }
    }
}

fn backend_shutdown() {
    if let Ok(mut guard) = STATE.lock() {
        if let Some(state) = guard.as_mut() {
            if state.mode == Mode::Hwmon {
                for c in state.channels.iter_mut() {
                    if c.writable && c.mode == FB_MODE_MANUAL {
                        let _ = restore_channel(c);
                    }
                }
            }
            for i in 0..4 {
                state.sim.mode[i] = FB_MODE_AUTO;
                state.sim.pwm_set[i] = -1.0;
            }
        }
    }
}

fn backend_identify() -> String {
    STATE
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|s| s.report.clone()))
        .unwrap_or_default()
}

/// Poignee sans etat : l'etat reel vit derriere `STATE`.
#[derive(Clone, Copy)]
pub struct Bridge;

impl Bridge {
    pub fn version() -> u32 {
        FB_API_VERSION
    }

    pub fn init() -> u8 {
        backend_init()
    }

    pub fn status() -> i32 {
        backend_status()
    }

    pub fn shutdown(&self) {
        backend_shutdown();
    }

    pub fn poll(&self) -> Option<RawSnapshot> {
        backend_poll()
    }

    pub fn set_pwm(&self, fan_id: i32, percent: f32) -> i32 {
        backend_set_pwm(fan_id, percent)
    }

    pub fn set_auto(&self, fan_id: i32) -> i32 {
        backend_set_auto(fan_id)
    }

    pub fn identify(&self) -> String {
        backend_identify()
    }
}
