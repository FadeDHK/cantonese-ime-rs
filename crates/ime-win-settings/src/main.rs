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
use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke, TextureHandle, Vec2};
use ime_core::AppOption;
use model::{resolve_app_display_name, Section, SettingsModel};
use theme::{
    apply_win11_titlebar, danger_button, load_windows_cjk_fonts, nav_item, primary_button,
    secondary_button, segmented_control, toggle_switch, FluentPalette,
};

const APP_ICON_PNG: &[u8] = include_bytes!("../../../assets/icon.png");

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

    let icon_data = load_window_icon();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("JyutIME 設定")
        .with_inner_size([780.0, 584.0])
        .with_min_inner_size([700.0, 520.0]);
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
        Box::new(|cc| {
            load_windows_cjk_fonts(&cc.egui_ctx);
            let palette = FluentPalette::detect();
            palette.apply_to_egui(&cc.egui_ctx);
            apply_win11_titlebar(palette.is_dark);
            Ok(Box::new(JyutSettingsApp::new(cc, palette)))
        }),
    )
}

fn load_window_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(APP_ICON_PNG).ok()?;
    let resized = img.resize_exact(64, 64, image::imageops::FilterType::Lanczos3).to_rgba8();
    Some(egui::IconData {
        rgba: resized.into_raw(),
        width: 64,
        height: 64,
    })
}

struct JyutSettingsApp {
    vm: SettingsModel,
    p: FluentPalette,
    icon_tex: Option<TextureHandle>,
    applied_titlebar: bool,
}

impl JyutSettingsApp {
    fn new(cc: &eframe::CreationContext<'_>, p: FluentPalette) -> Self {
        let icon_tex = image::load_from_memory(APP_ICON_PNG).ok().map(|img| {
            let resized = img
                .resize_exact(96, 96, image::imageops::FilterType::Lanczos3)
                .to_rgba8();
            let color_img = egui::ColorImage::from_rgba_unmultiplied([96, 96], resized.as_raw());
            cc.egui_ctx
                .load_texture("jyutime_icon", color_img, egui::TextureOptions::LINEAR)
        });
        Self {
            vm: SettingsModel::new(),
            p,
            icon_tex,
            applied_titlebar: false,
        }
    }

    fn render_sidebar(&mut self, ctx: &egui::Context) {
        let p = self.p;
        egui::SidePanel::left("sidebar")
            .resizable(false)
            .exact_width(196.0)
            .frame(
                egui::Frame::new()
                    .fill(p.sidebar_bg)
                    .stroke(Stroke::new(1.0_f32, p.divider))
                    .inner_margin(Margin::symmetric(12, 16)),
            )
            .show(ctx, |ui| {
                // Header: icon + JyutIME + version
                ui.horizontal(|ui| {
                    if let Some(ref tex) = self.icon_tex {
                        ui.add(egui::Image::new(tex).fit_to_exact_size(Vec2::new(38.0, 38.0)).corner_radius(CornerRadius::same(8)));
                    }
                    ui.vertical(|ui| {
                        ui.add_space(2.0);
                        ui.label(RichText::new("JyutIME").size(15.5).strong().color(p.text_primary));
                        ui.label(
                            RichText::new(format!("版本 {}", env!("CARGO_PKG_VERSION")))
                                .size(11.5)
                                .color(p.text_secondary),
                        );
                    });
                });

                ui.add_space(18.0);

                // Navigation items
                for &section in Section::ALL {
                    if nav_item(ui, section.label(), section.glyph(), self.vm.selected == section, &p).clicked() {
                        self.vm.selected = section;
                    }
                    ui.add_space(2.0);
                }

                // Footer stats pushed to bottom
                let remaining = ui.available_height() - 64.0;
                if remaining > 0.0 {
                    ui.add_space(remaining);
                }
                ui.separator();
                ui.add_space(6.0);
                let (phrases, bigrams) = self.vm.userdb.stats();
                let custom_count = self.vm.custom_words.active_count();
                ui.label(RichText::new(format!("已學詞頻：{phrases} 筆")).size(11.5).color(p.text_secondary));
                ui.label(RichText::new(format!("語境習慣：{bigrams} 筆")).size(11.5).color(p.text_secondary));
                ui.label(RichText::new(format!("自訂詞條：{custom_count} 筆")).size(11.5).color(p.text_secondary));
            });
    }

