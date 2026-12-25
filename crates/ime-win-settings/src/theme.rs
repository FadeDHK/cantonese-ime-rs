//! Windows 11 Fluent 2 (WinUI 3) theme tokens, icon font loader, and UI components.

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Frame, Layout, Margin, Mesh, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, Vec2,
};
use std::ffi::c_void;
use std::mem::size_of;
use std::sync::OnceLock;

pub const FLUENT_ICON_FAMILY: &str = "fluent_icons";
static HAS_FLUENT_ICONS: OnceLock<bool> = OnceLock::new();

#[derive(Clone, Copy)]
pub struct IconGlyph {
    pub fluent: &'static str,
    pub fallback: &'static str,
}

impl IconGlyph {
    pub const fn new(fluent: &'static str, fallback: &'static str) -> Self {
        Self { fluent, fallback }
    }

    pub fn rich_text(self, size: f32, color: Color32) -> RichText {
        if has_fluent_icons() {
            RichText::new(self.fluent)
                .family(FontFamily::Name(FLUENT_ICON_FAMILY.into()))
                .size(size)
                .color(color)
        } else {
            RichText::new(self.fallback).size(size).color(color)
        }
    }

    pub fn paint(self, painter: &egui::Painter, pos: Pos2, align: Align2, size: f32, color: Color32) {
        let (text, font) = if has_fluent_icons() {
            (self.fluent, FontId::new(size, FontFamily::Name(FLUENT_ICON_FAMILY.into())))
        } else {
            (self.fallback, FontId::proportional(size))
        };
        painter.text(pos, align, text, font, color);
    }
}

pub mod icons {
    use super::IconGlyph;

    // 6 Settings tabs
    pub const APPEARANCE: IconGlyph = IconGlyph::new("\u{E790}", "◐");
    pub const TYPING: IconGlyph = IconGlyph::new("\u{E765}", "⌨");
    pub const SYNC: IconGlyph = IconGlyph::new("\u{E753}", "☁");
    pub const CUSTOM_WORDS: IconGlyph = IconGlyph::new("\u{E82D}", "＋");
    pub const USER_DB: IconGlyph = IconGlyph::new("\u{E8F1}", "★");
    pub const APPS: IconGlyph = IconGlyph::new("\u{E71D}", "▦");

    // Inline actions & section badges
    pub const SEARCH: IconGlyph = IconGlyph::new("\u{E721}", "🔍");
    pub const ADD: IconGlyph = IconGlyph::new("\u{E710}", "＋");
    pub const EDIT: IconGlyph = IconGlyph::new("\u{E70F}", "✎");
    pub const DELETE: IconGlyph = IconGlyph::new("\u{E74D}", "🗑");
    pub const FOLDER: IconGlyph = IconGlyph::new("\u{E838}", "📁");
    pub const REFRESH: IconGlyph = IconGlyph::new("\u{E72C}", "↻");
    pub const UPDATE: IconGlyph = IconGlyph::new("\u{E895}", "⟳");
    pub const OPEN_LINK: IconGlyph = IconGlyph::new("\u{E8A7}", "↗");
    pub const CHECK: IconGlyph = IconGlyph::new("\u{E73E}", "✓");
    pub const DISMISS: IconGlyph = IconGlyph::new("\u{E711}", "×");
    pub const INFO: IconGlyph = IconGlyph::new("\u{E946}", "ℹ");
    pub const WARNING: IconGlyph = IconGlyph::new("\u{E7BA}", "⚠");
    pub const SETTINGS: IconGlyph = IconGlyph::new("\u{E713}", "⚙");
    pub const PERSON: IconGlyph = IconGlyph::new("\u{E77B}", "●");
    pub const GLOBE: IconGlyph = IconGlyph::new("\u{E774}", "◎");
    pub const FONT_SIZE: IconGlyph = IconGlyph::new("\u{E8E9}", "A");
    pub const LIGHTBULB: IconGlyph = IconGlyph::new("\u{EA80}", "✦");
    pub const WALLPAPER: IconGlyph = IconGlyph::new("\u{E8B9}", "▣");
    pub const HISTORY: IconGlyph = IconGlyph::new("\u{E81C}", "◷");
    pub const EMOJI: IconGlyph = IconGlyph::new("\u{E76E}", "☺");
    pub const TRANSLATE: IconGlyph = IconGlyph::new("\u{E8C1}", "文");
    pub const LIST_VERT: IconGlyph = IconGlyph::new("\u{E8FD}", "☰");
    pub const HORIZONTAL: IconGlyph = IconGlyph::new("\u{E8A1}", "⋯");
}

