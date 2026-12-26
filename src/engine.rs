//! Moteur temps reel : un thread de scrutation, etat partage sans verrou en lecture,
//! ecriture PWM immediate depuis le thread d'interface.

use crate::config::{Config, Curve, FanConfig, Mode};
use crate::ffi::{
    Bridge, RawSnapshot, FB_BACKEND_HWMON, FB_BACKEND_INPOUT, FB_BACKEND_PAWNIO, FB_BACKEND_SIM,
    FB_BACKEND_WINRING0, FB_CAP_CONTROL, FB_CAP_READONLY,
};
use arc_swap::ArcSwap;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

#[derive(Clone)]
pub struct TempView {
    pub id: i32,
    pub name: String,
    pub celsius: f32,
    #[allow(dead_code)]
    pub kind: u8,
}

#[derive(Clone)]
pub struct FanView {
    pub gpu: bool,
    pub limits: (f32, f32),
    pub id: i32,
    pub key: String,
    pub name: String,
    pub chip: String,
    pub controllable: bool,
    pub rpm: f32,
    pub hw_pwm: Option<f32>,
    pub mode: Mode,
    pub manual_pct: f32,
    pub curve: Curve,
    pub output_pct: Option<f32>,
    pub curve_temp_c: Option<f32>,
    pub error: Option<String>,
}

#[derive(Clone)]
pub struct View {
    pub backend: u8,
    pub status: i32,
    pub admin: bool,
    pub driver: String,
    pub chips: Vec<String>,
    pub fans: Vec<FanView>,
    pub temps: Vec<TempView>,
    pub poll_us: u32,
    pub poll_ms: u64,
    pub report: String,
    pub seq: u64,
    pub connected: bool,
}

impl View {
    pub fn backend_label(&self) -> &'static str {
        match self.backend {
            FB_BACKEND_WINRING0 => "WinRing0",
            FB_BACKEND_INPOUT => "InpOut",
            FB_BACKEND_PAWNIO => "PawnIO",
            5 => "NVML",
            FB_BACKEND_HWMON => "hwmon",
            FB_BACKEND_SIM => "Simulation",
            _ => "Inconnu",
        }
    }
}

struct FanCtrl {
    gpu: bool,
    limits: (f32, f32),
    id: i32,
    key: String,
    controllable: bool,
    cfg: FanConfig,
    applied_curve_pct: f32,
    error: Option<String>,
}

struct ControlState {
    poll_ms: u64,
    fans: Vec<FanCtrl>,
    dirty: bool,
    last_change: Instant,
    seq: u64,
}

struct Meta {
    backend: u8,
    status: i32,
    admin: bool,
    driver: String,
    report: String,
}

struct Shared {
    view: ArcSwap<View>,
    state: Mutex<ControlState>,
    wake: Condvar,
    stop: AtomicBool,
    bridge: Bridge,
    meta: Meta,
}