    fn render_general_tab(&mut self, ui: &mut egui::Ui) {
        let p = self.p;
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.label(RichText::new("一般與外觀").size(20.0).strong());
            ui.add_space(8.0);

            // Section 1: 候選視窗外觀
            ui.label(RichText::new("候選視窗外觀").size(13.0).strong().color(p.text_secondary));
            ui.add_space(4.0);
            p.card_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label("候選視窗排列");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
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
                            self.vm.save_config();
                        }
                    });
                });

                ui.add_space(4.0);
                ui.separator();
                ui.add_space(4.0);

                ui.horizontal(|ui| {
                    ui.label("候選字體大小");
                    let mut fs_f = self.vm.config.font_size as f32;
                    let mut changed_fs = false;
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{} pt", self.vm.config.font_size))
                                .color(p.text_secondary)
                                .monospace(),
                        );
                        let slider = egui::Slider::new(&mut fs_f, 13.0..=24.0)
                            .step_by(1.0)
                            .show_value(false);
                        if ui.add_sized([220.0, 20.0], slider).changed() {
                            changed_fs = true;
                        }
                    });
                    if changed_fs {
                        self.vm.config.font_size = fs_f.round().clamp(13.0, 24.0) as u16;
                        self.vm.save_config();
                    }
                });

                ui.add_space(8.0);
                // Live candidate preview centered
                ui.vertical_centered(|ui| {
                    self.render_candidate_preview(ui);
                });
            });

            ui.add_space(12.0);

            // Section 2: 輸入體驗
            ui.label(RichText::new("輸入體驗").size(13.0).strong().color(p.text_secondary));
            ui.add_space(4.0);
            p.card_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                let mut changed = false;

                changed |= toggle_row(
                    ui,
                    "單按 Shift 切換中文／英文模式（短按防誤觸）",
                    &mut self.vm.config.shift_switch,
                    &p,
                );
                ui.separator();
                changed |= toggle_row(ui, "啟用 Emoji 建議", &mut self.vm.config.emoji_enabled, &p);
                ui.separator();
                changed |= toggle_row(ui, "啟用個人化聯想詞", &mut self.vm.config.prediction_enabled, &p);
                ui.separator();
                changed |= toggle_row(ui, "使用香港繁體字形", &mut self.vm.config.hk_variants_enabled, &p);
                ui.separator();

                ui.horizontal(|ui| {
                    ui.label("每頁候選詞數量");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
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
                    });
                });
                ui.separator();

                ui.horizontal(|ui| {
                    ui.label(format!(
                        "英文自動空格／智能標點有效時間：{} 秒",
                        self.vm.config.auto_space_ttl_secs
                    ));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if secondary_button(ui, "＋", &p, self.vm.config.auto_space_ttl_secs < 30).clicked() {
                            self.vm.config.auto_space_ttl_secs = (self.vm.config.auto_space_ttl_secs + 1).min(30);
                            changed = true;
                        }
                        if secondary_button(ui, "－", &p, self.vm.config.auto_space_ttl_secs > 3).clicked() {
                            self.vm.config.auto_space_ttl_secs = (self.vm.config.auto_space_ttl_secs - 1).max(3);
                            changed = true;
                        }
                    });
                });

                if changed {
                    self.vm.save_config();
                }
            });

            ui.add_space(12.0);

            // Section 3: 資料與維護
            ui.label(RichText::new("資料與維護").size(13.0).strong().color(p.text_secondary));
            ui.add_space(4.0);
            p.card_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(
                    RichText::new("組字時按 Ctrl + Delete 可忘記錯誤自學詞，Shift + Tab 可往回選詞。")
                        .size(12.0)
                        .color(p.text_secondary),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if primary_button(ui, "重新部署", &p, true).clicked() {
                        self.vm.redeploy_now();
                    }
                    if secondary_button(ui, "開啟設定資料夾", &p, true).clicked() {
                        self.vm.open_config_folder();
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if danger_button(ui, "清除學習紀錄", &p).clicked() {
                            self.vm.show_clear_confirm = true;
                        }
                    });
                });
                if !self.vm.status_message.is_empty() {
                    ui.add_space(4.0);
                    ui.label(RichText::new(&self.vm.status_message).size(12.0).color(p.text_secondary));
                }
            });

            ui.add_space(12.0);
        });
    }

    fn render_candidate_preview(&self, ui: &mut egui::Ui) {
        let p = self.p;
        let is_vert = self.vm.config.candidate_layout == "vertical";
        let font_size = self.vm.config.font_size as f32;
        let small_size = (font_size - 4.0).max(10.0);
        let items = [("1", "唔該"), ("2", "唔係"), ("3", "唔好")];

        p.preview_card_frame().show(ui, |ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("m goi")
                        .size((font_size - 3.0).max(11.0))
                        .strong()
                        .color(p.text_primary),
                );
                ui.add_space(2.0);
                ui.separator();
                ui.add_space(2.0);
                if is_vert {
                    for (idx, (num, word)) in items.iter().enumerate() {
                        preview_pill(ui, num, word, idx == 0, font_size, small_size, &p);
                    }
                } else {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for (idx, (num, word)) in items.iter().enumerate() {
                            preview_pill(ui, num, word, idx == 0, font_size, small_size, &p);
                        }
                        ui.label(RichText::new("‹ 1/3 ›").size(10.5).color(p.text_secondary).monospace());
                    });
                }
            });
        });
    }

    fn render_sync_tab(&mut self, ui: &mut egui::Ui) {
        let p = self.p;
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.label(RichText::new("雲端同步").size(20.0).strong());
            ui.add_space(8.0);

            // Google Drive card
            ui.label(RichText::new("Google Drive 雲端同步").size(13.0).strong().color(p.text_secondary));
            ui.add_space(4.0);
            p.card_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    let dot_color = if self.vm.gdrive_status.connected { p.success } else { p.text_secondary };
                    ui.label(RichText::new(if self.vm.gdrive_status.connected { "●" } else { "○" }).size(16.0).color(dot_color));
                    ui.vertical(|ui| {
                        if self.vm.gdrive_status.connected {
                            let email = self.vm.gdrive_status.email.as_deref().unwrap_or("Google 帳號");
                            ui.label(RichText::new(format!("已連線：{email}")).strong());
                            ui.label(
                                RichText::new(format!("上次同步：{}", self.vm.last_sync_text()))
                                    .size(11.5)
                                    .color(p.text_secondary),
                            );
                        } else {
                            ui.label(RichText::new("尚未登入 Google Drive").color(p.text_secondary));
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.vm.gdrive_status.connected {
                            if secondary_button(ui, "登出", &p, !self.vm.is_busy).clicked() {
                                self.vm.logout_google_drive();
                            }
                        } else if primary_button(ui, "登入 Google Drive", &p, !self.vm.is_busy).clicked() {
                            self.vm.login_google_drive();
                        }
                        if self.vm.is_busy {
                            ui.spinner();
                        }
                    });
                });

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
                        ui.label("進階設定（自訂 OAuth 用戶端）");
                    })
                    .body(|ui| {
                        ui.add_space(4.0);
                        ui.label(RichText::new("Google OAuth Client ID").size(12.0).color(p.text_secondary));
                        if ui
                            .add(egui::TextEdit::singleline(&mut self.vm.gdrive_client_id).desired_width(f32::INFINITY))
                            .lost_focus()
                        {
                            self.vm.save_config();
                        }
                        ui.add_space(4.0);
                        ui.label(RichText::new("Google OAuth Client Secret（選填）").size(12.0).color(p.text_secondary));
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

                if !self.vm.status_message.is_empty() {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(&self.vm.status_message)
                            .size(12.0)
                            .color(p.accent),
                    );
                }

                ui.add_space(4.0);
                ui.label(
                    RichText::new("採用無鎖背景快照同步，僅存取應用程式專用隱藏空間（appDataFolder），不會阻塞打字或讀取您的其他檔案。")
                        .size(11.5)
                        .color(p.text_secondary),
                );
            });

            ui.add_space(12.0);

            // Auto sync options
            ui.label(RichText::new("自動同步選項（同步詞頻、習慣、外觀偏好及自訂詞條）").size(13.0).strong().color(p.text_secondary));
            ui.add_space(4.0);
            p.card_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                let mut changed = false;
                changed |= toggle_row(ui, "啟用背景自動同步", &mut self.vm.config.auto_sync_enabled, &p);
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label("自動同步間隔");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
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
                                    if ui.selectable_value(&mut self.vm.config.auto_sync_interval_secs, secs, lbl).changed() {
                                        changed = true;
                                    }
                                }
                            });
                    });
                });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label("裝置名稱 (device_id)");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(egui::TextEdit::singleline(&mut self.vm.config.device_id).desired_width(180.0))
                            .lost_focus()
                        {
                            changed = true;
                        }
                    });
                });
                if changed {
                    self.vm.save_config();
                }
            });

            ui.add_space(12.0);

            // Local fallback folder
            ui.label(RichText::new("備用：本機同步資料夾（未登入 Google Drive 時使用）").size(13.0).strong().color(p.text_secondary));
            ui.add_space(4.0);
            p.card_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    let path_text = self
                        .vm
                        .config
                        .sync_dir
                        .as_ref()
                        .map(|d| d.display().to_string())
                        .unwrap_or_else(|| "尚未設定".to_string());
                    let color = if self.vm.config.sync_dir.is_some() { p.text_primary } else { p.text_secondary };
                    ui.add(egui::Label::new(RichText::new(path_text).color(color)).truncate());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.vm.config.sync_dir.is_some() && secondary_button(ui, "清除", &p, true).clicked() {
                            self.vm.config.sync_dir = None;
                            self.vm.save_config();
                            self.vm.status_message = "已清除備用同步資料夾。".to_string();
                        }
                        if secondary_button(ui, "選擇資料夾…", &p, true).clicked() {
                            self.vm.choose_sync_folder();
                        }
                    });
                });
            });

            ui.add_space(12.0);

            // Actions
            p.card_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    if primary_button(ui, "立即同步", &p, !self.vm.is_busy).clicked() {
                        self.vm.sync_now();
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if secondary_button(ui, "開啟本機資料夾", &p, true).clicked() {
                            self.vm.open_config_folder();
                        }
                    });
                });
                if !self.vm.status_message.is_empty() {
                    ui.add_space(6.0);
                    ui.label(RichText::new(&self.vm.status_message).size(12.0).color(p.text_secondary));
                }
            });
        });
    }

    fn render_custom_words_tab(&mut self, ui: &mut egui::Ui) {
        let p = self.p;
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new("自訂詞條").size(20.0).strong());
                ui.label(
                    RichText::new("新增或點擊現有詞條即可編輯，變更即時生效並隨雲端同步。")
                        .size(12.0)
                        .color(p.text_secondary),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if secondary_button(ui, "匯出 TSV", &p, true).clicked() {
                    self.vm.export_custom_words_tsv();
                }
                if secondary_button(ui, "匯入 TSV", &p, true).clicked() {
                    self.vm.import_custom_words_tsv();
                }
            });
        });

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.vm.word_search)
                    .hint_text("搜尋編碼或詞語…")
                    .desired_width(ui.available_width() - 40.0),
            );
            if !self.vm.word_search.is_empty() && secondary_button(ui, "×", &p, true).clicked() {
                self.vm.word_search.clear();
            }
        });

        ui.add_space(8.0);

        let items = self.vm.active_custom_words();
        let list_h = (ui.available_height() - 88.0).max(160.0);
        let mut to_edit = None;
        let mut to_delete = None;

        p.card_frame().inner_margin(Margin::symmetric(8, 6)).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            egui::ScrollArea::vertical().max_height(list_h).show(ui, |ui| {
                if items.is_empty() {
                    ui.add_space(16.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("暫無符合的自訂詞條").color(p.text_secondary));
                    });
                    ui.add_space(16.0);
                } else {
                    for (idx, item) in items.iter().enumerate() {
                        if idx > 0 {
                            ui.separator();
                        }
                        ui.horizontal(|ui| {
                            ui.add_sized([120.0, 24.0], egui::Label::new(RichText::new(&item.code).monospace()));
                            ui.label(&item.text);
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if secondary_button(ui, "刪除", &p, true).clicked() {
                                    to_delete = Some((item.code.clone(), item.text.clone()));
                                }
                                if secondary_button(ui, "編輯", &p, true).clicked() {
                                    to_edit = Some(item.clone());
                                }
                            });
                        });
                    }
                }
            });
        });

        if let Some(item) = to_edit {
            self.vm.begin_edit_word(&item);
        }
        if let Some((code, text)) = to_delete {
            self.vm.remove_custom_word(&code, &text);
        }

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.vm.new_word_code)
                    .hint_text("編碼（例如 wfh）")
                    .desired_width(150.0),
            );
            let enter = ui
                .add(
                    egui::TextEdit::singleline(&mut self.vm.new_word_text)
                        .hint_text("詞語（例如 在家工作）")
                        .desired_width(ui.available_width() - 170.0),
                )
                .lost_focus()
                && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if self.vm.editing_original.is_some() && secondary_button(ui, "取消", &p, true).clicked() {
                self.vm.cancel_edit_word();
            }
            let btn_label = if self.vm.editing_original.is_some() { "更新" } else { "新增" };
            if primary_button(ui, btn_label, &p, true).clicked() || enter {
                self.vm.save_custom_word();
            }
        });

        if !self.vm.word_status_message.is_empty() {
            ui.add_space(4.0);
            ui.label(RichText::new(&self.vm.word_status_message).size(12.0).color(p.text_secondary));
        }
    }

    fn render_apps_tab(&mut self, ui: &mut egui::Ui) {
        let p = self.p;
        ui.label(RichText::new("預設英文程式").size(20.0).strong());
        ui.label(
            RichText::new("以下程式啟動時預設為英文模式，進入程式後仍可單按 Shift 隨時切換。")
                .size(12.0)
                .color(p.text_secondary),
        );

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.vm.app_search)
                    .hint_text("搜尋程式名稱或識別碼…")
                    .desired_width(ui.available_width() - 40.0),
            );
            if !self.vm.app_search.is_empty() && secondary_button(ui, "×", &p, true).clicked() {
                self.vm.app_search.clear();
            }
        });

        ui.add_space(8.0);

        let app_ids = self.vm.filtered_app_ids();
        let list_h = (ui.available_height() - 68.0).max(160.0);
        let mut to_remove = None;
        let mut config_changed = false;

        p.card_frame().inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            egui::ScrollArea::vertical().max_height(list_h).show(ui, |ui| {
                for (idx, app_id) in app_ids.iter().enumerate() {
                    if idx > 0 {
                        ui.separator();
                    }
                    let is_win = app_id.to_lowercase().ends_with(".exe");
                    let disp = resolve_app_display_name(app_id);
                    ui.horizontal(|ui| {
                        let badge_bg = if is_win { p.accent.gamma_multiply(0.18) } else { p.subtle_bg };
                        let badge_fg = if is_win { p.accent } else { p.text_secondary };
                        egui::Frame::new()
                            .fill(badge_bg)
                            .corner_radius(CornerRadius::same(5))
                            .inner_margin(Margin::symmetric(6, 3))
                            .show(ui, |ui| {
                                ui.label(RichText::new(if is_win { "WIN" } else { "MAC" }).size(10.0).strong().color(badge_fg));
                            });
                        ui.vertical(|ui| {
                            ui.label(RichText::new(disp).size(13.0).strong());
                            ui.label(RichText::new(app_id).size(11.0).monospace().color(p.text_secondary));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if secondary_button(ui, "刪除", &p, true).clicked() {
                                to_remove = Some(app_id.clone());
                            }
                            let mut enabled = self
                                .vm
                                .config
                                .app_options
                                .get(app_id)
                                .map(|o| o.ascii_mode)
                                .unwrap_or(true);
                            if toggle_switch(ui, &mut enabled, &p).changed() {
                                self.vm
                                    .config
                                    .app_options
                                    .insert(app_id.clone(), AppOption { ascii_mode: enabled });
                                config_changed = true;
                            }
                        });
                    });
                }
            });
        });

        if config_changed {
            self.vm.save_config();
        }
        if let Some(id) = to_remove {
            self.vm.remove_app(&id);
        }

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let enter = ui
                .add(
                    egui::TextEdit::singleline(&mut self.vm.new_app_id)
                        .hint_text("Windows 執行檔名稱或 Bundle ID（例如 notepad.exe）")
                        .desired_width(ui.available_width() - 210.0),
                )
                .lost_focus()
                && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if primary_button(ui, "新增", &p, true).clicked() || enter {
                let id = self.vm.new_app_id.clone();
                self.vm.add_app(&id);
            }
            if secondary_button(ui, "加入執行中程式", &p, true).clicked() {
                self.vm.refresh_running_apps();
                self.vm.show_running_picker = true;
            }
        });
    }
}