pub fn has_fluent_icons() -> bool {
    *HAS_FLUENT_ICONS.get().unwrap_or(&false)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

#[derive(Clone)]
pub struct ToastNotification {
    pub message: String,
    pub kind: ToastKind,
    pub created_at: std::time::Instant,
    pub duration: std::time::Duration,
}

impl ToastNotification {
    pub fn new(message: impl Into<String>, kind: ToastKind) -> Self {
        Self {
            message: message.into(),
            kind,
            created_at: std::time::Instant::now(),
            duration: std::time::Duration::from_millis(2800),
        }
    }

    pub fn alpha(&self) -> f32 {
        let elapsed = self.created_at.elapsed().as_secs_f32();
        let total = self.duration.as_secs_f32();
        if elapsed >= total {
            return 0.0;
        }
        let fade_in = (elapsed / 0.14).clamp(0.0, 1.0);
        let fade_out = ((total - elapsed) / 0.55).clamp(0.0, 1.0);
        fade_in.min(fade_out)
    }

    pub fn is_expired(&self) -> bool {
        self.created_at.elapsed() >= self.duration
    }
}

pub const CANDIDATE_THEMES: &[(&str, &str)] = &[
    ("system", "跟隨系統"),
    ("slate", "石板深藍"),
    ("nord", "北歐極光"),
    ("paper", "紙墨清雅"),
    ("ink", "純黑高對比"),
];

#[derive(Clone, Copy)]
pub struct CandidateThemeTokens {
    pub bg_top: Color32,
    pub bg_bot: Color32,
    pub alpha_solid: f32,
    #[allow(dead_code)]
    pub alpha_acrylic_blur: f32,
    pub alpha_acrylic_fallback: f32,
    pub border_solid: Color32,
    pub border_acrylic: Color32,
    pub rim_acrylic: Color32,
    pub rim_solid: Color32,
    pub divider: Color32,
    pub hover: Color32,
    pub hover_border: Color32,
    pub vsel: Color32,
    pub accent: Color32,
    pub hsel_fg: Color32,
    pub hsel_muted: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub comment: Color32,
    pub chip_bg: Color32,
    pub chip_border: Color32,
    pub chip_text: Color32,
    pub sheen_alpha: f32,
}

#[derive(Clone, Copy)]
pub struct CandidateDensity {
    pub pad_x: f32,
    pub pad_y: f32,
    pub pill_px: f32,
    pub pill_gap: f32,
    pub row_gap_v: f32,
    pub row_h_add: f32,
    #[allow(dead_code)]
    pub pre_area_h_add: f32,
    pub popup_radius: f32,
    pub pill_radius: f32,
    pub lbl_txt_gap_h: f32,
    pub lbl_txt_gap_v: f32,
    pub cmt_gap_h: f32,
    #[allow(dead_code)]
    pub cmt_gap_v: f32,
    #[allow(dead_code)]
    pub nav_h: f32,
    #[allow(dead_code)]
    pub nav_btn_w: f32,
    #[allow(dead_code)]
    pub nav_arrow_w: f32,
    pub chip_px: f32,
    #[allow(dead_code)]
    pub chip_h: f32,
    pub chip_gap: f32,
    pub accent_bar_w: f32,
    #[allow(dead_code)]
    pub accent_bar_radius: f32,
    pub vert_bar_ratio: f32,
}

pub fn candidate_density_metrics(density: &str) -> CandidateDensity {
    if density == "compact" {
        CandidateDensity {
            pad_x: 8.0,
            pad_y: 6.0,
            pill_px: 6.0,
            pill_gap: 3.0,
            row_gap_v: 1.0,
            row_h_add: 7.0,
            pre_area_h_add: 9.0,
            popup_radius: 8.0,
            pill_radius: 4.0,
            lbl_txt_gap_h: 4.0,
            lbl_txt_gap_v: 5.0,
            cmt_gap_h: 4.0,
            cmt_gap_v: 8.0,
            nav_h: 20.0,
            nav_btn_w: 22.0,
            nav_arrow_w: 18.0,
            chip_px: 4.0,
            chip_h: 14.0,
            chip_gap: 3.0,
            accent_bar_w: 3.0,
            accent_bar_radius: 1.5,
            vert_bar_ratio: 0.56,
        }
    } else {
        CandidateDensity {
            pad_x: 12.0,
            pad_y: 9.0,
            pill_px: 9.0,
            pill_gap: 5.0,
            row_gap_v: 2.0,
            row_h_add: 12.0,
            pre_area_h_add: 14.0,
            popup_radius: 8.0,
            pill_radius: 6.0,
            lbl_txt_gap_h: 5.0,
            lbl_txt_gap_v: 7.0,
            cmt_gap_h: 5.0,
            cmt_gap_v: 12.0,
            nav_h: 24.0,
            nav_btn_w: 26.0,
            nav_arrow_w: 20.0,
            chip_px: 6.0,
            chip_h: 16.0,
            chip_gap: 4.0,
            accent_bar_w: 3.0,
            accent_bar_radius: 1.5,
            vert_bar_ratio: 0.56,
        }
    }
}

fn rgba_f(r: u8, g: u8, b: u8, a: f32) -> Color32 {
    let ab = (a * 255.0 + 0.5) as u8;
    Color32::from_rgba_unmultiplied(r, g, b, ab)
}

fn with_alpha_f(c: Color32, a: f32) -> Color32 {
    let ab = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), ab)
}

fn auto_fg_for(accent: Color32) -> (Color32, Color32) {
    if is_light_color(accent) {
        (Color32::from_rgb(0x0D, 0x11, 0x17), rgba_f(0x1E, 0x26, 0x30, 0.88))
    } else {
        (Color32::WHITE, rgba_f(0xE8, 0xE8, 0xE8, 0.92))
    }
}

