//! Windows 11 Fluent 2 Light/Dark theme (solid surfaces, zero Liquid Glass).

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Frame, Margin, Stroke, Vec2};
use std::ffi::c_void;
use std::mem::size_of;

#[derive(Clone, Copy)]
pub struct FluentPalette {
    pub is_dark: bool,
    pub window_bg: Color32,
    pub sidebar_bg: Color32,
    pub card_bg: Color32,
    pub card_hover_bg: Color32,
    pub card_border: Color32,
    pub subtle_bg: Color32,
    pub divider: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub accent: Color32,
    #[allow(dead_code)]
    pub accent_hover: Color32,
    pub accent_text: Color32,
    pub nav_selected_bg: Color32,
    pub danger: Color32,
    pub success: Color32,
    pub control_bg: Color32,
    pub control_border: Color32,
}

impl FluentPalette {
    pub fn detect() -> Self {
        let is_dark = detect_dark_mode();
        let accent = detect_accent_color(is_dark);
        if is_dark {
            let accent_hover = lighten(accent, 0.12);
            Self {
                is_dark: true,
                window_bg: Color32::from_rgb(0x20, 0x20, 0x20),
                sidebar_bg: Color32::from_rgb(0x1C, 0x1C, 0x1C),
                card_bg: Color32::from_rgb(0x2B, 0x2B, 0x2B),
                card_hover_bg: Color32::from_rgb(0x32, 0x32, 0x32),
                card_border: Color32::from_rgb(0x3A, 0x3A, 0x3A),
                subtle_bg: Color32::from_rgb(0x26, 0x26, 0x26),
                divider: Color32::from_rgb(0x38, 0x38, 0x38),
                text_primary: Color32::from_rgb(0xFF, 0xFF, 0xFF),
                text_secondary: Color32::from_rgb(0xC2, 0xC2, 0xC2),
                accent,
                accent_hover,
                accent_text: if is_light_color(accent) { Color32::BLACK } else { Color32::WHITE },
                nav_selected_bg: Color32::from_rgb(0x2D, 0x2D, 0x2D),
                danger: Color32::from_rgb(0xFF, 0x7B, 0x7B),
                success: Color32::from_rgb(0x6C, 0xCB, 0x5F),
                control_bg: Color32::from_rgb(0x36, 0x36, 0x36),
                control_border: Color32::from_rgb(0x47, 0x47, 0x47),
            }
        } else {
            let accent_hover = darken(accent, 0.10);
            Self {
                is_dark: false,
                window_bg: Color32::from_rgb(0xF3, 0xF3, 0xF3),
                sidebar_bg: Color32::from_rgb(0xEE, 0xEE, 0xEE),
                card_bg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
                card_hover_bg: Color32::from_rgb(0xF6, 0xF6, 0xF6),
                card_border: Color32::from_rgb(0xE5, 0xE5, 0xE5),
                subtle_bg: Color32::from_rgb(0xF9, 0xF9, 0xF9),
                divider: Color32::from_rgb(0xE6, 0xE6, 0xE6),
                text_primary: Color32::from_rgb(0x1A, 0x1A, 0x1A),
                text_secondary: Color32::from_rgb(0x5F, 0x5F, 0x5F),
                accent,
                accent_hover,
                accent_text: if is_light_color(accent) { Color32::BLACK } else { Color32::WHITE },
                nav_selected_bg: Color32::from_rgb(0xE5, 0xE5, 0xE5),
                danger: Color32::from_rgb(0xC4, 0x2B, 0x1C),
                success: Color32::from_rgb(0x0F, 0x7B, 0x0F),
                control_bg: Color32::from_rgb(0xFB, 0xFB, 0xFB),
                control_border: Color32::from_rgb(0xD1, 0xD1, 0xD1),
            }
        }
    }

