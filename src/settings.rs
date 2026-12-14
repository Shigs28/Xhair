//! Settings window. Every change is saved to config.json and the overlay is told to reload,
//! so the real crosshair updates live while you edit.
//! Closing or minimizing it ends this process; Xhair keeps running in the tray.

use crate::{config::*, overlay, render};
use eframe::egui;
use std::time::SystemTime;

pub const TITLE: &str = "Xhair Settings";

pub fn run() {
    let mut viewport = egui::ViewportBuilder::default().with_title(TITLE).with_inner_size([600.0, 520.0]);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/xhair.png")) {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    let _ = eframe::run_native(TITLE, options, Box::new(|_| Ok(Box::new(App::default()))));
}

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Crosshair,
    Hotkeys,
}

#[derive(PartialEq, Clone, Copy)]
enum Bind {
    Toggle,
    Next,
    Prev,
}

impl Bind {
    fn slot(self, c: &mut Config) -> &mut Option<Hotkey> {
        match self {
            Bind::Toggle => &mut c.key_toggle,
            Bind::Next => &mut c.key_next,
            Bind::Prev => &mut c.key_prev,
        }
    }
}

struct App {
    cfg: Config,
    saved: Config,
    mtime: Option<SystemTime>,
    tab: Tab,
    binding: Option<Bind>,
    preview: Option<(Crosshair, egui::TextureHandle)>,
    error: Option<String>,
    picker: Option<Vec<(String, String)>>, // open programs, while the picker is open
}

impl Default for App {
    fn default() -> Self {
        Self {
            cfg: Config::default(),
            saved: Config::default(),
            mtime: None,
            tab: Tab::Crosshair,
            binding: None,
            preview: None,
            error: None,
            picker: None,
        }
    }
}

fn file_mtime() -> Option<SystemTime> {
    std::fs::metadata(Config::path()).and_then(|m| m.modified()).ok()
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        // Minimize = go to the tray, same as closing.
        if ctx.input(|i| i.viewport().minimized == Some(true)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        // Pick up changes made by the overlay (hotkeys) or a first load.
        let m = file_mtime();
        if m != self.mtime {
            self.mtime = m;
            self.cfg = Config::load();
            self.saved = self.cfg.clone();
        }

        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.cfg.visible, "Show crosshair");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Quit Xhair").clicked() {
                        overlay::close();
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.cfg.only_in_game, "Only show while I'm in:");
                let names = if self.cfg.games.is_empty() { "(nothing chosen)".to_string() } else { self.cfg.games.join(", ") };
                ui.add_enabled(self.cfg.only_in_game, egui::Label::new(names).truncate());
                if ui.add_enabled(self.cfg.only_in_game, egui::Button::new("Choose...")).clicked() {
                    self.picker = Some(overlay::running_programs());
                }
            });
        });
        self.picker_ui(ctx);
        egui::SidePanel::left("presets").resizable(false).exact_width(170.0).show(ctx, |ui| self.presets_ui(ui));
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.tab, Tab::Crosshair, "Crosshair");
                ui.selectable_value(&mut self.tab, Tab::Hotkeys, "Hotkeys");
            });
            ui.separator();
            match self.tab {
                Tab::Crosshair => self.crosshair_ui(ui),
                Tab::Hotkeys => self.hotkeys_ui(ui),
            }
            if let Some(e) = &self.error {
                ui.colored_label(egui::Color32::RED, e);
            }
        });

        if self.cfg != self.saved {
            self.error = self.cfg.save().err().map(|e| format!("Couldn't save settings: {e}"));
            self.saved = self.cfg.clone();
            self.mtime = file_mtime();
            overlay::notify_reload();
            ctx.request_repaint(); // refresh the preview
        }
    }
}