/// Exact Fluent 2 candidate window color tokens shared with `crates/ime-win/src/ui.rs`.
pub fn candidate_theme_tokens(
    theme_id: &str,
    is_dark: bool,
    os_accent: Color32,
) -> CandidateThemeTokens {
    let make_chip = |accent: Color32, dark: bool| {
        (
            with_alpha_f(accent, if dark { 0.16 } else { 0.12 }),
            with_alpha_f(accent, 0.30),
            accent,
        )
    };
    if is_dark {
        match theme_id {
            "slate" => {
                let accent = Color32::from_rgb(0x7C, 0xC4, 0xFA);
                let (chip_bg, chip_border, chip_text) = make_chip(accent, true);
                CandidateThemeTokens {
                    bg_top: Color32::from_rgb(0x24, 0x30, 0x40),
                    bg_bot: Color32::from_rgb(0x1C, 0x26, 0x34),
                    alpha_solid: 1.00,
                    alpha_acrylic_blur: 0.66,
                    alpha_acrylic_fallback: 0.76,
                    border_solid: Color32::from_rgb(0x3B, 0x4E, 0x66),
                    border_acrylic: Color32::from_rgb(0x53, 0x6B, 0x8A),
                    rim_acrylic: rgba_f(0xDC, 0xEA, 0xFF, 0.18),
                    rim_solid: rgba_f(0xDC, 0xEA, 0xFF, 0.08),
                    divider: rgba_f(0x9D, 0xB7, 0xD8, 0.14),
                    hover: rgba_f(0xDC, 0xEA, 0xFF, 0.09),
                    hover_border: rgba_f(0x9D, 0xB7, 0xD8, 0.16),
                    vsel: rgba_f(0x7C, 0xC4, 0xFA, 0.16),
                    accent,
                    hsel_fg: Color32::from_rgb(0x0D, 0x11, 0x17),
                    hsel_muted: rgba_f(0x1E, 0x26, 0x30, 0.88),
                    text: Color32::from_rgb(0xEF, 0xF4, 0xFA),
                    muted: Color32::from_rgb(0xA9, 0xBA, 0xCF),
                    comment: Color32::from_rgb(0x84, 0x99, 0xB3),
                    chip_bg,
                    chip_border,
                    chip_text,
                    sheen_alpha: 0.20,
                }
            }
            "nord" => {
                let accent = Color32::from_rgb(0x88, 0xC0, 0xD0);
                let (chip_bg, chip_border, chip_text) = make_chip(accent, true);
                CandidateThemeTokens {
                    bg_top: Color32::from_rgb(0x3B, 0x42, 0x52),
                    bg_bot: Color32::from_rgb(0x2E, 0x34, 0x40),
                    alpha_solid: 1.00,
                    alpha_acrylic_blur: 0.68,
                    alpha_acrylic_fallback: 0.78,
                    border_solid: Color32::from_rgb(0x4C, 0x56, 0x6A),
                    border_acrylic: Color32::from_rgb(0x61, 0x6E, 0x88),
                    rim_acrylic: rgba_f(0xEC, 0xEF, 0xF4, 0.16),
                    rim_solid: rgba_f(0xEC, 0xEF, 0xF4, 0.07),
                    divider: rgba_f(0xD8, 0xDE, 0xE9, 0.13),
                    hover: rgba_f(0x43, 0x4C, 0x5E, 0.85),
                    hover_border: rgba_f(0x61, 0x6E, 0x88, 0.45),
                    vsel: rgba_f(0x88, 0xC0, 0xD0, 0.18),
                    accent,
                    hsel_fg: Color32::from_rgb(0x0D, 0x11, 0x17),
                    hsel_muted: rgba_f(0x1E, 0x26, 0x30, 0.88),
                    text: Color32::from_rgb(0xEC, 0xEF, 0xF4),
                    muted: Color32::from_rgb(0xB8, 0xC1, 0xD1),
                    comment: Color32::from_rgb(0x93, 0xA1, 0xB8),
                    chip_bg,
                    chip_border,
                    chip_text,
                    sheen_alpha: 0.20,
                }
            }
            "paper" => {
                let accent = Color32::from_rgb(0xE0, 0xA4, 0x7A);
                let (chip_bg, chip_border, chip_text) = make_chip(accent, true);
                CandidateThemeTokens {
                    bg_top: Color32::from_rgb(0x30, 0x2B, 0x26),
                    bg_bot: Color32::from_rgb(0x26, 0x21, 0x1D),
                    alpha_solid: 1.00,
                    alpha_acrylic_blur: 0.70,
                    alpha_acrylic_fallback: 0.80,
                    border_solid: Color32::from_rgb(0x4A, 0x42, 0x3A),
                    border_acrylic: Color32::from_rgb(0x62, 0x57, 0x4C),
                    rim_acrylic: rgba_f(0xF5, 0xE9, 0xDA, 0.14),
                    rim_solid: rgba_f(0xF5, 0xE9, 0xDA, 0.06),
                    divider: rgba_f(0xE8, 0xDC, 0xCD, 0.12),
                    hover: rgba_f(0xF5, 0xE9, 0xDA, 0.08),
                    hover_border: rgba_f(0xE8, 0xDC, 0xCD, 0.14),
                    vsel: rgba_f(0xE0, 0xA4, 0x7A, 0.18),
                    accent,
                    hsel_fg: Color32::from_rgb(0x1C, 0x19, 0x17),
                    hsel_muted: rgba_f(0x2E, 0x28, 0x24, 0.88),
                    text: Color32::from_rgb(0xF5, 0xEF, 0xE6),
                    muted: Color32::from_rgb(0xBD, 0xB1, 0xA3),
                    comment: Color32::from_rgb(0x9C, 0x8E, 0x7F),
                    chip_bg,
                    chip_border,
                    chip_text,
                    sheen_alpha: 0.20,
                }
            }
            "ink" => {
                let accent = Color32::from_rgb(0x4C, 0xC2, 0xFF);
                let (chip_bg, chip_border, chip_text) = make_chip(accent, true);
                CandidateThemeTokens {
                    bg_top: Color32::from_rgb(0x14, 0x14, 0x14),
                    bg_bot: Color32::from_rgb(0x0B, 0x0B, 0x0B),
                    alpha_solid: 1.00,
                    alpha_acrylic_blur: 0.76,
                    alpha_acrylic_fallback: 0.86,
                    border_solid: Color32::from_rgb(0x38, 0x38, 0x38),
                    border_acrylic: Color32::from_rgb(0x59, 0x59, 0x59),
                    rim_acrylic: rgba_f(0xFF, 0xFF, 0xFF, 0.22),
                    rim_solid: rgba_f(0xFF, 0xFF, 0xFF, 0.12),
                    divider: rgba_f(0xFF, 0xFF, 0xFF, 0.18),
                    hover: rgba_f(0xFF, 0xFF, 0xFF, 0.12),
                    hover_border: rgba_f(0xFF, 0xFF, 0xFF, 0.24),
                    vsel: rgba_f(0x4C, 0xC2, 0xFF, 0.22),
                    accent,
                    hsel_fg: Color32::BLACK,
                    hsel_muted: rgba_f(0x14, 0x14, 0x14, 0.90),
                    text: Color32::WHITE,
                    muted: Color32::from_rgb(0xC8, 0xC8, 0xC8),
                    comment: Color32::from_rgb(0xA6, 0xA6, 0xA6),
                    chip_bg,
                    chip_border,
                    chip_text,
                    sheen_alpha: 0.20,
                }
            }
            _ => {
                let accent = os_accent;
                let (hsel_fg, hsel_muted) = auto_fg_for(accent);
                let (chip_bg, chip_border, chip_text) = make_chip(accent, true);
                CandidateThemeTokens {
                    bg_top: Color32::from_rgb(0x2F, 0x2F, 0x2F),
                    bg_bot: Color32::from_rgb(0x27, 0x27, 0x27),
                    alpha_solid: 1.00,
                    alpha_acrylic_blur: 0.64,
                    alpha_acrylic_fallback: 0.74,
                    border_solid: Color32::from_rgb(0x45, 0x45, 0x45),
                    border_acrylic: Color32::from_rgb(0x5C, 0x5C, 0x5C),
                    rim_acrylic: rgba_f(0xFF, 0xFF, 0xFF, 0.16),
                    rim_solid: rgba_f(0xFF, 0xFF, 0xFF, 0.07),
                    divider: rgba_f(0xFF, 0xFF, 0xFF, 0.11),
                    hover: rgba_f(0xFF, 0xFF, 0xFF, 0.08),
                    hover_border: rgba_f(0xFF, 0xFF, 0xFF, 0.10),
                    vsel: rgba_f(0xFF, 0xFF, 0xFF, 0.11),
                    accent,
                    hsel_fg,
                    hsel_muted,
                    text: Color32::from_rgb(0xF5, 0xF5, 0xF5),
                    muted: Color32::from_rgb(0xB0, 0xB0, 0xB0),
                    comment: Color32::from_rgb(0x92, 0x92, 0x92),
                    chip_bg,
                    chip_border,
                    chip_text,
                    sheen_alpha: 0.20,
                }
            }
        }
    } else {
        match theme_id {
            "slate" => {
                let accent = Color32::from_rgb(0x25, 0x63, 0xEB);
                let (chip_bg, chip_border, chip_text) = make_chip(accent, false);
                CandidateThemeTokens {
                    bg_top: Color32::from_rgb(0xF8, 0xFB, 0xFF),
                    bg_bot: Color32::from_rgb(0xEB, 0xF2, 0xFA),
                    alpha_solid: 1.00,
                    alpha_acrylic_blur: 0.70,
                    alpha_acrylic_fallback: 0.82,
                    border_solid: Color32::from_rgb(0xC4, 0xD4, 0xE8),
                    border_acrylic: Color32::from_rgb(0xB2, 0xC7, 0xE0),
                    rim_acrylic: rgba_f(0xFF, 0xFF, 0xFF, 0.80),
                    rim_solid: rgba_f(0xFF, 0xFF, 0xFF, 0.92),
                    divider: rgba_f(0x1E, 0x3A, 0x5F, 0.10),
                    hover: rgba_f(0x1E, 0x3A, 0x5F, 0.06),
                    hover_border: rgba_f(0x25, 0x63, 0xEB, 0.18),
                    vsel: rgba_f(0x25, 0x63, 0xEB, 0.11),
                    accent,
                    hsel_fg: Color32::WHITE,
                    hsel_muted: rgba_f(0xE6, 0xEE, 0xFF, 0.92),
                    text: Color32::from_rgb(0x0F, 0x17, 0x2A),
                    muted: Color32::from_rgb(0x47, 0x55, 0x69),
                    comment: Color32::from_rgb(0x64, 0x74, 0x8B),
                    chip_bg,
                    chip_border,
                    chip_text,
                    sheen_alpha: 0.28,
                }
            }
            "nord" => {
                let accent = Color32::from_rgb(0x5E, 0x81, 0xAC);
                let (chip_bg, chip_border, chip_text) = make_chip(accent, false);
                CandidateThemeTokens {
                    bg_top: Color32::from_rgb(0xF5, 0xF7, 0xFA),
                    bg_bot: Color32::from_rgb(0xE5, 0xE9, 0xF0),
                    alpha_solid: 1.00,
                    alpha_acrylic_blur: 0.72,
                    alpha_acrylic_fallback: 0.82,
                    border_solid: Color32::from_rgb(0xC8, 0xD0, 0xDC),
                    border_acrylic: Color32::from_rgb(0xB8, 0xC2, 0xD1),
                    rim_acrylic: rgba_f(0xFF, 0xFF, 0xFF, 0.80),
                    rim_solid: rgba_f(0xFF, 0xFF, 0xFF, 0.92),
                    divider: rgba_f(0x2E, 0x34, 0x40, 0.10),
                    hover: rgba_f(0x2E, 0x34, 0x40, 0.06),
                    hover_border: rgba_f(0x5E, 0x81, 0xAC, 0.22),
                    vsel: rgba_f(0x5E, 0x81, 0xAC, 0.13),
                    accent,
                    hsel_fg: Color32::WHITE,
                    hsel_muted: rgba_f(0xE5, 0xEB, 0xF2, 0.92),
                    text: Color32::from_rgb(0x2E, 0x34, 0x40),
                    muted: Color32::from_rgb(0x4C, 0x56, 0x6A),
                    comment: Color32::from_rgb(0x6B, 0x76, 0x8B),
                    chip_bg,
                    chip_border,
                    chip_text,
                    sheen_alpha: 0.28,
                }
            }
            "paper" => {
                let accent = Color32::from_rgb(0xB4, 0x53, 0x09);
                let (chip_bg, chip_border, chip_text) = make_chip(accent, false);
                CandidateThemeTokens {
                    bg_top: Color32::from_rgb(0xFB, 0xF8, 0xF1),
                    bg_bot: Color32::from_rgb(0xF2, 0xEC, 0xE0),
                    alpha_solid: 1.00,
                    alpha_acrylic_blur: 0.74,
                    alpha_acrylic_fallback: 0.84,
                    border_solid: Color32::from_rgb(0xDC, 0xD2, 0xC0),
                    border_acrylic: Color32::from_rgb(0xCF, 0xC2, 0xAC),
                    rim_acrylic: rgba_f(0xFF, 0xFD, 0xF8, 0.82),
                    rim_solid: rgba_f(0xFF, 0xFD, 0xF8, 0.94),
                    divider: rgba_f(0x44, 0x40, 0x3C, 0.11),
                    hover: rgba_f(0x44, 0x40, 0x3C, 0.06),
                    hover_border: rgba_f(0xB4, 0x53, 0x09, 0.18),
                    vsel: rgba_f(0xB4, 0x53, 0x09, 0.11),
                    accent,
                    hsel_fg: Color32::WHITE,
                    hsel_muted: rgba_f(0xFC, 0xEE, 0xE2, 0.92),
                    text: Color32::from_rgb(0x1C, 0x19, 0x17),
                    muted: Color32::from_rgb(0x57, 0x53, 0x4E),
                    comment: Color32::from_rgb(0x78, 0x71, 0x6C),
                    chip_bg,
                    chip_border,
                    chip_text,
                    sheen_alpha: 0.28,
                }
            }
            "ink" => {
                let accent = Color32::from_rgb(0x00, 0x5F, 0xB8);
                let (chip_bg, chip_border, chip_text) = make_chip(accent, false);
                CandidateThemeTokens {
                    bg_top: Color32::WHITE,
                    bg_bot: Color32::from_rgb(0xF5, 0xF5, 0xF5),
                    alpha_solid: 1.00,
                    alpha_acrylic_blur: 0.80,
                    alpha_acrylic_fallback: 0.90,
                    border_solid: Color32::from_rgb(0xB8, 0xB8, 0xB8),
                    border_acrylic: Color32::from_rgb(0x9A, 0x9A, 0x9A),
                    rim_acrylic: rgba_f(0xFF, 0xFF, 0xFF, 0.90),
                    rim_solid: rgba_f(0xFF, 0xFF, 0xFF, 1.00),
                    divider: rgba_f(0x00, 0x00, 0x00, 0.14),
                    hover: rgba_f(0x00, 0x00, 0x00, 0.08),
                    hover_border: rgba_f(0x00, 0x00, 0x00, 0.22),
                    vsel: rgba_f(0x00, 0x5F, 0xB8, 0.13),
                    accent,
                    hsel_fg: Color32::WHITE,
                    hsel_muted: rgba_f(0xE5, 0xF0, 0xFA, 0.94),
                    text: Color32::BLACK,
                    muted: Color32::from_rgb(0x3D, 0x3D, 0x3D),
                    comment: Color32::from_rgb(0x59, 0x59, 0x59),
                    chip_bg,
                    chip_border,
                    chip_text,
                    sheen_alpha: 0.28,
                }
            }
            _ => {
                let accent = os_accent;
                let (hsel_fg, hsel_muted) = auto_fg_for(accent);
                let (chip_bg, chip_border, chip_text) = make_chip(accent, false);
                CandidateThemeTokens {
                    bg_top: Color32::WHITE,
                    bg_bot: Color32::from_rgb(0xF4, 0xF4, 0xF4),
                    alpha_solid: 1.00,
                    alpha_acrylic_blur: 0.68,
                    alpha_acrylic_fallback: 0.80,
                    border_solid: Color32::from_rgb(0xD6, 0xD6, 0xD6),
                    border_acrylic: Color32::from_rgb(0xC8, 0xC8, 0xC8),
                    rim_acrylic: rgba_f(0xFF, 0xFF, 0xFF, 0.75),
                    rim_solid: rgba_f(0xFF, 0xFF, 0xFF, 0.90),
                    divider: rgba_f(0x00, 0x00, 0x00, 0.09),
                    hover: rgba_f(0x00, 0x00, 0x00, 0.05),
                    hover_border: rgba_f(0x00, 0x00, 0x00, 0.08),
                    vsel: with_alpha_f(accent, 0.12),
                    accent,
                    hsel_fg,
                    hsel_muted,
                    text: Color32::from_rgb(0x1A, 0x1A, 0x1A),
                    muted: Color32::from_rgb(0x5F, 0x5F, 0x5F),
                    comment: Color32::from_rgb(0x7A, 0x7A, 0x7A),
                    chip_bg,
                    chip_border,
                    chip_text,
                    sheen_alpha: 0.28,
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
pub struct FluentPalette {
    pub is_dark: bool,
    pub transparency_enabled: bool,
    pub window_bg: Color32,
    pub sidebar_bg: Color32,
    pub card_bg: Color32,
    pub card_elevated: Color32,
    pub card_hover_bg: Color32,
    pub card_border: Color32,
    pub top_highlight: Color32,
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
    pub warning: Color32,
    pub control_bg: Color32,
    pub control_border: Color32,
}

impl FluentPalette {
    pub fn detect() -> Self {
        let is_dark = detect_dark_mode();
        let transparency_enabled = detect_transparency_enabled();
        let accent = detect_accent_color(is_dark);
        if is_dark {
            let accent_hover = lighten(accent, 0.12);
            Self {
                is_dark: true,
                transparency_enabled,
                window_bg: Color32::from_rgb(0x20, 0x20, 0x20),
                sidebar_bg: Color32::from_rgb(0x1C, 0x1C, 0x1C),
                card_bg: Color32::from_rgb(0x2B, 0x2B, 0x2B),
                card_elevated: Color32::from_rgb(0x32, 0x32, 0x32),
                card_hover_bg: Color32::from_rgb(0x36, 0x36, 0x36),
                card_border: Color32::from_rgb(0x3A, 0x3A, 0x3A),
                top_highlight: rgba_f(0xFF, 0xFF, 0xFF, 0.06),
                subtle_bg: Color32::from_rgb(0x24, 0x24, 0x24),
                divider: Color32::from_rgb(0x36, 0x36, 0x36),
                text_primary: Color32::from_rgb(0xF8, 0xF8, 0xF8),
                text_secondary: Color32::from_rgb(0xB8, 0xB8, 0xB8),
                accent,
                accent_hover,
                accent_text: if is_light_color(accent) {
                    Color32::from_rgb(0x0D, 0x11, 0x17)
                } else {
                    Color32::WHITE
                },
                nav_selected_bg: Color32::from_rgb(0x2C, 0x2C, 0x2C),
                danger: Color32::from_rgb(0xFF, 0x7B, 0x7B),
                success: Color32::from_rgb(0x6C, 0xCB, 0x5F),
                warning: Color32::from_rgb(0xFC, 0xC4, 0x19),
                control_bg: Color32::from_rgb(0x36, 0x36, 0x36),
                control_border: Color32::from_rgb(0x47, 0x47, 0x47),
            }
        } else {
            let accent_hover = darken(accent, 0.10);
            Self {
                is_dark: false,
                transparency_enabled,
                window_bg: Color32::from_rgb(0xF3, 0xF3, 0xF3),
                sidebar_bg: Color32::from_rgb(0xEE, 0xEE, 0xEE),
                card_bg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
                card_elevated: Color32::from_rgb(0xFA, 0xFA, 0xFA),
                card_hover_bg: Color32::from_rgb(0xF4, 0xF4, 0xF4),
                card_border: Color32::from_rgb(0xE5, 0xE5, 0xE5),
                top_highlight: rgba_f(0xFF, 0xFF, 0xFF, 0.85),
                subtle_bg: Color32::from_rgb(0xF6, 0xF6, 0xF6),
                divider: Color32::from_rgb(0xE6, 0xE6, 0xE6),
                text_primary: Color32::from_rgb(0x1A, 0x1A, 0x1A),
                text_secondary: Color32::from_rgb(0x5F, 0x5F, 0x5F),
                accent,
                accent_hover,
                accent_text: if is_light_color(accent) {
                    Color32::from_rgb(0x0D, 0x11, 0x17)
                } else {
                    Color32::WHITE
                },
                nav_selected_bg: Color32::from_rgb(0xE4, 0xE4, 0xE4),
                danger: Color32::from_rgb(0xC4, 0x2B, 0x1C),
                success: Color32::from_rgb(0x0F, 0x7B, 0x0F),
                warning: Color32::from_rgb(0xB4, 0x53, 0x09),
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
        visuals.window_fill = self.card_elevated;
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
        visuals.popup_shadow = egui::epaint::Shadow {
            offset: [0, 4],
            blur: 16,
            spread: 0,
            color: Color32::from_black_alpha(if self.is_dark { 96 } else { 36 }),
        };
        ctx.set_visuals(visuals);

        let mut style = (*ctx.style()).clone();
        style.spacing.item_spacing = Vec2::new(8.0, 6.0);
        style.spacing.button_padding = Vec2::new(12.0, 5.0);
        style.spacing.interact_size.y = 28.0;
        style.spacing.scroll.floating = true;
        ctx.set_style(style);
    }

    pub fn card_frame(&self) -> Frame {
        Frame::new()
            .fill(self.card_bg)
            .stroke(Stroke::new(1.0_f32, self.card_border))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(16, 12))
    }

    pub fn elevated_card_frame(&self) -> Frame {
        Frame::new()
            .fill(self.card_elevated)
            .stroke(Stroke::new(1.0_f32, self.card_border))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(14, 12))
    }
}

pub fn load_windows_cjk_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let fonts_dir = std::env::var_os("WINDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"))
        .join("Fonts");

    let cjk_candidates = [
        "msjh.ttc",     // Microsoft JhengHei UI (Traditional Chinese)
        "msjhl.ttc",
        "mingliu.ttc",
        "segoeui.ttf",
    ];
    for name in cjk_candidates {
        if let Ok(bytes) = std::fs::read(fonts_dir.join(name)) {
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

    let mut loaded_icons = false;
    for name in ["SegoeIcons.ttf", "segmdl2.ttf"] {
        if let Ok(bytes) = std::fs::read(fonts_dir.join(name)) {
            fonts
                .font_data
                .insert(FLUENT_ICON_FAMILY.to_owned(), FontData::from_owned(bytes).into());
            fonts
                .families
                .entry(FontFamily::Name(FLUENT_ICON_FAMILY.into()))
                .or_default()
                .push(FLUENT_ICON_FAMILY.to_owned());
            loaded_icons = true;
            break;
        }
    }
    let _ = HAS_FLUENT_ICONS.set(loaded_icons);

    ctx.set_fonts(fonts);
}

#[cfg(target_os = "windows")]
pub fn apply_win11_titlebar(is_dark: bool, caption_bg: Color32, text_fg: Color32) {
    use windows::core::w;
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR,
        DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    };
    use windows::Win32::UI::WindowsAndMessaging::FindWindowW;

    let colorref = |c: Color32| -> u32 {
        (c.r() as u32) | ((c.g() as u32) << 8) | ((c.b() as u32) << 16)
    };

    unsafe {
        if let Ok(h) = FindWindowW(None, w!("JyutIME 設定")) {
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
                let cap = colorref(caption_bg);
                let _ = DwmSetWindowAttribute(
                    h,
                    DWMWA_CAPTION_COLOR,
                    &cap as *const u32 as *const c_void,
                    size_of::<u32>() as u32,
                );
                let txt = colorref(text_fg);
                let _ = DwmSetWindowAttribute(
                    h,
                    DWMWA_TEXT_COLOR,
                    &txt as *const u32 as *const c_void,
                    size_of::<u32>() as u32,
                );
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn apply_win11_titlebar(_is_dark: bool, _caption_bg: Color32, _text_fg: Color32) {}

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
fn detect_transparency_enabled() -> bool {
    use windows::core::w;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    let mut val: u32 = 1;
    let mut size = size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("EnableTransparency"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut val as *mut u32 as *mut c_void),
            Some(&mut size),
        )
    };
    if status.is_ok() {
        val != 0
    } else {
        true
    }
}

#[cfg(not(target_os = "windows"))]
fn detect_transparency_enabled() -> bool {
    true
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

pub fn is_light_color(c: Color32) -> bool {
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

/// Build a smooth rounded-rectangle vertical linear gradient mesh shape (zero square corner bleed).
pub fn rounded_vertical_gradient_shape(
    rect: Rect,
    radius: f32,
    top: Color32,
    bot: Color32,
) -> Shape {
    let r = radius.clamp(0.0, rect.width().min(rect.height()) * 0.5);
    if r <= 0.5 {
        let mut mesh = Mesh::default();
        mesh.colored_vertex(rect.left_top(), top);
        mesh.colored_vertex(rect.right_top(), top);
        mesh.colored_vertex(rect.right_bottom(), bot);
        mesh.colored_vertex(rect.left_bottom(), bot);
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        return Shape::mesh(mesh);
    }
    let lerp_c = |t: f32| -> Color32 {
        let t = t.clamp(0.0, 1.0);
        let ch = |a: u8, b: u8| ((a as f32) + (b as f32 - a as f32) * t).round() as u8;
        Color32::from_rgba_unmultiplied(
            ch(top.r(), bot.r()),
            ch(top.g(), bot.g()),
            ch(top.b(), bot.b()),
            ch(top.a(), bot.a()),
        )
    };
    let h = rect.height().max(1.0);
    let mut ring = Vec::with_capacity(28);
    let segs = 6usize;
    let corners = [
        (Pos2::new(rect.right() - r, rect.top() + r), -std::f32::consts::FRAC_PI_2),
        (Pos2::new(rect.right() - r, rect.bottom() - r), 0.0),
        (Pos2::new(rect.left() + r, rect.bottom() - r), std::f32::consts::FRAC_PI_2),
        (Pos2::new(rect.left() + r, rect.top() + r), std::f32::consts::PI),
    ];
    for (center, start_a) in corners {
        for i in 0..=segs {
            let a = start_a + (i as f32 / segs as f32) * std::f32::consts::FRAC_PI_2;
            ring.push(Pos2::new(center.x + a.cos() * r, center.y + a.sin() * r));
        }
    }
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.center(), lerp_c(0.5));
    for &pt in &ring {
        mesh.colored_vertex(pt, lerp_c((pt.y - rect.top()) / h));
    }
    let n = ring.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    Shape::mesh(mesh)
}

/// Paint a smooth rounded-rectangle vertical linear gradient inside `rect`.
pub fn paint_vertical_gradient(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    top: Color32,
    bot: Color32,
) {
    painter.add(rounded_vertical_gradient_shape(rect, radius, top, bot));
}

pub fn paint_top_highlight(painter: &egui::Painter, rect: Rect, color: Color32, inset: f32) {
    let y = rect.top() + 0.5;
    painter.line_segment(
        [Pos2::new(rect.left() + inset, y), Pos2::new(rect.right() - inset, y)],
        Stroke::new(1.0_f32, color),
    );
}

pub fn subtle_divider(ui: &mut egui::Ui, p: &FluentPalette) {
    let w = ui.available_width().max(1.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter().line_segment(
            [Pos2::new(rect.left(), rect.center().y), Pos2::new(rect.right(), rect.center().y)],
            Stroke::new(1.0_f32, p.divider),
        );
    }
}

pub fn group_label(ui: &mut egui::Ui, text: &str, p: &FluentPalette) {
    ui.add_space(2.0);
    ui.label(RichText::new(text).size(12.5).strong().color(p.text_secondary));
    ui.add_space(4.0);
}

pub fn page_header(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    p: &FluentPalette,
    right: impl FnOnce(&mut egui::Ui),
) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new(title).size(22.0).strong().color(p.text_primary));
            if !subtitle.is_empty() {
                ui.add_space(1.0);
                ui.label(RichText::new(subtitle).size(12.0).color(p.text_secondary));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), right);
    });
    ui.add_space(10.0);
}

/// WinUI 3 settings card with subtle top specular highlight stroke.
pub fn fluent_card(ui: &mut egui::Ui, p: &FluentPalette, add_contents: impl FnOnce(&mut egui::Ui)) {
    let resp = p.card_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        add_contents(ui);
    });
    paint_top_highlight(ui.painter(), resp.response.rect, p.top_highlight, 8.0);
}

