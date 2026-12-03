use crate::cli;
use crate::config::{AppData, Hemisphere, Mood, Wallpaper};
use crate::manager;
use crate::selector::{self, Season};
use anyhow::Result;
use chrono::DateTime;
use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke, Vec2};
use std::sync::{Arc, Mutex};

const GITHUB_URL: &str = "https://github.com/joaocastilho/wallp";
const RELEASES_URL: &str = "https://github.com/joaocastilho/wallp/releases";
const ISSUES_URL: &str = "https://github.com/joaocastilho/wallp/issues";
const UNSPLASH_DEV_URL: &str = "https://unsplash.com/oauth/applications";

const BG_CANVAS: Color32 = Color32::from_rgb(15, 18, 25);
const BG_CARD: Color32 = Color32::from_rgb(24, 29, 40);
const BG_ELEVATED: Color32 = Color32::from_rgb(33, 40, 54);
const BORDER_SUBTLE: Color32 = Color32::from_rgb(46, 55, 74);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(241, 245, 249);
const TEXT_MUTED: Color32 = Color32::from_rgb(148, 163, 184);
const ACCENT: Color32 = Color32::from_rgb(99, 102, 241);
const ACCENT_HOVER: Color32 = Color32::from_rgb(129, 140, 248);
const SUCCESS: Color32 = Color32::from_rgb(16, 185, 129);
const DANGER: Color32 = Color32::from_rgb(244, 63, 94);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiPage {
    Setup,
    Info,
    About,
}

impl UiPage {
    #[must_use]
    pub fn from_str_arg(s: &str) -> Option<Self> {
        match s.trim().to_lowercase().as_str() {
            "setup" | "settings" => Some(Self::Setup),
            "info" => Some(Self::Info),
            "about" => Some(Self::About),
            _ => None,
        }
    }
}

/// Launch a native cross-platform GUI window for Setup, Info, or About.
///
/// # Errors
///
/// Returns an error if the native GUI window fails to initialize.
pub fn run(page: UiPage) -> Result<()> {
    let (title, size, min_size) = match page {
        UiPage::Setup => ("Wallp — Settings", [560.0, 700.0], [460.0, 520.0]),
        UiPage::Info => ("Wallp — Current Wallpaper", [540.0, 580.0], [440.0, 440.0]),
        UiPage::About => ("About Wallp", [420.0, 400.0], [360.0, 340.0]),
    };

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size(size)
        .with_min_inner_size(min_size);

    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };

    eframe::run_native(
        title,
        options,
        Box::new(move |cc| {
            apply_theme(&cc.egui_ctx);
            let app: Box<dyn eframe::App> = match page {
                UiPage::Setup => Box::new(SetupApp::new()),
                UiPage::Info => Box::new(InfoApp::new(cc.egui_ctx.clone())),
                UiPage::About => Box::new(AboutApp::new(&cc.egui_ctx)),
            };
            Ok(app)
        }),
    )
    .map_err(|e| anyhow::anyhow!("Failed to launch GUI window: {e}"))
}

fn load_embedded_icon_rgba() -> Option<(Vec<u8>, u32, u32)> {
    let bytes = include_bytes!("../icon.png");
    let img = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    Some((img.into_raw(), w, h))
}

fn load_window_icon() -> Option<egui::IconData> {
    let (rgba, width, height) = load_embedded_icon_rgba()?;
    Some(egui::IconData {
        rgba,
        width,
        height,
    })
}

fn load_app_icon_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let (rgba, width, height) = load_embedded_icon_rgba()?;
    let color_image =
        egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], &rgba);
    Some(ctx.load_texture("wallp_app_icon", color_image, egui::TextureOptions::LINEAR))
}