impl App {
    /// Small window listing open programs; tick the games the crosshair should show in.
    fn picker_ui(&mut self, ctx: &egui::Context) {
        let Some(running) = &self.picker else { return };
        // Chosen programs that aren't open right now stay in the list so you can untick them.
        let mut rows: Vec<(String, String)> = self
            .cfg
            .games
            .iter()
            .filter(|g| !running.iter().any(|(e, _)| e.eq_ignore_ascii_case(g)))
            .map(|g| (g.clone(), "not running".to_string()))
            .collect();
        rows.extend(running.iter().cloned());

        let mut open = true;
        let mut refresh = false;
        egui::Window::new("Choose programs")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(380.0)
            .show(ctx, |ui| {
                ui.label("Tick the games the crosshair should show in. Not listed? Open the game, then Refresh.");
                if ui.button("Refresh").clicked() {
                    refresh = true;
                }
                ui.separator();
                egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                    for (exe, title) in &rows {
                        let games = &mut self.cfg.games;
                        let mut on = games.iter().any(|g| g.eq_ignore_ascii_case(exe));
                        ui.horizontal(|ui| {
                            if ui.checkbox(&mut on, egui::RichText::new(exe).strong()).changed() {
                                if on {
                                    games.push(exe.clone());
                                } else {
                                    games.retain(|g| !g.eq_ignore_ascii_case(exe));
                                }
                            }
                            ui.add(egui::Label::new(egui::RichText::new(title).weak()).truncate());
                        });
                    }
                });
            });
        if refresh {
            self.picker = Some(overlay::running_programs());
        }
        if !open {
            self.picker = None;
        }
    }

    fn presets_ui(&mut self, ui: &mut egui::Ui) {
        ui.heading("Presets");
        egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
            for i in 0..self.cfg.presets.len() {
                if ui.selectable_label(self.cfg.active == i, self.cfg.presets[i].name.as_str()).clicked() {
                    self.cfg.active = i;
                }
            }
        });
        ui.separator();
        let a = self.cfg.active;
        ui.label("Name");
        ui.text_edit_singleline(&mut self.cfg.presets[a].name);
        ui.horizontal(|ui| {
            let p = &mut self.cfg.presets;
            if ui.button("New").clicked() {
                p.push(Preset { name: format!("Preset {}", p.len() + 1), crosshair: Crosshair::default() });
                self.cfg.active = p.len() - 1;
            }
            if ui.button("Copy").clicked() {
                let mut copy = p[a].clone();
                copy.name += " copy";
                p.push(copy);
                self.cfg.active = p.len() - 1;
            }
            if ui.add_enabled(p.len() > 1, egui::Button::new("Delete")).clicked() {
                p.remove(a);
                self.cfg.active = a.min(p.len() - 1);
            }
        });
    }

    fn crosshair_ui(&mut self, ui: &mut egui::Ui) {
        let cur = self.cfg.current().clone();
        if self.preview.as_ref().map(|(c, _)| c) != Some(&cur) {
            let img = render::render(&cur);
            let rgba: Vec<u8> = img
                .px
                .iter()
                .flat_map(|p| {
                    let [b, g, r, a] = p.to_le_bytes();
                    [r, g, b, a]
                })
                .collect();
            let image = egui::ColorImage::from_rgba_premultiplied([img.size as usize; 2], &rgba);
            let tex = ui.ctx().load_texture("preview", image, egui::TextureOptions::NEAREST);
            self.preview = Some((cur, tex));
        }
        let tex = &self.preview.as_ref().unwrap().1;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(160.0, 160.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, 4.0, egui::Color32::from_rgb(110, 115, 100));
        let w = tex.size_vec2().x;
        let zoom = if w <= 160.0 { (160.0 / w).floor().min(4.0) } else { 160.0 / w };
        ui.painter().image(
            tex.id(),
            egui::Rect::from_center_size(rect.center(), tex.size_vec2() * zoom),
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
        ui.add_space(8.0);

        let a = self.cfg.active;
        let c = &mut self.cfg.presets[a].crosshair;
        egui::Grid::new("crosshair").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            ui.label("Color");
            ui.color_edit_button_srgba_unmultiplied(&mut c.color);
            ui.end_row();
            ui.label("Thickness");
            ui.add(egui::Slider::new(&mut c.thickness, 1..=20));
            ui.end_row();
            ui.label("Length");
            ui.add(egui::Slider::new(&mut c.length, 0..=100));
            ui.end_row();
            ui.label("Gap");
            ui.add(egui::Slider::new(&mut c.gap, 0..=50));
            ui.end_row();
            ui.label("T-shape");
            ui.checkbox(&mut c.t_style, "Hide top line");
            ui.end_row();
            ui.label("Center dot");
            ui.horizontal(|ui| {
                ui.checkbox(&mut c.dot, "");
                ui.add_enabled(c.dot, egui::Slider::new(&mut c.dot_size, 1..=20).text("size"));
            });
            ui.end_row();
            ui.label("Circle");
            ui.horizontal(|ui| {
                ui.checkbox(&mut c.circle, "");
                ui.add_enabled(c.circle, egui::Slider::new(&mut c.circle_radius, 2..=100).text("radius"));
            });
            ui.end_row();
            ui.label("Outline");
            ui.horizontal(|ui| {
                ui.add(egui::Slider::new(&mut c.outline, 0..=5));
                ui.color_edit_button_srgba_unmultiplied(&mut c.outline_color);
            });
            ui.end_row();
            ui.label("Offset");
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut c.offset_x).range(-1000..=1000).prefix("X "));
                ui.add(egui::DragValue::new(&mut c.offset_y).range(-1000..=1000).prefix("Y "));
            });
            ui.end_row();
        });
    }

    fn hotkeys_ui(&mut self, ui: &mut egui::Ui) {
        ui.label(
            "No keys are set by default. A key you bind here is taken by Xhair, \
             so the game won't receive it: pick one you don't use in game (e.g. F6, Insert, Home).",
        );
        ui.add_space(8.0);

        if let Some(b) = self.binding {
            let pressed = ui.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
                    _ => None,
                })
            });
            if let Some((key, m)) = pressed {
                if key == egui::Key::Escape {
                    self.binding = None;
                } else if let Some(vk) = vk_code(key) {
                    *b.slot(&mut self.cfg) =
                        Some(Hotkey { vk, ctrl: m.ctrl, alt: m.alt, shift: m.shift, name: key.name().to_string() });
                    self.binding = None;
                }
            }
        }

        egui::Grid::new("keys").num_columns(3).spacing([12.0, 6.0]).show(ui, |ui| {
            for (b, label) in [(Bind::Toggle, "Show / hide crosshair"), (Bind::Next, "Next preset"), (Bind::Prev, "Previous preset")] {
                ui.label(label);
                let text = if self.binding == Some(b) {
                    "Press a key... (Esc cancels)".to_string()
                } else {
                    b.slot(&mut self.cfg).as_ref().map_or("Not set".to_string(), Hotkey::label)
                };
                if ui.add(egui::Button::new(text).min_size(egui::vec2(200.0, 0.0))).clicked() {
                    self.binding = Some(b);
                }
                if ui.add_enabled(b.slot(&mut self.cfg).is_some(), egui::Button::new("Clear")).clicked() {
                    *b.slot(&mut self.cfg) = None;
                }
                ui.end_row();
            }
        });
    }
}