/// WinUI 3 setting row with icon badge, title, muted description subtitle, and right-aligned control.
pub fn setting_row_with_desc(
    ui: &mut egui::Ui,
    icon: IconGlyph,
    title: &str,
    desc: &str,
    p: &FluentPalette,
    control: impl FnOnce(&mut egui::Ui),
) {
    ui.horizontal(|ui| {
        // Icon badge
        let badge_size = Vec2::new(30.0, 30.0);
        let (brect, _) = ui.allocate_exact_size(badge_size, Sense::hover());
        if ui.is_rect_visible(brect) {
            ui.painter()
                .rect_filled(brect, CornerRadius::same(6), p.subtle_bg);
            ui.painter().rect_stroke(
                brect,
                CornerRadius::same(6),
                Stroke::new(1.0_f32, p.divider),
                StrokeKind::Inside,
            );
            icon.paint(ui.painter(), brect.center(), Align2::CENTER_CENTER, 14.0, p.accent);
        }
        ui.add_space(4.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(RichText::new(title).size(13.0).color(p.text_primary));
            if !desc.is_empty() {
                ui.label(RichText::new(desc).size(11.5).color(p.text_secondary));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), control);
    });
}

/// Rounded status pill with optional leading dot.
pub fn status_pill(
    ui: &mut egui::Ui,
    label: &str,
    fg: Color32,
    bg: Color32,
    dot: Option<Color32>,
) {
    Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, with_alpha_f(fg, 0.25)))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                if let Some(dc) = dot {
                    let (drect, _) = ui.allocate_exact_size(Vec2::new(6.0, 6.0), Sense::hover());
                    ui.painter().circle_filled(drect.center(), 3.0, dc);
                }
                ui.label(RichText::new(label).size(11.0).strong().color(fg));
            });
        });
}