fn apply_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG_CANVAS;
    visuals.window_fill = BG_CANVAS;
    visuals.extreme_bg_color = Color32::from_rgb(12, 15, 22);
    visuals.faint_bg_color = BG_CARD;
    visuals.override_text_color = Some(TEXT_PRIMARY);
    visuals.hyperlink_color = ACCENT_HOVER;

    visuals.widgets.noninteractive.bg_fill = BG_CARD;
    visuals.widgets.noninteractive.weak_bg_fill = BG_CARD;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);

    visuals.widgets.inactive.bg_fill = BG_ELEVATED;
    visuals.widgets.inactive.weak_bg_fill = BG_ELEVATED;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);

    visuals.widgets.hovered.bg_fill = Color32::from_rgb(44, 53, 72);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(44, 53, 72);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT_HOVER);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);

    visuals.widgets.active.bg_fill = ACCENT;
    visuals.widgets.active.weak_bg_fill = ACCENT;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT_HOVER);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);

    visuals.selection.bg_fill = ACCENT;
    visuals.selection.stroke = Stroke::new(1.0, ACCENT_HOVER);

    ctx.set_visuals(visuals);

    let mut style = (*ctx.global_style()).clone();
    style.spacing.item_spacing = Vec2::new(10.0, 10.0);
    style.spacing.button_padding = Vec2::new(14.0, 7.0);
    style.spacing.window_margin = Margin::same(16);
    ctx.set_global_style(style);
}

fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(14))
}

fn section_title(ui: &mut egui::Ui, title: &str, subtitle: &str) {
    ui.label(RichText::new(title).size(15.0).strong().color(TEXT_PRIMARY));
    if !subtitle.is_empty() {
        ui.label(RichText::new(subtitle).size(12.0).color(TEXT_MUTED));
    }
    ui.add_space(4.0);
}

fn pill_button(ui: &mut egui::Ui, label: &str, selected: bool) -> egui::Response {
    let fill = if selected { ACCENT } else { BG_ELEVATED };
    let text_color = if selected {
        Color32::WHITE
    } else {
        TEXT_PRIMARY
    };
    let stroke = if selected {
        Stroke::new(1.0, ACCENT_HOVER)
    } else {
        Stroke::new(1.0, BORDER_SUBTLE)
    };
    ui.add(
        egui::Button::new(RichText::new(label).color(text_color).size(13.0))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(8)),
    )
}

fn primary_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(
            RichText::new(label)
                .color(Color32::WHITE)
                .strong()
                .size(13.5),
        )
        .fill(ACCENT)
        .stroke(Stroke::new(1.0, ACCENT_HOVER))
        .corner_radius(CornerRadius::same(8))
        .min_size(Vec2::new(110.0, 34.0)),
    )
}

// ============================================================================
// Setup / Settings Window
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RetentionMode {
    Immediate,
    Days,
    Forever,
}

#[allow(clippy::struct_excessive_bools)]
struct SetupApp {
    access_key: String,
    show_key: bool,
    interval_input: String,
    selected_defaults: Vec<(String, String, bool)>,
    custom_collections: Vec<(String, String, bool)>,
    new_custom_id: String,
    new_custom_label: String,
    retention_mode: RetentionMode,
    retention_days: u64,
    seasonal_enabled: bool,
    hemisphere: Hemisphere,
    seasonal_ratio: u8,
    mood: Mood,
    min_width: u32,
    lockscreen_enabled: bool,
    autostart_enabled: bool,
    initial_autostart: bool,
    status: Option<(bool, String)>,
}

