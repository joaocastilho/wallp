use crate::cli;
use crate::config::{AppData, Hemisphere, Mood, Wallpaper};
use crate::manager;
use crate::selector::{self, Season};
use anyhow::Result;
use chrono::DateTime;
use eframe::egui::{
    self, Color32, CornerRadius, FontId, Margin, RichText, Stroke, TextStyle, Vec2,
};
use std::sync::{Arc, Mutex};

const GITHUB_URL: &str = "https://github.com/joaocastilho/wallp";
const UNSPLASH_DEV_URL: &str = "https://unsplash.com/oauth/applications";

const BG_CANVAS: Color32 = Color32::from_rgb(15, 18, 25);
const BG_CARD: Color32 = Color32::from_rgb(24, 29, 41);
const BG_INPUT: Color32 = Color32::from_rgb(17, 21, 32);
const BG_ELEVATED: Color32 = Color32::from_rgb(34, 41, 58);
const BG_HOVER: Color32 = Color32::from_rgb(46, 56, 78);
const BORDER_SUBTLE: Color32 = Color32::from_rgb(48, 58, 80);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(243, 246, 252);
const TEXT_MUTED: Color32 = Color32::from_rgb(176, 188, 208);
const ACCENT: Color32 = Color32::from_rgb(99, 102, 241);
const ACCENT_HOVER: Color32 = Color32::from_rgb(129, 140, 248);
const ACCENT_SOFT_BG: Color32 = Color32::from_rgb(33, 38, 66);
const SUCCESS: Color32 = Color32::from_rgb(52, 211, 153);
const DANGER: Color32 = Color32::from_rgb(251, 113, 133);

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
        UiPage::Setup => ("Wallp - Settings", [640.0, 760.0], [540.0, 560.0]),
        UiPage::Info => ("Wallp - Current Wallpaper", [600.0, 690.0], [500.0, 560.0]),
        UiPage::About => ("About Wallp", [440.0, 515.0], [400.0, 490.0]),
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
            load_native_font(&cc.egui_ctx);
            apply_theme(&cc.egui_ctx);
            let inner: Box<dyn eframe::App> = match page {
                UiPage::Setup => Box::new(SetupApp::new()),
                UiPage::Info => Box::new(InfoApp::new(cc.egui_ctx.clone())),
                UiPage::About => Box::new(AboutApp::new(&cc.egui_ctx)),
            };
            if let Ok(screenshot_path) = std::env::var("WALLP_SCREENSHOT_PATH")
                && !screenshot_path.is_empty()
            {
                let delay_frames = if page == UiPage::Info { 70 } else { 5 };
                let scroll_y = std::env::var("WALLP_SCREENSHOT_SCROLL")
                    .ok()
                    .and_then(|v| v.parse::<f32>().ok());
                return Ok(Box::new(ScreenshotWrapper {
                    inner,
                    path: std::path::PathBuf::from(screenshot_path),
                    frames: 0,
                    delay_frames,
                    scroll_y,
                    scrolled: false,
                    requested: false,
                }));
            }
            Ok(inner)
        }),
    )
    .map_err(|e| anyhow::anyhow!("Failed to launch GUI window: {e}"))
}

struct ScreenshotWrapper {
    inner: Box<dyn eframe::App>,
    path: std::path::PathBuf,
    frames: u32,
    delay_frames: u32,
    scroll_y: Option<f32>,
    scrolled: bool,
    requested: bool,
}

impl eframe::App for ScreenshotWrapper {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        if let Some(delta_y) = self.scroll_y
            && !self.scrolled
            && self.frames >= self.delay_frames.saturating_sub(4).max(2)
        {
            self.scrolled = true;
            raw_input
                .events
                .push(egui::Event::PointerMoved(egui::pos2(300.0, 350.0)));
            raw_input.events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: Vec2::new(0.0, delta_y),
                phase: egui::TouchPhase::Move,
                modifiers: egui::Modifiers::NONE,
                source: egui::MouseWheelSource::Wheel,
            });
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.inner.ui(ui, frame);
        self.frames += 1;
        let ctx = ui.ctx().clone();
        if !self.requested {
            if self.frames >= self.delay_frames {
                self.requested = true;
                let out_path = self.path.clone();
                let close_ctx = ctx.clone();
                ctx.request_screenshot(move |img: Arc<egui::ColorImage>| {
                    let [w, h] = img.resolution();
                    let mut raw = Vec::with_capacity(w * h * 4);
                    for p in img.pixels() {
                        raw.extend_from_slice(&p.to_array());
                    }
                    #[allow(clippy::cast_possible_truncation)]
                    if let Some(buf) = image::RgbaImage::from_raw(w as u32, h as u32, raw) {
                        let _ = buf.save(&out_path);
                    }
                    close_ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                });
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
    }
}

