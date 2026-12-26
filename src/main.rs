#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
#[cfg(windows)]
mod tray;
mod backdrop;
mod rotor;
mod config;
mod engine;
mod ffi;
mod icon;
mod platform;
mod theme;
mod widgets;

use eframe::egui;

/// Icone de fenetre 64x64 (meme generateur que l'icone de l'exe et de l'installateur).
fn make_icon() -> egui::IconData {
    egui::IconData {
        rgba: icon::rgba(64),
        width: 64,
        height: 64,
    }
}

/// Resume court d'un ventilateur pour le journal de diagnostic.
fn fan_line(f: &ffi::RawFan) -> String {
    format!(
        "fan {} [{}] rpm={:.0} pwm={:.0} mode={} caps=0x{:X}",
        f.name,
        f.id,
        f.rpm,
        f.pwm,
        if f.mode == ffi::FB_MODE_AUTO { "auto" } else { "manuel" },
        f.capabilities
    )
}

/// Mode diagnostic : `fanctl.exe --diag [fichier] [--test-pwm <id> <pct>]`
/// initialise le pont, ecrit le rapport, un instantane et sort. Avec `--test-pwm`,
/// applique une consigne, relit le PWM a plusieurs reprises puis restaure l'etat d'origine.
fn run_diag(path: &str, test_pwm: Option<(i32, f32)>) {
    use std::fmt::Write as _;
    let mut out = String::new();
    let bridge = ffi::Bridge;
    let backend = ffi::Bridge::init();
    let status = ffi::Bridge::status();
    let report = bridge.identify();
    let raw = bridge.poll();
    let _ = writeln!(out, "backend={backend} status={status} admin={}", platform::is_elevated());
    let _ = writeln!(out, "--- rapport ---\n{report}");
    if let Some(raw) = &raw {
        let _ = writeln!(out, "--- instantane --- poll_us={} fans={} temps={}", raw.poll_us, raw.fans.len(), raw.temps.len());
        for f in &raw.fans {
            let _ = writeln!(out, "{}", fan_line(f));
        }
        for t in &raw.temps {
            let _ = writeln!(out, "temp {} [{:.1} C]", t.name, t.celsius);
        }
    }
    if let Some((id, pct)) = test_pwm {
        let _ = writeln!(out, "--- test pwm fan={id} consigne={pct:.0}% ---");
        let rc = bridge.set_pwm(id, pct);
        let _ = writeln!(out, "set_pwm rc={rc}");
        for ms in [150u64, 500, 1200] {
            std::thread::sleep(std::time::Duration::from_millis(ms));
            if let Some(s) = bridge.poll() {
                if let Some(f) = s.fans.iter().find(|f| f.id == id) {
                    let _ = writeln!(out, "  +{ms}ms {}", fan_line(f));
                }
            }
        }
        let rc = bridge.set_auto(id);
        let _ = writeln!(out, "set_auto rc={rc}");
        for ms in [300u64, 800, 1500] {
            std::thread::sleep(std::time::Duration::from_millis(ms));
            if let Some(s) = bridge.poll() {
                if let Some(f) = s.fans.iter().find(|f| f.id == id) {
                    let _ = writeln!(out, "  auto+{ms}ms {}", fan_line(f));
                }
            }
        }
    }
    bridge.shutdown();
    let _ = std::fs::write(path, out);
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--diag") {
        let path = args
            .get(i + 1)
            .cloned()
            .unwrap_or_else(|| std::env::temp_dir().join("fanctl_diag.txt").to_string_lossy().into_owned());
        let test_pwm = args.iter().position(|a| a == "--test-pwm").and_then(|j| {
            let id = args.get(j + 1)?.parse::<i32>().ok()?;
            let pct = args.get(j + 2)?.parse::<f32>().ok()?;
            Some((id, pct))
        });
        run_diag(&path, test_pwm);
        return Ok(());
    }
    // Le controle materiel exige les droits administrateur sous Windows (relance UAC).
    platform::ensure_elevated();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("FanCtl")
            .with_inner_size([1220.0, 820.0])
            .with_min_inner_size([980.0, 660.0])
            .with_icon(make_icon()),
        ..Default::default()
    };
    eframe::run_native(
        "FanCtl",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}