impl SetupApp {
    fn new() -> Self {
        let data = AppData::load().unwrap_or_default();
        let cfg = &data.config;

        let defaults = cli::default_collections_info();
        let selected_defaults = defaults
            .into_iter()
            .map(|(id, name)| {
                let checked = cfg.collections.contains(&id);
                (id, name, checked)
            })
            .collect();

        let custom_collections = cfg
            .custom_collections
            .iter()
            .map(|(id, label)| {
                let checked = cfg.collections.contains(id);
                (id.clone(), label.clone(), checked)
            })
            .collect();

        let (retention_mode, retention_days) = match cfg.retention_days {
            None => (RetentionMode::Forever, 7),
            Some(0) => (RetentionMode::Immediate, 7),
            Some(n) => (RetentionMode::Days, n),
        };

        let autostart = cli::is_autostart_enabled();

        Self {
            access_key: cfg.unsplash_access_key.clone(),
            show_key: false,
            interval_input: cli::format_interval(cfg.interval_minutes),
            selected_defaults,
            custom_collections,
            new_custom_id: String::new(),
            new_custom_label: String::new(),
            retention_mode,
            retention_days,
            seasonal_enabled: cfg.seasonal_enabled,
            hemisphere: cfg.hemisphere,
            seasonal_ratio: cfg.seasonal_ratio.min(100),
            mood: cfg.mood,
            min_width: cfg.min_width,
            lockscreen_enabled: cfg.lockscreen_enabled,
            autostart_enabled: autostart,
            initial_autostart: autostart,
            status: None,
        }
    }

    fn save(&mut self) {
        let trimmed_key = self.access_key.trim().to_string();
        if trimmed_key.is_empty() {
            self.status = Some((false, "Unsplash Access Key is required.".to_string()));
            return;
        }

        let interval_minutes = match cli::parse_interval_str(&self.interval_input) {
            Ok(m) if m >= 30 => m,
            Ok(_) => {
                self.status = Some((
                    false,
                    "Update interval must be at least 30 minutes (e.g., 30m, 1h, 1d).".to_string(),
                ));
                return;
            }
            Err(e) => {
                self.status = Some((false, format!("Invalid interval: {e}")));
                return;
            }
        };

        let mut collections: Vec<String> = self
            .selected_defaults
            .iter()
            .filter(|(_, _, checked)| *checked)
            .map(|(id, _, _)| id.clone())
            .collect();

        let mut custom_list = Vec::new();
        for (id, label, checked) in &self.custom_collections {
            custom_list.push((id.clone(), label.clone()));
            if *checked && !collections.contains(id) {
                collections.push(id.clone());
            }
        }

        if collections.is_empty() && !self.seasonal_enabled {
            self.status = Some((
                false,
                "Enable Seasonal Mode or select at least one collection.".to_string(),
            ));
            return;
        }

        let retention_days = match self.retention_mode {
            RetentionMode::Immediate => Some(0),
            RetentionMode::Days => Some(self.retention_days.max(1)),
            RetentionMode::Forever => None,
        };

        let mut app_data = AppData::load().unwrap_or_default();
        app_data.config.unsplash_access_key = trimmed_key;
        app_data.config.interval_minutes = interval_minutes;
        app_data.config.collections = collections;
        app_data.config.custom_collections = custom_list;
        app_data.config.retention_days = retention_days;
        app_data.config.seasonal_enabled = self.seasonal_enabled;
        app_data.config.hemisphere = self.hemisphere;
        app_data.config.seasonal_ratio = self.seasonal_ratio.min(100);
        app_data.config.mood = self.mood;
        app_data.config.min_width = self.min_width;
        app_data.config.lockscreen_enabled = self.lockscreen_enabled;

        if let Err(e) = app_data.save() {
            self.status = Some((false, format!("Failed to save config: {e}")));
            return;
        }

        if self.autostart_enabled != self.initial_autostart
            && let Ok(exe) = std::env::current_exe()
        {
            if let Err(e) = cli::setup_autostart(self.autostart_enabled, &exe) {
                self.status = Some((
                    false,
                    format!("Saved settings, but autostart update failed: {e}"),
                ));
                return;
            }
            self.initial_autostart = self.autostart_enabled;
        }

        self.status = Some((true, "Settings saved successfully.".to_string()));
    }

