use crate::config::AppData;
use crate::manager;
use crate::scheduler;
use anyhow::Context;
use notify_rust::Notification;
use std::process::ExitCode;
use tao::event::Event;
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tray_icon::menu::MenuEvent;
use tray_icon::{
    TrayIconBuilder, TrayIconEvent,
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
};

#[derive(Debug)]
enum TrayUserEvent {
    Menu(MenuEvent),
    Tray(TrayIconEvent),
}

/// Interval between watchdog checks when restarting the scheduler after a crash.
const WATCHDOG_RESTART_DELAY: std::time::Duration = std::time::Duration::from_secs(5);

/// How often the tray refreshes its "next update" label and tooltip.
const TRAY_REFRESH_INTERVAL: std::time::Duration = std::time::Duration::from_secs(30);

static INFO_OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static SETUP_OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static ABOUT_OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn next_update_text() -> String {
    AppData::load().map_or_else(
        |_| "Next update: unknown".to_string(),
        |d| {
            format!(
                "Next update: {}",
                scheduler::describe_next_run(&d.state.next_run_at, d.state.is_running)
            )
        },
    )
}

#[allow(clippy::too_many_lines)]
#[must_use = "returns the process exit code"]
pub fn run() -> ExitCode {
    // Single instance check
    let instance = match single_instance::SingleInstance::new("wallp_tray_instance") {
        Ok(i) => i,
        Err(e) => {
            tracing::error!("Failed to create single instance: {e}");
            return ExitCode::FAILURE;
        }
    };
    if !instance.is_single() {
        tracing::info!("Another instance is already running, exiting");
        let _ = Notification::new()
            .summary("Wallp")
            .body("Wallp is already running in the system tray")
            .show();
        return ExitCode::SUCCESS;
    }

    // Spawn a watchdog thread that keeps the scheduler alive.
    // If the scheduler thread panics or exits, the watchdog restarts it.
    std::thread::Builder::new()
        .name("scheduler-watchdog".into())
        .spawn(|| {
            loop {
                tracing::info!("Watchdog: starting scheduler thread");

                let handle = std::thread::Builder::new()
                    .name("scheduler".into())
                    .spawn(|| {
                        match tokio::runtime::Builder::new_current_thread()
                            .enable_all()
                            .build()
                        {
                            Ok(rt) => rt.block_on(scheduler::start_background_task()),
                            Err(e) => tracing::error!("Failed to create tokio runtime: {e}"),
                        }
                    });

                match handle {
                    Ok(h) => {
                        if let Err(e) = h.join() {
                            tracing::error!(
                                "Watchdog: scheduler thread panicked: {e:?}. Restarting in {}s...",
                                WATCHDOG_RESTART_DELAY.as_secs()
                            );
                        } else {
                            // start_background_task runs an infinite loop, so it should
                            // never return normally. If it does, restart anyway.
                            tracing::warn!(
                                "Watchdog: scheduler exited unexpectedly. Restarting in {}s...",
                                WATCHDOG_RESTART_DELAY.as_secs()
                            );
                        }
                    }
                    Err(e) => {
                        tracing::error!(
                            "Watchdog: failed to spawn scheduler thread: {e}. Retrying in {}s...",
                            WATCHDOG_RESTART_DELAY.as_secs()
                        );
                    }
                }

                std::thread::sleep(WATCHDOG_RESTART_DELAY);
            }
        })
        .ok(); // If watchdog itself can't spawn, we still run the tray (degraded mode)

    // Create Event Loop with user events so tray/menu callbacks wake it immediately (0ms latency)
    let event_loop = EventLoopBuilder::<TrayUserEvent>::with_user_event().build();
    let menu_proxy = event_loop.create_proxy();
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event| {
        let _ = menu_proxy.send_event(TrayUserEvent::Menu(event));
    })));
    let tray_proxy = event_loop.create_proxy();
    TrayIconEvent::set_event_handler(Some(move |event| {
        let _ = tray_proxy.send_event(TrayUserEvent::Tray(event));
    }));

    // Menu Construction
    let tray_menu = Menu::new();

    // Check Autostart Status
    let autostart_enabled = check_autostart_status();

    // Check if scheduler is running
    let is_running = AppData::load().map_or(true, |d| d.state.is_running);

    let item_autostart = CheckMenuItem::new("Run at Startup", autostart_enabled, true, None);
    let item_pause = CheckMenuItem::new("Pause Scheduler", !is_running, true, None);
    let item_next_update = MenuItem::new(next_update_text(), false, None);
    let item_new = MenuItem::new("New Wallpaper", true, None);
    let item_next = MenuItem::new("Next", true, None);
    let item_prev = MenuItem::new("Previous", true, None);
    let item_info = MenuItem::new("Info", true, None);
    let item_setup = MenuItem::new("Settings", true, None);
    let item_folder = MenuItem::new("Open Folder", true, None);
    let item_config = MenuItem::new("Open Config", true, None);
    let item_about = MenuItem::new("About", true, None);
    let item_quit = MenuItem::new("Quit", true, None);

    if let Err(e) = tray_menu.append_items(&[
        &item_next_update,
        &PredefinedMenuItem::separator(),
        &item_new,
        &item_next,
        &item_prev,
        &item_info,
        &PredefinedMenuItem::separator(),
        &item_pause,
        &PredefinedMenuItem::separator(),
        &item_folder,
        &item_config,
        &item_setup,
        &PredefinedMenuItem::separator(),
        &item_autostart,
        &PredefinedMenuItem::separator(),
        &item_about,
        &item_quit,
    ]) {
        tracing::error!("Failed to create tray menu: {e}");
        return ExitCode::FAILURE;
    }

    // Load Icon
    let icon = match load_icon() {
        Ok(i) => i,
        Err(e) => {
            tracing::error!("Failed to load icon: {e}");
            return ExitCode::FAILURE;
        }
    };

    let tray_icon = match TrayIconBuilder::new()
        .with_menu(Box::new(tray_menu))
        .with_menu_on_left_click(false)
        .with_tooltip("Wallp - double-click for settings")
        .with_icon(icon)
        .build()
    {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("Failed to create tray icon: {e}");
            return ExitCode::FAILURE;
        }
    };

    // Event Loop (runs forever until exit)
    let mut last_refresh = std::time::Instant::now();
    let exit_code = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        event_loop.run(move |event, _, control_flow| {
            *control_flow =
                ControlFlow::WaitUntil(std::time::Instant::now() + TRAY_REFRESH_INTERVAL);

            // Throttle "next update" label and tooltip refreshes to avoid disk/Win32 churn
            // on every mouse-move or idle wakeup.
            if last_refresh.elapsed() >= TRAY_REFRESH_INTERVAL {
                last_refresh = std::time::Instant::now();
                let next_text = next_update_text();
                item_next_update.set_text(&next_text);
                let _ = tray_icon.set_tooltip(Some(format!("Wallp - {next_text}")));
            }

            if let Err(e) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match event {
                Event::UserEvent(TrayUserEvent::Tray(TrayIconEvent::DoubleClick { .. })) => {
                    spawn_ui_window(&SETUP_OPEN, "setup");
                }
                Event::UserEvent(TrayUserEvent::Menu(menu_event)) => {
                    if menu_event.id == item_quit.id() {
                        tracing::info!("Quit requested, exiting");
                        *control_flow = ControlFlow::Exit;
                    } else if menu_event.id == item_next.id() {
                        spawn_oneshot(manager::next);
                    } else if menu_event.id == item_prev.id() {
                        spawn_oneshot(manager::prev);
                    } else if menu_event.id == item_new.id() {
                        spawn_oneshot(manager::new);
                    } else if menu_event.id == item_info.id() {
                        spawn_ui_window(&INFO_OPEN, "info");
                    } else if menu_event.id == item_setup.id() {
                        spawn_ui_window(&SETUP_OPEN, "setup");
                    } else if menu_event.id == item_about.id() {
                        spawn_ui_window(&ABOUT_OPEN, "about");
                    } else if menu_event.id == item_folder.id() {
                        if let Ok(data_dir) = AppData::get_data_dir() {
                            let _ = open::that(data_dir.join("wallpapers"));
                        } else {
                            tracing::error!("Failed to get data directory");
                        }
                    } else if menu_event.id == item_config.id() {
                        if let Ok(path) = AppData::get_config_path() {
                            let _ = open::that(path);
                        }
                    } else if menu_event.id == item_pause.id() {
                        let is_paused = item_pause.is_checked();
                        if let Ok(mut app_data) = AppData::load() {
                            app_data.state.is_running = !is_paused;
                            if let Err(e) = app_data.save() {
                                tracing::error!("Failed to save scheduler state: {e}");
                                item_pause.set_checked(!is_paused);
                            } else {
                                last_refresh = std::time::Instant::now();
                                let next_text = format!(
                                    "Next update: {}",
                                    scheduler::describe_next_run(
                                        &app_data.state.next_run_at,
                                        app_data.state.is_running
                                    )
                                );
                                item_next_update.set_text(&next_text);
                                let _ = tray_icon.set_tooltip(Some(format!("Wallp - {next_text}")));
                            }
                        } else {
                            tracing::error!("Failed to load config to toggle scheduler state");
                            item_pause.set_checked(!is_paused);
                        }
                    } else if menu_event.id == item_autostart.id() {
                        let is_enabled = item_autostart.is_checked();
                        let result = std::env::current_exe()
                            .map(|exe| crate::cli::normalize_path_for_registry(&exe))
                            .map_or_else(
                                |_| Err(anyhow::anyhow!("Failed to determine current executable")),
                                |exe_path| crate::cli::setup_autostart(is_enabled, &exe_path),
                            );

                        if let Err(e) = result {
                            tracing::error!("Failed to toggle autostart: {e}");
                            item_autostart.set_checked(!is_enabled);
                            let _ = Notification::new()
                                .summary("Wallp Error")
                                .body(&format!("Failed to toggle autostart: {e}"))
                                .show();
                        } else if is_enabled && let Ok(mut app_data) = AppData::load() {
                            app_data.state.is_running = true;
                            let _ = app_data.save();
                        }
                    }
                }
                _ => {}
            })) {
                tracing::error!("Panic in menu event handler: {e:?}");
            }
        });
    }));

    match exit_code {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            tracing::error!("Event loop panicked: {e:?}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(target_os = "macos")]
fn build_auto_launch_for_check(exe_path: &str) -> Option<auto_launch::AutoLaunch> {
    auto_launch::AutoLaunchBuilder::new()
        .set_app_name("Wallp")
        .set_app_path(exe_path)
        .set_macos_launch_mode(auto_launch::MacOSLaunchMode::LaunchAgent)
        .build()
        .ok()
}

#[cfg(not(target_os = "macos"))]
fn build_auto_launch_for_check(exe_path: &str) -> Option<auto_launch::AutoLaunch> {
    auto_launch::AutoLaunchBuilder::new()
        .set_app_name("Wallp")
        .set_app_path(exe_path)
        .build()
        .ok()
}

fn check_autostart_status() -> bool {
    let Ok(current_exe) = std::env::current_exe() else {
        return false;
    };

    let exe_path = crate::cli::normalize_path_for_registry(&current_exe);

    let Some(exe_path) = exe_path.to_str() else {
        return false;
    };

    let Some(auto) = build_auto_launch_for_check(exe_path) else {
        return false;
    };

    auto.is_enabled().unwrap_or(false)
}

fn spawn_ui_window(flag: &'static std::sync::atomic::AtomicBool, page: &'static str) {
    use std::process::Stdio;

    if flag
        .compare_exchange(
            false,
            true,
            std::sync::atomic::Ordering::AcqRel,
            std::sync::atomic::Ordering::Acquire,
        )
        .is_err()
    {
        return;
    }

    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(e) => {
            tracing::error!("Failed to locate current executable for '{page}': {e}");
            flag.store(false, std::sync::atomic::Ordering::Release);
            return;
        }
    };

    let mut cmd = std::process::Command::new(&exe);
    cmd.args(["ui", page])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    match cmd.spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
                flag.store(false, std::sync::atomic::Ordering::Release);
            });
        }
        Err(e) => {
            tracing::error!(
                "Failed to spawn GUI window for '{page}' (exe={}): {e}",
                exe.display()
            );
            flag.store(false, std::sync::atomic::Ordering::Release);
        }
    }
}