/// WinUI 3 KPI metric card for Learned UserDb stats header.
pub fn kpi_card(
    ui: &mut egui::Ui,
    width: f32,
    icon: IconGlyph,
    value: &str,
    label: &str,
    tint: Color32,
    p: &FluentPalette,
) {
    let resp = Frame::new()
        .fill(p.card_bg)
        .stroke(Stroke::new(1.0_f32, p.card_border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width((width - 26.0).max(60.0));
            ui.horizontal(|ui| {
                let (brect, _) = ui.allocate_exact_size(Vec2::new(28.0, 28.0), Sense::hover());
                ui.painter().rect_filled(
                    brect,
                    CornerRadius::same(6),
                    with_alpha_f(tint, if p.is_dark { 0.16 } else { 0.12 }),
                );
                icon.paint(ui.painter(), brect.center(), Align2::CENTER_CENTER, 13.5, tint);
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(RichText::new(value).size(18.0).strong().color(p.text_primary));
                    ui.label(RichText::new(label).size(11.0).color(p.text_secondary));
                });
            });
        });
    paint_top_highlight(ui.painter(), resp.response.rect, p.top_highlight, 8.0);
}

/// Win11 styled keyboard keycap chip.
pub fn keycap_chip(ui: &mut egui::Ui, text: &str, p: &FluentPalette) {
    let resp = Frame::new()
        .fill(p.control_bg)
        .stroke(Stroke::new(1.0_f32, p.control_border))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.0).monospace().strong().color(p.text_primary));
        });
    let r = resp.response.rect;
    ui.painter().line_segment(
        [Pos2::new(r.left() + 3.0, r.bottom() - 0.5), Pos2::new(r.right() - 3.0, r.bottom() - 0.5)],
        Stroke::new(1.0_f32, if p.is_dark { rgba_f(0, 0, 0, 0.45) } else { rgba_f(0, 0, 0, 0.14) }),
    );
}