    fn render_api_card(&mut self, ui: &mut egui::Ui) {
        card_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Unsplash API").size(15.0).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.hyperlink_to("Get free API key ↗", UNSPLASH_DEV_URL);
                });
            });
            ui.label(
                RichText::new("Required to fetch curated high-resolution wallpapers.")
                    .size(12.0)
                    .color(TEXT_MUTED),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let edit = egui::TextEdit::singleline(&mut self.access_key)
                    .password(!self.show_key)
                    .hint_text("Paste your Unsplash Access Key")
                    .desired_width(ui.available_width() - 74.0);
                ui.add(edit);
                let toggle_label = if self.show_key { "Hide" } else { "Show" };
                if ui.button(toggle_label).clicked() {
                    self.show_key = !self.show_key;
                }
            });
        });
    }

    fn render_seasonal_card(&mut self, ui: &mut egui::Ui) {
        card_frame().show(ui, |ui| {
            let detected = Season::current(self.hemisphere);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Seasonal & Mood").size(15.0).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("Current season: {detected}"))
                            .size(12.0)
                            .color(ACCENT_HOVER),
                    );
                });
            });
            ui.label(
                RichText::new("Match wallpapers to your local season and time of day.")
                    .size(12.0)
                    .color(TEXT_MUTED),
            );
            ui.add_space(6.0);

            ui.checkbox(
                &mut self.seasonal_enabled,
                "Enable seasonal awareness (filters out off-season scenes)",
            );

            if self.seasonal_enabled {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Hemisphere:").color(TEXT_MUTED));
                    if pill_button(ui, "Northern", self.hemisphere == Hemisphere::North).clicked() {
                        self.hemisphere = Hemisphere::North;
                    }
                    if pill_button(ui, "Southern", self.hemisphere == Hemisphere::South).clicked() {
                        self.hemisphere = Hemisphere::South;
                    }
                });

                ui.horizontal(|ui| {
                    ui.label(RichText::new("Seasonal mix:").color(TEXT_MUTED));
                    ui.add(
                        egui::Slider::new(&mut self.seasonal_ratio, 0..=100)
                            .suffix("% seasonal"),
                    );
                });
            }

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Mood:").color(TEXT_MUTED));
                for (m, label) in [
                    (Mood::Auto, "Auto"),
                    (Mood::Dark, "Dark"),
                    (Mood::Bright, "Bright"),
                    (Mood::Any, "Any"),
                ] {
                    if pill_button(ui, label, self.mood == m).clicked() {
                        self.mood = m;
                    }
                }
            });
            if self.mood == Mood::Auto {
                let resolved = selector::current_resolved_mood(Mood::Auto);
                ui.label(
                    RichText::new(format!(
                        "Auto prefers darker wallpapers at night and brighter ones during the day (currently: {resolved})."
                    ))
                    .size(11.5)
                    .color(TEXT_MUTED),
                );
            }

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Min resolution:").color(TEXT_MUTED));
                for (w, label) in [
                    (0, "Any"),
                    (1920, "1080p"),
                    (2560, "1440p"),
                    (3840, "4K"),
                ] {
                    if pill_button(ui, label, self.min_width == w).clicked() {
                        self.min_width = w;
                    }
                }
            });
        });
    }

    fn render_schedule_card(&mut self, ui: &mut egui::Ui) {
        card_frame().show(ui, |ui| {
            section_title(
                ui,
                "Schedule & Storage",
                "Control how often wallpapers change and how long old files are kept.",
            );

            ui.horizontal(|ui| {
                ui.label(RichText::new("Update every:").color(TEXT_MUTED));
                for preset in ["30m", "1h", "6h", "12h", "1d"] {
                    let active = self.interval_input.trim().eq_ignore_ascii_case(preset);
                    if pill_button(ui, preset, active).clicked() {
                        self.interval_input = preset.to_string();
                    }
                }
                ui.add(
                    egui::TextEdit::singleline(&mut self.interval_input)
                        .desired_width(56.0)
                        .hint_text("1d"),
                );
            });

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Keep history:").color(TEXT_MUTED));
                if pill_button(ui, "Days", self.retention_mode == RetentionMode::Days).clicked() {
                    self.retention_mode = RetentionMode::Days;
                }
                if pill_button(ui, "Forever", self.retention_mode == RetentionMode::Forever)
                    .clicked()
                {
                    self.retention_mode = RetentionMode::Forever;
                }
                if pill_button(
                    ui,
                    "Delete old",
                    self.retention_mode == RetentionMode::Immediate,
                )
                .clicked()
                {
                    self.retention_mode = RetentionMode::Immediate;
                }

                if self.retention_mode == RetentionMode::Days {
                    ui.add(
                        egui::DragValue::new(&mut self.retention_days)
                            .range(1..=365)
                            .suffix(" days"),
                    );
                }
            });
        });
    }

    fn render_collections_card(&mut self, ui: &mut egui::Ui) {
        card_frame().show(ui, |ui| {
            section_title(
                ui,
                "Collections",
                "Used alongside seasonal queries (or exclusively if seasonal mode is off).",
            );

            ui.horizontal_wrapped(|ui| {
                for (id, name, checked) in &mut self.selected_defaults {
                    ui.checkbox(checked, format!("{name} ({id})"));
                }
            });

            if !self.custom_collections.is_empty() {
                ui.add_space(4.0);
                let mut to_remove = None;
                for (idx, (id, label, checked)) in self.custom_collections.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.checkbox(checked, format!("{label} ({id})"));
                        if ui
                            .small_button(RichText::new("×").color(DANGER))
                            .on_hover_text("Remove custom collection")
                            .clicked()
                        {
                            to_remove = Some(idx);
                        }
                    });
                }
                if let Some(idx) = to_remove {
                    self.custom_collections.remove(idx);
                }
            }

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_custom_id)
                        .hint_text("Collection ID")
                        .desired_width(130.0),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_custom_label)
                        .hint_text("Label (optional)")
                        .desired_width(170.0),
                );
                if ui.button("+ Add").clicked() {
                    let id = self.new_custom_id.trim().to_string();
                    if !id.is_empty()
                        && !self.custom_collections.iter().any(|(cid, _, _)| cid == &id)
                    {
                        let label = if self.new_custom_label.trim().is_empty() {
                            format!("Collection {id}")
                        } else {
                            self.new_custom_label.trim().to_string()
                        };
                        self.custom_collections.push((id, label, true));
                        self.new_custom_id.clear();
                        self.new_custom_label.clear();
                    }
                }
            });
        });
    }

    fn render_system_card(&mut self, ui: &mut egui::Ui) {
        card_frame().show(ui, |ui| {
            section_title(ui, "System", "Desktop integration preferences.");
            ui.checkbox(
                &mut self.autostart_enabled,
                "Launch Wallp automatically on login",
            );
            #[cfg(target_os = "windows")]
            {
                ui.checkbox(
                    &mut self.lockscreen_enabled,
                    "Sync desktop wallpaper to Windows LockScreen",
                );
            }
        });
    }
}

