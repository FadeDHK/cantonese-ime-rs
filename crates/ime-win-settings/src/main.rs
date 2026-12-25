#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(target_os = "windows")]
mod model;
#[cfg(target_os = "windows")]
mod theme;

#[cfg(not(target_os = "windows"))]
fn main() {}

#[cfg(target_os = "windows")]
fn main() -> eframe::Result<()> {
    win_settings::run()
}

#[cfg(target_os = "windows")]
mod win_settings {
use super::{model, theme};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Pos2, Rect,
    RichText, Sense, Stroke, StrokeKind, TextureHandle, Vec2,
};
use ime_core::AppOption;
use model::{resolve_app_display_name, PreviewBackdrop, Section, SettingsModel};
use theme::{
    apply_win11_titlebar, candidate_density_metrics, candidate_theme_tokens, danger_button,
    fluent_card, group_label, icon_button, icons, keycap_chip, kpi_card, load_windows_cjk_fonts,
    nav_item, page_header, paint_top_highlight, primary_button, render_toast,
    rounded_vertical_gradient_shape, search_box, secondary_button, segmented_control,
    setting_row_with_desc, status_pill, subtle_divider, theme_swatch_card, toggle_switch,
    CandidateDensity, CandidateThemeTokens, FluentPalette, ToastKind, CANDIDATE_THEMES,
};

const APP_ICON_PNG: &[u8] = include_bytes!("../../../assets/icon.png");

const PREVIEW_TRAD: &[(&str, &str, &str); 3] = &[
    ("1", "唔該", "m goi"),
    ("2", "唔係", "m hai"),
    ("3", "唔好", "m hou"),
];
const PREVIEW_SIMP: &[(&str, &str, &str); 3] = &[
    ("1", "唔该", "m goi"),
    ("2", "唔系", "m hai"),
    ("3", "唔好", "m hou"),
];

pub fn run() -> eframe::Result<()> {
    let _instance_mutex = {
        use windows::core::{w, PCWSTR};
        use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
        use windows::Win32::System::Threading::CreateMutexW;
        use windows::Win32::UI::WindowsAndMessaging::{
            FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE,
        };
        let mutex = unsafe { CreateMutexW(None, false, w!("Local\\JyutIME_Settings_Mutex")) };
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            unsafe {
                if let Ok(hwnd) = FindWindowW(PCWSTR::null(), w!("JyutIME 設定")) {
                    if !hwnd.0.is_null() {
                        let _ = ShowWindow(hwnd, SW_RESTORE);
                        let _ = SetForegroundWindow(hwnd);
                    }
                }
            }
            return Ok(());
        }
        mutex
    };

    let (icon_data, sidebar_rgba) = load_app_icons();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("JyutIME 設定")
        .with_inner_size([892.0, 648.0])
        .with_min_inner_size([760.0, 540.0]);
    if let Some(icon) = icon_data {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "JyutIME 設定",
        options,
        Box::new(move |cc| {
            load_windows_cjk_fonts(&cc.egui_ctx);
            let palette = FluentPalette::detect();
            palette.apply_to_egui(&cc.egui_ctx);
            apply_win11_titlebar(palette.is_dark, palette.sidebar_bg, palette.text_primary);
            Ok(Box::new(JyutSettingsApp::new(cc, palette, sidebar_rgba)))
        }),
    )
}

fn load_app_icons() -> (Option<egui::IconData>, Option<egui::ColorImage>) {
    let Ok(img) = image::load_from_memory(APP_ICON_PNG) else {
        return (None, None);
    };
    let s96 = img
        .resize_exact(96, 96, image::imageops::FilterType::Lanczos3)
        .to_rgba8();
    let sidebar = egui::ColorImage::from_rgba_unmultiplied([96, 96], s96.as_raw());
    let s64 = image::imageops::resize(&s96, 64, 64, image::imageops::FilterType::Triangle);
    let win_icon = egui::IconData {
        rgba: s64.into_raw(),
        width: 64,
        height: 64,
    };
    (Some(win_icon), Some(sidebar))
}

struct JyutSettingsApp {
    vm: SettingsModel,
    p: FluentPalette,
    icon_tex: Option<TextureHandle>,
    applied_titlebar: bool,
    was_focused: bool,
    last_theme_check: std::time::Instant,
    preview_selected_idx: usize,
}