/// Visual mini preview swatch card for each of the 5 candidate window themes.
pub fn theme_swatch_card(
    ui: &mut egui::Ui,
    theme_id: &str,
    label: &str,
    selected: bool,
    width: f32,
    p: &FluentPalette,
) -> egui::Response {
    let tok = candidate_theme_tokens(theme_id, p.is_dark, p.accent);
    let height = 74.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    if ui.is_rect_visible(rect) {
        let card_bg = if selected {
            with_alpha_f(p.accent, if p.is_dark { 0.14 } else { 0.10 })
        } else if response.hovered() {
            p.card_hover_bg
        } else {
            p.subtle_bg
        };
        let border_color = if selected {
            p.accent
        } else if response.hovered() {
            p.control_border
        } else {
            p.card_border
        };
        let border_w = if selected { 1.5_f32 } else { 1.0_f32 };
        ui.painter()
            .rect(rect, CornerRadius::same(7), card_bg, Stroke::new(border_w, border_color), StrokeKind::Inside);

        // Mini candidate card inside top area
        let sw = Rect::from_min_max(
            Pos2::new(rect.left() + 7.0, rect.top() + 7.0),
            Pos2::new(rect.right() - 7.0, rect.top() + 44.0),
        );
        let painter = ui.painter().with_clip_rect(sw);
        paint_vertical_gradient(&painter, sw, 5.0, tok.bg_top, tok.bg_bot);
        ui.painter().rect_stroke(
            sw,
            CornerRadius::same(5),
            Stroke::new(1.0_f32, tok.border_solid),
            StrokeKind::Inside,
        );
        // Inner accent selected pill
        let pill = Rect::from_min_size(Pos2::new(sw.left() + 6.0, sw.center().y - 7.0), Vec2::new(34.0, 14.0));
        ui.painter().rect_filled(pill, CornerRadius::same(3), tok.accent);
        ui.painter().text(
            pill.center(),
            Align2::CENTER_CENTER,
            "粵",
            FontId::proportional(9.5),
            tok.hsel_fg,
        );
        // Secondary muted bar
        let bar = Rect::from_min_size(Pos2::new(pill.right() + 5.0, sw.center().y - 3.0), Vec2::new((sw.right() - pill.right() - 12.0).max(8.0), 6.0));
        ui.painter().rect_filled(bar, CornerRadius::same(3), with_alpha_f(tok.text, 0.35));

        // Selected check dot top-right
        if selected {
            let dc = Pos2::new(rect.right() - 10.0, rect.top() + 10.0);
            ui.painter().circle_filled(dc, 6.5, p.accent);
            icons::CHECK.paint(ui.painter(), dc, Align2::CENTER_CENTER, 7.5, p.accent_text);
        }

        // Theme label
        ui.painter().text(
            Pos2::new(rect.center().x, rect.bottom() - 15.0),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(11.5),
            if selected { p.text_primary } else { p.text_secondary },
        );
    }
    response
}