impl eframe::App for SetupApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        egui::Panel::bottom("setup_footer")
            .frame(
                egui::Frame::new()
                    .fill(BG_CARD)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                    .inner_margin(Margin::symmetric(16, 12)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if let Some((ok, msg)) = &self.status {
                        let color = if *ok { SUCCESS } else { DANGER };
                        let prefix = if *ok { "✓ " } else { "⚠ " };
                        ui.label(
                            RichText::new(format!("{prefix}{msg}"))
                                .color(color)
                                .size(12.5),
                        );
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if primary_button(ui, "Save Settings").clicked() {
                            self.save();
                        }
                        if ui
                            .add(egui::Button::new("Close").min_size(Vec2::new(80.0, 34.0)))
                            .clicked()
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    });
                });
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BG_CANVAS)
                    .inner_margin(Margin::same(16)),
            )
            .show(ui, |ui| {
                ui.label(RichText::new("Wallp Settings").size(22.0).strong());
                ui.label(
                    RichText::new(
                        "Configure your wallpaper preferences, seasonal matching, and schedule.",
                    )
                    .size(12.5)
                    .color(TEXT_MUTED),
                );
                ui.add_space(10.0);

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.render_api_card(ui);
                        ui.add_space(10.0);
                        self.render_seasonal_card(ui);
                        ui.add_space(10.0);
                        self.render_schedule_card(ui);
                        ui.add_space(10.0);
                        self.render_collections_card(ui);
                        ui.add_space(10.0);
                        self.render_system_card(ui);
                        ui.add_space(6.0);
                    });
            });
    }
}

