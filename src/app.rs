//! Tableau de bord FanCtl.
use crate::config::{Curve, Mode};
use crate::engine::{Engine, FanView, TempView, View};
use crate::ffi::{FB_STATUS_NEED_ADMIN, FB_STATUS_NEED_DRIVER, FB_STATUS_NO_SUPERIO};
use crate::platform;
use crate::rotor::{Artwork, Motion};
use crate::theme::*;
use crate::widgets::*;
use eframe::egui::{self, vec2, Align, Align2, Color32, Frame, Layout, Margin, RichText, Sense, Stroke, Ui};
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

const HIST_CAP: usize = 96;
const POLL_OPTIONS: [u64; 5] = [25, 50, 100, 250, 500];
const GAP: f32 = 16.0;

pub struct App {
    #[cfg(windows)]
    tray: Option<crate::tray::Tray>,
    engine: Engine,
    art: Artwork,
    backdrop: crate::backdrop::Backdrop,
    last_seq: u64,
    last_hist: Instant,
    temp_hist: HashMap<i32, VecDeque<f32>>,
    rpm_hist: HashMap<i32, VecDeque<f32>>,
    curves: HashMap<i32, Curve>,
    spin: HashMap<i32, Motion>,
    list: bool,
    show_report: bool,
    driver_error: Option<String>,
}

fn push_hist(map: &mut HashMap<i32, VecDeque<f32>>, id: i32, value: f32) {
    let dq = map.entry(id).or_default();
    if dq.len() == HIST_CAP {
        dq.pop_front();
    }
    dq.push_back(value);
}

fn section(ui: &mut Ui, icon: Glyph, name: &str, count: Option<usize>) {
    ui.horizontal(|ui| {
        symbol(ui, icon, ACCENT);
        ui.label(RichText::new(name).font(display(17.0)).color(TEXT));
        if let Some(n) = count {
            ui.label(RichText::new(n.to_string()).font(mono(14.0)).color(FAINT));
        }
    });
}

fn divider(ui: &mut Ui) {
    ui.add_space(8.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0, BORDER));
    ui.add_space(8.0);
}

/// Reflet diffus sur la tranche haute, sans texture de fond ni décodage continu.
fn surface_light(ui: &Ui, origin: egui::Pos2, width: f32) {
    let mut mesh = egui::Mesh::default();
    for i in 0..=17 {
        let a = (i.min(17 - i) as f32 / 8.0) * std::f32::consts::FRAC_PI_2;
        let x = 15.0 - 14.0 * a.cos();
        let x = if i <= 8 { x } else { width - x };
        let top = 15.0 - 14.0 * a.sin();
        let light = ((1.0 - x / width) * 11.0) as u8;
        mesh.colored_vertex(origin + vec2(x, top), Color32::from_white_alpha(light));
        mesh.colored_vertex(origin + vec2(x, 135.0), Color32::TRANSPARENT);
        if i > 0 {
            let a = i * 2;
            mesh.add_triangle(a - 2, a - 1, a);
            mesh.add_triangle(a, a - 1, a + 1);
        }
    }
    ui.painter().add(egui::Shape::mesh(mesh));
}

fn status_dot(ui: &mut Ui, color: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
    ui.painter().circle_filled(r.center(), 6.0, color.gamma_multiply(0.13));
    ui.painter().circle_filled(r.center(), 3.2, color);
}