impl JyutSettingsApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        p: FluentPalette,
        sidebar_rgba: Option<egui::ColorImage>,
    ) -> Self {
        let icon_tex = sidebar_rgba.map(|color_img| {
            cc.egui_ctx
                .load_texture("jyutime_icon", color_img, egui::TextureOptions::LINEAR)
        });
        Self {
            vm: SettingsModel::new(),
            p,
            icon_tex,
            applied_titlebar: false,
            was_focused: true,
            last_theme_check: std::time::Instant::now(),
            preview_selected_idx: 0,
        }
    }

    fn render_sidebar(&mut self, ctx: &egui::Context) {
        let p = self.p;
        egui::SidePanel::left("sidebar")
            .resizable(false)
            .exact_width(212.0)
            .frame(
                Frame::new()
                    .fill(p.sidebar_bg)
                    .stroke(Stroke::new(1.0_f32, p.divider))
                    .inner_margin(Margin::symmetric(12, 16)),
            )
            .show(ctx, |ui| {
                // Brand header: icon + title + version badge
                ui.horizontal(|ui| {
                    if let Some(ref tex) = self.icon_tex {
                        ui.add(
                            egui::Image::new(tex)
                                .fit_to_exact_size(Vec2::new(40.0, 40.0))
                                .corner_radius(CornerRadius::same(9)),
                        );
                    }
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.label(
                                RichText::new("JyutIME")
                                    .size(16.0)
                                    .strong()
                                    .color(p.text_primary),
                            );
                            status_pill(
                                ui,
                                &format!("v{}", env!("CARGO_PKG_VERSION")),
                                p.accent,
                                p.accent.gamma_multiply(if p.is_dark { 0.16 } else { 0.12 }),
                                None,
                            );
                        });
                        // Compact live cloud sync status pill
                        let (sync_lbl, sync_fg, sync_dot) = if self.vm.is_busy {
                            ("背景處理中", p.accent, p.accent)
                        } else if self.vm.gdrive_status.connected {
                            ("雲端已連線", p.success, p.success)
                        } else {
                            ("僅本機儲存", p.text_secondary, p.text_secondary)
                        };
                        status_pill(
                            ui,
                            sync_lbl,
                            sync_fg,
                            if p.is_dark {
                                Color32::from_rgb(0x25, 0x25, 0x25)
                            } else {
                                Color32::from_rgb(0xE4, 0xE4, 0xE4)
                            },
                            Some(sync_dot),
                        );
                    });
                });

                ui.add_space(18.0);

                // 6 Navigation items
                for &section in Section::ALL {
                    if nav_item(
                        ui,
                        section.label(),
                        section.icon(),
                        self.vm.selected == section,
                        &p,
                    )
                    .clicked()
                    {
                        self.vm.selected = section;
                    }
                    ui.add_space(2.0);
                }

                // Anchored footer
                let has_update = self.vm.update_info.as_ref().is_some_and(|i| i.has_update);
                let footer_h = if has_update { 126.0 } else { 96.0 };
                let remaining = ui.available_height() - footer_h;
                if remaining > 0.0 {
                    ui.add_space(remaining);
                }
                subtle_divider(ui, &p);
                ui.add_space(8.0);

                let (phrases, bigrams) = self.vm.userdb_stats();
                let custom_count = self.vm.custom_words.active_count();
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("詞庫 {} · 自訂 {}", phrases + bigrams, custom_count))
                            .size(11.0)
                            .color(p.text_secondary),
                    );
                });
                ui.add_space(6.0);

                let half_w = (ui.available_width() - 6.0) * 0.5;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if sidebar_action_btn(ui, icons::REFRESH, "重新部署", half_w, &p, true)
                        .clicked()
                    {
                        self.vm.redeploy_now();
                    }
                    if sidebar_action_btn(
                        ui,
                        icons::UPDATE,
                        "檢查更新",
                        half_w,
                        &p,
                        !self.vm.is_busy,
                    )
                    .clicked()
                    {
                        self.vm.check_for_updates();
                    }
                });

                if let Some(ref info) = self.vm.update_info {
                    if info.has_update {
                        ui.add_space(6.0);
                        if primary_button(
                            ui,
                            &format!("下載 v{}", info.latest_version),
                            &p,
                            true,
                        )
                        .clicked()
                        {
                            SettingsModel::open_url(&info.release_url);
                        }
                    }
                }
            });
    }

    // ─── Page 1: 外觀與主題 ────────────────────────────────────────────────
    fn render_appearance_tab(&mut self, ui: &mut egui::Ui) {
        let p = self.p;
        egui::ScrollArea::vertical().show(ui, |ui| {
            page_header(
                ui,
                "外觀與主題",
                "即時預覽並自訂 Windows 11 候選視窗的配色、材質與排版密度。",
                &p,
                |ui| {
                    if secondary_button(ui, "開啟系統色彩設定", &p, true).clicked() {
                        SettingsModel::open_windows_color_settings();
                    }
                },
            );

            // Live Interactive Candidate Preview Studio
            fluent_card(ui, &p, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.label(icons::LIGHTBULB.rich_text(13.0, p.accent));
                    ui.label(
                        RichText::new("即時候選視窗預覽")
                            .size(12.5)
                            .strong()
                            .color(p.text_primary),
                    );
                    let density_lbl = if self.vm.config.candidate_density == "compact" {
                        "緊湊"
                    } else {
                        "舒適"
                    };
                    let layout_lbl = if self.vm.config.candidate_layout == "vertical" {
                        "直排"
                    } else {
                        "橫排"
                    };
                    ui.label(
                        RichText::new(format!(
                            "· {} pt · {layout_lbl} · {density_lbl}",
                            self.vm.config.font_size
                        ))
                        .size(11.5)
                        .color(p.text_secondary),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        segmented_control(
                            ui,
                            &mut self.vm.preview_backdrop,
                            &[
                                (PreviewBackdrop::Wallpaper, "彩色桌布"),
                                (PreviewBackdrop::Light, "淺色桌面"),
                                (PreviewBackdrop::Dark, "深色桌面"),
                            ],
                            &p,
                        );
                    });
                });
                ui.add_space(10.0);
                self.render_preview_studio(ui);
                ui.add_space(4.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("提示：點擊預覽中的候選詞可切換選取焦點，配色與候選視窗 100% 同步。")
                            .size(11.0)
                            .color(p.text_secondary),
                    );
                });
            });

            ui.add_space(12.0);
            group_label(ui, "候選視窗主題", &p);

            // 5 Theme Swatch Cards in a clean horizontal row
            let gap = 8.0;
            let card_w = ((ui.available_width() - gap * 4.0) / 5.0).max(96.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for &(id, label) in CANDIDATE_THEMES {
                    let is_sel = self.vm.config.candidate_theme == id;
                    if theme_swatch_card(ui, id, label, is_sel, card_w, &p).clicked() && !is_sel {
                        self.vm.config.candidate_theme = id.to_string();
                        self.vm.save_config();
                    }
                }
            });

            ui.add_space(14.0);
            group_label(ui, "排版與材質", &p);

            fluent_card(ui, &p, |ui| {
                let mut changed = false;

                setting_row_with_desc(
                    ui,
                    if self.vm.config.candidate_layout == "vertical" {
                        icons::LIST_VERT
                    } else {
                        icons::HORIZONTAL
                    },
                    "候選視窗排列",
                    "選擇橫向緊湊列或直向 WinUI 3 清單檢視",
                    &p,
                    |ui| {
                        let mut is_vert = self.vm.config.candidate_layout == "vertical";
                        if segmented_control(
                            ui,
                            &mut is_vert,
                            &[(false, "橫排"), (true, "直排")],
                            &p,
                        ) {
                            self.vm.config.candidate_layout = if is_vert {
                                "vertical".to_string()
                            } else {
                                "horizontal".to_string()
                            };
                            changed = true;
                        }
                    },
                );

                subtle_divider(ui, &p);

                setting_row_with_desc(
                    ui,
                    icons::WALLPAPER,
                    "候選視窗材質",
                    "Acrylic 半透明磨砂質感需搭配 Windows 系統透明效果",
                    &p,
                    |ui| {
                        let mut is_acrylic = self.vm.config.win_backdrop_acrylic;
                        if segmented_control(
                            ui,
                            &mut is_acrylic,
                            &[(false, "純實色"), (true, "半透明 Acrylic")],
                            &p,
                        ) {
                            self.vm.config.win_backdrop_acrylic = is_acrylic;
                            changed = true;
                        }
                    },
                );

                if self.vm.config.win_backdrop_acrylic && !p.transparency_enabled {
                    ui.add_space(4.0);
                    Frame::new()
                        .fill(p.warning.gamma_multiply(if p.is_dark { 0.12 } else { 0.10 }))
                        .stroke(Stroke::new(1.0_f32, p.warning.gamma_multiply(0.32)))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(10, 7))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(icons::WARNING.rich_text(13.0, p.warning));
                                ui.label(
                                    RichText::new(
                                        "Windows 系統「透明效果」目前關閉：候選窗將改用半透明後備底色。",
                                    )
                                    .size(11.5)
                                    .color(p.text_primary),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if secondary_button(ui, "前往開啟", &p, true).clicked() {
                                        SettingsModel::open_windows_color_settings();
                                    }
                                });
                            });
                        });
                }

                subtle_divider(ui, &p);

                setting_row_with_desc(
                    ui,
                    icons::SETTINGS,
                    "顯示密度",
                    "調整候選詞內距、行高與圓角比例",
                    &p,
                    |ui| {
                        let mut is_compact = self.vm.config.candidate_density == "compact";
                        if segmented_control(
                            ui,
                            &mut is_compact,
                            &[(false, "舒適"), (true, "緊湊")],
                            &p,
                        ) {
                            self.vm.config.candidate_density = if is_compact {
                                "compact".to_string()
                            } else {
                                "comfortable".to_string()
                            };
                            changed = true;
                        }
                    },
                );

                subtle_divider(ui, &p);

                setting_row_with_desc(
                    ui,
                    icons::FONT_SIZE,
                    "候選字體大小",
                    "支援 13 pt 至 24 pt，隨螢幕 DPI 自動縮放",
                    &p,
                    |ui| {
                        ui.label(
                            RichText::new(format!("{} pt", self.vm.config.font_size))
                                .size(12.0)
                                .strong()
                                .color(p.accent)
                                .monospace(),
                        );
                        let mut fs_f = self.vm.config.font_size as f32;
                        let slider = egui::Slider::new(&mut fs_f, 13.0..=24.0)
                            .step_by(1.0)
                            .show_value(false);
                        if ui.add_sized([190.0, 20.0], slider).changed() {
                            self.vm.config.font_size = fs_f.round().clamp(13.0, 24.0) as u16;
                            changed = true;
                        }
                    },
                );

                subtle_divider(ui, &p);

                setting_row_with_desc(
                    ui,
                    icons::APPS,
                    "每頁候選詞數量",
                    "控制單頁顯示的候選詞上限",
                    &p,
                    |ui| {
                        let mut ps = self.vm.config.page_size.clamp(5, 8);
                        if segmented_control(
                            ui,
                            &mut ps,
                            &[(5, "5 個"), (6, "6 個"), (7, "7 個"), (8, "8 個")],
                            &p,
                        ) {
                            self.vm.config.page_size = ps;
                            changed = true;
                        }
                    },
                );

                subtle_divider(ui, &p);

                setting_row_with_desc(
                    ui,
                    icons::TRANSLATE,
                    "顯示粵拼讀音提示",
                    "於候選詞旁以柔和色彩顯示對應粵語拼音",
                    &p,
                    |ui| {
                        if toggle_switch(ui, &mut self.vm.config.show_jyutping_hint, &p).changed() {
                            changed = true;
                        }
                    },
                );

                if changed {
                    self.vm.save_config();
                }
            });

            ui.add_space(12.0);
        });
    }

    fn render_preview_studio(&mut self, ui: &mut egui::Ui) {
        let p = self.p;
        let is_dark_stage = match self.vm.preview_backdrop {
            PreviewBackdrop::Dark => true,
            PreviewBackdrop::Light => false,
            PreviewBackdrop::Wallpaper => p.is_dark,
        };
        let tok = candidate_theme_tokens(&self.vm.config.candidate_theme, p.is_dark, p.accent);
        let den = candidate_density_metrics(&self.vm.config.candidate_density);
        let is_vert = self.vm.config.candidate_layout == "vertical";
        let is_acrylic = self.vm.config.win_backdrop_acrylic;
        let show_jp = self.vm.config.show_jyutping_hint;
        let font_size = self.vm.config.font_size as f32;
        let items = if self.vm.config.simplified_chinese {
            PREVIEW_SIMP
        } else {
            PREVIEW_TRAD
        };

        let bg_shape = ui.painter().add(egui::Shape::Noop);
        let stage = Frame::new()
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::new(1.0_f32, p.divider))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(24, 18))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.vertical_centered(|ui| {
                    self.render_candidate_popup_mock(
                        ui,
                        &tok,
                        &den,
                        items,
                        is_vert,
                        is_acrylic,
                        show_jp,
                        font_size,
                    );
                });
            });

        // Paint desktop backdrop behind popup
        let r = stage.response.rect;
        let painter = ui.painter().with_clip_rect(r);
        let shapes = match self.vm.preview_backdrop {
            PreviewBackdrop::Dark => vec![
                egui::Shape::rect_filled(r, CornerRadius::same(8), Color32::from_rgb(0x16, 0x19, 0x20)),
                egui::Shape::circle_filled(
                    Pos2::new(r.left() + r.width() * 0.25, r.center().y),
                    r.height() * 0.9,
                    Color32::from_rgba_unmultiplied(0x2D, 0x37, 0x48, 70),
                ),
            ],
            PreviewBackdrop::Light => vec![
                egui::Shape::rect_filled(r, CornerRadius::same(8), Color32::from_rgb(0xEA, 0xEE, 0xF5)),
                egui::Shape::circle_filled(
                    Pos2::new(r.right() - r.width() * 0.22, r.center().y),
                    r.height() * 0.95,
                    Color32::from_rgba_unmultiplied(0xCB, 0xD5, 0xE1, 90),
                ),
            ],
            PreviewBackdrop::Wallpaper => vec![
                egui::Shape::rect_filled(
                    r,
                    CornerRadius::same(8),
                    if is_dark_stage {
                        Color32::from_rgb(0x1A, 0x1F, 0x2E)
                    } else {
                        Color32::from_rgb(0xDD, 0xE8, 0xF8)
                    },
                ),
                egui::Shape::circle_filled(
                    Pos2::new(r.left() + r.width() * 0.20, r.top() + r.height() * 0.35),
                    r.height() * 0.85,
                    Color32::from_rgba_unmultiplied(
                        tok.accent.r(),
                        tok.accent.g(),
                        tok.accent.b(),
                        if is_dark_stage { 135 } else { 115 },
                    ),
                ),
                egui::Shape::circle_filled(
                    Pos2::new(r.left() + r.width() * 0.56, r.bottom() - r.height() * 0.12),
                    r.height() * 0.92,
                    Color32::from_rgba_unmultiplied(
                        0x8B,
                        0x5C,
                        0xF6,
                        if is_dark_stage { 125 } else { 105 },
                    ),
                ),
                egui::Shape::circle_filled(
                    Pos2::new(r.right() - r.width() * 0.16, r.top() + r.height() * 0.30),
                    r.height() * 0.80,
                    Color32::from_rgba_unmultiplied(
                        0x14,
                        0xB8,
                        0xA6,
                        if is_dark_stage { 115 } else { 95 },
                    ),
                ),
            ],
        };
        painter.set(bg_shape, egui::Shape::Vec(shapes));
    }

    #[allow(clippy::too_many_arguments)]
    fn render_candidate_popup_mock(
        &mut self,
        ui: &mut egui::Ui,
        tok: &CandidateThemeTokens,
        den: &CandidateDensity,
        items: &[(&str, &str, &str); 3],
        is_vert: bool,
        is_acrylic: bool,
        show_jp: bool,
        font_size: f32,
    ) {
        let lbl_size = (font_size - 3.5).max(10.0);
        let pre_size = (font_size - 1.5).max(11.5);
        let bg_alpha = if is_acrylic {
            if self.p.transparency_enabled {
                tok.alpha_acrylic_blur
            } else {
                tok.alpha_acrylic_fallback
            }
        } else {
            tok.alpha_solid
        };
        let top_c = mul_alpha(tok.bg_top, bg_alpha);
        let bot_c = mul_alpha(tok.bg_bot, bg_alpha);
        let border_c = if is_acrylic {
            tok.border_acrylic
        } else {
            tok.border_solid
        };
        let rim_c = if is_acrylic {
            tok.rim_acrylic
        } else {
            tok.rim_solid
        };
        let popup_r = den.popup_radius as u8;
        let bg_slot = ui.painter().add(egui::Shape::Noop);
        let resp = Frame::new()
            .fill(Color32::TRANSPARENT)
            .corner_radius(CornerRadius::same(popup_r))
            .inner_margin(Margin::symmetric(den.pad_x as i8, den.pad_y as i8))
            .show(ui, |ui| {
                if is_vert {
                    ui.set_min_width(248.0);
                    ui.set_max_width(290.0);
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    // Preedit Header Bar
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let bar_h = (pre_size + 4.0) * den.vert_bar_ratio + 4.0;
                        let (brect, _) =
                            ui.allocate_exact_size(Vec2::new(den.accent_bar_w, bar_h), Sense::hover());
                        ui.painter().rect_filled(
                            brect,
                            CornerRadius::same(2),
                            tok.accent,
                        );
                        ui.label(
                            RichText::new("m goi")
                                .size(pre_size)
                                .strong()
                                .color(tok.text),
                        );
                        // Caret bar
                        let (crect, _) =
                            ui.allocate_exact_size(Vec2::new(1.5, pre_size + 2.0), Sense::hover());
                        ui.painter().rect_filled(crect, CornerRadius::ZERO, tok.accent);

                        // Right-aligned micro status chips
                        let chips_simp = self.vm.config.simplified_chinese;
                        let chips_half = !self.vm.config.full_width_punct;
                        if chips_simp || chips_half {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = den.chip_gap;
                                if chips_half {
                                    draw_micro_chip(ui, "半", tok, den);
                                }
                                if chips_simp {
                                    draw_micro_chip(ui, "簡", tok, den);
                                }
                            });
                        }
                    });

                    // Hairline divider
                    let dw = ui.available_width().max(120.0);
                    let (drect, _) = ui.allocate_exact_size(Vec2::new(dw, 1.0), Sense::hover());
                    ui.painter().line_segment(
                        [Pos2::new(drect.left(), drect.center().y), Pos2::new(drect.right(), drect.center().y)],
                        Stroke::new(1.0_f32, tok.divider),
                    );

                    // Candidate Items
                    if is_vert {
                        ui.spacing_mut().item_spacing.y = den.row_gap_v;
                        for (idx, &(num, word, jp)) in items.iter().enumerate() {
                            let selected = idx == self.preview_selected_idx;
                            let row_h = font_size + den.row_h_add;
                            let (rrect, rresp) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width().max(220.0), row_h),
                                Sense::click(),
                            );
                            if rresp.clicked() {
                                self.preview_selected_idx = idx;
                            }
                            let pr = CornerRadius::same(den.pill_radius as u8);
                            if selected {
                                ui.painter().rect_filled(rrect, pr, tok.vsel);
                                let bar_h = rrect.height() * den.vert_bar_ratio;
                                let bar = Rect::from_min_size(
                                    Pos2::new(rrect.left() + 3.0, rrect.center().y - bar_h * 0.5),
                                    Vec2::new(den.accent_bar_w, bar_h),
                                );
                                ui.painter().rect_filled(bar, CornerRadius::same(2), tok.accent);
                            } else if rresp.hovered() {
                                ui.painter().rect(
                                    rrect,
                                    pr,
                                    tok.hover,
                                    Stroke::new(1.0_f32, tok.hover_border),
                                    StrokeKind::Inside,
                                );
                            }
                            let x_num = rrect.left() + den.pill_px + 4.0;
                            ui.painter().text(
                                Pos2::new(x_num, rrect.center().y),
                                Align2::LEFT_CENTER,
                                num,
                                FontId::proportional(lbl_size),
                                if selected { tok.accent } else { tok.muted },
                            );
                            ui.painter().text(
                                Pos2::new(x_num + 12.0 + den.lbl_txt_gap_v, rrect.center().y),
                                Align2::LEFT_CENTER,
                                word,
                                FontId::proportional(font_size),
                                tok.text,
                            );
                            if show_jp {
                                ui.painter().text(
                                    Pos2::new(rrect.right() - den.pill_px, rrect.center().y),
                                    Align2::RIGHT_CENTER,
                                    jp,
                                    FontId::proportional(lbl_size),
                                    tok.comment,
                                );
                            }
                        }

                        // Vertical footer pagination with hairline separator
                        ui.add_space(2.0);
                        let (fsep, _) =
                            ui.allocate_exact_size(Vec2::new(ui.available_width().max(120.0), 1.0), Sense::hover());
                        ui.painter().line_segment(
                            [Pos2::new(fsep.left(), fsep.center().y), Pos2::new(fsep.right(), fsep.center().y)],
                            Stroke::new(1.0_f32, tok.divider),
                        );
                        ui.horizontal(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                ui.label(RichText::new("›").size(lbl_size + 1.0).color(tok.muted));
                                ui.label(
                                    RichText::new("1 / 3")
                                        .size(lbl_size)
                                        .color(tok.muted)
                                        .monospace(),
                                );
                                ui.label(RichText::new("‹").size(lbl_size + 1.0).color(tok.muted));
                            });
                        });
                    } else {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = den.pill_gap;
                            for (idx, &(num, word, jp)) in items.iter().enumerate() {
                                let selected = idx == self.preview_selected_idx;
                                let pill_r = CornerRadius::same(den.pill_radius as u8);
                                let bg_slot_p = ui.painter().add(egui::Shape::Noop);
                                let p_resp = Frame::new()
                                    .fill(Color32::TRANSPARENT)
                                    .corner_radius(pill_r)
                                    .inner_margin(Margin::symmetric(den.pill_px as i8, 4))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = den.lbl_txt_gap_h;
                                            let num_fg = if selected { tok.hsel_muted } else { tok.muted };
                                            let txt_fg = if selected { tok.hsel_fg } else { tok.text };
                                            let cmt_fg = if selected { tok.hsel_muted } else { tok.comment };
                                            ui.label(RichText::new(num).size(lbl_size).strong().color(num_fg));
                                            ui.label(RichText::new(word).size(font_size).color(txt_fg));
                                            if show_jp {
                                                ui.add_space((den.cmt_gap_h - den.lbl_txt_gap_h).max(0.0));
                                                ui.label(RichText::new(jp).size(lbl_size).color(cmt_fg));
                                            }
                                        });
                                    });
                                let pr = p_resp.response.rect;
                                let hovered = ui.rect_contains_pointer(pr);
                                if p_resp.response.interact(Sense::click()).clicked() {
                                    self.preview_selected_idx = idx;
                                }
                                if selected {
                                    let sheen = Color32::from_rgba_unmultiplied(
                                        255,
                                        255,
                                        255,
                                        (tok.sheen_alpha * 255.0).round() as u8,
                                    );
                                    ui.painter().set(
                                        bg_slot_p,
                                        egui::Shape::Vec(vec![
                                            egui::Shape::rect_filled(pr, pill_r, tok.accent),
                                            egui::Shape::line_segment(
                                                [Pos2::new(pr.left() + 5.0, pr.top() + 0.75), Pos2::new(pr.right() - 5.0, pr.top() + 0.75)],
                                                Stroke::new(1.0_f32, sheen),
                                            ),
                                        ]),
                                    );
                                } else if hovered {
                                    ui.painter().set(
                                        bg_slot_p,
                                        egui::Shape::rect_stroke(
                                            pr,
                                            pill_r,
                                            Stroke::new(1.0_f32, tok.hover_border),
                                            StrokeKind::Inside,
                                        ),
                                    );
                                }
                            }
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("‹ 1/3 ›")
                                    .size(lbl_size)
                                    .color(tok.muted)
                                    .monospace(),
                            );
                        });
                    }
                });
            });

        // Paint rounded vertical linear gradient + outer border + 1px inner specular rim behind popup
        let r = resp.response.rect;
        let cp = ui.painter().with_clip_rect(r);
        cp.set(
            bg_slot,
            egui::Shape::Vec(vec![
                rounded_vertical_gradient_shape(r, den.popup_radius, top_c, bot_c),
                egui::Shape::rect_stroke(
                    r,
                    CornerRadius::same(popup_r),
                    Stroke::new(1.0_f32, border_c),
                    StrokeKind::Inside,
                ),
                egui::Shape::rect_stroke(
                    r.shrink(1.0),
                    CornerRadius::same(popup_r.saturating_sub(1)),
                    Stroke::new(1.0_f32, rim_c),
                    StrokeKind::Inside,
                ),
            ]),
        );
    }

    // ─── Page 2: 輸入與智能 ────────────────────────────────────────────────
    fn render_typing_tab(&mut self, ui: &mut egui::Ui) {
        let p = self.p;
        egui::ScrollArea::vertical().show(ui, |ui| {
            page_header(
                ui,
                "輸入與智能",
                "設定中英切換手感、標點繁簡規則、粵語口語引擎與即時試打。",
                &p,
                |_| {},
            );

            group_label(ui, "中英切換與標點", &p);
            fluent_card(ui, &p, |ui| {
                let mut changed = false;
                setting_row_with_desc(
                    ui,
                    icons::TYPING,
                    "單按 Shift 切換中文／英文",
                    "採用短按偵測避免組合鍵誤觸",
                    &p,
                    |ui| {
                        changed |= toggle_switch(ui, &mut self.vm.config.shift_switch, &p).changed();
                    },
                );
                subtle_divider(ui, &p);
                setting_row_with_desc(
                    ui,
                    icons::TYPING,
                    "短按 CapsLock 切換中文／英文",
                    "不干擾長按鎖定大寫字母",
                    &p,
                    |ui| {
                        changed |= toggle_switch(ui, &mut self.vm.config.caps_lock_switch, &p).changed();
                    },
                );
                subtle_divider(ui, &p);
                setting_row_with_desc(
                    ui,
                    icons::INFO,
                    "中文全形標點",
                    "關閉後改用半形標點，亦可用 Ctrl + . 即時切換",
                    &p,
                    |ui| {
                        changed |= toggle_switch(ui, &mut self.vm.config.full_width_punct, &p).changed();
                    },
                );
                subtle_divider(ui, &p);
                setting_row_with_desc(
                    ui,
                    icons::TRANSLATE,
                    "簡體中文輸出",
                    "一鍵切換繁體／簡體輸出，快捷鍵 Ctrl + Shift + F",
                    &p,
                    |ui| {
                        changed |= toggle_switch(ui, &mut self.vm.config.simplified_chinese, &p).changed();
                    },
                );
                if changed {
                    self.vm.save_config();
                }
            });

            ui.add_space(12.0);
            group_label(ui, "粵語智能引擎", &p);
            fluent_card(ui, &p, |ui| {
                let mut changed = false;
                setting_row_with_desc(
                    ui,
                    icons::GLOBE,
                    "港式口語與香港異體字",
                    "優先呈現香港慣用詞彙與正體字形（如「唔該」、「喺」）",
                    &p,
                    |ui| {
                        changed |= toggle_switch(ui, &mut self.vm.config.hk_variants_enabled, &p).changed();
                    },
                );
                subtle_divider(ui, &p);
                setting_row_with_desc(
                    ui,
                    icons::LIGHTBULB,
                    "個人化語境聯想",
                    "上字後根據個人 Bigram 習慣推薦下一詞",
                    &p,
                    |ui| {
                        changed |= toggle_switch(ui, &mut self.vm.config.prediction_enabled, &p).changed();
                    },
                );
                subtle_divider(ui, &p);
                setting_row_with_desc(
                    ui,
                    icons::EMOJI,
                    "Emoji 聯想建議",
                    "輸入相關粵語詞彙時顯示對應 Emoji 候選",
                    &p,
                    |ui| {
                        changed |= toggle_switch(ui, &mut self.vm.config.emoji_enabled, &p).changed();
                    },
                );
                subtle_divider(ui, &p);
                setting_row_with_desc(
                    ui,
                    icons::HISTORY,
                    "英文自動空格／智能標點逾時",
                    "混合輸入英文單詞後保留自動空格的有效秒數",
                    &p,
                    |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            if secondary_button(
                                ui,
                                "＋",
                                &p,
                                self.vm.config.auto_space_ttl_secs < 30,
                            )
                            .clicked()
                            {
                                self.vm.config.auto_space_ttl_secs =
                                    (self.vm.config.auto_space_ttl_secs + 1).min(30);
                                changed = true;
                            }
                            status_pill(
                                ui,
                                &format!("{} 秒", self.vm.config.auto_space_ttl_secs),
                                p.text_primary,
                                p.subtle_bg,
                                None,
                            );
                            if secondary_button(
                                ui,
                                "－",
                                &p,
                                self.vm.config.auto_space_ttl_secs > 3,
                            )
                            .clicked()
                            {
                                self.vm.config.auto_space_ttl_secs =
                                    (self.vm.config.auto_space_ttl_secs - 1).max(3);
                                changed = true;
                            }
                        });
                    },
                );
                if changed {
                    self.vm.save_config();
                }
            });

            ui.add_space(12.0);
            group_label(ui, "快捷鍵與指令速查卡", &p);
            fluent_card(ui, &p, |ui| {
                let shortcuts = [
                    ("Shift", "切換中文／英文模式"),
                    ("Ctrl + .", "切換全形／半形標點"),
                    ("Ctrl + Shift + F", "切換繁體／簡體輸出"),
                    ("Ctrl + Del", "忘記錯誤的個人自學詞"),
                    ("'", "手動分隔音節（例：si'on）"),
                    ("/rq", "插入今日日期"),
                    ("/sj", "插入現在時間"),
                    ("/fh", "展開常用符號選單"),
                    ("=算式", "即時計算機（例：=100+20）"),
                    ("Shift + Tab", "往回切換候選詞分組"),
                ];
                let col_w = (ui.available_width() - 18.0) * 0.5;
                for pair in shortcuts.chunks(2) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 18.0;
                        for &(key, desc) in pair {
                            ui.allocate_ui_with_layout(
                                Vec2::new(col_w, 26.0),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    keycap_chip(ui, key, &p);
                                    ui.add_space(4.0);
                                    ui.label(RichText::new(desc).size(12.0).color(p.text_secondary));
                                },
                            );
                        }
                    });
                    ui.add_space(2.0);
                }
            });

            ui.add_space(12.0);
            group_label(ui, "即時打字測試沙盒", &p);
            fluent_card(ui, &p, |ui| {
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut self.vm.sandbox_text)
                        .hint_text("點擊此處切換 JyutIME 即可直接試打（例如 ngoseungheuisikfaan、=100+20）…")
                        .desired_width(ui.available_width()),
                );
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                    ui.label(RichText::new("推薦試打：").size(11.5).color(p.text_secondary));
                    for &(sample, hint) in &[
                        ("checkhaa", "中英夾雜：check 下"),
                        ("ngoseungheuisikfaan", "長句：我想去食飯"),
                        ("mgs", "簡拼：唔該晒"),
                        ("3.14", "智慧小數點"),
                        ("=100+20", "即時算式"),
                        ("/rq", "今日日期"),
                    ] {
                        let resp = ui
                            .add(
                                egui::Button::new(
                                    RichText::new(sample).size(11.5).monospace().color(p.accent),
                                )
                                .fill(p.accent.gamma_multiply(if p.is_dark { 0.14 } else { 0.10 }))
                                .stroke(Stroke::new(1.0_f32, p.accent.gamma_multiply(0.28)))
                                .corner_radius(CornerRadius::same(12)),
                            )
                            .on_hover_text(format!("{hint}（點擊複製並聚焦輸入框）"));
                        if resp.clicked() {
                            ui.ctx().copy_text(sample.to_string());
                            edit.request_focus();
                            self.vm.push_toast(
                                format!("已複製「{sample}」（{hint}），可直接鍵入或貼上試打"),
                                ToastKind::Info,
                            );
                        }
                    }
                });
            });

            ui.add_space(12.0);
        });
    }

    // ─── Page 3: 雲端同步 ──────────────────────────────────────────────────
    fn render_sync_tab(&mut self, ui: &mut egui::Ui) {
        let p = self.p;
        egui::ScrollArea::vertical().show(ui, |ui| {
            page_header(
                ui,
                "雲端同步",
                "透過 Google Drive 專用隱藏空間或本機資料夾，跨裝置安全同步詞庫與偏好。",
                &p,
                |ui| {
                    if primary_button(ui, "立即同步", &p, !self.vm.is_busy).clicked() {
                        self.vm.sync_now();
                    }
                },
            );

            // Account Hero Card
            let resp = p.elevated_card_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (av_rect, _) = ui.allocate_exact_size(Vec2::new(46.0, 46.0), Sense::hover());
                    let av_tint = if self.vm.gdrive_status.connected {
                        p.success
                    } else {
                        p.accent
                    };
                    ui.painter().rect_filled(
                        av_rect,
                        CornerRadius::same(10),
                        av_tint.gamma_multiply(if p.is_dark { 0.18 } else { 0.12 }),
                    );
                    icons::SYNC.paint(ui.painter(), av_rect.center(), Align2::CENTER_CENTER, 20.0, av_tint);
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.horizontal(|ui| {
                            if self.vm.gdrive_status.connected {
                                let email = self
                                    .vm
                                    .gdrive_status
                                    .email
                                    .as_deref()
                                    .unwrap_or("Google 帳號");
                                ui.label(RichText::new(email).size(15.0).strong());
                                status_pill(
                                    ui,
                                    "已連線",
                                    p.success,
                                    p.success.gamma_multiply(if p.is_dark { 0.16 } else { 0.12 }),
                                    Some(p.success),
                                );
                            } else {
                                ui.label(RichText::new("Google Drive").size(15.0).strong());
                                status_pill(
                                    ui,
                                    "未登入",
                                    p.text_secondary,
                                    p.subtle_bg,
                                    Some(p.text_secondary),
                                );
                            }
                        });
                        ui.label(
                            RichText::new(format!("上次同步：{}", self.vm.last_sync_text()))
                                .size(12.0)
                                .color(p.text_secondary),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.vm.gdrive_status.connected {
                            if secondary_button(ui, "登出", &p, !self.vm.is_busy).clicked() {
                                self.vm.logout_google_drive();
                            }
                        } else if primary_button(ui, "登入 Google Drive", &p, !self.vm.is_busy)
                            .clicked()
                        {
                            self.vm.login_google_drive();
                        }
                        if self.vm.is_busy {
                            ui.spinner();
                        }
                    });
                });

                if !self.vm.status_message.is_empty() {
                    ui.add_space(8.0);
                    subtle_divider(ui, &p);
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(icons::INFO.rich_text(12.5, p.accent));
                        ui.label(RichText::new(&self.vm.status_message).size(12.0).color(p.text_secondary));
                    });
                }

                ui.add_space(6.0);
                let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(
                    ui.ctx(),
                    ui.make_persistent_id("advanced_oauth_header"),
                    self.vm.show_advanced_oauth,
                );
                if self.vm.show_advanced_oauth {
                    state.set_open(true);
                    self.vm.show_advanced_oauth = false;
                }
                state
                    .show_header(ui, |ui| {
                        ui.label(
                            RichText::new("進階設定（自訂 OAuth 用戶端）")
                                .size(12.0)
                                .color(p.text_secondary),
                        );
                    })
                    .body(|ui| {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("Google OAuth Client ID")
                                .size(11.5)
                                .color(p.text_secondary),
                        );
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut self.vm.gdrive_client_id)
                                    .desired_width(f32::INFINITY),
                            )
                            .lost_focus()
                        {
                            self.vm.save_config();
                        }
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("Google OAuth Client Secret（選填）")
                                .size(11.5)
                                .color(p.text_secondary),
                        );
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut self.vm.gdrive_client_secret)
                                    .password(true)
                                    .desired_width(f32::INFINITY),
                            )
                            .lost_focus()
                        {
                            self.vm.save_config();
                        }
                    });
            });
            paint_top_highlight(ui.painter(), resp.response.rect, p.top_highlight, 8.0);

            ui.add_space(12.0);
            group_label(ui, "自動同步偏好", &p);
            fluent_card(ui, &p, |ui| {
                let mut changed = false;
                setting_row_with_desc(
                    ui,
                    icons::REFRESH,
                    "啟用背景自動同步",
                    "自動合併詞頻、語境習慣、主題密度偏好與自訂詞條",
                    &p,
                    |ui| {
                        changed |= toggle_switch(ui, &mut self.vm.config.auto_sync_enabled, &p).changed();
                    },
                );
                subtle_divider(ui, &p);
                setting_row_with_desc(
                    ui,
                    icons::HISTORY,
                    "自動同步間隔",
                    "無鎖背景快照同步，不影響打字流暢度",
                    &p,
                    |ui| {
                        let cur_label = match self.vm.config.auto_sync_interval_secs {
                            60 => "每 1 分鐘",
                            300 => "每 5 分鐘",
                            900 => "每 15 分鐘",
                            1800 => "每 30 分鐘",
                            _ => "每 5 分鐘",
                        };
                        egui::ComboBox::from_id_salt("sync_interval")
                            .selected_text(cur_label)
                            .show_ui(ui, |ui| {
                                for (secs, lbl) in [
                                    (60, "每 1 分鐘"),
                                    (300, "每 5 分鐘"),
                                    (900, "每 15 分鐘"),
                                    (1800, "每 30 分鐘"),
                                ] {
                                    if ui
                                        .selectable_value(
                                            &mut self.vm.config.auto_sync_interval_secs,
                                            secs,
                                            lbl,
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                    }
                                }
                            });
                    },
                );
                subtle_divider(ui, &p);
                setting_row_with_desc(
                    ui,
                    icons::PERSON,
                    "裝置名稱 (device_id)",
                    "於多台裝置間區分同步來源",
                    &p,
                    |ui| {
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut self.vm.config.device_id)
                                    .desired_width(180.0),
                            )
                            .lost_focus()
                        {
                            changed = true;
                        }
                    },
                );
                if changed {
                    self.vm.save_config();
                }
            });

            ui.add_space(12.0);
            group_label(ui, "本機備用同步資料夾", &p);
            fluent_card(ui, &p, |ui| {
                let path_text = self
                    .vm
                    .config
                    .sync_dir
                    .as_ref()
                    .map(|d| d.display().to_string())
                    .unwrap_or_else(|| "尚未設定（未登入 Google Drive 時作為備用同步來源）".to_string());
                setting_row_with_desc(
                    ui,
                    icons::FOLDER,
                    "同步目錄",
                    &path_text,
                    &p,
                    |ui| {
                        ui.horizontal(|ui| {
                            if secondary_button(ui, "選擇資料夾…", &p, true).clicked() {
                                self.vm.choose_sync_folder();
                            }
                            if self.vm.config.sync_dir.is_some()
                                && secondary_button(ui, "清除", &p, true).clicked()
                            {
                                self.vm.config.sync_dir = None;
                                self.vm.save_config();
                                self.vm.push_toast("已清除備用同步資料夾。", ToastKind::Info);
                            }
                            icon_button(
                                ui,
                                icons::OPEN_LINK,
                                "開啟本機設定資料夾",
                                p.text_secondary,
                                &p,
                            )
                            .clicked()
                            .then(|| self.vm.open_config_folder());
                        });
                    },
                );
            });
            ui.add_space(12.0);
        });
    }

    // ─── Page 4: 自訂詞條 ──────────────────────────────────────────────────
    fn render_custom_words_tab(&mut self, ui: &mut egui::Ui) {
        let p = self.p;
        page_header(
            ui,
            "自訂詞條",
            "新增專屬簡拼與詞語，變更即時寫入並隨雲端同步。",
            &p,
            |ui| {
                if secondary_button(ui, "匯出 TSV", &p, true).clicked() {
                    self.vm.export_custom_words_tsv();
                }
                if secondary_button(ui, "匯入 TSV", &p, true).clicked() {
                    self.vm.import_custom_words_tsv();
                }
            },
        );

        // Inline add/edit card at top
        fluent_card(ui, &p, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(icons::ADD.rich_text(13.0, p.accent));
                let code_edit = ui.add(
                    egui::TextEdit::singleline(&mut self.vm.new_word_code)
                        .hint_text("編碼（如 wfh）")
                        .desired_width(140.0),
                );
                let text_w = (ui.available_width()
                    - if self.vm.editing_original.is_some() {
                        178.0
                    } else {
                        96.0
                    })
                .max(120.0);
                let text_resp = ui.add(
                    egui::TextEdit::singleline(&mut self.vm.new_word_text)
                        .hint_text("詞語（如 在家工作）")
                        .desired_width(text_w),
                );
                let enter = (code_edit.lost_focus() || text_resp.lost_focus())
                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if self.vm.editing_original.is_some()
                    && secondary_button(ui, "取消", &p, true).clicked()
                {
                    self.vm.cancel_edit_word();
                }
                let btn_label = if self.vm.editing_original.is_some() {
                    "更新"
                } else {
                    "新增"
                };
                if primary_button(ui, btn_label, &p, true).clicked() || enter {
                    self.vm.save_custom_word();
                }
            });
        });

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            search_box(
                ui,
                &mut self.vm.word_search,
                "搜尋編碼或詞語…",
                (ui.available_width() - 90.0).max(180.0),
                &p,
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                status_pill(
                    ui,
                    &format!("{} 筆", self.vm.custom_words.active_count()),
                    p.text_secondary,
                    p.subtle_bg,
                    None,
                );
            });
        });
        ui.add_space(8.0);

        let list_h = (ui.available_height() - 16.0).max(140.0);
        let mut to_edit_idx: Option<usize> = None;
        let mut to_delete_idx: Option<usize> = None;

        {
            let items = self.vm.cached_custom_words();
            let resp = p
                .card_frame()
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    egui::ScrollArea::vertical().max_height(list_h).show(ui, |ui| {
                        if items.is_empty() {
                            ui.add_space(28.0);
                            ui.vertical_centered(|ui| {
                                ui.label(icons::CUSTOM_WORDS.rich_text(22.0, p.text_secondary));
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new("暫無符合的自訂詞條")
                                        .color(p.text_secondary),
                                );
                            });
                            ui.add_space(28.0);
                        } else {
                            for (idx, item) in items.iter().enumerate() {
                                if idx > 0 {
                                    subtle_divider(ui, &p);
                                }
                                ui.horizontal(|ui| {
                                    ui.add_space(2.0);
                                    // Monospace code pill
                                    Frame::new()
                                        .fill(p.subtle_bg)
                                        .stroke(Stroke::new(1.0_f32, p.divider))
                                        .corner_radius(CornerRadius::same(4))
                                        .inner_margin(Margin::symmetric(7, 2))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(&item.code)
                                                    .size(12.0)
                                                    .monospace()
                                                    .color(p.accent),
                                            );
                                        });
                                    ui.label(RichText::new("→").size(11.5).color(p.text_secondary));
                                    ui.label(RichText::new(&item.text).size(13.0).color(p.text_primary));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if icon_button(ui, icons::DELETE, "刪除此詞條", p.danger, &p)
                                            .clicked()
                                        {
                                            to_delete_idx = Some(idx);
                                        }
                                        if icon_button(
                                            ui,
                                            icons::EDIT,
                                            "編輯此詞條",
                                            p.text_secondary,
                                            &p,
                                        )
                                        .clicked()
                                        {
                                            to_edit_idx = Some(idx);
                                        }
                                    });
                                });
                            }
                        }
                    });
                });
            paint_top_highlight(ui.painter(), resp.response.rect, p.top_highlight, 8.0);
        }

        if let Some(idx) = to_edit_idx {
            if let Some(item) = self.vm.cached_custom_words().get(idx).cloned() {
                self.vm.begin_edit_word(&item);
            }
        }
        if let Some(idx) = to_delete_idx {
            if let Some((code, text)) = self
                .vm
                .cached_custom_words()
                .get(idx)
                .map(|item| (item.code.clone(), item.text.clone()))
            {
                self.vm.remove_custom_word(&code, &text);
            }
        }
    }

    // ─── Page 5: 學習詞庫 ──────────────────────────────────────────────────
    fn render_userdb_tab(&mut self, ui: &mut egui::Ui) {
        let p = self.p;
        page_header(
            ui,
            "學習詞庫",
            "檢視、搜尋與忘記錯誤的個人詞頻及語境習慣（刪除會隨雲端同步防復活）。",
            &p,
            |ui| {
                if danger_button(ui, "清除學習紀錄", &p).clicked() {
                    self.vm.show_clear_confirm = true;
                }
            },
        );

        // 3-Card KPI stats header
        let (phrases, bigrams) = self.vm.userdb_stats();
        let total = phrases + bigrams;
        let kpi_gap = 10.0;
        let kpi_w = ((ui.available_width() - kpi_gap * 2.0) / 3.0).max(120.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = kpi_gap;
            kpi_card(ui, kpi_w, icons::USER_DB, &total.to_string(), "總學習詞條", p.accent, &p);
            kpi_card(ui, kpi_w, icons::TRANSLATE, &phrases.to_string(), "詞頻詞組", p.success, &p);
            kpi_card(
                ui,
                kpi_w,
                icons::LIGHTBULB,
                &bigrams.to_string(),
                "語境 Bigram",
                p.warning,
                &p,
            );
        });

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            search_box(
                ui,
                &mut self.vm.userdb_search,
                "搜尋編碼、前詞或文字…",
                (ui.available_width() - 210.0).max(160.0),
                &p,
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                segmented_control(
                    ui,
                    &mut self.vm.userdb_filter,
                    &[(0, "全部"), (1, "詞頻"), (2, "語境")],
                    &p,
                );
            });
        });
        ui.add_space(8.0);

        let list_h = (ui.available_height() - 16.0).max(140.0);
        let mut to_remove_idx: Option<usize> = None;

        {
            let rows = self.vm.cached_userdb_rows();
            let resp = p
                .card_frame()
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    egui::ScrollArea::vertical().max_height(list_h).show(ui, |ui| {
                        if rows.is_empty() {
                            ui.add_space(28.0);
                            ui.vertical_centered(|ui| {
                                ui.label(icons::USER_DB.rich_text(22.0, p.text_secondary));
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new("暫無符合的學習紀錄")
                                        .color(p.text_secondary),
                                );
                            });
                            ui.add_space(28.0);
                        } else {
                            for (idx, row) in rows.iter().take(200).enumerate() {
                                if idx > 0 {
                                    subtle_divider(ui, &p);
                                }
                                ui.horizontal(|ui| {
                                    let (badge, b_fg, b_bg) = if row.is_bigram {
                                        (
                                            "語境",
                                            p.warning,
                                            p.warning.gamma_multiply(if p.is_dark { 0.16 } else { 0.12 }),
                                        )
                                    } else {
                                        (
                                            "詞頻",
                                            p.accent,
                                            p.accent.gamma_multiply(if p.is_dark { 0.16 } else { 0.12 }),
                                        )
                                    };
                                    status_pill(ui, badge, b_fg, b_bg, None);
                                    Frame::new()
                                        .fill(p.subtle_bg)
                                        .corner_radius(CornerRadius::same(4))
                                        .inner_margin(Margin::symmetric(6, 2))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(&row.code)
                                                    .size(11.5)
                                                    .monospace()
                                                    .color(p.text_secondary),
                                            );
                                        });
                                    ui.label(RichText::new("→").size(11.0).color(p.text_secondary));
                                    ui.label(RichText::new(&row.text).size(13.0).color(p.text_primary));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if icon_button(
                                            ui,
                                            icons::DELETE,
                                            "忘記並刪除（寫入墓碑防復活）",
                                            p.danger,
                                            &p,
                                        )
                                        .clicked()
                                        {
                                            to_remove_idx = Some(idx);
                                        }
                                        status_pill(
                                            ui,
                                            &row.count_label,
                                            p.text_secondary,
                                            p.subtle_bg,
                                            None,
                                        );
                                    });
                                });
                            }
                            if rows.len() > 200 {
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new(format!(
                                        "僅顯示前 200 筆（共 {} 筆），請使用搜尋縮小範圍。",
                                        rows.len()
                                    ))
                                    .size(11.5)
                                    .color(p.text_secondary),
                                );
                            }
                        }
                    });
                });
            paint_top_highlight(ui.painter(), resp.response.rect, p.top_highlight, 8.0);
        }

        if let Some(idx) = to_remove_idx {
            if let Some((raw_key, label)) = self
                .vm
                .cached_userdb_rows()
                .get(idx)
                .map(|r| (r.raw_key.clone(), r.label.clone()))
            {
                self.vm.remove_userdb_entry(&raw_key, &label);
            }
        }
    }

    // ─── Page 6: 預設英文程式 ──────────────────────────────────────────────
    fn render_apps_tab(&mut self, ui: &mut egui::Ui) {
        let p = self.p;
        page_header(
            ui,
            "預設英文程式",
            "指定啟動時自動切換為英文模式的應用程式，進入後仍可按 Shift 切換。",
            &p,
            |ui| {
                if secondary_button(ui, "加入執行中程式", &p, true).clicked() {
                    self.vm.refresh_running_apps();
                    self.vm.show_running_picker = true;
                }
            },
        );

        // Inline add card
        fluent_card(ui, &p, |ui| {
            ui.horizontal(|ui| {
                ui.label(icons::ADD.rich_text(13.0, p.accent));
                let enter = ui
                    .add(
                        egui::TextEdit::singleline(&mut self.vm.new_app_id)
                            .hint_text("輸入執行檔名稱或 macOS Bundle ID（例如 notepad.exe）")
                            .desired_width((ui.available_width() - 108.0).max(160.0)),
                    )
                    .lost_focus()
                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if primary_button(ui, "新增", &p, true).clicked() || enter {
                    let id = self.vm.new_app_id.clone();
                    self.vm.add_app(&id);
                }
            });
        });

        ui.add_space(10.0);
        search_box(
            ui,
            &mut self.vm.app_search,
            "搜尋程式名稱或識別碼…",
            ui.available_width(),
            &p,
        );
        ui.add_space(8.0);

        let list_h = (ui.available_height() - 16.0).max(140.0);
        let mut to_remove_idx: Option<usize> = None;
        let mut toggled: Option<(usize, bool)> = None;

        {
            let _ = self.vm.cached_apps();
            let app_options = &self.vm.config.app_options;
            let apps = self.vm.apps_cache_ref();
            let resp = p
                .card_frame()
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    egui::ScrollArea::vertical().max_height(list_h).show(ui, |ui| {
                        if apps.is_empty() {
                            ui.add_space(24.0);
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    RichText::new("暫無符合的應用程式").color(p.text_secondary),
                                );
                            });
                            ui.add_space(24.0);
                        } else {
                            for (idx, app) in apps.iter().enumerate() {
                                if idx > 0 {
                                    subtle_divider(ui, &p);
                                }
                                ui.horizontal(|ui| {
                                    let (badge, b_fg, b_bg) = if app.is_win {
                                        (
                                            "WIN",
                                            p.accent,
                                            p.accent.gamma_multiply(if p.is_dark { 0.16 } else { 0.12 }),
                                        )
                                    } else {
                                        ("MAC", p.text_secondary, p.subtle_bg)
                                    };
                                    status_pill(ui, badge, b_fg, b_bg, None);
                                    ui.add_space(4.0);
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 0.0;
                                        ui.label(
                                            RichText::new(&app.display_name)
                                                .size(13.0)
                                                .strong()
                                                .color(p.text_primary),
                                        );
                                        ui.label(
                                            RichText::new(&app.id)
                                                .size(11.0)
                                                .monospace()
                                                .color(p.text_secondary),
                                        );
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if icon_button(ui, icons::DELETE, "移除規則", p.danger, &p)
                                            .clicked()
                                        {
                                            to_remove_idx = Some(idx);
                                        }
                                        let mut enabled = app_options
                                            .get(&app.id)
                                            .map(|o| o.ascii_mode)
                                            .unwrap_or(true);
                                        if toggle_switch(ui, &mut enabled, &p).changed() {
                                            toggled = Some((idx, enabled));
                                        }
                                    });
                                });
                            }
                        }
                    });
                });
            paint_top_highlight(ui.painter(), resp.response.rect, p.top_highlight, 8.0);
        }

        if let Some((idx, enabled)) = toggled {
            if let Some(id) = self.vm.apps_cache_ref().get(idx).map(|a| a.id.clone()) {
                self.vm
                    .config
                    .app_options
                    .insert(id, AppOption { ascii_mode: enabled });
                self.vm.save_config();
            }
        }
        if let Some(idx) = to_remove_idx {
            if let Some(id) = self.vm.apps_cache_ref().get(idx).map(|a| a.id.clone()) {
                self.vm.remove_app(&id);
            }
        }
    }
}