// ============================================================================
// Info Window (Current Wallpaper Preview + Controls)
// ============================================================================

struct LoadedPreview {
    wallpaper_id: String,
    image: egui::ColorImage,
}

struct InfoShared {
    busy: bool,
    status_error: Option<String>,
    pending_preview: Option<LoadedPreview>,
    needs_reload: bool,
}

struct InfoApp {
    ctx: egui::Context,
    wallpaper: Option<Wallpaper>,
    season: Season,
    mood: Mood,
    texture: Option<egui::TextureHandle>,
    loaded_id: Option<String>,
    shared: Arc<Mutex<InfoShared>>,
}

impl InfoApp {
    fn new(ctx: egui::Context) -> Self {
        let shared = Arc::new(Mutex::new(InfoShared {
            busy: false,
            status_error: None,
            pending_preview: None,
            needs_reload: false,
        }));
        let mut app = Self {
            ctx,
            wallpaper: None,
            season: Season::Winter,
            mood: Mood::Auto,
            texture: None,
            loaded_id: None,
            shared,
        };
        app.reload_metadata();
        app
    }

    fn reload_metadata(&mut self) {
        let data = AppData::load().unwrap_or_default();
        self.season = Season::current(data.config.hemisphere);
        self.mood = selector::current_resolved_mood(data.config.mood);
        self.wallpaper = manager::get_current_wallpaper().ok().flatten();

        if let Some(w) = &self.wallpaper {
            if self.loaded_id.as_deref() != Some(w.id.as_str()) {
                self.loaded_id = Some(w.id.clone());
                self.texture = None;
                Self::spawn_preview_loader(
                    w.id.clone(),
                    w.filename.clone(),
                    Arc::clone(&self.shared),
                    self.ctx.clone(),
                );
            }
        } else {
            self.loaded_id = None;
            self.texture = None;
        }
    }

    fn spawn_preview_loader(
        id: String,
        filename: String,
        shared: Arc<Mutex<InfoShared>>,
        ctx: egui::Context,
    ) {
        std::thread::spawn(move || {
            let Ok(data_dir) = AppData::get_data_dir() else {
                return;
            };
            let path = data_dir.join("wallpapers").join(filename);
            let Ok(img) = image::open(&path) else {
                return;
            };
            let resized = img.thumbnail(960, 540).into_rgba8();
            let (w, h) = resized.dimensions();
            let color_image = egui::ColorImage::from_rgba_unmultiplied(
                [w as usize, h as usize],
                &resized.into_raw(),
            );

            if let Ok(mut guard) = shared.lock() {
                guard.pending_preview = Some(LoadedPreview {
                    wallpaper_id: id,
                    image: color_image,
                });
            }
            ctx.request_repaint();
        });
    }

    fn trigger_action<F, Fut>(&self, action: F)
    where
        F: FnOnce() -> Fut + Send + 'static,
        Fut: std::future::Future<Output = Result<()>> + Send + 'static,
    {
        if let Ok(mut guard) = self.shared.lock() {
            if guard.busy {
                return;
            }
            guard.busy = true;
            guard.status_error = None;
        }

        let shared = Arc::clone(&self.shared);
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let outcome = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| anyhow::anyhow!("Failed to create runtime: {e}"))
                .and_then(|rt| rt.block_on(action()));

