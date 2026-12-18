use crate::cli;
use crate::config::{AppData, Hemisphere, Mood, Orientation, SearchQuery, SortBy, Wallpaper};
use crate::manager;
use crate::scheduler;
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
const DANGER_BG: Color32 = Color32::from_rgb(55, 22, 32);
const DANGER_TEXT: Color32 = Color32::from_rgb(254, 205, 211);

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

    #[must_use]
    const fn storage_key(self) -> &'static str {
        match self {
            Self::Setup => "setup",
            Self::Info => "info",
            Self::About => "about",
        }
    }

    #[must_use]
    const fn window_spec(self) -> (&'static str, [f32; 2], [f32; 2]) {
        match self {
            Self::Setup => ("Wallp - Settings", [640.0, 760.0], [540.0, 560.0]),
            Self::Info => ("Wallp - Current Wallpaper", [600.0, 690.0], [500.0, 560.0]),
            Self::About => ("About Wallp", [440.0, 515.0], [400.0, 490.0]),
        }
    }
}

const MAX_SAVED_WINDOW_DIM: f32 = 10_000.0;

#[must_use]
fn resolve_initial_window_size(page: UiPage, saved: Option<[f32; 2]>) -> [f32; 2] {
    let (_, default_size, min_size) = page.window_spec();
    match saved {
        Some([w, h]) if w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 => [
            w.clamp(min_size[0], MAX_SAVED_WINDOW_DIM),
            h.clamp(min_size[1], MAX_SAVED_WINDOW_DIM),
        ],
        _ => default_size,
    }
}

fn persist_window_size_in(path: &std::path::Path, page: UiPage, size: [f32; 2]) -> Result<()> {
    let (_, _, min_size) = page.window_spec();
    let clamped = [
        size[0].round().clamp(min_size[0], MAX_SAVED_WINDOW_DIM),
        size[1].round().clamp(min_size[1], MAX_SAVED_WINDOW_DIM),
    ];
    let mut data = AppData::load_from(path)?;
    data.state
        .window_sizes
        .insert(page.storage_key().to_string(), clamped);
    data.save_to(path)
}

fn persist_window_size(page: UiPage, size: [f32; 2]) {
    if let Ok(path) = AppData::get_config_path() {
        let _ = persist_window_size_in(&path, page, size);
    }
}

/// Launch a native cross-platform GUI window for Setup, Info, or About.
///
/// # Errors
///
/// Returns an error if the native GUI window fails to initialize.
pub fn run(page: UiPage) -> Result<()> {
    let (title, default_size, min_size) = page.window_spec();
    let screenshot_mode = std::env::var("WALLP_SCREENSHOT_PATH")
        .ok()
        .filter(|s| !s.is_empty());

    let initial_data = AppData::load().unwrap_or_default();
    let saved_size = if screenshot_mode.is_some() {
        None
    } else {
        initial_data
            .state
            .window_sizes
            .get(page.storage_key())
            .copied()
    };
    let initial_size = if screenshot_mode.is_some() {
        default_size
    } else {
        resolve_initial_window_size(page, saved_size)
    };

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size(initial_size)
        .with_min_inner_size(min_size);

    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        persist_window: false,
        multisampling: 0,
        depth_buffer: 0,
        stencil_buffer: 0,
        ..Default::default()
    };

    eframe::run_native(
        title,
        options,
        Box::new(move |cc| {
            load_native_font(&cc.egui_ctx);
            apply_theme(&cc.egui_ctx);
            let inner: Box<dyn eframe::App> = match page {
                UiPage::Setup => Box::new(SetupApp::new(initial_data)),
                UiPage::Info => {
                    let app = InfoApp::new(cc.egui_ctx.clone(), &initial_data);
                    if screenshot_mode.is_some()
                        && let Ok(err) = std::env::var("WALLP_SCREENSHOT_ERROR")
                        && !err.is_empty()
                        && let Ok(mut guard) = app.shared.lock()
                    {
                        guard.status_error = Some(err);
                    }
                    Box::new(app)
                }
                UiPage::About => Box::new(AboutApp::new(&cc.egui_ctx)),
            };
            if let Some(screenshot_path) = screenshot_mode {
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
            Ok(Box::new(WindowSizeTracker {
                inner,
                page,
                min_size,
                initial_size,
                last_size: None,
                saved_on_close: false,
            }))
        }),
    )
    .map_err(|e| anyhow::anyhow!("Failed to launch GUI window: {e}"))
}