/// WinUI 3 search bar with leading Fluent Search icon and clear button.
pub fn search_box(
    ui: &mut egui::Ui,
    text: &mut String,
    hint: &str,
    width: f32,
    p: &FluentPalette,
) {
    Frame::new()
        .fill(p.control_bg)
        .stroke(Stroke::new(1.0_f32, p.control_border))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.set_width((width - 18.0).max(80.0));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(icons::SEARCH.rich_text(12.5, p.text_secondary));
                let edit_w = (ui.available_width() - if text.is_empty() { 4.0 } else { 24.0 }).max(40.0);
                ui.add_sized(
                    [edit_w, 20.0],
                    egui::TextEdit::singleline(text)
                        .hint_text(hint)
                        .frame(false),
                );
                if !text.is_empty()
                    && ui
                        .add(
                            egui::Button::new(icons::DISMISS.rich_text(10.0, p.text_secondary))
                                .frame(false)
                                .min_size(Vec2::new(18.0, 18.0)),
                        )
                        .on_hover_text("清除搜尋")
                        .clicked()
                {
                    text.clear();
                }
            });
        });
}

/// Compact subtle icon button with optional hover tooltip.
pub fn icon_button(
    ui: &mut egui::Ui,
    icon: IconGlyph,
    tooltip: &str,
    fg: Color32,
    p: &FluentPalette,
) -> egui::Response {
    let resp = ui.add(
        egui::Button::new(icon.rich_text(13.0, fg))
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(4))
            .min_size(Vec2::new(26.0, 26.0)),
    );
    if resp.hovered() {
        ui.painter().rect_filled(resp.rect, CornerRadius::same(4), p.card_hover_bg);
        icon.paint(ui.painter(), resp.rect.center(), Align2::CENTER_CENTER, 13.0, fg);
    }
    resp.on_hover_text(tooltip)
}