    pub fn apply_to_egui(&self, ctx: &egui::Context) {
        let mut visuals = if self.is_dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        visuals.panel_fill = self.window_bg;
        visuals.window_fill = self.card_bg;
        visuals.faint_bg_color = self.subtle_bg;
        visuals.extreme_bg_color = self.control_bg;
        visuals.override_text_color = Some(self.text_primary);
        visuals.selection.bg_fill = self.accent;
        visuals.selection.stroke = Stroke::new(1.0_f32, self.accent_text);

        visuals.widgets.noninteractive.bg_fill = self.card_bg;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, self.card_border);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, self.text_primary);
        visuals.widgets.noninteractive.corner_radius = CornerRadius::same(6);

        visuals.widgets.inactive.bg_fill = self.control_bg;
        visuals.widgets.inactive.weak_bg_fill = self.control_bg;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, self.control_border);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, self.text_primary);
        visuals.widgets.inactive.corner_radius = CornerRadius::same(4);

        visuals.widgets.hovered.bg_fill = self.card_hover_bg;
        visuals.widgets.hovered.weak_bg_fill = self.card_hover_bg;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, self.accent);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, self.text_primary);
        visuals.widgets.hovered.corner_radius = CornerRadius::same(4);

        visuals.widgets.active.bg_fill = self.accent;
        visuals.widgets.active.weak_bg_fill = self.accent;
        visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, self.accent);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, self.accent_text);
        visuals.widgets.active.corner_radius = CornerRadius::same(4);

        visuals.window_corner_radius = CornerRadius::same(8);
        visuals.window_stroke = Stroke::new(1.0_f32, self.card_border);
        ctx.set_visuals(visuals);

        let mut style = (*ctx.style()).clone();
        style.spacing.item_spacing = Vec2::new(8.0, 6.0);
        style.spacing.button_padding = Vec2::new(12.0, 5.0);
        style.spacing.interact_size.y = 28.0;
        ctx.set_style(style);
    }

    pub fn card_frame(&self) -> Frame {
        Frame::new()
            .fill(self.card_bg)
            .stroke(Stroke::new(1.0_f32, self.card_border))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(16, 12))
    }

    pub fn preview_card_frame(&self) -> Frame {
        Frame::new()
            .fill(if self.is_dark {
                Color32::from_rgb(0x2C, 0x2C, 0x2C)
            } else {
                Color32::from_rgb(0xFF, 0xFF, 0xFF)
            })
            .stroke(Stroke::new(1.0_f32, self.control_border))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(12, 9))
    }
}

pub fn load_windows_cjk_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let candidates = [
        r"C:\Windows\Fonts\msjh.ttc",     // Microsoft JhengHei UI (Traditional Chinese)
        r"C:\Windows\Fonts\msjhl.ttc",
        r"C:\Windows\Fonts\mingliu.ttc",
        r"C:\Windows\Fonts\segoeui.ttf",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("win_cjk".to_owned(), FontData::from_owned(bytes).into());
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "win_cjk".to_owned());
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .push("win_cjk".to_owned());
            break;
        }
    }
    ctx.set_fonts(fonts);
}

#[cfg(target_os = "windows")]
pub fn apply_win11_titlebar(is_dark: bool) {
    use windows::core::w;
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
        DWMWCP_ROUND,
    };
    use windows::Win32::UI::WindowsAndMessaging::FindWindowW;

    unsafe {
        let hwnd = FindWindowW(None, w!("JyutIME 設定"));
        if let Ok(h) = hwnd {
            if !h.0.is_null() {
                let dark: i32 = if is_dark { 1 } else { 0 };
                let _ = DwmSetWindowAttribute(
                    h,
                    DWMWA_USE_IMMERSIVE_DARK_MODE,
                    &dark as *const i32 as *const c_void,
                    size_of::<i32>() as u32,
                );
                let corner = DWMWCP_ROUND;
                let _ = DwmSetWindowAttribute(
                    h,
                    DWMWA_WINDOW_CORNER_PREFERENCE,
                    &corner as *const _ as *const c_void,
                    size_of::<u32>() as u32,
                );
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn apply_win11_titlebar(_is_dark: bool) {}

#[cfg(target_os = "windows")]
fn detect_dark_mode() -> bool {
    use windows::core::w;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    let mut val: u32 = 1;
    let mut size = size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut val as *mut u32 as *mut c_void),
            Some(&mut size),
        )
    };
    if status.is_ok() {
        val == 0
    } else {
        false
    }
}

