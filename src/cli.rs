use crate::config::{AppData, Hemisphere, Mood, Orientation, SearchQuery, SortBy};
use crate::manager;
use crate::selector::{self, Season};
use anyhow::{Context, Result};
use chrono::DateTime;
pub use clap::{Parser, Subcommand};
use dialoguer::{Confirm, Input, MultiSelect, Select};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn format_datetime(iso: &str) -> String {
    DateTime::parse_from_rfc3339(iso).map_or_else(
        |_| iso.to_string(),
        |dt| dt.format("%b %d, %Y at %l:%M %p").to_string(),
    )
}

#[cfg(target_os = "windows")]
#[must_use]
pub fn normalize_path_for_registry(path: &Path) -> PathBuf {
    let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let path_str = canonical.to_string_lossy();
    if let Some(stripped) = path_str.strip_prefix("\\\\?\\") {
        PathBuf::from(stripped)
    } else {
        canonical
    }
}

#[cfg(not(target_os = "windows"))]
#[must_use]
pub fn normalize_path_for_registry(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

#[derive(Parser)]
#[command(name = "wallp")]
#[command(version = env!("CARGO_PKG_VERSION"), disable_version_flag = true, about = "A cross-platform wallpaper manager.", long_about = None)]
#[command(disable_help_flag = true)]
pub struct Cli {
    #[arg(long, help = "print help")]
    pub help: bool,
    #[arg(short = 'v', long, action = clap::ArgAction::Version)]
    pub version: Option<bool>,
    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Subcommand)]
#[allow(clippy::enum_variant_names)]
pub enum Commands {
    /// fetch a new random wallpaper
    New,
    /// advance to next wallpaper
    Next,
    /// go back to previous wallpaper
    Prev,
    /// show current wallpaper details
    Info,
    /// set wallpaper by number from history (shows list if no number provided)
    Set {
        /// wallpaper number to set (see 'wallp list')
        index: Option<usize>,
    },

    /// show scheduler status
    Status,
    /// list recent wallpaper history
    List,
    /// show current configuration settings
    Settings,
    /// open wallpapers folder in file manager
    Folder,
    /// open configuration file in default editor
    Config,

    /// run interactive setup wizard
    Setup,
    /// configure seasonal awareness and mood preferences
    Seasonal {
        /// enable or disable seasonal mode ("on", "off", "status")
        action: Option<String>,
        /// hemisphere for season calculation ("north" or "south")
        #[arg(long)]
        hemisphere: Option<String>,
        /// percentage of fetches using seasonal queries (0-100)
        #[arg(long)]
        ratio: Option<u8>,
        /// color/brightness mood preference ("auto", "dark", "bright", "any")
        #[arg(long)]
        mood: Option<String>,
    },
    /// configure Unsplash search queries (with orientation and sort order)
    Search {
        /// action: "add", "remove", "clear", or "list" (default: list)
        action: Option<String>,
        /// search query string, Unsplash search URL, or index/query to remove
        query: Option<String>,
        /// photo orientation ("landscape", "portrait", "squarish", "any")
        #[arg(long)]
        orientation: Option<String>,
        /// sort order ("relevant", "latest", "curated")
        #[arg(long = "sort")]
        sort: Option<String>,
    },
    /// configure lockscreen wallpaper
    Lockscreen {
        /// enable lockscreen (e.g., "on", "off", "status")
        action: Option<String>,
        /// collection IDs for lockscreen (comma-separated)
        #[arg(long = "collections")]
        collections: Option<String>,
    },
    /// remove wallp and all data
    Uninstall,
    /// open a native GUI window ("setup", "info", or "about")
    Ui {
        /// window to open: "setup", "info", or "about"
        page: String,
    },
}

impl Commands {
    #[must_use]
    pub const fn group_index(&self) -> usize {
        match self {
            Self::New | Self::Next | Self::Prev | Self::Info | Self::Set { .. } => 0,
            Self::Status | Self::List | Self::Settings | Self::Folder | Self::Config => 1,
            Self::Setup
            | Self::Seasonal { .. }
            | Self::Search { .. }
            | Self::Uninstall
            | Self::Lockscreen { .. }
            | Self::Ui { .. } => 2,
        }
    }

    #[must_use]
    pub fn all_commands() -> Vec<(String, String, usize)> {
        use clap::CommandFactory;
        let cmd = Cli::command();
        cmd.get_subcommands()
            .map(|sub| {
                let name = sub.get_name().to_string();
                let about = sub
                    .get_about()
                    .map_or_default(std::string::ToString::to_string);
                let variant = match name.as_str() {
                    "next" => Self::Next,
                    "prev" => Self::Prev,
                    "info" => Self::Info,
                    "set" => Self::Set { index: None },
                    "status" => Self::Status,
                    "list" => Self::List,
                    "settings" => Self::Settings,
                    "folder" => Self::Folder,
                    "config" => Self::Config,
                    "setup" => Self::Setup,
                    "seasonal" => Self::Seasonal {
                        action: None,
                        hemisphere: None,
                        ratio: None,
                        mood: None,
                    },
                    "search" => Self::Search {
                        action: None,
                        query: None,
                        orientation: None,
                        sort: None,
                    },
                    "lockscreen" => Self::Lockscreen {
                        action: None,
                        collections: None,
                    },
                    "uninstall" => Self::Uninstall,
                    "ui" => Self::Ui {
                        page: String::new(),
                    },
                    _ => Self::New,
                };
                (name, about, variant.group_index())
            })
            .collect()
    }
}

pub fn print_grouped_help() {
    use clap::CommandFactory;
    let cmd = Cli::command();
    let bin_name = cmd.get_name();

    println!("\nusage: {bin_name} [<command>] [<options>]");
    println!("\nCommands:");

    let commands = Commands::all_commands();
    let max_name_len = commands
        .iter()
        .map(|(name, _, _)| name.len())
        .max()
        .unwrap_or(10);

    for group_idx in 0..3 {
        for (name, about, cmd_group) in &commands {
            if *cmd_group == group_idx {
                let padding = " ".repeat(max_name_len.saturating_sub(name.len()) + 2);
                println!("  {name}{padding}{about}");
            }
        }
    }

    println!("\nOptions:");
    println!("  -h, --help     print help");
    println!("  -v, --version  print version");
}

const fn get_exe_name() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "wallp.exe"
    }
    #[cfg(not(target_os = "windows"))]
    {
        "wallp"
    }
}

const MIN_INTERVAL_MINUTES: u64 = 30;

fn parse_interval(input: &str) -> Result<u64, String> {
    let input = input.trim().to_lowercase();
    if let Ok(minutes) = input.parse::<u64>() {
        return Ok(minutes);
    }
    let last_char = input.chars().last().ok_or("Empty input")?;
    let number_part = &input[..input.len() - last_char.len_utf8()];
    let value: u64 = number_part.parse().map_err(|_| "Invalid number")?;
    match last_char {
        'd' => Ok(value * 24 * 60),
        'h' => Ok(value * 60),
        'm' => Ok(value),
        _ => Err("Use: d (days), h (hours), m (minutes)".to_string()),
    }
}

fn mask_api_key(key: &str) -> String {
    if key.is_empty() {
        return "Not set".to_string();
    }
    let char_count = key.chars().count();
    if char_count <= 4 {
        return "****".to_string();
    }
    let suffix: String = key.chars().skip(char_count - 4).collect();
    format!("****{suffix}")
}

fn format_interval_for_display(minutes: u64) -> String {
    if minutes >= 60 * 24 {
        format!("{}d", minutes / (60 * 24))
    } else if minutes >= 60 {
        format!("{}h", minutes / 60)
    } else {
        format!("{minutes}m")
    }
}

/// Parse an interval string such as `"30m"`, `"6h"`, or `"1d"` into minutes.
///
/// # Errors
///
/// Returns an error string if the input cannot be parsed.
pub fn parse_interval_str(input: &str) -> Result<u64, String> {
    parse_interval(input)
}

/// Format an interval in minutes for compact display (e.g., `"1d"`, `"6h"`, `"30m"`).
#[must_use]
pub fn format_interval(minutes: u64) -> String {
    format_interval_for_display(minutes)
}

/// Return the built-in default Unsplash collections as `(id, label)` pairs.
#[must_use]
pub fn default_collections_info() -> Vec<(String, String)> {
    get_default_collections_info()
}

fn get_default_collections_info() -> Vec<(String, String)> {
    vec![
        ("1065976".to_string(), "Wallpapers".to_string()),
        ("3330448".to_string(), "Nature".to_string()),
        ("894".to_string(), "Earth & Planets".to_string()),
    ]
}

#[must_use]
pub fn is_initialized() -> bool {
    let is_installed = {
        #[cfg(target_os = "linux")]
        {
            AppData::get_binary_dir().is_ok_and(|dir| dir.join(get_exe_name()).exists())
        }
        #[cfg(not(target_os = "linux"))]
        {
            AppData::get_data_dir().is_ok_and(|dir| dir.join(get_exe_name()).exists())
        }
    };

    if is_installed {
        return true;
    }

    if let Ok(config_path) = AppData::get_config_path()
        && config_path.exists()
    {
        let _ = fs::remove_file(&config_path);
    }

    false
}