/// Non-intrusive bottom-right auto-fading Fluent 2 toast notification.
pub fn render_toast(ctx: &egui::Context, toast: &ToastNotification, p: &FluentPalette) {
    let alpha = toast.alpha();
    if alpha <= 0.01 {
        return;
    }
    let stripe = match toast.kind {
        ToastKind::Success => p.success,
        ToastKind::Error => p.danger,
        ToastKind::Info => p.accent,
    };
    let icon = match toast.kind {
        ToastKind::Success => icons::CHECK,
        ToastKind::Error => icons::WARNING,
        ToastKind::Info => icons::INFO,
    };
    let bg = with_alpha_f(p.card_elevated, alpha);
    let border = with_alpha_f(p.card_border, alpha);
    let fg = with_alpha_f(p.text_primary, alpha);
    let stripe_a = with_alpha_f(stripe, alpha);

    egui::Area::new(egui::Id::new("fluent_toast_overlay"))
        .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-18.0, -16.0))
        .order(egui::Order::Tooltip)
        .interactable(false)
        .show(ctx, |ui| {
            let resp = Frame::new()
                .fill(bg)
                .stroke(Stroke::new(1.0_f32, border))
                .corner_radius(CornerRadius::same(6))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 3],
                    blur: 10,
                    spread: 0,
                    color: Color32::from_black_alpha((70.0 * alpha) as u8),
                })
                .inner_margin(Margin::symmetric(14, 9))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.label(icon.rich_text(13.0, stripe_a));
                        ui.label(RichText::new(&toast.message).size(12.5).color(fg));
                    });
                });
            let r = resp.response.rect;
            let bar = Rect::from_min_size(Pos2::new(r.left() + 1.0, r.top() + 5.0), Vec2::new(3.0, (r.height() - 10.0).max(4.0)));
            ui.painter().rect_filled(bar, CornerRadius::same(2), stripe_a);
        });
}

/// WinUI 3 style pill toggle switch.
pub fn toggle_switch(ui: &mut egui::Ui, value: &mut bool, p: &FluentPalette) -> egui::Response {
    let desired_size = Vec2::new(40.0, 20.0);
    let (rect, mut response) = ui.allocate_exact_size(desired_size, Sense::click());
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
        ui.painter()
            .rect(rect, CornerRadius::same(radius as u8), bg, stroke, StrokeKind::Inside);
        let circle_x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on);
        let knob_color = if *value { p.accent_text } else { p.text_secondary };
        let knob_radius = if response.hovered() {
            radius * 0.65
        } else {
            radius * 0.56
        };
        ui.painter()
            .circle_filled(Pos2::new(circle_x, rect.center().y), knob_radius, knob_color);
    }
    response
}

/// Fluent primary accent button.
pub fn primary_button(
    ui: &mut egui::Ui,
    label: &str,
    p: &FluentPalette,
    enabled: bool,
) -> egui::Response {
    let fill = if enabled { p.accent } else { p.control_bg };
    let text_color = if enabled { p.accent_text } else { p.text_secondary };
    let btn = egui::Button::new(RichText::new(label).color(text_color).size(12.5))
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, if enabled { p.accent } else { p.control_border }))
        .corner_radius(CornerRadius::same(4))
        .min_size(Vec2::new(72.0, 28.0));
    ui.add_enabled(enabled, btn)
}

/// Fluent secondary neutral button.
pub fn secondary_button(
    ui: &mut egui::Ui,
    label: &str,
    p: &FluentPalette,
    enabled: bool,
) -> egui::Response {
    let btn = egui::Button::new(
        RichText::new(label)
            .color(if enabled { p.text_primary } else { p.text_secondary })
            .size(12.5),
    )
    .fill(p.control_bg)
    .stroke(Stroke::new(1.0_f32, p.control_border))
    .corner_radius(CornerRadius::same(4))
    .min_size(Vec2::new(66.0, 28.0));
    ui.add_enabled(enabled, btn)
}

/// Fluent destructive button.
pub fn danger_button(ui: &mut egui::Ui, label: &str, p: &FluentPalette) -> egui::Response {
    let btn = egui::Button::new(RichText::new(label).color(p.danger).size(12.5))
        .fill(p.control_bg)
        .stroke(Stroke::new(1.0_f32, with_alpha_f(p.danger, 0.35)))
        .corner_radius(CornerRadius::same(4))
        .min_size(Vec2::new(78.0, 28.0));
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
                        egui::Button::new(RichText::new(label).color(fg).size(12.0))
                            .fill(bg)
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(4))
                            .min_size(Vec2::new(50.0, 24.0)),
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

/// WinUI 3 NavigationView item with crisp Fluent vector icon and 3x16 left accent indicator pill.
pub fn nav_item(
    ui: &mut egui::Ui,
    label: &str,
    icon: IconGlyph,
    selected: bool,
    p: &FluentPalette,
) -> egui::Response {
    let desired = Vec2::new(ui.available_width(), 36.0);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());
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
        ui.painter().rect_filled(rect, CornerRadius::same(5), bg);
        if selected {
            let pill = Rect::from_min_size(
                Pos2::new(rect.left() + 2.0, rect.center().y - 8.0),
                Vec2::new(3.0, 16.0),
            );
            ui.painter()
                .rect_filled(pill, CornerRadius::same(2), p.accent);
        }
        let icon_color = if selected { p.accent } else { p.text_secondary };
        let text_color = p.text_primary;
        icon.paint(
            ui.painter(),
            Pos2::new(rect.left() + 20.0, rect.center().y),
            Align2::CENTER_CENTER,
            14.5,
            icon_color,
        );
        ui.painter().text(
            Pos2::new(rect.left() + 38.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(13.0),
            text_color,
        );
    }
    response
}