struct WindowSizeTracker {
    inner: Box<dyn eframe::App>,
    page: UiPage,
    min_size: [f32; 2],
    initial_size: [f32; 2],
    last_size: Option<[f32; 2]>,
    saved_on_close: bool,
}

impl WindowSizeTracker {
    fn flush_size(&mut self) {
        if self.saved_on_close {
            return;
        }
        if let Some(size) = self.last_size {
            let changed = (size[0] - self.initial_size[0]).abs() > 0.5
                || (size[1] - self.initial_size[1]).abs() > 0.5;
            if changed {
                self.saved_on_close = true;
                persist_window_size(self.page, size);
            }
        }
    }
}

impl eframe::App for WindowSizeTracker {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.inner.ui(ui, frame);
        let (inner_size, minimized, close_requested) = ui.ctx().input(|i| {
            let vp = i.viewport();
            (
                vp.inner_rect.map(|r| r.size()),
                vp.minimized.unwrap_or(false),
                vp.close_requested(),
            )
        });
        let size = inner_size.unwrap_or_else(|| ui.ctx().content_rect().size());
        if !minimized
            && size.x.is_finite()
            && size.y.is_finite()
            && size.x >= self.min_size[0] - 1.0
            && size.y >= self.min_size[1] - 1.0
        {
            self.last_size = Some([size.x.round(), size.y.round()]);
        }
        if close_requested {
            self.flush_size();
        }
    }

    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        self.flush_size();
        self.inner.on_exit(gl);
    }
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

fn status_pill(ui: &mut egui::Ui, active: bool, text: &str) {
    let (fill, border, color) = if active {
        (ACCENT_SOFT_BG, SUCCESS, SUCCESS)
    } else {
        (BG_ELEVATED, BORDER_SUBTLE, TEXT_MUTED)
    };
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::symmetric(10, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(12.5).strong().color(color));
        });
}

fn card_header(ui: &mut egui::Ui, title: &str, subtitle: &str, active: bool, pill: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).size(17.0).strong().color(TEXT_PRIMARY));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            status_pill(ui, active, pill);
        });
    });
    if !subtitle.is_empty() {
        ui.label(RichText::new(subtitle).size(13.5).color(TEXT_MUTED));
    }
    ui.add_space(6.0);
}

fn group_heading(ui: &mut egui::Ui, title: &str, subtitle: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(title).size(12.5).strong().color(ACCENT_HOVER));
    ui.label(RichText::new(subtitle).size(13.0).color(TEXT_MUTED));
    ui.add_space(4.0);
}

fn source_row(ui: &mut egui::Ui, active: bool, name: &str, detail: &str) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            Vec2::new(38.0, 22.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(38.0);
                let (text, color) = if active {
                    ("ON", SUCCESS)
                } else {
                    ("OFF", TEXT_MUTED)
                };
                ui.label(RichText::new(text).size(12.5).strong().color(color));
            },
        );
        ui.label(RichText::new(name).size(14.0).strong().color(TEXT_PRIMARY));
        ui.label(RichText::new(detail).size(13.5).color(TEXT_MUTED));
    });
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
    search_queries: Vec<SearchQuery>,
    new_query_input: String,
    new_query_orientation: Orientation,
    new_query_sort_by: SortBy,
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
    next_run_at: String,
    is_running: bool,
    status: Option<(bool, String)>,
}