pub struct Engine {
    shared: Arc<Shared>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

fn backend_name(code: u8) -> String {
    match code {
        FB_BACKEND_WINRING0 => "WinRing0".into(),
        FB_BACKEND_INPOUT => "InpOut".into(),
        FB_BACKEND_PAWNIO => "PawnIO".into(),
        5 => "NVML".into(),
        FB_BACKEND_HWMON => "hwmon".into(),
        _ => "Simulation".into(),
    }
}

fn resolve_temp(raw: &RawSnapshot, wanted: &str) -> Option<(String, f32)> {
    if let Some(t) = raw.temps.iter().find(|t| t.name == wanted && t.celsius > 0.0 && t.celsius < 130.0) {
        return Some((t.name.clone(), t.celsius));
    }
    raw.temps
        .iter()
        .filter(|t| t.celsius > 0.0 && t.celsius < 130.0)
        .max_by(|a, b| a.celsius.partial_cmp(&b.celsius).unwrap_or(std::cmp::Ordering::Equal))
        .map(|t| (t.name.clone(), t.celsius))
}

fn build_view(st: &ControlState, raw: Option<&RawSnapshot>, meta: &Meta) -> View {
    let mut view = View {
        backend: meta.backend,
        status: meta.status,
        admin: meta.admin,
        driver: meta.driver.clone(),
        chips: Vec::new(),
        fans: Vec::new(),
        temps: Vec::new(),
        poll_us: 0,
        poll_ms: st.poll_ms,
        report: meta.report.clone(),
        seq: st.seq,
        connected: raw.is_some(),
    };
    let Some(raw) = raw else {
        // Etat minimal : on garde les fans configures pour que l'interface reste stable.
        for fc in &st.fans {
            view.fans.push(FanView {
                gpu: fc.gpu,
                limits: fc.limits,
                id: fc.id,
                key: fc.key.clone(),
                name: fc.key.clone(),
                chip: String::new(),
                controllable: fc.controllable,
                rpm: -1.0,
                hw_pwm: None,
                mode: fc.cfg.mode,
                manual_pct: fc.cfg.manual_pct,
                curve: fc.cfg.curve.clone(),
                output_pct: None,
                curve_temp_c: None,
                error: Some("Pont injoignable".into()),
            });
        }
        return view;
    };

    view.poll_us = raw.poll_us;
    for c in &raw.chips {
        view.chips.push(format!("{} · {}", c.name, c.driver));
    }
    for t in &raw.temps {
        view.temps.push(TempView {
            id: t.id,
            name: t.name.clone(),
            celsius: t.celsius,
            kind: t.kind,
        });
    }
    for (i, fc) in st.fans.iter().enumerate() {
        let rf = raw.fans.get(i);
        let chip_name = rf
            .and_then(|r| raw.chips.get(r.chip_index.max(0) as usize))
            .map(|c| c.name.clone())
            .unwrap_or_default();
        let rpm = rf.map(|r| r.rpm).filter(|v| v.is_finite() && *v >= 0.0).unwrap_or(-1.0);
        let hw_pwm = rf
            .map(|r| r.pwm)
            .filter(|v| v.is_finite() && *v >= -0.5 && *v <= 100.5)
            .map(|v| v.clamp(0.0, 100.0));
        let mut output = None;
        let mut curve_temp_c = None;
        match fc.cfg.mode {
            Mode::Auto => output = hw_pwm,
            Mode::Manual if fc.controllable => output = Some(fc.cfg.manual_pct.clamp(0.0, 100.0)),
            Mode::Manual => output = hw_pwm,
            Mode::Curve if fc.controllable => {
                if let Some((_, t)) = resolve_temp(raw, &fc.cfg.curve.temp) {
                    curve_temp_c = Some(t);
                    output = Some(fc.cfg.curve.eval(t).clamp(fc.limits.0, fc.limits.1));
                }
            }
            Mode::Curve => output = hw_pwm,
        }
        view.fans.push(FanView {
            gpu: fc.gpu,
            limits: fc.limits,
            id: fc.id,
            key: fc.key.clone(),
            name: rf.map(|r| r.name.clone()).unwrap_or_else(|| fc.key.clone()),
            chip: chip_name,
            controllable: fc.controllable,
            rpm,
            hw_pwm,
            mode: fc.cfg.mode,
            manual_pct: fc.cfg.manual_pct,
            curve: fc.cfg.curve.clone(),
            output_pct: output,
            curve_temp_c,
            error: fc.error.clone(),
        });
    }
    view
}

fn collect_config(st: &ControlState) -> Config {
    let mut fans = BTreeMap::new();
    for fc in &st.fans {
        if fc.controllable {
            fans.insert(fc.key.clone(), fc.cfg.clone());
        }
    }
    Config { poll_ms: st.poll_ms, fans }
}

impl Engine {
    pub fn start() -> Engine {
        let bridge = Bridge;
        let _ = Bridge::init();
        let report = bridge.identify();
        let status = Bridge::status();
        let cfg = Config::load();
        let raw = bridge.poll();

        let mut fans = Vec::new();
        if let Some(raw) = &raw {
            for rf in &raw.fans {
                let chip_name = raw
                    .chips
                    .get(rf.chip_index.max(0) as usize)
                    .map(|c| c.name.clone())
                    .unwrap_or_default();
                let key = format!("{}/{}", chip_name, rf.name);
                let controllable = (rf.capabilities & FB_CAP_CONTROL) != 0
                    && (rf.capabilities & FB_CAP_READONLY) == 0;
                let mut fan_cfg = cfg.fans.get(&key).cloned().unwrap_or_default();
                let caps = rf.capabilities;
                let gpu = caps & 8 != 0;
                let limits = if gpu && controllable {
                    (((caps >> 8) & 255) as f32, ((caps >> 16) & 255) as f32)
                } else {
                    (0.0, 100.0)
                };
                if gpu {
                    fan_cfg.manual_pct = fan_cfg.manual_pct.clamp(limits.0, limits.1);
                    // Never reapply a fixed GPU speed without an explicit request.
                    if !controllable || fan_cfg.mode == Mode::Manual {
                        fan_cfg.mode = Mode::Auto;
                    }
                }
                fans.push(FanCtrl {
                    gpu,
                    limits,
                    id: rf.id,
                    key,
                    controllable,
                    cfg: fan_cfg,
                    applied_curve_pct: -1.0,
                    error: None,
                });
            }
        }

        let meta = Meta {
            backend: raw.as_ref().map(|r| r.backend).unwrap_or(FB_BACKEND_SIM),
            status,
            admin: raw.as_ref().map(|r| r.admin).unwrap_or(false),
            driver: raw.as_ref().map(|r| backend_name(r.backend)).unwrap_or_else(|| "Simulation".into()),
            report,
        };
        let mut st = ControlState {
            poll_ms: cfg.poll_ms.clamp(25, 2000),
            fans,
            dirty: false,
            last_change: Instant::now(),
            seq: 0,
        };
        st.seq = 1;
        let initial_view = build_view(&st, raw.as_ref(), &meta);
        let shared = Arc::new(Shared {
            view: ArcSwap::from_pointee(initial_view),
            state: Mutex::new(st),
            wake: Condvar::new(),
            stop: AtomicBool::new(false),
            bridge,
            meta,
        });

        let worker_shared = Arc::clone(&shared);
        let handle = thread::Builder::new()
            .name("fanctl-poller".into())
            .spawn(move || worker_loop(worker_shared))
            .expect("thread de scrutation");

        Engine {
            shared,
            thread: Mutex::new(Some(handle)),
        }
    }