#[cfg(not(target_os = "windows"))]
fn detect_dark_mode() -> bool {
    false
}

#[cfg(target_os = "windows")]
fn detect_accent_color(is_dark: bool) -> Color32 {
    use windows::core::w;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    let mut val: u32 = 0;
    let mut size = size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent"),
            w!("AccentColorMenu"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut val as *mut u32 as *mut c_void),
            Some(&mut size),
        )
    };
    if status.is_ok() && (val & 0x00FF_FFFF) != 0 {
        let r = (val & 0xFF) as u8;
        let g = ((val >> 8) & 0xFF) as u8;
        let b = ((val >> 16) & 0xFF) as u8;
        let sat = r.max(g).max(b) - r.min(g).min(b);
        let base = Color32::from_rgb(r, g, b);
        if sat >= 36 {
            if is_dark {
                return if is_light_color(base) {
                    base
                } else {
                    lighten(base, 0.32)
                };
            } else if !is_light_color(base) {
                return base;
            }
        }
    }
    if is_dark {
        Color32::from_rgb(0x60, 0xCD, 0xFF)
    } else {
        Color32::from_rgb(0x00, 0x67, 0xC0)
    }
}

#[cfg(not(target_os = "windows"))]
fn detect_accent_color(is_dark: bool) -> Color32 {
    if is_dark {
        Color32::from_rgb(0x60, 0xCD, 0xFF)
    } else {
        Color32::from_rgb(0x00, 0x67, 0xC0)
    }
}

fn is_light_color(c: Color32) -> bool {
    let luma = 0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32;
    luma > 160.0
}

fn lighten(c: Color32, amt: f32) -> Color32 {
    let r = (c.r() as f32 + (255.0 - c.r() as f32) * amt).round().clamp(0.0, 255.0) as u8;
    let g = (c.g() as f32 + (255.0 - c.g() as f32) * amt).round().clamp(0.0, 255.0) as u8;
    let b = (c.b() as f32 + (255.0 - c.b() as f32) * amt).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(r, g, b)
}

fn darken(c: Color32, amt: f32) -> Color32 {
    let r = (c.r() as f32 * (1.0 - amt)).round().clamp(0.0, 255.0) as u8;
    let g = (c.g() as f32 * (1.0 - amt)).round().clamp(0.0, 255.0) as u8;
    let b = (c.b() as f32 * (1.0 - amt)).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(r, g, b)
}

/// WinUI 3 style pill toggle switch.
pub fn toggle_switch(ui: &mut egui::Ui, value: &mut bool, p: &FluentPalette) -> egui::Response {
    let desired_size = Vec2::new(40.0, 20.0);
    let (rect, mut response) = ui.allocate_exact_size(desired_size, egui::Sense::click());
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let how_on = ui.ctx().animate_bool_responsive(response.id, *value);
        let radius = rect.height() * 0.5;
        let bg = if *value { p.accent } else { p.control_bg };
        let stroke = if *value {
            Stroke::new(1.0_f32, p.accent)
        } else {
            Stroke::new(1.0_f32, p.text_secondary)
        };
        ui.painter().rect(rect, CornerRadius::same(radius as u8), bg, stroke, egui::StrokeKind::Inside);
        let circle_x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on);
        let knob_color = if *value { p.accent_text } else { p.text_secondary };
        let knob_radius = if response.hovered() { radius * 0.65 } else { radius * 0.56 };
        ui.painter()
            .circle_filled(egui::pos2(circle_x, rect.center().y), knob_radius, knob_color);
    }
    response
}