#[must_use]
pub fn is_autostart_enabled() -> bool {
    let Ok(current_exe) = std::env::current_exe() else {
        return false;
    };

    let exe_path = normalize_path_for_registry(&current_exe);

    let Some(exe_path) = exe_path.to_str() else {
        return false;
    };

    #[cfg(target_os = "macos")]
    let auto = auto_launch::AutoLaunchBuilder::new()
        .set_app_name("Wallp")
        .set_app_path(exe_path)
        .set_macos_launch_mode(auto_launch::MacOSLaunchMode::LaunchAgent)
        .build();

    #[cfg(not(target_os = "macos"))]
    let auto = auto_launch::AutoLaunchBuilder::new()
        .set_app_name("Wallp")
        .set_app_path(exe_path)
        .build();

    auto.is_ok_and(|a| a.is_enabled().unwrap_or(false))
}

fn prompt_new_search_query() -> Result<Option<SearchQuery>> {
    let raw_input: String = Input::new()
        .with_prompt("Search query (e.g. oled 4k wallpaper, or Unsplash search URL)")
        .allow_empty(true)
        .interact()
        .context("Failed to get search query")?;

    let Some((query, parsed_ori, parsed_sort)) = SearchQuery::parse_raw_input(&raw_input) else {
        return Ok(None);
    };

    let orientations = [
        Orientation::Landscape,
        Orientation::Portrait,
        Orientation::Squarish,
        Orientation::Any,
    ];
    let ori_labels: Vec<&str> = orientations.iter().map(|o| o.label()).collect();
    let default_ori_idx = parsed_ori
        .and_then(|o| orientations.iter().position(|x| *x == o))
        .unwrap_or(0);
    let ori_idx = Select::new()
        .with_prompt("Orientation")
        .items(&ori_labels)
        .default(default_ori_idx)
        .interact()
        .context("Failed to select orientation")?;

    let sort_options = [SortBy::Relevant, SortBy::Latest, SortBy::Curated];
    let sort_labels: Vec<&str> = sort_options.iter().map(|s| s.label()).collect();
    let default_sort_idx = parsed_sort
        .and_then(|s| sort_options.iter().position(|x| *x == s))
        .unwrap_or(0);
    let sort_idx = Select::new()
        .with_prompt("Sort by")
        .items(&sort_labels)
        .default(default_sort_idx)
        .interact()
        .context("Failed to select sort order")?;

    Ok(Some(SearchQuery {
        query,
        orientation: orientations[ori_idx],
        sort_by: sort_options[sort_idx],
        enabled: true,
    }))
}

/// Runs the interactive setup wizard.
///
/// # Errors
///
/// Returns an error if interacting with the user or saving configuration fails.
#[allow(clippy::too_many_lines)]
pub fn setup_wizard() -> Result<()> {
    let is_installed = is_initialized();

    if is_installed {
        println!("Wallp Setup - Modify Settings");
        println!("-----------------------------");
        println!();

        if !Confirm::new()
            .with_prompt("Wallp is already installed. Do you want to modify settings?")
            .default(false)
            .interact()?
        {
            println!("No changes made.");
            return Ok(());
        }
    } else {
        println!("Welcome to Wallp Setup Wizard!");
        println!("------------------------------");
        println!();

        if !Confirm::new()
            .with_prompt("Do you want to install Wallp?")
            .default(true)
            .interact()?
        {
            println!("Setup cancelled.");
            return Ok(());
        }
    }

    // Load existing config if any
    let mut app_data = AppData::load().unwrap_or_default();

    println!();
    println!("📋 Configuration");
    println!("Get your API key at: https://unsplash.com/oauth/applications");

    let access_key: String = Input::new()
        .with_prompt("Unsplash Access Key")
        .default(app_data.config.unsplash_access_key.clone())
        .interact()
        .context("Failed to get access key")?;

    // Parse interval with validation
    let interval = loop {
        let input: String = Input::new()
            .with_prompt("Update Interval (e.g., 1d, 12h, 30m)")
            .default(format_interval_for_display(
                app_data.config.interval_minutes,
            ))
            .interact()
            .context("Failed to get interval")?;

        match parse_interval(&input) {
            Ok(minutes) if minutes >= MIN_INTERVAL_MINUTES => break minutes,
            Ok(_) => {
                println!(
                    "Interval must be at least 30 minutes to avoid exceeding Unsplash's rate limit of 50 requests per day"
                );
            }
            Err(e) => {
                println!("Invalid input: {e}");
            }
        }
    };

    println!();

    // Collection selection with checkboxes
    let default_collections = get_default_collections_info();
    let current_collections = app_data.config.collections.clone();
    let custom_collections = app_data.config.custom_collections.clone();

    // Build items: defaults + custom + add option
    let mut all_items: Vec<(String, String, bool)> = default_collections
        .iter()
        .map(|(id, desc)| (id.clone(), format!("{desc} - {id}"), false))
        .collect();

    for (id, desc) in &custom_collections {
        all_items.push((id.clone(), format!("Custom: {desc} - {id}"), true));
    }

    let add_custom_index = all_items.len();
    all_items.push((
        String::new(),
        "[+] Add custom collection(s)".to_string(),
        false,
    ));

    // Build display items and defaults
    let items: Vec<String> = all_items.iter().map(|(_, desc, _)| desc.clone()).collect();

    let defaults: Vec<bool> = all_items
        .iter()
        .map(|(id, _, _)| !id.is_empty() && current_collections.contains(id))
        .collect();

    println!("Select collections (Space to toggle, Enter to confirm):");
    println!("Find more at: https://unsplash.com/collections");
    println!();

    let selections = MultiSelect::new()
        .items(&items)
        .defaults(&defaults)
        .interact()
        .context("Failed to select collections")?;

    // Handle "Add custom collection(s)" if selected
    let mut new_collections: Vec<String> = Vec::new();
    let mut updated_custom_collections: Vec<(String, String)> = custom_collections;

    for idx in &selections {
        if *idx == add_custom_index {
            let ids_input: String = Input::new()
                .with_prompt("Enter collection IDs (comma-separated, e.g., 1234567,8901234)")
                .interact()
                .context("Failed to get collection IDs")?;

            for id in ids_input
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let desc: String = Input::new()
                    .with_prompt(format!(
                        "Description for {id} (optional, press Enter to skip):"
                    ))
                    .default(format!("Collection {id}"))
                    .interact()
                    .context("Failed to get description")?;

                let final_desc = if desc.is_empty() || desc == format!("Collection {id}") {
                    format!("Collection {id}")
                } else {
                    desc
                };

                if !updated_custom_collections.iter().any(|(cid, _)| cid == id) {
                    updated_custom_collections.push((id.to_string(), final_desc));
                }
                if !new_collections.iter().any(|cid| cid == id) {
                    new_collections.push(id.to_string());
                }
            }
        } else {
            new_collections.push(all_items[*idx].0.clone());
        }
    }

    // Search Queries selection / addition
    println!();
    println!("🔍 Search Queries (optional - use instead of or alongside collections)");
    let mut updated_search_queries = app_data.config.search_queries.clone();
    let mut should_add_queries = if updated_search_queries.is_empty() {
        Confirm::new()
            .with_prompt("Add an Unsplash search query?")
            .default(false)
            .interact()
            .context("Failed to confirm search query addition")?
    } else {
        let mut q_items: Vec<String> = updated_search_queries
            .iter()
            .map(|q| {
                format!(
                    "{} ({} · {})",
                    q.query,
                    q.orientation.label(),
                    q.sort_by.label()
                )
            })
            .collect();
        let add_query_idx = q_items.len();
        q_items.push("[+] Add search query".to_string());

        let mut q_defaults: Vec<bool> = updated_search_queries.iter().map(|q| q.enabled).collect();
        q_defaults.push(false);

        println!("Select active search queries (Space to toggle, Enter to confirm):");
        let selected_q = MultiSelect::new()
            .items(&q_items)
            .defaults(&q_defaults)
            .interact()
            .context("Failed to select search queries")?;

        for (idx, sq) in updated_search_queries.iter_mut().enumerate() {
            sq.enabled = selected_q.contains(&idx);
        }
        selected_q.contains(&add_query_idx)
    };

    while should_add_queries {
        if let Some(sq) = prompt_new_search_query()? {
            if let Some(existing) = updated_search_queries.iter_mut().find(|q| {
                q.query.eq_ignore_ascii_case(&sq.query)
                    && q.orientation == sq.orientation
                    && q.sort_by == sq.sort_by
            }) {
                existing.enabled = true;
            } else {
                updated_search_queries.push(sq);
            }
        }
        should_add_queries = Confirm::new()
            .with_prompt("Add another search query?")
            .default(false)
            .interact()
            .context("Failed to confirm adding another search query")?;
    }

    // Retention prompt
    let default_retention = app_data
        .config
        .retention_days
        .map_or_else(String::new, |d| d.to_string());
    let retention_days: Option<u64> = loop {
        let input: String = Input::new()
            .with_prompt("Keep wallpapers for how many days? (leave empty for forever, 0 to delete immediately)")
            .default(default_retention.clone())
            .allow_empty(true)
            .interact()
            .context("Failed to get retention days")?;

        if input.trim().is_empty() {
            break None;
        }

        match input.trim().parse::<u64>() {
            Ok(0) => break Some(0),
            Ok(n) => break Some(n),
            Err(_) => {
                println!("Invalid input. Please enter a number, or leave empty for forever.");
            }
        }
    };

    // LockScreen prompt
    println!();
    println!("🔒 LockScreen Configuration");
    println!("Note: LockScreen wallpaper support is currently Windows-only.");

    let enable_lockscreen = Confirm::new()
        .with_prompt("Enable LockScreen wallpaper?")
        .default(app_data.config.lockscreen_enabled)
        .interact()
        .context("Failed to get lockscreen confirmation")?;

    let lockscreen_collections = if enable_lockscreen {
        println!(
            "Enter lockScreen collection IDs (comma-separated, leave empty to use desktop collections):"
        );
        let input: String = Input::new()
            .with_prompt("LockScreen collections (optional)")
            .default(app_data.config.lockscreen_collections.join(","))
            .interact()
            .context("Failed to get lockscreen collections")?;
        input
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect()
    } else {
        Vec::new()
    };

    // Ask about system integration (skip PATH if already installed)
    println!();
    println!("🔧 System Integration");

    let enable_autostart = Confirm::new()
        .with_prompt("Enable Autostart on Login?")
        .default(true)
        .interact()
        .context("Failed to get autostart confirmation")?;

    let add_to_path = if is_installed {
        false
    } else {
        Confirm::new()
            .with_prompt("Add Wallp to PATH?")
            .default(true)
            .interact()?
    };

    // Ask to proceed
    println!();
    if is_installed {
        if !Confirm::new()
            .with_prompt("Save changes?")
            .default(true)
            .interact()?
        {
            println!("No changes made.");
            return Ok(());
        }
    } else {
        println!("Ready to install.");
        if !Confirm::new()
            .with_prompt("Proceed with installation?")
            .default(true)
            .interact()?
        {
            println!("Setup cancelled.");
            return Ok(());
        }
    }

    // ===== ACTUAL CHANGES START HERE =====

    // Skip binary installation if already installed
    if is_installed {
        // Just update settings without reinstallation
        if enable_autostart != is_autostart_enabled()
            && let Ok(current_exe) = env::current_exe()
        {
            setup_autostart(enable_autostart, &current_exe)?;
        }

        // Save configuration
        app_data.config.unsplash_access_key = access_key;
        app_data.config.interval_minutes = interval;
        app_data.config.collections = new_collections;
        app_data.config.custom_collections = updated_custom_collections;
        app_data.config.search_queries = updated_search_queries;
        app_data.config.retention_days = retention_days;
        app_data.config.lockscreen_enabled = enable_lockscreen;
        app_data.config.lockscreen_collections = lockscreen_collections;
        app_data.save()?;

        println!();
        println!("✅ Settings saved successfully!");
    } else {
        let current_exe = env::current_exe()?;

        // Platform-specific installation paths
        #[cfg(target_os = "linux")]
        let (install_dir, target_exe) = {
            let binary_dir = AppData::get_binary_dir()?;
            let target = binary_dir.join(get_exe_name());
            (binary_dir, target)
        };

        #[cfg(not(target_os = "linux"))]
        let (install_dir, target_exe) = {
            let data_dir = AppData::get_data_dir()?;
            let target = data_dir.join(get_exe_name());
            (data_dir, target)
        };

        // Ensure all necessary directories exist
        if !install_dir.exists() {
            fs::create_dir_all(&install_dir).context("Failed to create installation directory")?;
        }

        // Ensure config directory exists
        let config_dir = AppData::get_config_dir()?;
        if !config_dir.exists() {
            fs::create_dir_all(&config_dir).context("Failed to create config directory")?;
        }

        // Ensure data directory exists
        let data_dir = AppData::get_data_dir()?;
        if !data_dir.exists() {
            fs::create_dir_all(&data_dir).context("Failed to create data directory")?;
        }

        // Copy to installation directory if not already there
        let current_exe_canonical = current_exe
            .canonicalize()
            .unwrap_or_else(|_| current_exe.clone());
        let target_exe_canonical = target_exe.canonicalize().ok();

        let is_running_from_install =
            target_exe_canonical.is_some_and(|t| t == current_exe_canonical);

        let final_exe_path = if is_running_from_install {
            println!("ℹ️  Already running from installation directory.");
            current_exe
        } else {
            println!("Installing Wallp to {}", target_exe.display());
            match fs::copy(&current_exe, &target_exe) {
                Ok(_) => {
                    println!("✅ Wallp copied to installation directory.");

                    // Give the filesystem a moment to settle
                    std::thread::sleep(std::time::Duration::from_millis(500));
                    target_exe
                }
                Err(e) => {
                    println!(
                        "⚠️  Failed to copy executable: {e}. Proceeding with current executable."
                    );
                    current_exe
                }
            }
        };

        // Canonicalize the final path
        let final_exe_path = final_exe_path.canonicalize().unwrap_or(final_exe_path);

        // Save configuration
        app_data.config.unsplash_access_key = access_key;
        app_data.config.interval_minutes = interval;
        app_data.config.collections = new_collections;
        app_data.config.custom_collections = updated_custom_collections;
        app_data.config.search_queries = updated_search_queries;
        app_data.config.retention_days = retention_days;
        app_data.config.lockscreen_enabled = enable_lockscreen;
        app_data.config.lockscreen_collections = lockscreen_collections;
        app_data.save()?;

        // Setup Autostart
        if enable_autostart {
            setup_autostart(true, &final_exe_path)?;
            println!("✅ Autostart enabled.");
        } else {
            setup_autostart(false, &final_exe_path)?;
            println!("ℹ️ Autostart disabled.");
        }

        // Add to PATH
        if add_to_path {
            #[cfg(target_os = "linux")]
            {
                add_local_bin_to_path()?;
            }
            #[cfg(target_os = "windows")]
            {
                add_to_path_windows()?;
            }
            #[cfg(target_os = "macos")]
            {
                add_to_path_unix(&final_exe_path)?;
            }
        }

        println!();
        println!("✅ Wallp installed successfully!");
        println!("\nUsage:");
        println!("  wallp new     - Get new wallpaper");
        println!("  wallp next    - Next wallpaper");
        println!("  wallp prev    - Previous wallpaper");
        println!("  wallp --help  - See all commands");
        if !is_running_from_install && final_exe_path != env::current_exe()? {
            println!("\nYou can delete this installer file.");
        }

        println!();

        start_background_process(&final_exe_path)?;
    }

    Ok(())
}