impl eframe::App for JyutSettingsApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.applied_titlebar {
            apply_win11_titlebar(self.p.is_dark, self.p.sidebar_bg, self.p.text_primary);
            self.applied_titlebar = true;
        }
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        let regained_focus = focused && !self.was_focused;
        self.was_focused = focused;
        let poll_interval = if focused {
            std::time::Duration::from_secs(5)
        } else {
            std::time::Duration::from_secs(15)
        };
        // Live Windows Dark/Light + Accent Color tracking
        if regained_focus || self.last_theme_check.elapsed() >= poll_interval {
            self.last_theme_check = std::time::Instant::now();
            let detected = FluentPalette::detect();
            if detected.is_dark != self.p.is_dark
                || detected.accent != self.p.accent
                || detected.transparency_enabled != self.p.transparency_enabled
            {
                self.p = detected;
                self.p.apply_to_egui(ctx);
                apply_win11_titlebar(self.p.is_dark, self.p.sidebar_bg, self.p.text_primary);
            }
        }
        self.vm.poll_bg(poll_interval, regained_focus);
        if self.vm.is_busy {
            ctx.request_repaint_after(std::time::Duration::from_millis(120));
        } else if self.vm.toast.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        } else {
            ctx.request_repaint_after(poll_interval);
        }

        self.render_sidebar(ctx);

        let p = self.p;
        egui::CentralPanel::default()
            .frame(Frame::new().fill(p.window_bg).inner_margin(Margin::symmetric(22, 18)))
            .show(ctx, |ui| match self.vm.selected {
                Section::Appearance => self.render_appearance_tab(ui),
                Section::Typing => self.render_typing_tab(ui),
                Section::Sync => self.render_sync_tab(ui),
                Section::CustomWords => self.render_custom_words_tab(ui),
                Section::UserDb => self.render_userdb_tab(ui),
                Section::Apps => self.render_apps_tab(ui),
            });

        // Confirm clear learning history modal
        if self.vm.show_clear_confirm {
            egui::Window::new("確認清除所有學習紀錄？")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_max_width(360.0);
                    ui.label("此操作會清除本機的個人詞頻及語境 Bigram 紀錄，但不會刪除自訂詞條或偏好設定。");
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if danger_button(ui, "清除紀錄", &p).clicked() {
                                self.vm.clear_learning_history();
                                self.vm.show_clear_confirm = false;
                            }
                            if secondary_button(ui, "取消", &p, true).clicked() {
                                self.vm.show_clear_confirm = false;
                            }
                        });
                    });
                });
        }

        // Running apps picker modal
        if self.vm.show_running_picker {
            let mut open = self.vm.show_running_picker;
            let mut picked = None;
            egui::Window::new("加入執行中程式")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .default_size([380.0, 340.0])
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                        for exe in &self.vm.running_apps_cache {
                            let label = format!("{}  ({})", resolve_app_display_name(exe), exe);
                            if ui.selectable_label(false, label).clicked() {
                                picked = Some(exe.clone());
                            }
                        }
                    });
                });
            self.vm.show_running_picker = open;
            if let Some(exe) = picked {
                self.vm.add_app(&exe);
                self.vm.show_running_picker = false;
            }
        }

        // Auto-fading bottom-right toast overlay
        if let Some(ref toast) = self.vm.toast {
            render_toast(ctx, toast, &p);
        }
    }
}