/// Fluent primary accent button.
pub fn primary_button(ui: &mut egui::Ui, label: &str, p: &FluentPalette, enabled: bool) -> egui::Response {
    let fill = if enabled { p.accent } else { p.control_bg };
    let text_color = if enabled { p.accent_text } else { p.text_secondary };
    let btn = egui::Button::new(egui::RichText::new(label).color(text_color).size(13.0))
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, if enabled { p.accent } else { p.control_border }))
        .corner_radius(CornerRadius::same(4))
        .min_size(Vec2::new(76.0, 28.0));
    ui.add_enabled(enabled, btn)
}

/// Fluent secondary neutral button.
pub fn secondary_button(ui: &mut egui::Ui, label: &str, p: &FluentPalette, enabled: bool) -> egui::Response {
    let btn = egui::Button::new(egui::RichText::new(label).color(if enabled { p.text_primary } else { p.text_secondary }).size(13.0))
        .fill(p.control_bg)
        .stroke(Stroke::new(1.0_f32, p.control_border))
        .corner_radius(CornerRadius::same(4))
        .min_size(Vec2::new(72.0, 28.0));
    ui.add_enabled(enabled, btn)
}

/// Fluent destructive button.
pub fn danger_button(ui: &mut egui::Ui, label: &str, p: &FluentPalette) -> egui::Response {
    let btn = egui::Button::new(egui::RichText::new(label).color(p.danger).size(13.0))
        .fill(p.control_bg)
        .stroke(Stroke::new(1.0_f32, p.control_border))
        .corner_radius(CornerRadius::same(4))
        .min_size(Vec2::new(84.0, 28.0));
    ui.add(btn)
}

/// WinUI 3 style segmented selector.
pub fn segmented_control<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    selected: &mut T,
    options: &[(T, &str)],
    p: &FluentPalette,
) -> bool {
    let mut changed = false;
    Frame::new()
        .fill(p.subtle_bg)
        .stroke(Stroke::new(1.0_f32, p.control_border))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::same(2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for &(val, label) in options {
                    let is_sel = *selected == val;
                    let bg = if is_sel { p.accent } else { Color32::TRANSPARENT };
                    let fg = if is_sel { p.accent_text } else { p.text_primary };
                    let resp = ui.add(
                        egui::Button::new(egui::RichText::new(label).color(fg).size(12.5))
                            .fill(bg)
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(4))
                            .min_size(Vec2::new(56.0, 24.0)),
                    );
                    if resp.clicked() && !is_sel {
                        *selected = val;
                        changed = true;
                    }
                }
            });
        });
    changed
}

/// WinUI 3 NavigationView item with left accent indicator pill.
pub fn nav_item(ui: &mut egui::Ui, label: &str, glyph: &str, selected: bool, p: &FluentPalette) -> egui::Response {
    let desired = Vec2::new(ui.available_width(), 34.0);
    let (rect, response) = ui.allocate_exact_size(desired, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let bg = if selected {
            p.nav_selected_bg
        } else if response.hovered() {
            if p.is_dark {
                Color32::from_rgb(0x28, 0x28, 0x28)
            } else {
                Color32::from_rgb(0xE8, 0xE8, 0xE8)
            }
        } else {
            Color32::TRANSPARENT
        };
        ui.painter()
            .rect_filled(rect, CornerRadius::same(5), bg);
        if selected {
            let pill = egui::Rect::from_min_size(
                egui::pos2(rect.left() + 2.0, rect.center().y - 8.0),
                Vec2::new(3.0, 16.0),
            );
            ui.painter()
                .rect_filled(pill, CornerRadius::same(2), p.accent);
        }
        let icon_color = if selected { p.accent } else { p.text_secondary };
        let text_color = p.text_primary;
        ui.painter().text(
            egui::pos2(rect.left() + 14.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            glyph,
            egui::FontId::proportional(14.0),
            icon_color,
        );
        ui.painter().text(
            egui::pos2(rect.left() + 36.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(13.0),
            text_color,
        );
    }
    response
}