    pub fn view(&self) -> Arc<View> {
        self.shared.view.load_full()
    }

    fn mark_dirty(st: &mut ControlState) {
        st.dirty = true;
        st.last_change = Instant::now();
    }

    fn patch_view<F: FnOnce(&mut View)>(&self, f: F) {
        let current = self.shared.view.load_full();
        let mut next = (*current).clone();
        f(&mut next);
        self.shared.view.store(Arc::new(next));
    }

    /// Changement de mode : l'ecriture materielle est immediate.
    pub fn set_mode(&self, fan_id: i32, mode: Mode) {
        let mut st = self.shared.state.lock().unwrap();
        let Some(fc) = st.fans.iter_mut().find(|f| f.id == fan_id && f.controllable) else {
            return;
        };
        if fc.cfg.mode == mode && fc.error.is_none() {
            return;
        }
        fc.cfg.mode = mode;
        fc.applied_curve_pct = -1.0;
        match mode {
            Mode::Auto => {
                let rc = self.shared.bridge.set_auto(fc.id);
                fc.error = if rc == 0 { None } else { Some(format!("Erreur restauration auto ({rc})")) };
            }
            Mode::Manual => {
                let pct = fc.cfg.manual_pct.clamp(0.0, 100.0);
                let rc = self.shared.bridge.set_pwm(fc.id, pct);
                fc.error = if rc == 0 { None } else { Some(format!("Erreur PWM ({rc})")) };
            }
            Mode::Curve => {}
        }
        let manual_pct = fc.cfg.manual_pct;
        let error = fc.error.clone();
        Engine::mark_dirty(&mut st);
        drop(st);
        self.patch_view(|v| {
            if let Some(f) = v.fans.iter_mut().find(|f| f.id == fan_id) {
                f.mode = mode;
                f.error = error;
                if mode == Mode::Manual {
                    f.output_pct = Some(manual_pct);
                }
                if mode == Mode::Auto {
                    f.output_pct = f.hw_pwm;
                }
            }
        });
        self.shared.wake.notify_all();
    }

    /// Consigne manuelle : ecriture directe dans le pont, sans attendre le thread de scrutation.
    pub fn set_manual(&self, fan_id: i32, pct: f32) {
        let pct = pct.clamp(0.0, 100.0);
        let mut st = self.shared.state.lock().unwrap();
        let Some(fc) = st.fans.iter_mut().find(|f| f.id == fan_id && f.controllable) else {
            return;
        };
        let pct = pct.clamp(fc.limits.0, fc.limits.1);
        fc.cfg.manual_pct = pct;
        fc.cfg.mode = Mode::Manual;
        fc.applied_curve_pct = -1.0;
        let rc = self.shared.bridge.set_pwm(fc.id, pct);
        fc.error = if rc == 0 { None } else { Some(format!("Erreur PWM ({rc})")) };
        let error = fc.error.clone();
        Engine::mark_dirty(&mut st);
        drop(st);
        self.patch_view(|v| {
            if let Some(f) = v.fans.iter_mut().find(|f| f.id == fan_id) {
                f.mode = Mode::Manual;
                f.manual_pct = pct;
                f.output_pct = Some(pct);
                f.error = error;
            }
        });
        self.shared.wake.notify_all();
    }