fn load_native_font(ctx: &egui::Context) {
    #[cfg(target_os = "windows")]
    let candidates = [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\arial.ttf",
    ];
    #[cfg(target_os = "macos")]
    let candidates = [
        "/System/Library/Fonts/SFNS.ttf",
        "/System/Library/Fonts/Helvetica.ttc",
    ];
    #[cfg(target_os = "linux")]
    let candidates = [
        "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
    ];

    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            let mut fonts = egui::FontDefinitions::default();
            fonts.font_data.insert(
                "native_sans".to_owned(),
                Arc::new(egui::FontData::from_owned(bytes)),
            );
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, "native_sans".to_owned());
            ctx.set_fonts(fonts);
            break;
        }
    }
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

fn build_dark_visuals() -> egui::Visuals {
    let mut visuals = egui::Visuals::dark();
    visuals.dark_mode = true;
    visuals.panel_fill = BG_CANVAS;
    visuals.window_fill = BG_CANVAS;
    visuals.extreme_bg_color = BG_INPUT;
    visuals.faint_bg_color = BG_CARD;
    visuals.override_text_color = Some(TEXT_PRIMARY);
    visuals.hyperlink_color = ACCENT_HOVER;

    visuals.widgets.noninteractive.bg_fill = BG_CARD;
    visuals.widgets.noninteractive.weak_bg_fill = BG_CARD;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);

    visuals.widgets.inactive.bg_fill = BG_ELEVATED;
    visuals.widgets.inactive.weak_bg_fill = BG_ELEVATED;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);

    visuals.widgets.hovered.bg_fill = BG_HOVER;
    visuals.widgets.hovered.weak_bg_fill = BG_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT_HOVER);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.5, Color32::WHITE);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);

    visuals.widgets.active.bg_fill = ACCENT;
    visuals.widgets.active.weak_bg_fill = ACCENT;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT_HOVER);
    visuals.widgets.active.fg_stroke = Stroke::new(1.5, Color32::WHITE);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);

    visuals.selection.bg_fill = ACCENT;
    visuals.selection.stroke = Stroke::new(1.0, ACCENT_HOVER);

    visuals
}

fn apply_theme(ctx: &egui::Context) {
    let visuals = build_dark_visuals();
    // Force our dark palette regardless of OS Light/Dark mode so text contrast never breaks
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, visuals.clone());
    ctx.set_visuals_of(egui::Theme::Light, visuals);

    let mut style = (*ctx.global_style()).clone();
    style.text_styles = [
        (TextStyle::Small, FontId::proportional(13.0)),
        (TextStyle::Body, FontId::proportional(15.0)),
        (TextStyle::Button, FontId::proportional(14.5)),
        (TextStyle::Heading, FontId::proportional(24.0)),
        (TextStyle::Monospace, FontId::monospace(14.0)),
    ]
    .into();
    style.spacing.item_spacing = Vec2::new(10.0, 10.0);
    style.spacing.button_padding = Vec2::new(14.0, 8.0);
    style.spacing.slider_width = 220.0;
    style.spacing.interact_size = Vec2::new(40.0, 32.0);
    style.spacing.window_margin = Margin::same(18);
    style.spacing.scroll = egui::style::ScrollStyle {
        floating: false,
        bar_width: 8.0,
        bar_inner_margin: 8.0,
        bar_outer_margin: 2.0,
        ..egui::style::ScrollStyle::solid()
    };
    ctx.set_global_style(style);
}

fn full_width_card(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    let available_w = ui.available_width();
    egui::Frame::new()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width((available_w - 34.0).max(200.0));
            add_contents(ui);
        });
}