#[cfg(target_os = "windows")]
fn add_to_path_windows() -> Result<()> {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    let install_dir = AppData::get_data_dir()?;
    let install_dir_str = install_dir
        .to_str()
        .context("Invalid path")?
        .replace('/', "\\");

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (env, _) = hkcu.create_subkey("Environment")?; // Create or open
    let path_val: String = env.get_value("Path").unwrap_or_default();

    let normalized_install = install_dir_str.trim_end_matches('\\');
    let paths: Vec<&str> = path_val.split(';').collect();
    if paths.iter().any(|p| {
        p.trim_end_matches('\\')
            .eq_ignore_ascii_case(normalized_install)
    }) {
        println!("ℹ️ Directory already in PATH");
        return Ok(());
    }

    let new_path = if path_val.is_empty() {
        install_dir_str
    } else {
        format!("{path_val};{install_dir_str}")
    };

    env.set_value("Path", &new_path)?;
    broadcast_environment_change();
    println!("✅ Added to PATH (restart terminal to apply changes)");

    Ok(())
}

#[cfg(target_os = "windows")]
fn broadcast_environment_change() {
    use std::ffi::CString;
    if let Ok(param) = CString::new("Environment") {
        // SAFETY: `param` is a valid NUL-terminated C string living for the duration of the call.
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::SendMessageTimeoutA(
                windows::Win32::UI::WindowsAndMessaging::HWND_BROADCAST,
                windows::Win32::UI::WindowsAndMessaging::WM_SETTINGCHANGE,
                windows::Win32::Foundation::WPARAM(0),
                windows::Win32::Foundation::LPARAM(param.as_ptr() as isize),
                windows::Win32::UI::WindowsAndMessaging::SMTO_ABORTIFHUNG,
                5000,
                None,
            );
        }
    }
}

#[cfg(not(target_family = "unix"))]
#[allow(dead_code)]
fn add_to_path_unix(_exe_path: &Path) {
    // Stub for non-unix platforms
}

#[allow(dead_code)]
fn get_shell_name() -> &'static str {
    let shell =
        std::env::var("SHELL").map_or("bash", |s| if s.contains("zsh") { "zsh" } else { "bash" });

    // Validate shell exists
    let shell_paths = ["/bin", "/usr/bin", "/usr/local/bin"];
    let shell_exists = shell_paths
        .iter()
        .any(|path| PathBuf::from(format!("{path}/{shell}")).exists());

    if shell_exists { shell } else { "sh" }
}

#[cfg(test)]
#[must_use]
pub fn get_shell_files(shell: &str) -> (String, String) {
    if shell == "zsh" {
        (".zshrc".to_string(), ".zprofile".to_string())
    } else {
        (".bashrc".to_string(), ".bash_profile".to_string())
    }
}