impl eframe::App for JyutSettingsApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.applied_titlebar {
            apply_win11_titlebar(self.p.is_dark);
            self.applied_titlebar = true;
        }
        self.vm.poll_bg();
        if self.vm.is_busy {
            ctx.request_repaint_after(std::time::Duration::from_millis(120));
        } else if self.vm.selected == Section::Sync {
            ctx.request_repaint_after(std::time::Duration::from_secs(2));
        }

        self.render_sidebar(ctx);

        let p = self.p;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(p.window_bg).inner_margin(Margin::symmetric(20, 16)))
            .show(ctx, |ui| match self.vm.selected {
                Section::General => self.render_general_tab(ui),
                Section::Sync => self.render_sync_tab(ui),
                Section::CustomWords => self.render_custom_words_tab(ui),
                Section::Apps => self.render_apps_tab(ui),
            });

        // Confirm clear learning history dialog
        if self.vm.show_clear_confirm {
            egui::Window::new("確認清除所有學習紀錄？")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_max_width(360.0);
                    ui.label("此操作會清除本機的個人詞頻及語境 Bigram 紀錄，但不會刪除自訂詞條或偏好設定。");
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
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

        // Running apps picker dialog
        if self.vm.show_running_picker {
            let mut open = self.vm.show_running_picker;
            let mut picked = None;
            egui::Window::new("加入執行中程式")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .default_size([360.0, 320.0])
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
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
    }
}

fn toggle_row(ui: &mut egui::Ui, label: &str, value: &mut bool, p: &FluentPalette) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(label);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if toggle_switch(ui, value, p).changed() {
                changed = true;
            }
        });
    });
    changed
}

fn preview_pill(
    ui: &mut egui::Ui,
    num: &str,
    text: &str,
    selected: bool,
    font_size: f32,
    small_size: f32,
    p: &FluentPalette,
) {
    let bg = if selected { p.accent } else { Color32::TRANSPARENT };
    let num_fg = if selected { p.accent_text.gamma_multiply(0.85) } else { p.text_secondary };
    let txt_fg = if selected { p.accent_text } else { p.text_primary };
    egui::Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(RichText::new(num).size(small_size).color(num_fg));
                ui.label(RichText::new(text).size(font_size).color(txt_fg));
            });
        });
}
}