fn truncate(ui: &mut Ui, label: &str, font: egui::FontId, color: Color32) {
    ui.add(egui::Label::new(RichText::new(label).font(font).color(color)).truncate());
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> App {
        crate::theme::install(&cc.egui_ctx);
        App {
            #[cfg(windows)]
            tray: crate::tray::Tray::new(&cc.egui_ctx),
            engine: Engine::start(),
            art: Artwork::new(&cc.egui_ctx),
            backdrop: crate::backdrop::Backdrop::new(),
            last_seq: 0,
            last_hist: Instant::now() - Duration::from_secs(1),
            temp_hist: HashMap::new(),
            rpm_hist: HashMap::new(),
            curves: HashMap::new(),
            spin: HashMap::new(),
            list: false,
            show_report: false,
            driver_error: None,
        }
    }

    fn restart_engine(&mut self) {
        self.engine = Engine::start();
        self.last_seq = 0;
        self.last_hist = Instant::now() - Duration::from_secs(1);
        self.temp_hist.clear();
        self.rpm_hist.clear();
        self.curves.clear();
        self.spin.clear();
    }

    fn ingest(&mut self, view: &View) {
        if self.last_seq == view.seq || self.last_hist.elapsed() < Duration::from_millis(220) {
            return;
        }
        self.last_seq = view.seq;
        self.last_hist = Instant::now();
        for t in &view.temps {
            if t.celsius.is_finite() && t.celsius > -50.0 {
                push_hist(&mut self.temp_hist, t.id, t.celsius);
            } else {
                self.temp_hist.remove(&t.id);
            }
        }
        for f in &view.fans {
            if f.rpm >= 0.0 {
                push_hist(&mut self.rpm_hist, f.id, f.rpm);
            } else {
                self.rpm_hist.remove(&f.id);
            }
        }
    }

    fn header(&mut self, ui: &mut Ui, view: &View) {
        ui.horizontal_centered(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::hover());
            self.art.mark(ui.painter(), r.center(), 36.0);
            ui.label(RichText::new("FanCtl").font(display(23.0)).color(TEXT));
            ui.add_space(12.0);
            let (r, _) = ui.allocate_exact_size(vec2(1.0, 23.0), Sense::hover());
            ui.painter()
                .vline(r.center().x, r.y_range(), Stroke::new(1.0, BORDER_HI));
            ui.add_space(12.0);
            let (label, color) = if !view.connected {
                ("Hors ligne", RED)
            } else if view.backend == 0 {
                ("Simulation", AMBER)
            } else {
                (view.backend_label(), GREEN)
            };
            status_dot(ui, color);
            ui.label(RichText::new(label).font(display(13.5)).color(color));
            ui.add_space(12.0);
            if view.admin {
                symbol(ui, Glyph::Shield, MUTED);
            }
            ui.label(
                RichText::new(platform::admin_label(view.admin))
                    .font(text(13.0))
                    .color(MUTED),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if action(ui, "Tout en auto", Some(Glyph::Reset), true, ACCENT) {
                    self.engine.all_auto();
                }
                if action(ui, "Rapport", Some(Glyph::Report), false, ACCENT) {
                    self.show_report = !self.show_report;
                }
                if action(ui, "Fond", Some(Glyph::Picture), false, ACCENT) {
                    self.backdrop.open = !self.backdrop.open;
                }
            });
        });
    }

    fn side_panel(&mut self, ui: &mut Ui, view: &View, ctx: &egui::Context) {
        egui::ScrollArea::vertical()
            .id_salt("sensors")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                section(ui, Glyph::Temp, "Températures", Some(view.temps.len()));
                if view.temps.is_empty() {
                    ui.label(RichText::new("Aucun capteur détecté").color(MUTED));
                }
                ui.add_space(2.0);
                for t in &view.temps {
                    let valid = t.celsius.is_finite() && t.celsius > -50.0;
                    let col = if valid { temp_color(t.celsius) } else { FAINT };
                    let val = if valid {
                        format!("{:.1} °C", t.celsius).replace('.', ",")
                    } else {
                        "—".into()
                    };
                    let w = ui.available_width();
                    ui.allocate_ui_with_layout(vec2(w, 39.0), Layout::left_to_right(Align::Center), |ui| {
                        let chart = (w * 0.27).floor();
                        let name_w = w - chart - 81.0;
                        ui.allocate_ui_with_layout(
                            vec2(name_w, 36.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.set_width(name_w);
                                truncate(ui, &t.name, display(13.5), TEXT);
                            },
                        );
                        trend(ui, vec2(chart, 23.0), self.temp_hist.get(&t.id), col, false);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(val).font(display(15.0)).color(col));
                        });
                    });
                }
                divider(ui);
                section(ui, Glyph::Pulse, "Acquisition", None);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Intervalle de lecture").font(text(13.0)).color(MUTED));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{} ms", view.poll_ms))
                                .font(display(13.0))
                                .color(TEXT),
                        );
                    });
                });
                let selected = POLL_OPTIONS
                    .iter()
                    .position(|&x| x == view.poll_ms)
                    .unwrap_or(usize::MAX);
                if let Some(i) = segmented(ui, &["25", "50", "100", "250", "500"], &[], selected, ACCENT) {
                    self.engine.set_poll_ms(POLL_OPTIONS[i]);
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Dernier cycle").font(text(12.5)).color(FAINT));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let us = if view.connected {
                            format!("{} µs", view.poll_us)
                        } else {
                            "—".into()
                        };
                        ui.label(RichText::new(us).font(mono(12.5)).color(MUTED));
                    });
                });
                divider(ui);
                section(ui, Glyph::Chip, "Matériel", None);
                if view.backend == 0 {
                    ui.label(RichText::new("Simulation intégrée").font(display(13.5)).color(TEXT));
                } else {
                    for chip in &view.chips {
                        ui.add(egui::Label::new(RichText::new(chip).font(text(13.0)).color(MUTED)).wrap());
                    }
                    ui.label(
                        RichText::new(format!("{} · {}", platform::driver_label(), view.driver))
                            .font(text(12.5))
                            .color(FAINT),
                    );
                }
                if view.backend == 0 {
                    let msg = match view.status {
                        FB_STATUS_NEED_ADMIN => platform::msg_need_admin(),
                        FB_STATUS_NEED_DRIVER => platform::msg_need_driver(),
                        FB_STATUS_NO_SUPERIO => platform::msg_no_superio(),
                        _ => platform::msg_fallback(),
                    };
                    Frame::NONE
                        .fill(AMBER.gamma_multiply(0.065))
                        .stroke(Stroke::new(1.0, AMBER.gamma_multiply(0.22)))
                        .corner_radius(10)
                        .inner_margin(13)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.add(
                                egui::Label::new(
                                    RichText::new(msg).font(text(12.5)).color(lerp_color(AMBER, TEXT, 0.41)),
                                )
                                .wrap(),
                            );
                            if matches!(view.status, FB_STATUS_NEED_ADMIN | FB_STATUS_NEED_DRIVER) {
                                ui.horizontal_wrapped(|ui| self.fix_buttons(ui, view, ctx));
                            }
                            if let Some(err) = &self.driver_error {
                                ui.add(egui::Label::new(RichText::new(err).font(text(12.0)).color(RED)).wrap());
                            }
                        });
                }
            });
    }

    /// Actions de correction proposees dans le bandeau ambre selon la plateforme.
    fn fix_buttons(&mut self, ui: &mut Ui, view: &View, ctx: &egui::Context) {
        match view.status {
            FB_STATUS_NEED_ADMIN => {
                #[cfg(target_os = "windows")]
                {
                    if ghost_button(ui, "Relancer en administrateur", AMBER) && platform::relaunch_elevated() {
                        if let Some(tray) = &mut self.tray { tray.quitting = true; }
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
                #[cfg(target_os = "linux")]
                {
                    if ghost_button(ui, "Autoriser l'accès PWM", AMBER) {
                        match platform::install_udev_rule() {
                            Ok(()) => {
                                self.driver_error = None;
                                self.restart_engine();
                                ctx.request_repaint();
                            }
                            Err(e) => self.driver_error = Some(e),
                        }
                    }
                }
            }
            FB_STATUS_NEED_DRIVER => {
                #[cfg(target_os = "windows")]
                {
                    if ghost_button(ui, "Installer PawnIO", AMBER) {
                        self.driver_error = None;
                        match platform::install_pawnio() {
                            Ok(()) => {
                                self.restart_engine();
                                ctx.request_repaint();
                            }
                            Err(e) => self.driver_error = Some(e),
                        }
                    }
                }
                #[cfg(target_os = "linux")]
                {
                    if ghost_button(ui, "Réanalyser", AMBER) {
                        self.driver_error = None;
                        self.restart_engine();
                        ctx.request_repaint();
                    }
                }
            }
            _ => {}
        }
    }

    fn controls(&mut self, ui: &mut Ui, f: &FanView, temps: &[TempView], color: Color32) {
        if !f.controllable {
            ui.label(RichText::new(platform::readonly_hint()).font(text(12.5)).color(MUTED));
            return;
        }
        let modes = [Mode::Auto, Mode::Manual, Mode::Curve];
        let index = modes.iter().position(|&m| m == f.mode).unwrap_or_default();
        let icons = [Glyph::Auto, Glyph::Manual, Glyph::Curve];
        if let Some(i) = segmented(ui, &["Auto", "Manuel", "Courbe"], &icons, index, color) {
            self.engine.set_mode(f.id, modes[i]);
        }
        match f.mode {
            Mode::Auto => {
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), 34.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        status_dot(ui, color);
                        ui.label(RichText::new("Régulation matérielle").font(text(12.5)).color(MUTED));
                    },
                );
            }
            Mode::Manual => {
                let mut value = f.manual_pct;
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(45.0, 30.0), Sense::hover());
                    ui.painter().text(
                        r.left_center(),
                        Align2::LEFT_CENTER,
                        format!("{value:.0} %"),
                        display(14.0),
                        color,
                    );
                    if slider_pwm(ui, &mut value, f.limits, color) {
                        self.engine.set_manual(f.id, value);
                    }
                });
            }
            Mode::Curve => {
                let curve = self.curves.entry(f.id).or_insert_with(|| f.curve.clone());
                let mut changed = false;
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Source").font(text(12.5)).color(MUTED));
                    let name = if curve.temp.is_empty() {
                        "La plus chaude"
                    } else {
                        &curve.temp
                    };
                    egui::ComboBox::from_id_salt(("curve_src", f.id))
                        .selected_text(RichText::new(name).font(text(13.0)).color(TEXT))
                        .width(ui.available_width())
                        .truncate()
                        .show_ui(ui, |ui| {
                            changed |= ui
                                .selectable_value(&mut curve.temp, String::new(), "La plus chaude")
                                .changed();
                            for t in temps.iter().filter(|t| t.celsius > 0.0 && t.celsius < 130.0) {
                                changed |= ui.selectable_value(&mut curve.temp, t.name.clone(), &t.name).changed();
                            }
                        });
                });
                changed |= curve_editor(ui, curve, f.curve_temp_c, color);
                if changed {
                    curve.sanitize();
                    self.engine.set_curve(f.id, curve.clone());
                }
                let info = match f.curve_temp_c {
                    Some(t) => format!("{t:.1} °C  →  {:.0} %", curve.eval(t)).replace('.', ","),
                    None => "Capteur indisponible".to_string(),
                };
                ui.label(RichText::new(info).font(mono(12.5)).color(MUTED));
            }
        }
    }

    fn readings(&self, ui: &mut Ui, f: &FanView, color: Color32, size: f32, wide: bool) {
        let w = ui.available_width();
        let h = size.max(110.0);
        ui.allocate_ui_with_layout(vec2(w, h), Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 20.0;
            self.art.gauge(ui, size, f.output_pct, color, &self.spin[&f.id]);
            let rw = w - size - 20.0;
            let compact = size < 130.0;
            ui.allocate_ui_with_layout(vec2(rw, h - 8.0), Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
                if wide {
                    truncate(ui, &f.name, display(16.0), TEXT);
                }
                let rpm = if f.rpm >= 0.0 {
                    format!("{:.0}", f.rpm)
                } else {
                    "—".into()
                };
                let font_size = if rw < 155.0 || compact { 28.0 } else { 35.0 };
                let font_size = if rpm.len() >= 5 {
                    (font_size as f32).min((rw - 50.0) / rpm.len() as f32 * 1.65)
                } else {
                    font_size
                };
                ui.horizontal(|ui| {
                    ui.label(RichText::new(rpm).font(display(font_size)).color(TEXT));
                    ui.label(RichText::new("tr/min").font(text(13.0)).color(MUTED));
                });
                let chart_h = if wide {
                    23.0
                } else if compact {
                    28.0
                } else {
                    (h - 93.0).clamp(35.0, 60.0)
                };
                if f.rpm >= 0.0 {
                    trend(ui, vec2(rw, chart_h), self.rpm_hist.get(&f.id), color, true);
                } else {
                    ui.allocate_ui(vec2(rw, chart_h), |ui| {
                        truncate(ui, "Vitesse indisponible", text(12.0), FAINT);
                    });
                }
                ui.horizontal(|ui| {
                    if f.mode == Mode::Auto && f.rpm >= 0.0 {
                        if let Some(history) = self.rpm_hist.get(&f.id) {
                            let min = history.iter().copied().fold(f.rpm, f32::min);
                            let max = history.iter().copied().fold(f.rpm, f32::max);
                            ui.label(RichText::new(format!("Min. {min:.0}")).font(text(12.0)).color(MUTED));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(RichText::new(format!("Max. {max:.0}")).font(text(12.0)).color(MUTED));
                            });
                            return;
                        }
                    }
                    let mismatch = f.mode == Mode::Manual && f.hw_pwm.is_some_and(|p| (p - f.manual_pct).abs() > 2.0);
                    let label = if mismatch { "PWM lu ≠ cible" } else { "PWM lu" };
                    ui.label(RichText::new(label).font(text(12.5)).color(if mismatch { AMBER } else { MUTED }))
                        .on_hover_text("Valeur lue sur le contrôleur. Si l’écart persiste, ajuste le curseur pour envoyer une nouvelle consigne.");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let value = f.hw_pwm.map_or_else(|| "—".into(), |v| format!("{v:.0} %"));
                        ui.label(RichText::new(value).font(display(13.5)).color(TEXT));
                    });
                });
            });
        });
    }

    fn fan_card(&mut self, ui: &mut Ui, f: &FanView, temps: &[TempView], width: f32, wide: bool) {
        let color = match (f.controllable, f.mode) {
            (false, _) => MUTED,
            (_, Mode::Auto) => ACCENT,
            (_, Mode::Manual) => AMBER,
            (_, Mode::Curve) => COLD,
        };
        let w = width - 38.0;
        let origin = ui.next_widget_position();
        let frame = Frame::NONE
            .fill(self.backdrop.surface(CARD, 199))
            .stroke(Stroke::new(1.0, BORDER))
            .corner_radius(15)
            .inner_margin(Margin::symmetric(18, 15))
            .shadow(egui::epaint::Shadow {
                offset: [0, 5],
                blur: 14,
                spread: 0,
                color: Color32::from_black_alpha(65),
            });
        let result = frame.show(ui, |ui| {
            ui.set_width(w);
            surface_light(ui, origin, width);
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            let chip = if !f.controllable { "Lecture seule" } else { &f.chip };
            if !wide {
                ui.horizontal(|ui| {
                    let left = if chip.is_empty() { w } else { w * 0.60 };
                    ui.allocate_ui_with_layout(vec2(left, 26.0), Layout::left_to_right(Align::Center), |ui| {
                        truncate(ui, &f.name, display(18.0), TEXT);
                    })
                    .response
                    .on_hover_text(&f.key);
                    if !chip.is_empty() {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            truncate(ui, chip, text(12.5), MUTED);
                        });
                    }
                });
            }
            if wide {
                let row_height = if f.controllable && f.mode == Mode::Curve {
                    226.0
                } else {
                    116.0
                };
                ui.allocate_ui_with_layout(vec2(w, row_height), Layout::left_to_right(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 22.0;
                    let a = (w * 0.49).min(510.0);
                    ui.allocate_ui_with_layout(vec2(a, 116.0), Layout::top_down(Align::Min), |ui| {
                        self.readings(ui, f, color, 114.0, true);
                    })
                    .response
                    .on_hover_text(&f.key);
                    ui.allocate_ui_with_layout(vec2(w - a - 22.0, 76.0), Layout::top_down(Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        self.controls(ui, f, temps, color);
                    });
                });
            } else {
                let size = (w * 0.42).clamp(112.0, 154.0);
                self.readings(ui, f, color, size, false);
                self.controls(ui, f, temps, color);
            }
            if let Some(err) = &f.error {
                ui.label(RichText::new(err).font(text(12.5)).color(RED));
            }
        });
        let r = result.response.rect;
        ui.painter().hline(
            r.left() + 14.0..=r.right() - 14.0,
            r.top() + 0.5,
            Stroke::new(1.0, BORDER),
        );
    }

    fn central(&mut self, ui: &mut Ui, view: &View) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Ventilateurs").font(display(23.0)).color(TEXT));
            ui.label(RichText::new(view.fans.len().to_string()).font(mono(17.0)).color(FAINT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                for (list, icon, hint) in [(true, Glyph::List, "Liste compacte"), (false, Glyph::Grid, "Grille")] {
                    let (r, resp) = ui.allocate_exact_size(vec2(34.0, 32.0), Sense::click());
                    let active = self.list == list;
                    if active || resp.hovered() || resp.has_focus() {
                        ui.painter()
                            .rect_filled(r, 7, if active { SURFACE_2 } else { SURFACE_1 });
                    }
                    glyph(ui.painter(), icon, r.center(), if active { TEXT } else { FAINT });
                    if resp
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(hint)
                        .clicked()
                    {
                        self.list = list;
                    }
                }
            });
        });
        ui.add_space(6.0);
        if !view.connected {
            ui.label(RichText::new(platform::msg_unreachable()).color(RED));
        }
        if view.fans.is_empty() {
            ui.add_space(60.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new("Aucun ventilateur détecté")
                        .font(display(20.0))
                        .color(MUTED),
                );
                ui.label(RichText::new(platform::msg_empty_fans()).font(text(13.0)).color(FAINT));
            });
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt(("fans", self.list))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let avail = ui.available_width();
                let wide = self.list && avail >= 600.0;
                let cols = if wide {
                    1
                } else {
                    (((avail + GAP) / 334.0).floor() as usize).clamp(1, 4)
                };
                let card_w = ((avail + GAP) / cols as f32 - GAP).floor();
                ui.spacing_mut().item_spacing = vec2(GAP, if wide { 10.0 } else { GAP });
                ui.horizontal_top(|ui| {
                    for col in 0..cols.min(view.fans.len()) {
                        ui.allocate_ui_with_layout(vec2(card_w, 1.0), Layout::top_down(Align::Min), |ui| {
                            ui.set_width(card_w);
                            for f in view.fans.iter().skip(col).step_by(cols) {
                                ui.push_id(f.id, |ui| self.fan_card(ui, f, &view.temps, card_w, wide));
                            }
                        });
                    }
                });
                ui.add_space(4.0);
            });
    }

    fn report_window(&mut self, ctx: &egui::Context, view: &View) {
        if !self.show_report {
            return;
        }
        let mut open = true;
        egui::Window::new("Rapport d'identification matérielle")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(680.0)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(460.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let text = if view.report.is_empty() {
                            "(rapport vide)"
                        } else {
                            view.report.as_str()
                        };
                        ui.add(
                            egui::Label::new(RichText::new(text).font(mono(11.5)).color(TEXT))
                                .selectable(true)
                                .wrap(),
                        );
                    });
            });
        self.show_report = open;
    }
}