fn draw_micro_chip(ui: &mut egui::Ui, text: &str, tok: &CandidateThemeTokens, den: &CandidateDensity) {
    Frame::new()
        .fill(tok.chip_bg)
        .stroke(Stroke::new(1.0_f32, tok.chip_border))
        .corner_radius(CornerRadius::same(3))
        .inner_margin(Margin::symmetric(den.chip_px as i8, 1))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(10.0).strong().color(tok.chip_text));
        });
}

fn sidebar_action_btn(
    ui: &mut egui::Ui,
    icon: theme::IconGlyph,
    label: &str,
    width: f32,
    p: &FluentPalette,
    enabled: bool,
) -> egui::Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 28.0), sense);
    if ui.is_rect_visible(rect) {
        let bg = if enabled && resp.hovered() {
            p.card_hover_bg
        } else {
            p.control_bg
        };
        let fg = if enabled {
            p.text_primary
        } else {
            p.text_secondary
        };
        ui.painter().rect(
            rect,
            CornerRadius::same(4),
            bg,
            Stroke::new(1.0_f32, p.control_border),
            StrokeKind::Inside,
        );
        icon.paint(
            ui.painter(),
            Pos2::new(rect.left() + 14.0, rect.center().y),
            Align2::CENTER_CENTER,
            11.5,
            if enabled { p.accent } else { p.text_secondary },
        );
        ui.painter().text(
            Pos2::new(rect.left() + 26.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(11.0),
            fg,
        );
    }
    if enabled {
        resp
    } else {
        resp.on_hover_text("背景工作中…")
    }
}

fn mul_alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0).round() as u8)
}
}