fn spawn_oneshot<F, Fut>(f: F)
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: std::future::Future<Output = anyhow::Result<()>> + Send + 'static,
{
    static ACTION_IN_PROGRESS: std::sync::atomic::AtomicBool =
        std::sync::atomic::AtomicBool::new(false);

    if ACTION_IN_PROGRESS
        .compare_exchange(
            false,
            true,
            std::sync::atomic::Ordering::AcqRel,
            std::sync::atomic::Ordering::Acquire,
        )
        .is_err()
    {
        tracing::info!("Ignoring tray wallpaper action while another action is already running");
        return;
    }

    std::thread::spawn(move || {
        // catch_unwind so a panic in a tray action doesn't kill the thread silently
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => {
                    if let Err(e) = rt.block_on(f()) {
                        tracing::error!("Tray action error: {e}");
                        let _ = Notification::new()
                            .summary("Wallp Error")
                            .body(&e.to_string())
                            .show();
                    }
                }
                Err(e) => tracing::error!("Failed to create tokio runtime: {e}"),
            }
        }));

        ACTION_IN_PROGRESS.store(false, std::sync::atomic::Ordering::Release);

        if let Err(e) = result {
            tracing::error!("Tray action panicked: {e:?}");
            let _ = Notification::new()
                .summary("Wallp Error")
                .body("An unexpected error occurred")
                .show();
        }
    });
}

fn load_icon() -> anyhow::Result<tray_icon::Icon> {
    #[cfg(target_os = "windows")]
    let icon_bytes = include_bytes!("../icon.ico");

    #[cfg(not(target_os = "windows"))]
    let icon_bytes = include_bytes!("../icon.png");

    let image = image::load_from_memory(icon_bytes)
        .context("Failed to load embedded icon")?
        .into_rgba8();

    let (width, height) = image.dimensions();
    let icon = tray_icon::Icon::from_rgba(image.into_raw(), width, height)?;
    Ok(icon)
}