impl eframe::App for App {
    #[cfg(windows)]
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if let Some(tray) = &mut self.tray {
            tray.logic(ctx, &self.engine);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let view = self.engine.view();
        self.ingest(&view);
        let dt = ui.input(|i| i.stable_dt);
        let mut moving = false;
        for f in &view.fans {
            let rotor = self.spin.entry(f.id).or_default();
            rotor.advance(f.rpm, f.hw_pwm.or(f.output_pct), dt);
            moving |= rotor.moving();
        }
        let side_width = (ui.available_width() * 0.258).clamp(270.0, 330.0);
        self.backdrop.paint(ui);
        egui::Panel::top("header")
            .exact_size(68.0)
            .frame(Frame::NONE.fill(HEADER).inner_margin(Margin::symmetric(24, 0)))
            .show(ui, |ui| self.header(ui, &view));
        egui::Panel::right("side")
            .resizable(false)
            .exact_size(side_width)
            .frame(
                Frame::NONE
                    .fill(self.backdrop.surface(SIDE, 211))
                    .inner_margin(Margin::symmetric(20, 18)),
            )
            .show(ui, |ui| self.side_panel(ui, &view, &ctx));
        egui::CentralPanel::default()
            .frame(Frame::NONE.inner_margin(Margin::symmetric(22, 18)))
            .show(ui, |ui| self.central(ui, &view));
        self.report_window(&ctx, &view);
        self.backdrop.window(&ctx);
        let delay = if moving { 16 } else { view.poll_ms.clamp(25, 150) };
        ctx.request_repaint_after(Duration::from_millis(delay));
    }
}