            if let Ok(mut guard) = shared.lock() {
                guard.busy = false;
                match outcome {
                    Ok(()) => guard.needs_reload = true,
                    Err(e) => guard.status_error = Some(e.to_string()),
                }
            }
            ctx.request_repaint();
        });
    }
}

impl eframe::App for InfoApp {
    #[allow(clippy::too_many_lines)]
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        // Pull any completed background work
        let (busy, status_error, should_reload, preview) =
            self.shared
                .lock()
                .map_or((false, None, false, None), |mut guard| {
                    let reload = guard.needs_reload;
                    guard.needs_reload = false;
                    (
                        guard.busy,
                        guard.status_error.clone(),
                        reload,
                        guard.pending_preview.take(),
                    )
                });

        if should_reload {
            self.reload_metadata();
        }
        if let Some(loaded) = preview
            && self.loaded_id.as_deref() == Some(loaded.wallpaper_id.as_str())
        {
            self.texture = Some(ctx.load_texture(
                format!("preview_{}", loaded.wallpaper_id),
                loaded.image,
                egui::TextureOptions::LINEAR,
            ));
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG_CANVAS).inner_margin(Margin::same(16)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Current Wallpaper").size(20.0).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{} · {} mood", self.season, self.mood))
                                .size(12.0)
                                .color(ACCENT_HOVER),
                        );
                    });
                });
                ui.add_space(10.0);

                // Preview frame
                let preview_width = ui.available_width();
                let preview_height = (preview_width * 9.0 / 16.0).min(270.0);
                card_frame()
                    .inner_margin(Margin::same(6))
                    .show(ui, |ui| {
                        if let Some(tex) = &self.texture {
                            ui.add(
                                egui::Image::new(tex)
                                    .fit_to_exact_size(Vec2::new(preview_width - 14.0, preview_height))
                                    .corner_radius(CornerRadius::same(8)),
                            );
                        } else {
                            let (rect, _) = ui.allocate_exact_size(
                                Vec2::new(preview_width - 14.0, preview_height),
                                egui::Sense::hover(),
                            );
                            ui.painter().rect_filled(rect, 8.0, BG_ELEVATED);
                            let msg = if self.wallpaper.is_some() {
                                "Loading preview…"
                            } else {
                                "No wallpaper applied yet"
                            };
                            ui.painter().text(
                                rect.center(),
                                egui::Align2::CENTER_CENTER,
                                msg,
                                egui::FontId::proportional(14.0),
                                TEXT_MUTED,
                            );
                        }
                    });

                ui.add_space(10.0);

                // Metadata card
                card_frame().show(ui, |ui| {
                    if let Some(w) = &self.wallpaper {
                        let title = w
                            .title
                            .as_deref()
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or("Untitled Wallpaper");
                        ui.label(RichText::new(title).size(16.0).strong());
                        ui.add_space(2.0);

                        if let Some(author) = &w.author {
                            ui.label(
                                RichText::new(format!("Photo by {author} on Unsplash"))
                                    .size(13.0)
                                    .color(TEXT_MUTED),
                            );
                        }

                        let applied_fmt = DateTime::parse_from_rfc3339(&w.applied_at).map_or_else(
                            |_| w.applied_at.clone(),
                            |dt| dt.format("%b %d, %Y at %l:%M %p").to_string(),
                        );
                        ui.label(
                            RichText::new(format!("Applied: {applied_fmt}"))
                                .size(12.0)
                                .color(TEXT_MUTED),
                        );

                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if let Some(url) = &w.url {
                                ui.hyperlink_to("View on Unsplash ↗", url);
                            }
                            ui.add_space(12.0);
                            if ui.button("Open Wallpapers Folder").clicked()
                                && let Ok(data_dir) = AppData::get_data_dir()
                            {
                                let _ = open::that(data_dir.join("wallpapers"));
                            }
                        });
                    } else {
                        ui.label(
                            RichText::new("No wallpaper in history yet. Click New Wallpaper below to fetch one.")
                                .color(TEXT_MUTED),
                        );
                    }
                });

                ui.add_space(12.0);

                if let Some(err) = status_error {
                    ui.label(RichText::new(format!("⚠ {err}")).color(DANGER).size(12.5));
                    ui.add_space(4.0);
                }

                // Controls bar
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(!busy, |ui| {
                        if ui.button("◀ Previous").clicked() {
                            self.trigger_action(manager::prev);
                        }
                        if ui.button("Next ▶").clicked() {
                            self.trigger_action(manager::next);
                        }
                        if primary_button(ui, "New Wallpaper").clicked() {
                            self.trigger_action(manager::new);
                        }
                    });

                    if busy {
                        ui.spinner();
                        ui.label(RichText::new("Updating…").color(TEXT_MUTED).size(12.5));
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    });
                });
            });
    }
}