fn section_title(ui: &mut egui::Ui, title: &str, subtitle: &str) {
    ui.label(RichText::new(title).size(17.0).strong().color(TEXT_PRIMARY));
    if !subtitle.is_empty() {
        ui.label(RichText::new(subtitle).size(13.5).color(TEXT_MUTED));
    }
    ui.add_space(6.0);
}

fn badge_pill(ui: &mut egui::Ui, text: &str) {
    egui::Frame::new()
        .fill(ACCENT_SOFT_BG)
        .stroke(Stroke::new(1.0, ACCENT))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::symmetric(12, 4))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(13.0).strong().color(ACCENT_HOVER));
        });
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
        egui::Button::new(RichText::new(label).color(text_color).size(14.0))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(8))
            .min_size(Vec2::new(0.0, 32.0)),
    )
}

fn secondary_button(ui: &mut egui::Ui, label: &str, min_width: f32) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).color(TEXT_PRIMARY).size(14.5))
            .fill(BG_ELEVATED)
            .stroke(Stroke::new(1.0, BORDER_SUBTLE))
            .corner_radius(CornerRadius::same(8))
            .min_size(Vec2::new(min_width, 36.0)),
    )
}

fn primary_button(ui: &mut egui::Ui, label: &str, min_width: f32) -> egui::Response {
    ui.add(
        egui::Button::new(
            RichText::new(label)
                .color(Color32::WHITE)
                .strong()
                .size(14.5),
        )
        .fill(ACCENT)
        .stroke(Stroke::new(1.0, ACCENT_HOVER))
        .corner_radius(CornerRadius::same(8))
        .min_size(Vec2::new(min_width, 36.0)),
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
        full_width_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Unsplash API")
                        .size(17.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.hyperlink_to(
                        RichText::new("Get free API key")
                            .size(13.5)
                            .color(ACCENT_HOVER),
                        UNSPLASH_DEV_URL,
                    );
                });
            });
            ui.label(
                RichText::new("Required to fetch curated high-resolution wallpapers.")
                    .size(13.5)
                    .color(TEXT_MUTED),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let input_w = (ui.available_width() - 92.0).max(180.0);
                ui.add_sized(
                    [input_w, 34.0],
                    egui::TextEdit::singleline(&mut self.access_key)
                        .password(!self.show_key)
                        .hint_text("Paste your Unsplash Access Key")
                        .margin(Margin::symmetric(10, 7)),
                );
                let toggle_label = if self.show_key { "Hide" } else { "Show" };
                if secondary_button(ui, toggle_label, 76.0).clicked() {
                    self.show_key = !self.show_key;
                }
            });
        });
    }

    fn render_seasonal_card(&mut self, ui: &mut egui::Ui) {
        full_width_card(ui, |ui| {
            let detected = Season::current(self.hemisphere);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Seasonal & Mood")
                        .size(17.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    badge_pill(ui, &format!("Season: {detected}"));
                });
            });
            ui.label(
                RichText::new("Match wallpapers to your local season and time of day.")
                    .size(13.5)
                    .color(TEXT_MUTED),
            );
            ui.add_space(6.0);

            ui.checkbox(
                &mut self.seasonal_enabled,
                RichText::new("Enable seasonal awareness (filters out off-season scenes)")
                    .size(14.5)
                    .color(TEXT_PRIMARY),
            );

            if self.seasonal_enabled {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Hemisphere").size(14.5).color(TEXT_MUTED));
                    ui.add_space(4.0);
                    if pill_button(ui, "Northern", self.hemisphere == Hemisphere::North).clicked() {
                        self.hemisphere = Hemisphere::North;
                    }
                    if pill_button(ui, "Southern", self.hemisphere == Hemisphere::South).clicked() {
                        self.hemisphere = Hemisphere::South;
                    }
                });

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Seasonal mix").size(14.5).color(TEXT_MUTED));
                    ui.add_space(4.0);
                    ui.add(
                        egui::Slider::new(&mut self.seasonal_ratio, 0..=100).suffix("% seasonal"),
                    );
                });
            }

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Mood").size(14.5).color(TEXT_MUTED));
                ui.add_space(4.0);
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
                        "Prefers darker wallpapers at night and brighter ones during the day (currently: {resolved})."
                    ))
                    .size(13.0)
                    .color(TEXT_MUTED),
                );
            }

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Min resolution").size(14.5).color(TEXT_MUTED));
                ui.add_space(4.0);
                for (w, label) in [(0, "Any"), (1920, "1080p"), (2560, "1440p"), (3840, "4K")] {
                    if pill_button(ui, label, self.min_width == w).clicked() {
                        self.min_width = w;
                    }
                }
            });
        });
    }

    fn render_schedule_card(&mut self, ui: &mut egui::Ui) {
        full_width_card(ui, |ui| {
            section_title(
                ui,
                "Schedule & Storage",
                "Control how often wallpapers change and how long old files are kept.",
            );

            ui.horizontal(|ui| {
                ui.label(RichText::new("Update every").size(14.5).color(TEXT_MUTED));
                ui.add_space(4.0);
                for preset in ["30m", "1h", "6h", "12h", "1d"] {
                    let active = self.interval_input.trim().eq_ignore_ascii_case(preset);
                    if pill_button(ui, preset, active).clicked() {
                        self.interval_input = preset.to_string();
                    }
                }
                ui.add_sized(
                    [64.0, 32.0],
                    egui::TextEdit::singleline(&mut self.interval_input)
                        .hint_text("1d")
                        .margin(Margin::symmetric(8, 6)),
                );
            });

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Keep history").size(14.5).color(TEXT_MUTED));
                ui.add_space(4.0);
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
        full_width_card(ui, |ui| {
            section_title(
                ui,
                "Collections",
                "Used alongside seasonal queries (or exclusively if seasonal mode is off).",
            );

            ui.horizontal_wrapped(|ui| {
                for (id, name, checked) in &mut self.selected_defaults {
                    ui.checkbox(
                        checked,
                        RichText::new(format!("{name} ({id})"))
                            .size(14.5)
                            .color(TEXT_PRIMARY),
                    );
                }
            });

            if !self.custom_collections.is_empty() {
                ui.add_space(6.0);
                let mut to_remove = None;
                for (idx, (id, label, checked)) in self.custom_collections.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.checkbox(
                            checked,
                            RichText::new(format!("{label} ({id})"))
                                .size(14.5)
                                .color(TEXT_PRIMARY),
                        );
                        if ui
                            .small_button(RichText::new("Remove").color(DANGER).size(13.0))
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

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add_sized(
                    [150.0, 32.0],
                    egui::TextEdit::singleline(&mut self.new_custom_id)
                        .hint_text("Collection ID")
                        .margin(Margin::symmetric(8, 6)),
                );
                ui.add_sized(
                    [200.0, 32.0],
                    egui::TextEdit::singleline(&mut self.new_custom_label)
                        .hint_text("Label (optional)")
                        .margin(Margin::symmetric(8, 6)),
                );
                if secondary_button(ui, "+ Add", 76.0).clicked() {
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
        full_width_card(ui, |ui| {
            section_title(ui, "System", "Desktop integration preferences.");
            ui.checkbox(
                &mut self.autostart_enabled,
                RichText::new("Launch Wallp automatically on login")
                    .size(14.5)
                    .color(TEXT_PRIMARY),
            );
            #[cfg(target_os = "windows")]
            {
                ui.checkbox(
                    &mut self.lockscreen_enabled,
                    RichText::new("Sync desktop wallpaper to Windows LockScreen")
                        .size(14.5)
                        .color(TEXT_PRIMARY),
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
                    .inner_margin(Margin::symmetric(20, 14)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if let Some((ok, msg)) = &self.status {
                        let color = if *ok { SUCCESS } else { DANGER };
                        ui.label(RichText::new(msg).color(color).size(14.0).strong());
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if primary_button(ui, "Save Settings", 136.0).clicked() {
                            self.save();
                        }
                        if secondary_button(ui, "Close", 88.0).clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    });
                });
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BG_CANVAS)
                    .inner_margin(Margin::same(20)),
            )
            .show(ui, |ui| {
                ui.label(
                    RichText::new("Wallp Settings")
                        .size(24.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.label(
                    RichText::new(
                        "Configure your wallpaper preferences, seasonal matching, and schedule.",
                    )
                    .size(14.0)
                    .color(TEXT_MUTED),
                );
                ui.add_space(12.0);

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.render_api_card(ui);
                        ui.add_space(12.0);
                        self.render_seasonal_card(ui);
                        ui.add_space(12.0);
                        self.render_schedule_card(ui);
                        ui.add_space(12.0);
                        self.render_collections_card(ui);
                        ui.add_space(12.0);
                        self.render_system_card(ui);
                        ui.add_space(8.0);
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
            let resized = img
                .resize(1120, 630, image::imageops::FilterType::Triangle)
                .into_rgba8();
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
    #[allow(clippy::too_many_lines)]
    fn render(&mut self, ui: &mut egui::Ui) -> f32 {
        let ctx = ui.ctx().clone();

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

        egui::Panel::bottom("info_footer")
            .frame(
                egui::Frame::new()
                    .fill(BG_CARD)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                    .inner_margin(Margin::symmetric(20, 14)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(!busy, |ui| {
                        if secondary_button(ui, "< Previous", 104.0).clicked() {
                            self.trigger_action(manager::prev);
                        }
                        if secondary_button(ui, "Next >", 88.0).clicked() {
                            self.trigger_action(manager::next);
                        }
                        if primary_button(ui, "New Wallpaper", 136.0).clicked() {
                            self.trigger_action(manager::new);
                        }
                    });

                    if busy {
                        ui.spinner();
                        ui.label(RichText::new("Updating...").color(TEXT_MUTED).size(13.5));
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if secondary_button(ui, "Close", 84.0).clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    });
                });
            });

        let mut scroll_offset_y = 0.0;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG_CANVAS).inner_margin(Margin::same(20)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Current Wallpaper")
                            .size(23.0)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        badge_pill(ui, &format!("{}  |  {} mood", self.season, self.mood));
                    });
                });
                ui.add_space(12.0);

                let scroll_id = ("info_scroll", self.loaded_id.as_deref().unwrap_or("none"));
                let scroll_out = egui::ScrollArea::vertical()
                    .id_salt(scroll_id)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        // Preview frame (full width, centered image for any aspect ratio)
                        let preview_w = ui.available_width();
                        let inner_w = (preview_w - 18.0).max(200.0);
                        let preview_h = (inner_w * 9.0 / 16.0).min(300.0);
                        egui::Frame::new()
                            .fill(BG_CARD)
                            .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(Margin::same(8))
                            .show(ui, |ui| {
                                ui.set_width(inner_w);
                                if let Some(tex) = &self.texture {
                                    ui.vertical_centered(|ui| {
                                        ui.add(
                                            egui::Image::new(tex)
                                                .max_size(Vec2::new(inner_w, preview_h))
                                                .corner_radius(CornerRadius::same(8)),
                                        );
                                    });
                                } else {
                                    let (rect, _) = ui.allocate_exact_size(
                                        Vec2::new(inner_w, preview_h),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().rect_filled(rect, 8.0, BG_ELEVATED);
                                    let msg = if self.wallpaper.is_some() {
                                        "Loading preview..."
                                    } else {
                                        "No wallpaper applied yet"
                                    };
                                    ui.painter().text(
                                        rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        msg,
                                        FontId::proportional(15.0),
                                        TEXT_MUTED,
                                    );
                                }
                            });

                        ui.add_space(12.0);

                        // Metadata card (full width)
                        full_width_card(ui, |ui| {
                            if let Some(w) = &self.wallpaper {
                                let title = w
                                    .title
                                    .as_deref()
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or("Untitled Wallpaper");
                                let is_long = is_long_description(title);
                                let title_text = if is_long {
                                    RichText::new(title).size(15.5).color(TEXT_PRIMARY)
                                } else {
                                    RichText::new(title).size(19.0).strong().color(TEXT_PRIMARY)
                                };
                                ui.label(title_text);
                                ui.add_space(if is_long { 8.0 } else { 4.0 });

                                if let Some(author) = &w.author {
                                    ui.label(
                                        RichText::new(format!("Photo by {author} on Unsplash"))
                                            .size(14.5)
                                            .color(TEXT_MUTED),
                                    );
                                }

                                let applied_fmt =
                                    DateTime::parse_from_rfc3339(&w.applied_at).map_or_else(
                                        |_| w.applied_at.clone(),
                                        |dt| dt.format("%b %d, %Y at %l:%M %p").to_string(),
                                    );
                                ui.label(
                                    RichText::new(format!("Applied: {applied_fmt}"))
                                        .size(13.5)
                                        .color(TEXT_MUTED),
                                );

                                ui.add_space(10.0);
                                ui.horizontal_wrapped(|ui| {
                                    if let Some(url) = &w.url
                                        && secondary_button(ui, "View on Unsplash", 148.0).clicked()
                                    {
                                        let _ = open::that(url);
                                    }
                                    if secondary_button(ui, "Open Wallpapers Folder", 180.0)
                                        .clicked()
                                        && let Ok(data_dir) = AppData::get_data_dir()
                                    {
                                        let _ = open::that(data_dir.join("wallpapers"));
                                    }
                                });
                            } else {
                                ui.label(
                                    RichText::new(
                                        "No wallpaper in history yet. Click New Wallpaper below to fetch one.",
                                    )
                                    .size(14.5)
                                    .color(TEXT_MUTED),
                                );
                            }
                        });

                        if let Some(err) = status_error {
                            ui.add_space(8.0);
                            ui.label(RichText::new(err).color(DANGER).size(13.5));
                        }
                    });
                scroll_offset_y = scroll_out.state.clamped_offset().y;
            });
        scroll_offset_y
    }
}