#[allow(dead_code)]
fn shell_escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('$', "\\$")
}

#[cfg(target_os = "windows")]
fn powershell_escape(s: &str) -> String {
    // PowerShell escaping: escape quotes, backticks, and dollar signs
    s.replace('"', "\"\"").replace('`', "``").replace('$', "`$")
}

#[cfg(test)]
#[must_use]
pub fn create_export_line(install_dir: &str) -> String {
    let escaped = shell_escape(install_dir);
    format!(r#"export PATH="$PATH:{escaped}""#)
}

#[cfg(test)]
#[must_use]
pub fn add_path_to_profile_content(content: &str, install_dir: &str) -> String {
    let export_line = create_export_line(install_dir);
    // Use exact line matching to avoid false positives
    if content.lines().any(|line| line.trim() == export_line) {
        return content.to_string();
    }
    format!("{content}\n# Wallp\n{export_line}\n")
}

#[cfg(test)]
#[must_use]
pub fn remove_path_from_profile_content(content: &str, install_dir: &str) -> String {
    let export_line = create_export_line(install_dir);
    content
        .lines()
        .filter(|line| line.trim() != export_line && !line.contains("# Wallp"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
#[must_use]
pub fn is_path_in_profile(content: &str, install_dir: &str) -> bool {
    let export_line = create_export_line(install_dir);
    content.lines().any(|line| line.trim() == export_line)
}

#[cfg(unix)]
#[allow(dead_code)]
fn add_to_path_unix(exe_path: &Path) -> Result<()> {
    use std::io::Write;

    let install_dir = exe_path
        .parent()
        .context("Failed to get executable directory")?;
    let install_dir_str = install_dir.to_str().context("Invalid path")?;
    let escaped_path = shell_escape(install_dir_str);

    let shell = get_shell_name();
    let (rc_file, profile_file) = if shell == "zsh" {
        (".zshrc".to_string(), ".zprofile".to_string())
    } else {
        (".bashrc".to_string(), ".bash_profile".to_string())
    };

    let base_dirs = directories::BaseDirs::new().context("Failed to get home directory")?;
    let home_dir = base_dirs.home_dir();

    let export_line = format!(r#"export PATH="$PATH:{escaped_path}""#);

    for profile_name in &[&rc_file, &profile_file] {
        let profile_path = home_dir.join(profile_name);

        // Check permissions if file exists
        if profile_path.exists() {
            let metadata = fs::metadata(&profile_path)?;
            if metadata.permissions().readonly() {
                println!("⚠️  Profile {profile_name} is read-only, skipping");
                continue;
            }
        }

        let profile_content = if profile_path.exists() {
            fs::read_to_string(&profile_path).unwrap_or_default()
        } else {
            String::new()
        };

        // Use exact line matching to avoid false positives
        if profile_content
            .lines()
            .any(|line| line.trim() == export_line)
        {
            println!("ℹ️ Directory already in PATH ({profile_name})");
            continue;
        }

        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&profile_path)
            .context(format!("Failed to open {profile_name}"))?;

        writeln!(file, "\n# Wallp\nexport PATH=\"$PATH:{escaped_path}\"")
            .context(format!("Failed to write to {profile_name}"))?;
    }

    println!("✅ Added to PATH (restart terminal to apply changes)");

    Ok(())
}

#[cfg(target_os = "linux")]
fn add_local_bin_to_path() -> Result<()> {
    use std::io::Write;

    let binary_dir = AppData::get_binary_dir()?;
    let binary_dir_str = binary_dir.to_str().context("Invalid path")?;
    let escaped_path = shell_escape(binary_dir_str);

    let shell = get_shell_name();
    let (rc_file, profile_file) = if shell == "zsh" {
        (".zshrc".to_string(), ".zprofile".to_string())
    } else {
        (".bashrc".to_string(), ".bash_profile".to_string())
    };

    let base_dirs = directories::BaseDirs::new().context("Failed to get home directory")?;
    let home_dir = base_dirs.home_dir();

    let export_line = format!(r#"export PATH="$PATH:{escaped_path}""#);

    for profile_name in &[&rc_file, &profile_file] {
        let profile_path = home_dir.join(profile_name);

        // Check permissions if file exists
        if profile_path.exists() {
            let metadata = fs::metadata(&profile_path)?;
            if metadata.permissions().readonly() {
                println!("⚠️  Profile {profile_name} is read-only, skipping");
                continue;
            }
        }

        let profile_content = if profile_path.exists() {
            fs::read_to_string(&profile_path).unwrap_or_default()
        } else {
            String::new()
        };

        // Use exact line matching to avoid false positives
        if profile_content
            .lines()
            .any(|line| line.trim() == export_line)
        {
            println!("ℹ️ Directory already in PATH");
            continue;
        }

        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&profile_path)
            .context(format!("Failed to open {profile_name}"))?;

        writeln!(file, "\n# Wallp\nexport PATH=\"$PATH:{escaped_path}\"")
            .context(format!("Failed to write to {profile_name}"))?;
    }

    println!("✅ Added to PATH (restart terminal to apply changes)");

    Ok(())
}

#[cfg(not(target_os = "linux"))]
#[allow(dead_code)]
fn add_local_bin_to_path() -> Result<()> {
    anyhow::bail!("add_local_bin_to_path is only applicable on Linux")
}

#[cfg(target_os = "macos")]
fn build_auto_launch(app_path: &str) -> Result<auto_launch::AutoLaunch> {
    auto_launch::AutoLaunchBuilder::new()
        .set_app_name("Wallp")
        .set_app_path(app_path)
        .set_macos_launch_mode(auto_launch::MacOSLaunchMode::LaunchAgent)
        .build()
        .map_err(|e| anyhow::anyhow!("Failed to build auto_launch: {e}"))
}

#[cfg(not(target_os = "macos"))]
fn build_auto_launch(app_path: &str) -> Result<auto_launch::AutoLaunch> {
    auto_launch::AutoLaunchBuilder::new()
        .set_app_name("Wallp")
        .set_app_path(app_path)
        .build()
        .map_err(|e| anyhow::anyhow!("Failed to build auto_launch: {e}"))
}

/// Setup autostart for the application.
///
/// # Errors
///
/// Returns an error if the auto-launch builder fails or if enabling/disabling fails.
pub fn setup_autostart(enable: bool, exe_path: &Path) -> Result<()> {
    let normalized_path = normalize_path_for_registry(exe_path);
    let app_path = normalized_path
        .to_str()
        .context("Failed to get executable path as string")?;

    let auto = build_auto_launch(app_path)?;

    if enable {
        auto.enable()
            .map_err(|e| anyhow::anyhow!("Failed to enable autostart: {e}"))?;
    } else {
        auto.disable()
            .map_err(|e| anyhow::anyhow!("Failed to disable autostart: {e}"))?;
    }
    Ok(())
}

fn start_background_process(exe_path: &Path) -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        let mut cmd = Command::new(exe_path);
        cmd.creation_flags(DETACHED_PROCESS);
        cmd.spawn().context("Failed to start background process")?;
    }

    #[cfg(not(target_os = "windows"))]
    {
        let exe_str = exe_path.display().to_string();
        Command::new("nohup")
            .arg(&exe_str)
            .arg("-")
            .spawn()
            .context("Failed to start background process")?;
    }

    println!("🚀 Wallp started in background.");
    Ok(())
}

fn run_async<F: std::future::Future<Output = Result<()>>>(fut: F) -> Result<()> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("Failed to create tokio runtime")?;
    rt.block_on(fut)
}

/// Handle the parsed CLI command.
///
/// # Errors
///
/// Returns an error if the command fails to execute or if the tokio runtime fails to create.
#[allow(clippy::too_many_lines)]
pub fn handle_command(cmd: &Commands) -> Result<()> {
    match cmd {
        Commands::Setup => {
            setup_wizard()?;
        }
        Commands::New => {
            run_async(manager::new())?;
            println!("✨ New wallpaper set.");
        }
        Commands::Next => {
            run_async(manager::next())?;
            println!("⏩ Next wallpaper set.");
        }
        Commands::Prev => {
            run_async(manager::prev())?;
            println!("⏪ Previous wallpaper set.");
        }
        Commands::Status => {
            let data = AppData::load()?;
            println!(
                "Status: {}",
                if data.state.is_running {
                    "Running"
                } else {
                    "Stopped"
                }
            );
            println!("Next Run: {}", format_datetime(&data.state.next_run_at));
            println!("Last Run: {}", format_datetime(&data.state.last_run_at));
            if let Some(w) = manager::get_current_wallpaper()? {
                let title = w.title.unwrap_or_default();
                let author = w.author.unwrap_or_default();
                if !title.is_empty() && !author.is_empty() {
                    println!("Current: {title} by {author}");
                }
            }
        }
        Commands::Info => {
            if let Some(w) = manager::get_current_wallpaper()? {
                println!("Title: {}", w.title.unwrap_or_default());
                println!("Author: {}", w.author.unwrap_or_default());
                if let Some(url) = w.url {
                    println!();
                    println!("View: {url}");
                }
            } else {
                println!("No wallpaper in history.");
            }
        }
        Commands::Set { index } => {
            let data = AppData::load()?;
            let history_len = data.history.len();

            if history_len == 0 {
                println!("No wallpaper in history.");
                return Ok(());
            }

            if let Some(idx) = index {
                run_async(manager::set_by_index(*idx))?;
                println!("✅ Wallpaper set to index {idx}");
            } else {
                println!("Select a wallpaper (most recent is 0):");
                println!();

                let mut shown = 0;
                let mut total_shown = 0;
                let max_initial = 5;
                let max_more = 10;

                loop {
                    if shown >= history_len {
                        break;
                    }

                    let to_show = if shown == 0 { max_initial } else { max_more };
                    let items: Vec<String> = data
                        .history
                        .iter()
                        .rev()
                        .skip(shown)
                        .take(to_show)
                        .enumerate()
                        .map(|(i, w)| {
                            let idx = shown + i;
                            format!(
                                "{}: {} by {}",
                                idx,
                                w.title.clone().unwrap_or_default(),
                                w.author.clone().unwrap_or_default()
                            )
                        })
                        .collect();

                    for item in &items {
                        println!("{item}");
                    }

                    shown += items.len();
                    total_shown += items.len();

                    if shown >= history_len {
                        break;
                    }

                    let prompt = if total_shown == max_initial {
                        "Enter number (or 'm' for more):"
                    } else {
                        "Enter number (or 'm' for more, 'q' to quit):"
                    };

                    let input: String = Input::new()
                        .with_prompt(prompt)
                        .interact()
                        .context("Failed to get input")?;

                    if input.eq_ignore_ascii_case("q") {
                        println!("Cancelled.");
                        return Ok(());
                    }

                    if input.eq_ignore_ascii_case("m") {
                        continue;
                    }

                    match input.trim().parse::<usize>() {
                        Ok(idx) => {
                            run_async(manager::set_by_index(idx))?;
                            println!("✅ Wallpaper set to index {idx}");
                            break;
                        }
                        Err(_) => {
                            println!(
                                "Invalid input. Enter a number, 'm' for more, or 'q' to quit."
                            );
                        }
                    }
                }
            }
        }
        Commands::Folder => {
            let path = AppData::get_data_dir()?.join("wallpapers");
            open::that(path)?;
        }
        Commands::Config => {
            let path = AppData::get_config_path()?;
            open::that(path)?;
        }
        Commands::List => {
            let data = AppData::load()?;
            let history_len = data.history.len();
            let max_initial = 5;
            let max_more = 10;

            let mut shown = 0;
            loop {
                let to_show = if shown == 0 { max_initial } else { max_more };
                let items: Vec<String> = data
                    .history
                    .iter()
                    .rev()
                    .skip(shown)
                    .take(to_show)
                    .enumerate()
                    .map(|(i, w)| {
                        let idx = shown + i;
                        format!(
                            "{}: {} by {}",
                            idx,
                            w.title.clone().unwrap_or_default(),
                            w.author.clone().unwrap_or_default()
                        )
                    })
                    .collect();

                for item in &items {
                    println!("{item}");
                }

                shown += items.len();

                if shown >= history_len {
                    break;
                }

                let prompt = "Enter 'm' for more, 'q' to quit";
                let input: String = Input::new()
                    .with_prompt(prompt)
                    .interact()
                    .context("Failed to get input")?;

                if input.eq_ignore_ascii_case("q") {
                    break;
                }

                if !input.eq_ignore_ascii_case("m") {
                    break;
                }
            }
        }
        Commands::Settings => {
            let data = AppData::load()?;
            let config = &data.config;

            // Format API key (masked)
            let api_key = mask_api_key(&config.unsplash_access_key);

            // Build collections list with descriptions
            let default_collections = get_default_collections_info();
            let mut collection_lines = Vec::new();

            for col_id in &config.collections {
                let desc = default_collections
                    .iter()
                    .find(|(id, _)| id == col_id)
                    .map(|(_, d)| d.clone())
                    .or_else(|| {
                        config
                            .custom_collections
                            .iter()
                            .find(|(id, _)| id == col_id)
                            .map(|(_, d)| d.clone())
                    })
                    .unwrap_or_else(|| "Unknown".to_string());

                collection_lines.push(format!("  - {desc} ({col_id})"));
            }

            // Format interval
            let interval_str = format_interval_for_display(config.interval_minutes);

            // Format retention
            let retention_str = match config.retention_days {
                Some(0) => "Delete immediately".to_string(),
                Some(n) => format!("{n} days"),
                None => "Forever".to_string(),
            };

            // Autostart status
            let autostart_str = if is_autostart_enabled() {
                "Enabled"
            } else {
                "Disabled"
            };

            // PATH status
            let path_str = if which::which("wallp").is_ok() {
                "Yes"
            } else {
                "No"
            };

            println!();
            println!("API Key: {api_key}");
            println!("Search Queries:");
            if config.search_queries.is_empty() {
                println!("  (none)");
            } else {
                for sq in &config.search_queries {
                    let state_suffix = if sq.enabled { "" } else { " [disabled]" };
                    println!(
                        "  - \"{}\" ({}, sort: {}){state_suffix}",
                        sq.query,
                        sq.orientation.label(),
                        sq.sort_by.label()
                    );
                }
            }
            println!("Collections:");
            if collection_lines.is_empty() {
                println!("  (none)");
            } else {
                for line in collection_lines {
                    println!("{line}");
                }
            }
            println!("Update Interval: {interval_str}");
            println!("Retention: {retention_str}");
            println!("Autostart: {autostart_str}");
            println!("Application in PATH: {path_str}");
            println!(
                "LockScreen Enabled: {}",
                if config.lockscreen_enabled {
                    "Yes"
                } else {
                    "No"
                }
            );
            if config.lockscreen_enabled {
                let lockscreen_col_str = if config.lockscreen_collections.is_empty() {
                    "Use desktop collections".to_string()
                } else {
                    config.lockscreen_collections.join(", ")
                };
                println!("LockScreen Collections: {lockscreen_col_str}");
            }
            let current_season = Season::current(config.hemisphere);
            if config.seasonal_enabled {
                println!(
                    "Seasonal Mode: Enabled ({current_season}, {}, {}% seasonal)",
                    config.hemisphere,
                    config.seasonal_ratio.min(100)
                );
            } else {
                println!("Seasonal Mode: Disabled");
            }
            let resolved_mood = selector::current_resolved_mood(config.mood);
            if config.mood == Mood::Auto {
                println!("Mood: auto (currently {resolved_mood})");
            } else {
                println!("Mood: {}", config.mood);
            }
            println!("Min Width: {}px", config.min_width);
        }
        Commands::Seasonal {
            action,
            hemisphere,
            ratio,
            mood,
        } => {
            let mut data = AppData::load()?;
            let mut changed = false;

            if let Some(hemi) = hemisphere {
                match hemi.to_lowercase().as_str() {
                    "north" | "n" => {
                        data.config.hemisphere = Hemisphere::North;
                        changed = true;
                        println!("✅ Hemisphere set to north.");
                    }
                    "south" | "s" => {
                        data.config.hemisphere = Hemisphere::South;
                        changed = true;
                        println!("✅ Hemisphere set to south.");
                    }
                    other => {
                        anyhow::bail!("Unknown hemisphere '{other}'. Use 'north' or 'south'.");
                    }
                }
            }

            if let Some(r) = ratio {
                data.config.seasonal_ratio = (*r).min(100);
                changed = true;
                println!("✅ Seasonal ratio set to {}%.", data.config.seasonal_ratio);
            }

            if let Some(m) = mood {
                match m.to_lowercase().as_str() {
                    "auto" => {
                        data.config.mood = Mood::Auto;
                        changed = true;
                        println!("✅ Mood set to auto (matches time of day).");
                    }
                    "dark" => {
                        data.config.mood = Mood::Dark;
                        changed = true;
                        println!("✅ Mood set to dark.");
                    }
                    "bright" => {
                        data.config.mood = Mood::Bright;
                        changed = true;
                        println!("✅ Mood set to bright.");
                    }
                    "any" => {
                        data.config.mood = Mood::Any;
                        changed = true;
                        println!("✅ Mood set to any.");
                    }
                    other => {
                        anyhow::bail!(
                            "Unknown mood '{other}'. Use 'auto', 'dark', 'bright', or 'any'."
                        );
                    }
                }
            }

            match action.as_deref() {
                Some("on" | "enable") => {
                    data.config.seasonal_enabled = true;
                    changed = true;
                    println!("✅ Seasonal mode enabled.");
                }
                Some("off" | "disable") => {
                    data.config.seasonal_enabled = false;
                    changed = true;
                    println!("✅ Seasonal mode disabled.");
                }
                Some("status") | None => {
                    if !changed {
                        let season = Season::current(data.config.hemisphere);
                        let resolved = selector::current_resolved_mood(data.config.mood);
                        println!();
                        println!(
                            "Seasonal Mode: {}",
                            if data.config.seasonal_enabled {
                                "Enabled"
                            } else {
                                "Disabled"
                            }
                        );
                        println!("Current Season: {season} ({})", data.config.hemisphere);
                        println!("Seasonal Ratio: {}%", data.config.seasonal_ratio.min(100));
                        println!("Mood: {} (currently {resolved})", data.config.mood);
                    }
                }
                Some(other) => {
                    anyhow::bail!("Unknown action '{other}'. Use 'on', 'off', or 'status'.");
                }
            }

            if changed {
                data.save()?;
            }
        }
        Commands::Search {
            action,
            query,
            orientation,
            sort,
        } => {
            let mut data = AppData::load()?;
            match action
                .as_deref()
                .unwrap_or("list")
                .to_ascii_lowercase()
                .as_str()
            {
                "add" => {
                    let new_sq = if let Some(raw) = query {
                        let (parsed_query, url_ori, url_sort) =
                            SearchQuery::parse_raw_input(raw)
                                .ok_or_else(|| anyhow::anyhow!("Search query cannot be empty."))?;

                        let final_ori = match orientation {
                            Some(o) => Orientation::parse_str(o).ok_or_else(|| {
                                anyhow::anyhow!(
                                    "Unknown orientation '{o}'. Use 'landscape', 'portrait', 'squarish', or 'any'."
                                )
                            })?,
                            None => url_ori.unwrap_or(Orientation::Landscape),
                        };

                        let final_sort = match sort {
                            Some(s) => SortBy::parse_str(s).ok_or_else(|| {
                                anyhow::anyhow!(
                                    "Unknown sort order '{s}'. Use 'relevant', 'latest', or 'curated'."
                                )
                            })?,
                            None => url_sort.unwrap_or(SortBy::Relevant),
                        };

                        SearchQuery {
                            query: parsed_query,
                            orientation: final_ori,
                            sort_by: final_sort,
                            enabled: true,
                        }
                    } else if let Some(sq) = prompt_new_search_query()? {
                        sq
                    } else {
                        println!("Cancelled.");
                        return Ok(());
                    };

                    if let Some(existing) = data.config.search_queries.iter_mut().find(|q| {
                        q.query.eq_ignore_ascii_case(&new_sq.query)
                            && q.orientation == new_sq.orientation
                            && q.sort_by == new_sq.sort_by
                    }) {
                        existing.enabled = true;
                    } else {
                        data.config.search_queries.push(new_sq.clone());
                    }
                    data.save()?;
                    println!(
                        "✅ Search query added: \"{}\" ({}, sort: {})",
                        new_sq.query,
                        new_sq.orientation.label(),
                        new_sq.sort_by.label()
                    );
                }
                "remove" | "rm" | "delete" => {
                    let target = query
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .ok_or_else(|| {
                            anyhow::anyhow!(
                                "Specify a query number or query string to remove (e.g. 'wallp search remove 1')."
                            )
                        })?;

                    let removed = if let Ok(num) = target.parse::<usize>()
                        && num >= 1
                        && num <= data.config.search_queries.len()
                    {
                        Some(data.config.search_queries.remove(num - 1))
                    } else if let Some(pos) = data
                        .config
                        .search_queries
                        .iter()
                        .position(|q| q.query.eq_ignore_ascii_case(target))
                    {
                        Some(data.config.search_queries.remove(pos))
                    } else {
                        None
                    };

                    if let Some(sq) = removed {
                        data.save()?;
                        println!("✅ Removed search query: \"{}\"", sq.query);
                    } else {
                        anyhow::bail!("No matching search query found for '{target}'.");
                    }
                }
                "clear" => {
                    data.config.search_queries.clear();
                    data.save()?;
                    println!("✅ All search queries cleared.");
                }
                "list" | "status" => {
                    println!();
                    println!("Search Queries:");
                    if data.config.search_queries.is_empty() {
                        println!("  (none)");
                    } else {
                        for (idx, sq) in data.config.search_queries.iter().enumerate() {
                            let state = if sq.enabled { "" } else { " [disabled]" };
                            println!(
                                "  {}. \"{}\" ({}, sort: {}){state}",
                                idx + 1,
                                sq.query,
                                sq.orientation.label(),
                                sq.sort_by.label()
                            );
                        }
                    }
                }
                other => {
                    anyhow::bail!(
                        "Unknown search action '{other}'. Use 'add', 'remove', 'clear', or 'list'."
                    );
                }
            }
        }
        Commands::Lockscreen {
            action,
            collections,
        } => {
            let mut data = AppData::load()?;

            if let Some(cols) = collections {
                data.config.lockscreen_collections = cols
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .collect();
                data.save()?;
                println!("✅ LockScreen collections updated.");
            }

            match action.as_deref() {
                Some("on" | "enable") => {
                    data.config.lockscreen_enabled = true;
                    data.save()?;
                    println!("✅ LockScreen wallpaper enabled.");
                }
                Some("off" | "disable") => {
                    data.config.lockscreen_enabled = false;
                    data.save()?;
                    println!("✅ LockScreen wallpaper disabled.");
                }
                Some("status") | None => {
                    println!();
                    println!(
                        "LockScreen: {}",
                        if data.config.lockscreen_enabled {
                            "Enabled"
                        } else {
                            "Disabled"
                        }
                    );
                    let col_str = if data.config.lockscreen_collections.is_empty() {
                        "Use desktop collections".to_string()
                    } else {
                        data.config.lockscreen_collections.join(", ")
                    };
                    println!("Collections: {col_str}");
                }
                Some(other) => {
                    eprintln!("Unknown action: {other}. Use 'on', 'off', or 'status'.");
                }
            }
        }
        Commands::Uninstall => handle_uninstall()?,
        Commands::Ui { page } => {
            let ui_page = crate::gui::UiPage::from_str_arg(page).ok_or_else(|| {
                anyhow::anyhow!("Unknown UI page '{page}'. Use 'setup', 'info', or 'about'.")
            })?;
            crate::gui::run(ui_page)?;
        }
    }
    Ok(())
}

#[allow(clippy::too_many_lines)]
fn handle_uninstall() -> Result<()> {
    println!("[WARNING] This will permanently remove Wallp and all associated data:");
    println!("          - Remove from system startup");
    println!("          - Delete configuration and wallpaper history");
    println!("          - Remove from PATH environment variable");
    println!();

    if !Confirm::new()
        .with_prompt("Are you sure you want to uninstall Wallp?")
        .default(false)
        .interact()?
    {
        println!();
        println!("Uninstall cancelled.");
        return Ok(());
    }

    println!();
    println!("Uninstalling Wallp...");
    // Kill other wallp instances (Tray app)
    #[cfg(target_os = "windows")]
    {
        let my_pid = std::process::id();
        let output = Command::new("taskkill")
            .args(["/F", "/IM", "wallp.exe", "/FI", &format!("PID ne {my_pid}")])
            .output();

        if output.is_ok_and(|o| o.status.success()) {
            println!("[  OK  ] Stopped background processes");
            std::thread::sleep(std::time::Duration::from_secs(2));
        } else {
            println!("[WARNING] Could not stop all Wallp processes - please close Wallp manually");
        }
    }
    #[cfg(target_os = "linux")]
    {
        let output = Command::new("pkill").args(["-x", "wallp"]).output();
        if output.is_ok_and(|o| o.status.success()) {
            println!("[  OK  ] Stopped background processes");
            std::thread::sleep(std::time::Duration::from_secs(2));
        } else {
            println!("[WARNING] Could not stop all Wallp processes - please close Wallp manually");
        }
    }
    #[cfg(target_os = "macos")]
    {
        let output = Command::new("killall").arg("wallp").output();
        if output.is_ok_and(|o| o.status.success()) {
            println!("[  OK  ] Stopped background processes");
            std::thread::sleep(std::time::Duration::from_secs(2));
        } else {
            println!("[WARNING] Could not stop all Wallp processes - please close Wallp manually");
        }
    }

    // Remove from autostart using the appropriate paths for each platform
    #[cfg(target_os = "linux")]
    {
        if let Ok(binary_dir) = AppData::get_binary_dir() {
            let installed_exe = binary_dir.join("wallp");
            let _ = setup_autostart(false, &installed_exe);
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        if let Ok(data_dir) = AppData::get_data_dir() {
            let exe_name = if cfg!(target_os = "windows") {
                "wallp.exe"
            } else {
                "wallp"
            };
            let installed_exe = data_dir.join(exe_name);
            let _ = setup_autostart(false, &installed_exe);
        }
    }
    // Also try current exe just in case
    if let Ok(current_exe) = env::current_exe() {
        let _ = setup_autostart(false, &current_exe);
    }

    #[cfg(target_os = "windows")]
    {
        if let Err(e) = remove_from_path_windows() {
            println!("[FAILED] Failed to remove from PATH: {e}");
        } else {
            println!("[  OK  ] Removed from PATH");
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Err(e) = remove_local_bin_from_path() {
            println!("[FAILED] Failed to remove from PATH: {e}");
        } else {
            println!("[  OK  ] Removed from PATH");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Err(e) = remove_from_path_unix() {
            println!("[FAILED] Failed to remove from PATH: {e}");
        } else {
            println!("[  OK  ] Removed from PATH");
        }
    }

    // Platform-specific cleanup
    let current_exe = env::current_exe()?;

    #[cfg(target_os = "linux")]
    {
        if let Ok(binary_dir) = AppData::get_binary_dir() {
            let binary_path = binary_dir.join("wallp");
            if binary_path.exists() {
                match std::fs::remove_file(&binary_path) {
                    Ok(()) => println!("[  OK  ] Removed binary"),
                    Err(e) => println!("[FAILED] Failed to remove binary: {e}"),
                }
            }
        }

        if let Ok(config_dir) = AppData::get_config_dir()
            && config_dir.exists()
        {
            if std::fs::remove_dir_all(&config_dir).is_ok() {
                println!("[  OK  ] Removed configuration");
            } else {
                std::thread::sleep(std::time::Duration::from_secs(1));
                let _ = std::fs::remove_dir_all(&config_dir);
            }
        }

        if let Ok(data_dir) = AppData::get_data_dir()
            && data_dir.exists()
        {
            if std::fs::remove_dir_all(&data_dir).is_ok() {
                println!("[  OK  ] Removed data directory");
            } else {
                std::thread::sleep(std::time::Duration::from_secs(1));
                let _ = std::fs::remove_dir_all(&data_dir);
            }
        }
    }

    #[cfg(not(target_os = "linux"))]
    {
        if let Ok(data_dir) = AppData::get_data_dir()
            && data_dir.exists()
        {
            if std::fs::remove_dir_all(&data_dir).is_ok() {
                println!("[  OK  ] Removed data and configuration");
            } else {
                std::thread::sleep(std::time::Duration::from_secs(1));
                let _ = std::fs::remove_dir_all(&data_dir);
            }
        }
    }

    // Check if running from installation directory
    let is_running_from_install = AppData::get_data_dir().is_ok_and(|data_dir| {
        let data_dir_canonical = data_dir.canonicalize().unwrap_or_else(|_| data_dir.clone());
        let current_exe_canonical = current_exe
            .canonicalize()
            .unwrap_or_else(|_| current_exe.clone());
        current_exe_canonical.starts_with(&data_dir_canonical)
    });

    #[cfg(target_os = "linux")]
    let is_running_from_install = is_running_from_install || {
        AppData::get_binary_dir().is_ok_and(|binary_dir| {
            let binary_dir_canonical = binary_dir
                .canonicalize()
                .unwrap_or_else(|_| binary_dir.clone());
            let current_exe_canonical = current_exe
                .canonicalize()
                .unwrap_or_else(|_| current_exe.clone());
            current_exe_canonical.starts_with(&binary_dir_canonical)
        })
    };

    if is_running_from_install {
        // Self-delete: spawn to delete exe and directories after we exit
        println!("[INFO] Running from installation directory - scheduling self-deletion");

        #[allow(unused_variables)]
        let exe_path = current_exe.display().to_string();

        #[cfg(target_os = "windows")]
        {
            let data_dir = AppData::get_data_dir().map_or_default(|p| p.display().to_string());

            let escaped_exe_path = powershell_escape(&exe_path);
            let escaped_data_dir = powershell_escape(&data_dir);

            let ps_script = format!(
                r#"Start-Sleep -Seconds 2
Set-Location $env:TEMP
Remove-Item -LiteralPath "{escaped_exe_path}" -Force -ErrorAction SilentlyContinue
Remove-Item -LiteralPath "{escaped_data_dir}" -Recurse -Force -ErrorAction SilentlyContinue"#
            );
            let _ = Command::new("powershell")
                .args(["-WindowStyle", "Hidden", "-Command", &ps_script])
                .spawn();
        }

        #[cfg(target_os = "linux")]
        {
            let exe_path = current_exe.display().to_string();
            let data_dir = AppData::get_data_dir().map_or_default(|p| p.display().to_string());
            let config_dir = AppData::get_config_dir().map_or_default(|p| p.display().to_string());
            let binary_dir =
                AppData::get_binary_dir().map_or_default(|p| p.join("wallp").display().to_string());

            let escaped_exe = shell_escape(&exe_path);
            let escaped_data = shell_escape(&data_dir);
            let escaped_config = shell_escape(&config_dir);
            let escaped_binary = shell_escape(&binary_dir);

            let script = format!(
                r#"for i in 1 2 3 4 5; do
  sleep 1
  rm -f "{escaped_exe}" 2>/dev/null
  rm -rf "{escaped_data}" 2>/dev/null
  rm -rf "{escaped_config}" 2>/dev/null
  rm -f "{escaped_binary}" 2>/dev/null
done"#
            );
            let _ = Command::new("sh").args(["-c", &script]).spawn();
        }

        #[cfg(target_os = "macos")]
        {
            let exe_path = current_exe.display().to_string();
            let data_dir = AppData::get_data_dir().map_or_default(|p| p.display().to_string());

            let escaped_exe = shell_escape(&exe_path);
            let escaped_data = shell_escape(&data_dir);

            let script = format!(
                r#"for i in 1 2 3 4 5; do
  sleep 1
  rm -f "{escaped_exe}" 2>/dev/null
  rm -rf "{escaped_data}" 2>/dev/null
done"#
            );
            let _ = Command::new("sh").args(["-c", &script]).spawn();
        }

        println!();
        println!("Uninstall complete. All installed files will be removed shortly.");
        std::process::exit(0);
    }

    println!();
    println!("Uninstall complete. You can now delete this executable.");
    Ok(())
}

#[cfg(target_os = "windows")]
fn remove_from_path_windows() -> Result<()> {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    // Remove BOTH current dir and installed dir if present, just to be sure
    let current_exe = env::current_exe()?;
    let current_dir = current_exe.parent().unwrap_or_else(|| Path::new(""));

    let data_dir = AppData::get_data_dir()?; // roaming/wallp

    let paths_to_remove = [current_dir.to_path_buf(), data_dir];

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (env, _) = hkcu.create_subkey("Environment")?;
    let path_val: String = env.get_value("Path").unwrap_or_default();

    let mut paths: Vec<&str> = path_val.split(';').collect();
    let original_len = paths.len();

    paths.retain(|p| {
        let p_path = PathBuf::from(p);
        !paths_to_remove
            .iter()
            .any(|r| p_path == *r || p.eq_ignore_ascii_case(r.to_str().unwrap_or("")))
            && !p.is_empty()
    });

    if paths.len() == original_len {
        println!("ℹ️ Directory was not in PATH.");
        return Ok(());
    }

    let new_path = paths.join(";");
    env.set_value("Path", &new_path)?;
    broadcast_environment_change();
    println!("✅ Removed from PATH.");

    Ok(())
}

#[cfg(unix)]
#[allow(dead_code)]
fn remove_from_path_unix() -> Result<()> {
    let data_dir = AppData::get_data_dir()?;
    let install_dir_str = data_dir.to_str().context("Invalid path")?;
    let escaped_path = shell_escape(install_dir_str);

    let shell = get_shell_name();
    let (rc_file, profile_file) = if shell == "zsh" {
        (".zshrc".to_string(), ".zprofile".to_string())
    } else {
        (".bashrc".to_string(), ".bash_profile".to_string())
    };

    let base_dirs = directories::BaseDirs::new().context("Failed to get home directory")?;
    let home_dir = base_dirs.home_dir().to_path_buf();

    let export_line = format!(r#"export PATH="$PATH:{escaped_path}""#);

    for profile_name in &[&rc_file, &profile_file] {
        let profile_path = home_dir.join(profile_name);
        if !profile_path.exists() {
            continue;
        }

        let profile_content =
            fs::read_to_string(&profile_path).context("Failed to read shell profile")?;

        // Use exact line matching to avoid false positives
        if !profile_content
            .lines()
            .any(|line| line.trim() == export_line)
        {
            continue;
        }

        let new_content: String = profile_content
            .lines()
            .filter(|line| line.trim() != export_line && !line.contains("# Wallp"))
            .collect::<Vec<_>>()
            .join("\n");

        fs::write(&profile_path, new_content).context("Failed to write shell profile")?;
    }

    println!("✅ Removed from PATH.");
    println!("ℹ️ Restart your terminal or run 'source {rc_file}' to apply changes.");

    Ok(())
}

#[cfg(target_os = "linux")]
fn remove_local_bin_from_path() -> Result<()> {
    let binary_dir = AppData::get_binary_dir()?;
    let binary_dir_str = binary_dir.to_str().context("Invalid path")?;
    let escaped_path = shell_escape(binary_dir_str);

    let shell = get_shell_name();
    let (rc_file, profile_file) = if shell == "zsh" {
        (".zshrc".to_string(), ".zprofile".to_string())
    } else {
        (".bashrc".to_string(), ".bash_profile".to_string())
    };

    let base_dirs = directories::BaseDirs::new().context("Failed to get home directory")?;
    let home_dir = base_dirs.home_dir().to_path_buf();

    let export_line = format!(r#"export PATH="$PATH:{escaped_path}""#);

    for profile_name in &[&rc_file, &profile_file] {
        let profile_path = home_dir.join(profile_name);
        if !profile_path.exists() {
            continue;
        }

        let profile_content =
            fs::read_to_string(&profile_path).context("Failed to read shell profile")?;

        // Use exact line matching to avoid false positives
        if !profile_content
            .lines()
            .any(|line| line.trim() == export_line)
        {
            continue;
        }

        let new_content: String = profile_content
            .lines()
            .filter(|line| line.trim() != export_line && !line.contains("# Wallp"))
            .collect::<Vec<_>>()
            .join("\n");

        fs::write(&profile_path, new_content).context("Failed to write shell profile")?;
    }

    println!("✅ Removed from PATH.");
    println!("ℹ️ Restart your terminal or run 'source {rc_file}' to apply changes.");

    Ok(())
}

#[cfg(not(target_os = "linux"))]
#[allow(dead_code)]
fn remove_local_bin_from_path() -> Result<()> {
    anyhow::bail!("remove_local_bin_from_path is only applicable on Linux")
}

#[cfg(not(target_family = "unix"))]
#[allow(dead_code)]
fn remove_from_path_unix() {
    // Stub for non-unix platforms
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_get_shell_files_bash() {
        let (rc, profile) = get_shell_files("bash");
        assert_eq!(rc, ".bashrc");
        assert_eq!(profile, ".bash_profile");
    }

    #[test]
    fn test_get_shell_files_zsh() {
        let (rc, profile) = get_shell_files("zsh");
        assert_eq!(rc, ".zshrc");
        assert_eq!(profile, ".zprofile");
    }

    #[test]
    fn test_create_export_line() {
        let line = create_export_line("/home/user/.config/wallp");
        assert_eq!(line, r#"export PATH="$PATH:/home/user/.config/wallp""#);
    }

    #[test]
    fn test_create_export_line_with_spaces() {
        let line = create_export_line("/home/user/My Documents/wallp");
        assert_eq!(line, r#"export PATH="$PATH:/home/user/My Documents/wallp""#);
    }

    #[test]
    fn test_add_path_to_profile_empty() {
        let result = add_path_to_profile_content("", "/home/user/.config/wallp");
        assert!(result.contains(r#"export PATH="$PATH:/home/user/.config/wallp""#));
        assert!(result.contains("# Wallp"));
    }

    #[test]
    fn test_add_path_to_profile_existing() {
        let existing = r#"export PATH="$PATH:/usr/bin"
export EDITOR=vim"#;
        let result = add_path_to_profile_content(existing, "/home/user/.config/wallp");
        assert!(result.contains(r#"export PATH="$PATH:/usr/bin""#));
        assert!(result.contains(r#"export PATH="$PATH:/home/user/.config/wallp""#));
        assert!(result.contains("# Wallp"));
    }

    #[test]
    fn test_add_path_to_profile_already_exists() {
        let existing = r#"export PATH="$PATH:/home/user/.config/wallp"
export EDITOR=vim"#;
        let result = add_path_to_profile_content(existing, "/home/user/.config/wallp");
        let count = result
            .matches("export PATH=\"$PATH:/home/user/.config/wallp\"")
            .count();
        assert_eq!(count, 1);
    }

    #[test]
    fn test_remove_path_from_profile() {
        let existing = r#"export PATH="$PATH:/usr/bin"
# Wallp
export PATH="$PATH:/home/user/.config/wallp"
export EDITOR=vim"#;
        let result = remove_path_from_profile_content(existing, "/home/user/.config/wallp");
        assert!(!result.contains("/home/user/.config/wallp"));
        assert!(!result.contains("# Wallp"));
        assert!(result.contains("/usr/bin"));
        assert!(result.contains("EDITOR=vim"));
    }

    #[test]
    fn test_remove_path_not_present() {
        let existing = r#"export PATH="$PATH:/usr/bin"
export EDITOR=vim"#;
        let result = remove_path_from_profile_content(existing, "/home/user/.config/wallp");
        assert_eq!(result, existing);
    }

    #[test]
    fn test_is_path_in_profile_true() {
        let content = r#"export PATH="$PATH:/home/user/.config/wallp"
export EDITOR=vim"#;
        assert!(is_path_in_profile(content, "/home/user/.config/wallp"));
    }

    #[test]
    fn test_is_path_in_profile_false() {
        let content = r#"export PATH="$PATH:/usr/bin"
export EDITOR=vim"#;
        assert!(!is_path_in_profile(content, "/home/user/.config/wallp"));
    }

    #[test]
    fn test_is_path_in_profile_partial_match() {
        let content = r#"export PATH="$PATH:/home/user/.config/wallp2""#;
        assert!(!is_path_in_profile(content, "/home/user/.config/wallp"));
    }

    #[test]
    fn test_path_with_spaces() {
        let line = create_export_line("/home/user/My Documents/wallp");
        let content = "";
        let result = add_path_to_profile_content(content, "/home/user/My Documents/wallp");
        assert!(result.contains(&line));
        // Verify the space is in the path (not escaped as it's within quotes)
        assert!(line.contains("My Documents"));
    }

    #[test]
    fn test_path_with_quotes() {
        // Test that quotes in path are escaped
        let escaped = shell_escape("/path/with\"quote");
        assert_eq!(escaped, r#"/path/with\"quote"#);
    }

    #[test]
    fn test_path_with_dollar() {
        // Test that dollar signs in path are escaped
        let escaped = shell_escape("/path/$HOME/wallp");
        assert_eq!(escaped, r"/path/\$HOME/wallp");
    }

    #[test]
    fn test_multiple_wallp_entries() {
        let existing = r#"# Wallp
export PATH="$PATH:/home/user/.config/wallp"
# Wallp
export PATH="$PATH:/home/user/.config/wallp"
export EDITOR=vim"#;
        let result = remove_path_from_profile_content(existing, "/home/user/.config/wallp");
        assert!(!result.contains("/home/user/.config/wallp"));
        assert!(!result.contains("# Wallp"));
        assert!(result.contains("EDITOR=vim"));
    }

    #[test]
    fn test_shell_escape_preserves_slashes() {
        let escaped = shell_escape("/home/user/.config/wallp");
        assert!(escaped.contains("/home/user/.config/wallp"));
    }

    #[test]
    fn test_format_datetime_valid() {
        let formatted = format_datetime("2023-10-25T14:30:00Z");
        assert!(formatted.contains("Oct 25, 2023"));
        assert!(formatted.contains("2:30 PM"));
    }

    #[test]
    fn test_format_datetime_invalid() {
        let formatted = format_datetime("not-a-date");
        assert_eq!(formatted, "not-a-date");
    }

    #[test]
    fn test_parse_interval_valid_minutes() -> anyhow::Result<()> {
        assert_eq!(parse_interval("30m").map_err(|e| anyhow::anyhow!(e))?, 30);
        Ok(())
    }

    #[test]
    fn test_parse_interval_valid_hours() -> anyhow::Result<()> {
        assert_eq!(parse_interval("2h").map_err(|e| anyhow::anyhow!(e))?, 120);
        Ok(())
    }

    #[test]
    fn test_parse_interval_valid_days() -> anyhow::Result<()> {
        assert_eq!(parse_interval("1d").map_err(|e| anyhow::anyhow!(e))?, 1440);
        Ok(())
    }

    #[test]
    fn test_parse_interval_default() -> anyhow::Result<()> {
        assert_eq!(parse_interval("45").map_err(|e| anyhow::anyhow!(e))?, 45);
        Ok(())
    }

    #[test]
    fn test_parse_interval_invalid() {
        assert!(parse_interval("").is_err());
        assert!(parse_interval("abc").is_err());
        assert!(parse_interval("1x").is_err());
    }

    #[test]
    fn test_format_interval_for_display() {
        assert_eq!(format_interval_for_display(45), "45m");
        assert_eq!(format_interval_for_display(60), "1h");
        assert_eq!(format_interval_for_display(90), "1h");
        assert_eq!(format_interval_for_display(1440), "1d");
        assert_eq!(format_interval_for_display(2880), "2d");
    }

    #[test]
    fn test_get_default_collections_info() {
        let collections = get_default_collections_info();
        assert_eq!(collections.len(), 3);
        assert_eq!(collections[0].1, "Wallpapers");
    }

    #[test]
    fn test_group_index() {
        assert_eq!(Commands::New.group_index(), 0);
        assert_eq!(Commands::Status.group_index(), 1);
        assert_eq!(Commands::Setup.group_index(), 2);
    }

    #[test]
    fn test_all_commands() {
        let commands = Commands::all_commands();
        assert_ne!(commands, []);
        assert!(commands.iter().any(|(name, _, _)| name == "new"));
    }

    #[test]
    fn test_get_exe_name() {
        let name = get_exe_name();
        #[cfg(target_os = "windows")]
        assert_eq!(name, "wallp.exe");
        #[cfg(not(target_os = "windows"))]
        assert_eq!(name, "wallp");
    }

    #[test]
    fn test_mask_api_key_edge_cases() {
        assert_eq!(mask_api_key(""), "Not set");
        assert_eq!(mask_api_key("ab"), "****");
        assert_eq!(mask_api_key("abcd"), "****");
        assert_eq!(mask_api_key("12345678"), "****5678");
        assert_eq!(mask_api_key("ééééé"), "****éééé");
    }

    #[test]
    fn test_parse_interval_multibyte_utf8_no_panic() {
        assert!(parse_interval("1é").is_err());
        assert!(parse_interval("🔥").is_err());
    }
}