// ============================================================================
// About Window
// ============================================================================

struct AboutApp {
    icon_texture: Option<egui::TextureHandle>,
}

impl AboutApp {
    fn new(ctx: &egui::Context) -> Self {
        Self {
            icon_texture: load_app_icon_texture(ctx),
        }
    }
}

impl eframe::App for AboutApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG_CANVAS).inner_margin(Margin::same(22)))
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(6.0);

                    if let Some(tex) = &self.icon_texture {
                        ui.add(
                            egui::Image::new(tex)
                                .fit_to_exact_size(Vec2::splat(72.0))
                                .corner_radius(CornerRadius::same(16)),
                        );
                        ui.add_space(10.0);
                    }

                    ui.label(RichText::new("Wallp").size(26.0).strong());
                    ui.add_space(2.0);

                    egui::Frame::new()
                        .fill(BG_ELEVATED)
                        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(Margin::symmetric(10, 3))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!("Version {}", env!("CARGO_PKG_VERSION")))
                                    .size(12.5)
                                    .color(ACCENT_HOVER)
                                    .strong(),
                            );
                        });

                    ui.add_space(12.0);
                    ui.label(
                        RichText::new(
                            "A lightweight, seasonally aware desktop wallpaper manager powered by Unsplash.",
                        )
                        .size(13.0)
                        .color(TEXT_MUTED),
                    );

                    ui.add_space(16.0);

                    card_frame().show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.hyperlink_to(
                                RichText::new("GitHub Repository ↗").size(14.0).strong(),
                                GITHUB_URL,
                            );
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.add_space(56.0);
                                ui.hyperlink_to("Releases ↗", RELEASES_URL);
                                ui.label(RichText::new("·").color(TEXT_MUTED));
                                ui.hyperlink_to("Report an Issue ↗", ISSUES_URL);
                            });
                        });
                    });

                    ui.add_space(14.0);
                    ui.label(
                        RichText::new(format!("Built: {}", env!("BUILD_DATETIME")))
                            .size(11.5)
                            .color(TEXT_MUTED),
                    );
                    ui.label(
                        RichText::new("MIT License · Created by Joao Castilho")
                            .size(11.5)
                            .color(TEXT_MUTED),
                    );

                    ui.add_space(14.0);
                    if ui
                        .add(egui::Button::new("Close").min_size(Vec2::new(100.0, 32.0)))
                        .clicked()
                    {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ui_page_parsing() {
        assert_eq!(UiPage::from_str_arg("setup"), Some(UiPage::Setup));
        assert_eq!(UiPage::from_str_arg("settings"), Some(UiPage::Setup));
        assert_eq!(UiPage::from_str_arg("INFO"), Some(UiPage::Info));
        assert_eq!(UiPage::from_str_arg("about"), Some(UiPage::About));
        assert_eq!(UiPage::from_str_arg("unknown"), None);
    }
}