impl eframe::App for InfoApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let _ = self.render(ui);
    }
}

fn is_long_description(text: &str) -> bool {
    text.chars().count() > 80 || text.contains('\n')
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
            .frame(egui::Frame::new().fill(BG_CANVAS).inner_margin(Margin::same(28)))
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(8.0);

                    if let Some(tex) = &self.icon_texture {
                        ui.add(
                            egui::Image::new(tex)
                                .fit_to_exact_size(Vec2::splat(76.0))
                                .corner_radius(CornerRadius::same(18)),
                        );
                        ui.add_space(14.0);
                    }

                    ui.label(
                        RichText::new("Wallp")
                            .size(28.0)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.add_space(8.0);

                    // Tight centered version pill
                    ui.add(
                        egui::Button::new(
                            RichText::new(format!("Version {}", env!("CARGO_PKG_VERSION")))
                                .size(13.5)
                                .strong()
                                .color(ACCENT_HOVER),
                        )
                        .fill(ACCENT_SOFT_BG)
                        .stroke(Stroke::new(1.0, ACCENT))
                        .corner_radius(CornerRadius::same(14))
                        .sense(egui::Sense::hover()),
                    );

                    ui.add_space(16.0);
                    ui.label(
                        RichText::new(
                            "A lightweight, seasonally aware desktop wallpaper manager powered by Unsplash.",
                        )
                        .size(15.0)
                        .color(TEXT_MUTED),
                    );

                    ui.add_space(16.0);

                    if primary_button(ui, "Open on GitHub", 210.0).clicked() {
                        let _ = open::that(GITHUB_URL);
                    }

                    ui.add_space(16.0);
                    ui.label(
                        RichText::new(format!("Built {}", env!("BUILD_DATETIME")))
                            .size(13.0)
                            .color(TEXT_MUTED),
                    );
                    ui.label(
                        RichText::new("MIT License  |  Joao Castilho")
                            .size(13.0)
                            .color(TEXT_MUTED),
                    );

                    ui.add_space(16.0);
                    if secondary_button(ui, "Close", 120.0).clicked() {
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

    #[test]
    fn test_is_long_description() {
        assert!(!is_long_description("mountain with fog"));
        assert!(!is_long_description("A".repeat(80).as_str()));
        assert!(is_long_description("A".repeat(81).as_str()));
        assert!(is_long_description("Line one\nLine two"));
    }

    #[test]
    fn test_info_window_scrolls_long_description() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);

        let long_desc = "It is a breathtaking landscape that you can see from the Explore hotel in the middle of Torres del Paine.\n\
            Those are two lies! It is actually not at the end of the world when you get accustomed to Patagonia.\n\
            The next lie is that you will see wonderful nature. This is a huge understatement! It is an utterly breathtaking, mindboggling experience, especially with a blue sky.";

        let shared = Arc::new(Mutex::new(InfoShared {
            busy: false,
            status_error: None,
            pending_preview: None,
            needs_reload: false,
        }));
        let mut app = InfoApp {
            ctx: ctx.clone(),
            wallpaper: Some(Wallpaper {
                id: "long_desc_test".to_string(),
                filename: "missing.jpg".to_string(),
                applied_at: "2026-12-08T19:37:44Z".to_string(),
                title: Some(long_desc.to_string()),
                author: Some("Kurt Cotoaga".to_string()),
                url: Some("https://unsplash.com/photos/example".to_string()),
            }),
            season: Season::Winter,
            mood: Mood::Dark,
            texture: None,
            loaded_id: Some("long_desc_test".to_string()),
            shared,
        };

        let screen_rect = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(600.0, 690.0));

        // Frame 1: initial layout + hover inside the scroll area
        let mut input1 = egui::RawInput {
            screen_rect: Some(screen_rect),
            ..Default::default()
        };
        input1
            .events
            .push(egui::Event::PointerMoved(egui::pos2(300.0, 350.0)));
        let mut initial_offset_y = 0.0_f32;
        let mut out1 = ctx.run_ui(input1, |ui| {
            initial_offset_y = app.render(ui);
        });
        out1.textures_delta.clear();
        assert!(
            initial_offset_y.abs() < f32::EPSILON,
            "Expected initial scroll offset to be 0, got {initial_offset_y}"
        );

        // Frame 2: scroll down via mouse wheel
        let mut input2 = egui::RawInput {
            screen_rect: Some(screen_rect),
            ..Default::default()
        };
        input2
            .events
            .push(egui::Event::PointerMoved(egui::pos2(300.0, 350.0)));
        input2.events.push(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: Vec2::new(0.0, -300.0),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        });
        let mut out2 = ctx.run_ui(input2, |ui| {
            let _ = app.render(ui);
        });
        out2.textures_delta.clear();

        // Frame 3: render settled state and verify scroll area moved
        let input3 = egui::RawInput {
            screen_rect: Some(screen_rect),
            ..Default::default()
        };
        let mut final_offset_y = 0.0_f32;
        let mut out3 = ctx.run_ui(input3, |ui| {
            final_offset_y = app.render(ui);
        });
        out3.textures_delta.clear();

        assert!(
            final_offset_y > 0.0,
            "Expected Info ScrollArea to scroll down on MouseWheel, got offset.y={final_offset_y}"
        );
    }

    #[test]
    fn test_info_window_short_title_fits_without_scrolling() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);

        let shared = Arc::new(Mutex::new(InfoShared {
            busy: false,
            status_error: None,
            pending_preview: None,
            needs_reload: false,
        }));
        let mut app = InfoApp {
            ctx: ctx.clone(),
            wallpaper: Some(Wallpaper {
                id: "short_desc_test".to_string(),
                filename: "missing.jpg".to_string(),
                applied_at: "2026-12-06T10:11:16Z".to_string(),
                title: Some("Mountain with fog".to_string()),
                author: Some("Fabrizio Conti".to_string()),
                url: Some("https://unsplash.com/photos/example".to_string()),
            }),
            season: Season::Winter,
            mood: Mood::Dark,
            texture: None,
            loaded_id: Some("short_desc_test".to_string()),
            shared,
        };

        let screen_rect = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(600.0, 690.0));

        let mut input1 = egui::RawInput {
            screen_rect: Some(screen_rect),
            ..Default::default()
        };
        input1
            .events
            .push(egui::Event::PointerMoved(egui::pos2(300.0, 350.0)));
        let mut out1 = ctx.run_ui(input1, |ui| {
            let _ = app.render(ui);
        });
        out1.textures_delta.clear();

        let mut input2 = egui::RawInput {
            screen_rect: Some(screen_rect),
            ..Default::default()
        };
        input2
            .events
            .push(egui::Event::PointerMoved(egui::pos2(300.0, 350.0)));
        input2.events.push(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: Vec2::new(0.0, -300.0),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        });
        let mut offset_y = 0.0_f32;
        let mut out2 = ctx.run_ui(input2, |ui| {
            offset_y = app.render(ui);
        });
        out2.textures_delta.clear();

        assert!(
            offset_y.abs() < f32::EPSILON,
            "Short title should fit without needing scroll, got offset.y={offset_y}"
        );
    }
}