    pub fn set_curve(&self, fan_id: i32, curve: Curve) {
        let mut curve = curve;
        curve.sanitize();
        let mut st = self.shared.state.lock().unwrap();
        let Some(fc) = st.fans.iter_mut().find(|f| f.id == fan_id && f.controllable) else {
            return;
        };
        fc.cfg.curve = curve.clone();
        fc.applied_curve_pct = -1.0;
        Engine::mark_dirty(&mut st);
        drop(st);
        self.patch_view(|v| {
            if let Some(f) = v.fans.iter_mut().find(|f| f.id == fan_id) {
                f.curve = curve;
            }
        });
        self.shared.wake.notify_all();
    }

    pub fn set_poll_ms(&self, ms: u64) {
        let ms = ms.clamp(25, 2000);
        let mut st = self.shared.state.lock().unwrap();
        if st.poll_ms == ms {
            return;
        }
        st.poll_ms = ms;
        Engine::mark_dirty(&mut st);
        drop(st);
        self.patch_view(|v| v.poll_ms = ms);
        self.shared.wake.notify_all();
    }

    /// Repasse tous les canaux controlables en mode automatique materiel.
    pub fn all_auto(&self) {
        let mut st = self.shared.state.lock().unwrap();
        for fc in st.fans.iter_mut() {
            if !fc.controllable || fc.cfg.mode == Mode::Auto {
                continue;
            }
            fc.cfg.mode = Mode::Auto;
            fc.applied_curve_pct = -1.0;
            let rc = self.shared.bridge.set_auto(fc.id);
            fc.error = if rc == 0 { None } else { Some(format!("Erreur restauration auto ({rc})")) };
        }
        Engine::mark_dirty(&mut st);
        drop(st);
        self.patch_view(|v| {
            for f in v.fans.iter_mut() {
                if f.controllable {
                    f.mode = Mode::Auto;
                    f.output_pct = f.hw_pwm;
                }
            }
        });
        self.shared.wake.notify_all();
    }

}

impl Drop for Engine {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        self.shared.wake.notify_all();
        if let Ok(mut guard) = self.thread.lock() {
            if let Some(h) = guard.take() {
                let _ = h.join();
            }
        }
        // Restaure le mode automatique d'origine sur tous les canaux.
        self.shared.bridge.shutdown();
    }
}