/// egui key -> Windows virtual-key code (what RegisterHotKey wants).
fn vk_code(key: egui::Key) -> Option<u32> {
    use egui::Key as K;
    let n = key.name();
    if n.len() == 1 && n.as_bytes()[0].is_ascii_alphanumeric() {
        return Some(n.as_bytes()[0].to_ascii_uppercase() as u32); // A-Z, 0-9 match ASCII
    }
    if let Some(f) = n.strip_prefix('F').and_then(|s| s.parse::<u32>().ok()) {
        return (1..=24).contains(&f).then_some(0x6F + f);
    }
    Some(match key {
        K::Insert => 0x2D,
        K::Delete => 0x2E,
        K::Home => 0x24,
        K::End => 0x23,
        K::PageUp => 0x21,
        K::PageDown => 0x22,
        K::ArrowLeft => 0x25,
        K::ArrowUp => 0x26,
        K::ArrowRight => 0x27,
        K::ArrowDown => 0x28,
        K::Space => 0x20,
        K::Tab => 0x09,
        K::Enter => 0x0D,
        K::Backspace => 0x08,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_codes() {
        assert_eq!(vk_code(egui::Key::A), Some(0x41));
        assert_eq!(vk_code(egui::Key::Num5), Some(0x35));
        assert_eq!(vk_code(egui::Key::F6), Some(0x75));
        assert_eq!(vk_code(egui::Key::Insert), Some(0x2D));
        assert_eq!(vk_code(egui::Key::Escape), None);
    }
}