impl SetupApp {
    fn new(data: AppData) -> Self {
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
            search_queries: cfg.search_queries.clone(),
            new_query_input: String::new(),
            new_query_orientation: Orientation::Landscape,
            new_query_sort_by: SortBy::Relevant,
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
            next_run_at: data.state.next_run_at,
            is_running: data.state.is_running,
            status: None,
        }
    }

    fn add_pending_search_query(&mut self) {
        if let Some(parsed) = SearchQuery::from_input(
            &self.new_query_input,
            self.new_query_orientation,
            self.new_query_sort_by,
        ) {
            if let Some(existing) = self.search_queries.iter_mut().find(|q| {
                q.query.eq_ignore_ascii_case(&parsed.query)
                    && q.orientation == parsed.orientation
                    && q.sort_by == parsed.sort_by
            }) {
                existing.enabled = true;
            } else {
                self.search_queries.push(parsed);
            }
            self.new_query_input.clear();
        }
    }

    fn save(&mut self) {
        if !self.new_query_input.trim().is_empty() {
            self.add_pending_search_query();
        }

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

        let has_enabled_queries = self
            .search_queries
            .iter()
            .any(|q| q.enabled && !q.query.trim().is_empty());

        if collections.is_empty() && !has_enabled_queries && !self.seasonal_enabled {
            self.status = Some((
                false,
                "Enable Seasonal Mode or add at least one search query or collection.".to_string(),
            ));
            return;
        }

        let retention_days = match self.retention_mode {
            RetentionMode::Immediate => Some(0),
            RetentionMode::Days => Some(self.retention_days.max(1)),
            RetentionMode::Forever => None,
        };

        let mut app_data = AppData::load().unwrap_or_default();
        let interval_changed = app_data.config.interval_minutes != interval_minutes;
        app_data.config.unsplash_access_key = trimmed_key;
        app_data.config.interval_minutes = interval_minutes;
        app_data.config.collections = collections;
        app_data.config.custom_collections = custom_list;
        app_data
            .config
            .search_queries
            .clone_from(&self.search_queries);
        app_data.config.retention_days = retention_days;
        app_data.config.seasonal_enabled = self.seasonal_enabled;
        app_data.config.hemisphere = self.hemisphere;
        app_data.config.seasonal_ratio = self.seasonal_ratio.min(100);
        app_data.config.mood = self.mood;
        app_data.config.min_width = self.min_width;
        app_data.config.lockscreen_enabled = self.lockscreen_enabled;

        if interval_changed {
            #[allow(clippy::cast_possible_wrap)]
            let next_run = chrono::Utc::now() + chrono::Duration::minutes(interval_minutes as i64);
            app_data.state.next_run_at = next_run.to_rfc3339();
        }
        self.next_run_at.clone_from(&app_data.state.next_run_at);
        self.is_running = app_data.state.is_running;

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

    fn active_query_count(&self) -> usize {
        self.search_queries
            .iter()
            .filter(|q| q.enabled && !q.query.trim().is_empty())
            .count()
    }

    fn active_collection_count(&self) -> usize {
        self.selected_defaults
            .iter()
            .filter(|(_, _, checked)| *checked)
            .count()
            + self
                .custom_collections
                .iter()
                .filter(|(_, _, checked)| *checked)
                .count()
    }

    fn render_overview_card(&self, ui: &mut egui::Ui) {
        let q_count = self.active_query_count();
        let c_count = self.active_collection_count();
        let next_str = scheduler::describe_next_run(&self.next_run_at, self.is_running);

        full_width_card(ui, |ui| {
            card_header(
                ui,
                "Active Setup",
                "Summary of what is active and when the next wallpaper will be fetched.",
                self.is_running,
                if self.is_running {
                    "Scheduler Running"
                } else {
                    "Scheduler Paused"
                },
            );

            ui.horizontal(|ui| {
                ui.label(RichText::new("Next update:").size(14.0).color(TEXT_MUTED));
                ui.label(
                    RichText::new(next_str)
                        .size(14.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
            });

            ui.add_space(6.0);
            let q_detail = if q_count == 0 {
                "— none enabled".to_string()
            } else if q_count == 1 {
                "— 1 active query".to_string()
            } else {
                format!("— {q_count} active queries")
            };
            source_row(ui, q_count > 0, "Search Queries", &q_detail);

            let c_detail = if c_count == 0 {
                "— none selected".to_string()
            } else if c_count == 1 {
                "— 1 selected".to_string()
            } else {
                format!("— {c_count} selected")
            };
            source_row(ui, c_count > 0, "Collections", &c_detail);

            let s_detail = if self.seasonal_enabled {
                let season = Season::current(self.hemisphere);
                format!("— {}% of fetches ({season})", self.seasonal_ratio)
            } else {
                "— disabled".to_string()
            };
            source_row(ui, self.seasonal_enabled, "Seasonal", &s_detail);

            ui.add_space(6.0);
            let mood_label = if self.mood == Mood::Auto {
                format!("Auto ({})", selector::current_resolved_mood(Mood::Auto))
            } else {
                format!("{}", self.mood)
            };
            let res_label = match self.min_width {
                0 => "Any",
                1920 => "1080p",
                2560 => "1440p",
                3840 => "4K",
                _ => "Custom",
            };
            ui.label(
                RichText::new(format!(
                    "Ranking filter (applied to every fetch): Mood {mood_label} · Min resolution {res_label}"
                ))
                .size(13.0)
                .color(TEXT_MUTED),
            );
        });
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
            let pill = if self.seasonal_enabled {
                format!("Active · {detected}")
            } else {
                "Off".to_string()
            };
            card_header(
                ui,
                "Seasonal",
                "Optional source: mixes in built-in seasonal queries and filters out off-season scenes.",
                self.seasonal_enabled,
                &pill,
            );

            ui.checkbox(
                &mut self.seasonal_enabled,
                RichText::new("Enable seasonal wallpapers")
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
        });
    }

    fn render_mood_quality_card(&mut self, ui: &mut egui::Ui) {
        full_width_card(ui, |ui| {
            card_header(
                ui,
                "Mood & Quality",
                "Ranks candidates from whichever source is fetched — does not pick a separate source.",
                true,
                "Always Active",
            );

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

    fn render_search_query_list(&mut self, ui: &mut egui::Ui) {
        if self.search_queries.is_empty() {
            return;
        }
        let mut to_remove = None;
        for (idx, sq) in self.search_queries.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.checkbox(
                    &mut sq.enabled,
                    RichText::new(&sq.query).size(14.5).color(TEXT_PRIMARY),
                );
                egui::Frame::new()
                    .fill(BG_ELEVATED)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(8, 2))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!(
                                "{} · {}",
                                sq.orientation.label(),
                                sq.sort_by.label()
                            ))
                            .size(12.0)
                            .color(TEXT_MUTED),
                        );
                    });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .small_button(RichText::new("Remove").color(DANGER).size(13.0))
                        .clicked()
                    {
                        to_remove = Some(idx);
                    }
                });
            });
        }
        if let Some(idx) = to_remove {
            self.search_queries.remove(idx);
        }
        ui.add_space(8.0);
    }

    fn render_search_queries_card(&mut self, ui: &mut egui::Ui) {
        let active_count = self.active_query_count();
        let pill = if active_count == 0 {
            "Off".to_string()
        } else {
            format!("Active · {active_count}")
        };
        full_width_card(ui, |ui| {
            card_header(
                ui,
                "Search Queries",
                "Optional source: fetch by Unsplash search terms or pasted search URL.",
                active_count > 0,
                &pill,
            );

            self.render_search_query_list(ui);

            let input_w = ui.available_width();
            let input_resp = ui.add_sized(
                [input_w, 34.0],
                egui::TextEdit::singleline(&mut self.new_query_input)
                    .hint_text("e.g. oled 4k wallpaper or https://unsplash.com/s/photos/...")
                    .margin(Margin::symmetric(10, 7)),
            );

            if input_resp.changed()
                && self
                    .new_query_input
                    .to_ascii_lowercase()
                    .contains("unsplash.com/s/photos/")
                && let Some((parsed_query, parsed_ori, parsed_sort)) =
                    SearchQuery::parse_raw_input(&self.new_query_input)
            {
                self.new_query_input = parsed_query;
                if let Some(ori) = parsed_ori {
                    self.new_query_orientation = ori;
                }
                if let Some(sort) = parsed_sort {
                    self.new_query_sort_by = sort;
                }
            }

            let enter_pressed =
                input_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(82.0, 32.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_min_width(82.0);
                        ui.label(RichText::new("Orientation").size(14.0).color(TEXT_MUTED));
                    },
                );
                for ori in [
                    Orientation::Landscape,
                    Orientation::Portrait,
                    Orientation::Squarish,
                    Orientation::Any,
                ] {
                    if pill_button(ui, ori.label(), self.new_query_orientation == ori).clicked() {
                        self.new_query_orientation = ori;
                    }
                }
            });

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(82.0, 32.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_min_width(82.0);
                        ui.label(RichText::new("Sort by").size(14.0).color(TEXT_MUTED));
                    },
                );
                for sort in [SortBy::Relevant, SortBy::Latest, SortBy::Curated] {
                    if pill_button(ui, sort.label(), self.new_query_sort_by == sort).clicked() {
                        self.new_query_sort_by = sort;
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if secondary_button(ui, "+ Add", 76.0).clicked() || enter_pressed {
                        self.add_pending_search_query();
                    }
                });
            });
        });
    }

    fn render_collections_card(&mut self, ui: &mut egui::Ui) {
        let active_count = self.active_collection_count();
        let pill = if active_count == 0 {
            "Off".to_string()
        } else {
            format!("Active · {active_count}")
        };
        full_width_card(ui, |ui| {
            card_header(
                ui,
                "Collections",
                "Optional source: uncheck all collections to use search queries or seasonal mode only.",
                active_count > 0,
                &pill,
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
                        self.render_overview_card(ui);
                        ui.add_space(12.0);
                        group_heading(
                            ui,
                            "WALLPAPER SOURCES",
                            "Where wallpapers are fetched from. Enable one or mix several.",
                        );
                        self.render_search_queries_card(ui);
                        ui.add_space(12.0);
                        self.render_collections_card(ui);
                        ui.add_space(12.0);
                        self.render_seasonal_card(ui);
                        ui.add_space(12.0);
                        group_heading(
                            ui,
                            "RANKING & SCHEDULE",
                            "How candidates are scored and how often your wallpaper updates.",
                        );
                        self.render_mood_quality_card(ui);
                        ui.add_space(12.0);
                        self.render_schedule_card(ui);
                        ui.add_space(12.0);
                        group_heading(ui, "SYSTEM & API", "Credentials and OS integration.");
                        self.render_api_card(ui);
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
    fn new(ctx: egui::Context, data: &AppData) -> Self {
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
        app.apply_metadata(data);
        app
    }

    fn reload_metadata(&mut self) {
        let data = AppData::load().unwrap_or_default();
        self.apply_metadata(&data);
    }

    fn apply_metadata(&mut self, data: &AppData) {
        self.season = Season::current(data.config.hemisphere);
        self.mood = selector::current_resolved_mood(data.config.mood);
        self.wallpaper = if data.history.is_empty() {
            None
        } else {
            let idx = data.state.current_history_index.min(data.history.len() - 1);
            data.history.get(idx).cloned()
        };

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
            let resized = img.thumbnail(1120, 630).into_rgba8();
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

                let outer_w = ui.available_width();
                // Compute preview height from the outer panel width (before ScrollArea) so
                // showing/hiding the vertical scrollbar never shrinks the preview height and
                // triggers a ScrollArea layout oscillation loop.
                let preview_h = ((outer_w - 18.0).max(200.0) * 9.0 / 16.0)
                    .min(420.0)
                    .round();

                if let Some(err) = status_error {
                    egui::Frame::new()
                        .fill(DANGER_BG)
                        .stroke(Stroke::new(1.0, DANGER))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.set_width((outer_w - 26.0).max(200.0));
                            ui.label(RichText::new(err).color(DANGER_TEXT).size(13.5));
                        });
                    ui.add_space(10.0);
                }

                let scroll_id = ("info_scroll", self.loaded_id.as_deref().unwrap_or("none"));
                let scroll_out = egui::ScrollArea::vertical()
                    .id_salt(scroll_id)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        // Preview frame (full width, fixed height, centered image for any aspect ratio)
                        let preview_w = ui.available_width();
                        let inner_w = (preview_w - 18.0).max(200.0);
                        egui::Frame::new()
                            .fill(BG_CARD)
                            .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(Margin::same(8))
                            .show(ui, |ui| {
                                ui.allocate_ui_with_layout(
                                    Vec2::new(inner_w, preview_h),
                                    egui::Layout::top_down(egui::Align::Center),
                                    |ui| {
                                        ui.set_min_size(Vec2::new(inner_w, preview_h));
                                        if let Some(tex) = &self.texture {
                                            let tex_size = tex.resolution_vec2();
                                            let fitted = if tex_size.x > 0.0 && tex_size.y > 0.0 {
                                                let scale = (inner_w / tex_size.x)
                                                    .min(preview_h / tex_size.y)
                                                    .min(1.0);
                                                Vec2::new(
                                                    (tex_size.x * scale).round(),
                                                    (tex_size.y * scale).round(),
                                                )
                                            } else {
                                                Vec2::new(inner_w, preview_h)
                                            };
                                            let pad_y =
                                                ((preview_h - fitted.y) * 0.5).max(0.0).floor();
                                            if pad_y > 0.0 {
                                                ui.add_space(pad_y);
                                            }
                                            ui.add(
                                                egui::Image::new(tex)
                                                    .fit_to_exact_size(fitted)
                                                    .corner_radius(CornerRadius::same(8)),
                                            );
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
                                    },
                                );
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
                        ui.add(egui::Image::new(tex).fit_to_exact_size(Vec2::splat(76.0)));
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

    #[test]
    fn test_resolve_initial_window_size_clamps_and_falls_back() {
        assert_eq!(
            resolve_initial_window_size(UiPage::Info, None),
            [600.0, 690.0]
        );
        assert_eq!(
            resolve_initial_window_size(UiPage::Info, Some([820.0, 740.0])),
            [820.0, 740.0]
        );
        // Below min_size clamps up to min_size
        assert_eq!(
            resolve_initial_window_size(UiPage::Info, Some([200.0, 100.0])),
            [500.0, 560.0]
        );
        // Invalid values fall back to default
        assert_eq!(
            resolve_initial_window_size(UiPage::Info, Some([f32::NAN, 700.0])),
            [600.0, 690.0]
        );
        assert_eq!(
            resolve_initial_window_size(UiPage::Info, Some([-10.0, 700.0])),
            [600.0, 690.0]
        );
    }

    #[test]
    fn test_persist_window_size_roundtrip_preserves_other_state() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wallp.json");

        let mut initial = AppData::default();
        initial.config.unsplash_access_key = "secret_key".to_string();
        initial.state.current_wallpaper_id = Some("abc123".to_string());
        initial.save_to(&path).unwrap();

        persist_window_size_in(&path, UiPage::Info, [760.4, 812.6]).unwrap();
        persist_window_size_in(&path, UiPage::Setup, [700.0, 820.0]).unwrap();

        let reloaded = AppData::load_from(&path).unwrap();
        assert_eq!(reloaded.config.unsplash_access_key, "secret_key");
        assert_eq!(
            reloaded.state.current_wallpaper_id.as_deref(),
            Some("abc123")
        );
        assert_eq!(
            reloaded.state.window_sizes.get("info").copied(),
            Some([760.0, 813.0])
        );
        assert_eq!(
            reloaded.state.window_sizes.get("setup").copied(),
            Some([700.0, 820.0])
        );
    }

    #[test]
    fn test_persist_window_size_does_not_overwrite_unparseable_config() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wallp.json");
        let original = "{ not valid json";
        std::fs::write(&path, original).unwrap();

        let res = persist_window_size_in(&path, UiPage::Info, [750.0, 800.0]);
        assert!(res.is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
    }

    #[test]
    fn test_load_from_handles_utf8_bom() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wallp.json");
        let mut initial = AppData::default();
        initial.config.unsplash_access_key = "bom_key".to_string();
        let json = serde_json::to_string_pretty(&initial).unwrap();
        std::fs::write(&path, format!("\u{feff}{json}")).unwrap();

        let loaded = AppData::load_from(&path).unwrap();
        assert_eq!(loaded.config.unsplash_access_key, "bom_key");
    }

    #[test]
    fn test_info_window_no_scrollbar_oscillation() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let shared_tex = ctx.load_texture(
            "osc_preview",
            egui::ColorImage::filled([1120, 630], Color32::from_rgb(30, 40, 60)),
            egui::TextureOptions::LINEAR,
        );

        let mut sim_time = 0.0_f64;
        for (label, with_error, with_texture) in [
            ("error_no_texture", true, false),
            ("error_with_texture", true, true),
            ("no_error_with_texture", false, true),
        ] {
            for height in (560_u16..=760).step_by(2) {
                let id = format!("osc_{label}_{height}");
                let shared = Arc::new(Mutex::new(InfoShared {
                    busy: false,
                    status_error: with_error.then(|| {
                        "Unsplash Access Key is missing. Run 'wallp setup' to configure."
                            .to_string()
                    }),
                    pending_preview: None,
                    needs_reload: false,
                }));
                let mut app = InfoApp {
                    ctx: ctx.clone(),
                    wallpaper: Some(Wallpaper {
                        id: id.clone(),
                        filename: "missing.jpg".to_string(),
                        applied_at: "2026-12-16T07:10:42Z".to_string(),
                        title: Some("Northern Lights above the mountains".to_string()),
                        author: Some("Nicolas Lafargue".to_string()),
                        url: Some("https://unsplash.com/photos/example".to_string()),
                    }),
                    season: Season::Winter,
                    mood: Mood::Bright,
                    texture: with_texture.then(|| shared_tex.clone()),
                    loaded_id: Some(id),
                    shared,
                };

                let screen_rect = egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(600.0, f32::from(height)),
                );

                // Run 25 frames at 60 FPS so any scrollbar animation finishes if stable
                let mut last_repaint_delay = std::time::Duration::MAX;
                for _ in 0..25_u32 {
                    sim_time += 1.0 / 60.0;
                    let input = egui::RawInput {
                        screen_rect: Some(screen_rect),
                        time: Some(sim_time),
                        ..Default::default()
                    };
                    let mut out = ctx.run_ui(input, |ui| {
                        let _ = app.render(ui);
                    });
                    out.textures_delta.clear();
                    last_repaint_delay = out
                        .viewport_output
                        .get(&egui::ViewportId::ROOT)
                        .map_or(std::time::Duration::MAX, |vp| vp.repaint_delay);
                }

                assert!(
                    last_repaint_delay > std::time::Duration::from_millis(100),
                    "Layout oscillation detected for case '{label}' at 600x{height}: still requesting immediate repaint ({last_repaint_delay:?}) after 25 frames"
                );
            }
        }
    }
}