fn worker_loop(shared: Arc<Shared>) {
    loop {
        if shared.stop.load(Ordering::Acquire) {
            break;
        }
        let (view, save_cfg, poll_ms) = {
            let mut st = shared.state.lock().unwrap();
            let raw = shared.bridge.poll();
            let mut protected = false;
            if let Some(raw) = &raw {
                for (i, fc) in st.fans.iter_mut().enumerate() {
                    let Some(rf) = raw.fans.get(i) else { continue };
                    if rf.id != fc.id || !fc.controllable {
                        continue;
                    }
                    if fc.gpu && fc.cfg.mode != Mode::Auto && rf.mode == crate::ffi::FB_MODE_AUTO
                        && (fc.cfg.mode == Mode::Manual || fc.applied_curve_pct >= 0.0)
                        && fc.error.is_none()
                    {
                        fc.cfg.mode = Mode::Auto;
                        fc.error = Some("GPU : retour automatique de protection".into());
                        protected = true;
                        continue;
                    }
                    if fc.cfg.mode != Mode::Curve {
                        continue;
                    }
                    let Some((_, temp_c)) = resolve_temp(raw, &fc.cfg.curve.temp) else {
                        continue;
                    };
                    let pct = fc.cfg.curve.eval(temp_c).clamp(fc.limits.0, fc.limits.1);
                    if fc.applied_curve_pct < 0.0 || (pct - fc.applied_curve_pct).abs() >= 0.5 {
                        let rc = shared.bridge.set_pwm(fc.id, pct);
                        if rc == 0 {
                            fc.applied_curve_pct = pct;
                            fc.error = None;
                        } else {
                            fc.error = Some(format!("Erreur PWM ({rc})"));
                        }
                    }
                }
            }
            st.dirty |= protected;
            st.seq = st.seq.wrapping_add(1);
            let view = build_view(&st, raw.as_ref(), &shared.meta);
            let save_cfg = if st.dirty && st.last_change.elapsed() >= Duration::from_millis(600) {
                st.dirty = false;
                Some(collect_config(&st))
            } else {
                None
            };
            (view, save_cfg, st.poll_ms)
        };
        shared.view.store(Arc::new(view));
        if let Some(cfg) = save_cfg {
            cfg.save();
        }

        let st = shared.state.lock().unwrap();
        if shared.stop.load(Ordering::Acquire) {
            break;
        }
        let (st, _) = shared
            .wake
            .wait_timeout(st, Duration::from_millis(poll_ms))
            .unwrap_or_else(|e| e.into_inner());
        drop(st);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn wait_for<F: Fn(&View) -> bool>(engine: &Engine, timeout: Duration, pred: F) -> bool {
        let start = Instant::now();
        loop {
            let v = engine.view();
            if pred(&v) {
                return true;
            }
            if start.elapsed() >= timeout {
                return false;
            }
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn simulation_controls_and_persistence() {
        let tmp = std::env::temp_dir().join(format!("fanctl-selftest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        // Dossier de configuration isole + simulation forcee (Linux sans hwmon ou VM de test).
        std::env::set_var("FANCTL_CONFIG_DIR", &tmp);
        std::env::set_var("FANCTL_FORCE_SIM", "1");

        let engine = Engine::start();
        assert!(wait_for(&engine, Duration::from_secs(3), |v| {
            v.connected && v.backend == FB_BACKEND_SIM && v.fans.len() == 4 && v.temps.len() == 4
        }));
        let v = engine.view();
        assert!(v.report.contains("simulation"));
        assert!(v.fans.iter().all(|f| f.controllable));
        let id0 = v.fans[0].id;
        let id1 = v.fans[1].id;

        // Manuel : ecriture immediate, visible sans attendre le thread de scrutation.
        engine.set_manual(id0, 63.0);
        let v = engine.view();
        assert_eq!(v.fans[0].mode, Mode::Manual);
        assert_eq!(v.fans[0].manual_pct, 63.0);
        assert_eq!(v.fans[0].output_pct, Some(63.0));
        assert!(
            wait_for(&engine, Duration::from_secs(2), |v| {
                v.fans[0].mode == Mode::Manual && v.fans[0].hw_pwm.map_or(false, |p| (p - 63.0).abs() < 1.0)
            }),
            "le PWM lu doit refleter la consigne manuelle"
        );

        // Courbe : PWM constant 10 % evalue par le thread de scrutation.
        let curve = Curve { temp: "CPU Package".into(), points: vec![[20.0, 10.0], [100.0, 10.0]] };
        engine.set_curve(id1, curve);
        engine.set_mode(id1, Mode::Curve);
        assert!(
            wait_for(&engine, Duration::from_secs(2), |v| {
                let f = &v.fans[1];
                f.mode == Mode::Curve
                    && f.output_pct.map_or(false, |p| (p - 10.0).abs() < 0.01)
                    && f.hw_pwm.map_or(false, |p| (p - 10.0).abs() < 1.0)
                    && f.curve_temp_c.is_some()
            }),
            "la courbe doit piloter le PWM"
        );

        // Intervalle de scrutation + retour auto global.
        engine.set_poll_ms(25);
        engine.set_mode(id0, Mode::Auto);
        engine.all_auto();
        assert!(engine.view().fans.iter().all(|f| f.mode == Mode::Auto));

        // Persistance differee (~600 ms) dans FANCTL_CONFIG_DIR/config.json.
        let cfg_path: PathBuf = tmp.join("config.json");
        let deadline = Instant::now() + Duration::from_secs(3);
        while !cfg_path.exists() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
        thread::sleep(Duration::from_millis(50));
        let text = std::fs::read_to_string(&cfg_path).expect("config.json ecrit");
        let saved: Config = serde_json::from_str(&text).expect("config.json valide");
        assert_eq!(saved.poll_ms, 25);
        assert_eq!(saved.fans.len(), 4);
        let f1 = saved.fans.values().find(|f| f.curve.points[0][1] == 10.0).expect("courbe persistee");
        assert_eq!(f1.mode, Mode::Auto);
        assert_eq!(f1.curve.temp, "CPU Package");

        // Arret propre : restaure l'etat automatique et libere le pont.
        drop(engine);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
