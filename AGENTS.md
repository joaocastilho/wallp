# AGENTS.md - Wallp Development Guide

## Project Overview

**Wallp** is a cross-platform desktop wallpaper manager built in Rust. It fetches curated, seasonally aware wallpapers from Unsplash, scores candidate batches by quality and time-of-day mood, and manages automatic cycling, history navigation, blocklisting, and system tray integration.

- **Platforms**: Windows, macOS, Linux
- **Edition**: Rust 2024
- **Binary Name**: `wallp` (or `wallp.exe` on Windows)
- **Version**: Single source of truth in `Cargo.toml` (read automatically by `build.rs` and `src/main.rs`)

---

## Build Instructions

### Prerequisites

| Platform | Dependencies |
|----------|--------------|
| Windows | Visual Studio Build Tools (C++) |
| Linux | `libgtk-3-dev`, `libappindicator3-dev`, `xdotool`, `libxdo-dev` |
| macOS | Xcode Command Line Tools, `libnotify` (via Homebrew: `brew install libnotify`) |

### Build Commands

```bash
# Development build
cargo build

# Release build
cargo build --release

# Check (compile without running)
cargo check --all-targets

# Run
cargo run --release
```

### Local Rebuild & Relaunch (Required After Finishing Any Change)

Whenever finishing a code or asset change locally on Windows, **always** rebuild and relaunch the installed tray binary properly before concluding:

1. Build the release binary: `cargo build --release`
2. Stop any running `wallp` process(es) and copy `target\release\wallp.exe` to `%LOCALAPPDATA%\wallp\wallp.exe`.
3. Relaunch `%LOCALAPPDATA%\wallp\wallp.exe` as a **persistent background daemon** so it stays alive in the system tray after the command returns (for example, `Start-Process -FilePath "$env:LOCALAPPDATA\wallp\wallp.exe" -WindowStyle Hidden -Wait` launched with `IsDaemon: true`, never a short-lived shell call whose job object kills child processes on exit).
4. Verify in a separate follow-up check that `wallp` is still running in the user's interactive session (`SessionId >= 1`) and logged `wallp started` in `%LOCALAPPDATA%\wallp\wallp.log.*`.

---

## Testing & Linting

```bash
# Run all tests
cargo test

# Run tests with output
cargo test -- --nocapture

# Run specific test
cargo test test_name

# Run integration tests
cargo test --test integration_tests

# Run clippy lints (CI enforces strict pedantic checks)
cargo clippy --all-targets -- -D warnings -W clippy::pedantic

# Check formatting
cargo fmt -- --check
```

**Test Suite**: 76 tests (65 unit + 7 integration + 4 CLI).

---

## Project Structure

```text
wallp/
├── src/
│   ├── main.rs       # Entry point, Windows console detection/detachment, banner
│   ├── lib.rs        # Library module exports
│   ├── cli.rs        # CLI commands (clap), setup wizard, autostart, PATH management
│   ├── gui.rs        # Native cross-OS egui/eframe windows (Settings, Info preview, About)
│   ├── config.rs     # AppData, Config, Hemisphere, Mood, State, Wallpaper + atomic persistence
│   ├── selector.rs   # Seasonal queries, off-season keyword filter, mood/luminance & quality scoring
│   ├── manager.rs    # Batch candidate fetching, wallpaper & lockscreen setting, history, dislike
│   ├── unsplash.rs   # Unsplash API client (batch random fetch, Imgix raw sizing, atomic downloads)
│   ├── scheduler.rs  # Background cycling task (MissedTickBehavior::Skip, 15m error backoff)
│   ├── tray.rs       # System tray menu, watchdog thread, concurrency-guarded actions
│   └── logging.rs    # Daily rolling file logger (capped at 7 files) + panic hook
├── tests/
│   ├── integration_tests.rs
│   ├── cli_tests.rs
│   ├── cli_repro.rs
│   └── tray_tests.rs
├── .github/workflows/
│   ├── ci.yml           # Lint, cross-platform test matrix, cargo-audit
│   ├── auto-version.yml # Conventional-commit semver auto-bump & tag on push to main
│   └── release.yml      # Cross-platform release binaries + Windows MSI
├── build.rs          # Windows icon/version resource compilation + build timestamp
├── Cargo.toml        # Dependencies and package metadata
└── icon.ico / icon.png
```

---

## Key Dependencies

| Dependency | Version | Purpose |
|------------|---------|---------|
| `tao` | 0.38.0 | System tray event loop |
| `tray-icon` | 0.28.0 | Native system tray icon & menu |
| `eframe` | 0.38.0 | Native cross-OS GUI windows (`glow` backend, `Setup`, `Info`, `About`) |
| `wallpaper` | 3.2.0 | Desktop wallpaper setter |
| `reqwest` | 0.13.5 | Async HTTP client for Unsplash API |
| `tokio` | 1.54.1 | Async runtime (lazy single-threaded runtimes in CLI/tray/scheduler) |
| `chrono` | 0.4.45 | Date/time, local season & hour detection |
| `clap` | 4.6.10 | CLI argument parsing |
| `dialoguer` | 0.12.0 | Interactive CLI prompts |
| `single-instance` | 0.3.3 | Prevent multiple tray instances |
| `auto-launch` | 0.6.0 | Auto-start on login |
| `directories` | 6.0.0 | Platform-specific config/data dirs |
| `tracing` / `tracing-appender` | 0.1.44 / 0.2.5 | Structured rolling file logs |
| `which` | 8.0.6 | PATH detection |

### Platform-Specific

| Platform | Dependencies |
|----------|--------------|
| Windows | `windows` 0.101.0, `winreg` 0.56.0, `notify-rust` 4.19.0, `winres` 0.1.12 (build) |
| Unix | `notify-rust` 4.19.0 |

---

## Code Organization

### Entry Point (`src/main.rs`)

- Parses CLI arguments via `cli::Cli`
- Handles Windows console detection (`GetConsoleProcessList`) and detachment (`FreeConsole`) for tray mode
- Routes to `cli::setup_wizard()`, `cli::handle_command()`, or `tray::run()`

### CLI Commands (`src/cli.rs`)

- `Commands`: `New`, `Next`, `Prev`, `Dislike`, `Info`, `Set`, `Status`, `List`, `Settings`, `Folder`, `Config`, `Setup`, `Seasonal`, `Lockscreen`, `Uninstall`
- `setup_wizard()`: Interactive installation and settings editor
- `handle_command()`: Routes subcommands; lazily creates a single-threaded Tokio runtime only for async commands
- `setup_autostart()`: Platform-specific autostart registration
- `add_to_path_*` / `remove_from_path_*`: PATH management (broadcasts `WM_SETTINGCHANGE` on Windows)
- `handle_uninstall()`: Stops background processes, cleans up files/PATH/autostart, and schedules self-deletion

### Configuration (`src/config.rs`)

- `AppData`: Root persistence structure (`config`, `state`, `history`, `blocked_ids`)
- `Config`: User settings (`unsplash_access_key`, `collections`, `custom_collections`, `interval_minutes`, `retention_days`, `lockscreen_enabled`, `lockscreen_collections`, `seasonal_enabled`, `hemisphere`, `seasonal_ratio`, `mood`, `min_width`)
- `State`: Runtime state (`is_running`, `next_run_at`, `last_run_at`, `current_wallpaper_id`, `current_history_index`)
- `Wallpaper`: Historical wallpaper record
- `AppData::save_to()`: Atomic write via PID-scoped temporary file + rename
- `cleanup_old_wallpapers_in()`: Prunes expired wallpapers and re-syncs `current_history_index`

**Config & Data Locations**:
- Windows: `%LOCALAPPDATA%\wallp\wallp.json` (data & wallpapers in `%LOCALAPPDATA%\wallp\`)
- Linux: `~/.config/wallp/wallp.json` (data & wallpapers in `~/.local/share/wallp/`)
- macOS: `~/Library/Application Support/wallp/wallp.json`

### Smart Selector (`src/selector.rs`)

- `Season::from_month()` / `Season::current()`: Hemisphere-aware season detection (`North` / `South`)
- `mix_seed()`: `SplitMix64` seed mixer avoiding Windows 100ns `FILETIME` modulo bias
- `is_off_season()`: Word-boundary matching for single words + substring matching for multi-word phrases
- `hex_to_luminance()` & `resolve_mood()`: Perceived luminance matching for `Auto` (time-of-day), `Dark`, `Bright`, `Any`
- `score_photo()` & `select_best_photo()`: Excludes `history` and `blocked_ids`, filters off-season photos, and ranks by resolution, 16:9 aspect ratio, mood luminance, log-scaled `likes`, and seasonal affinity

### Manager (`src/manager.rs`)

- `new()`: Fetch a batch of 15 candidates (weighted seasonal query vs. evergreen collections), score, download, and apply
- `next()` / `prev()` / `set_by_index()`: Clamped history navigation with missing-file recovery
- `dislike()`: Adds current photo ID to `blocked_ids`, removes file/history entry, and fetches a replacement
- `set_lockscreen_from_file()`: Best-effort Windows LockScreen sync (logs warning on failure without aborting desktop update)

### Unsplash Client (`src/unsplash.rs`)

- `fetch_random_batch()`: Fetches up to 30 landscape candidates per API call by `query` or `collections`
- `UnsplashPhoto::download_url()`: Appends Imgix sizing params (`w=3840&q=85&fm=jpg&fit=max`) to `urls.raw` with `urls.full` fallback
- `download_image()`: Atomic download via PID-scoped temp file with 10s connect / 30s request timeouts and `User-Agent`

### Scheduler (`src/scheduler.rs`)

- `start_background_task()`: Checks every 60 seconds with `MissedTickBehavior::Skip` (no tick burst after sleep)
- `check_and_run()`: Applies 15-minute backoff on errors to protect Unsplash API rate limits

### System Tray (`src/tray.rs`)

- Single-instance enforcement (`single-instance`)
- Watchdog thread keeping the scheduler alive
- `AtomicBool` guards preventing overlapping wallpaper actions (`ACTION_IN_PROGRESS`) and duplicate Info/Setup windows

---

## Common Development Tasks

### Adding a New CLI Command

1. Add a variant to `Commands` in `src/cli.rs`
2. Update `Commands::group_index()` and `Commands::all_commands()` in `src/cli.rs`
3. Handle it in `cli.rs::handle_command()` (use `run_async(...)` if async)
4. If the command should work before first-run setup, add it to `needs_init` in `src/main.rs`
5. Add unit/CLI tests

### Adding a Configuration Option

1. Add the field to `Config` in `src/config.rs` with a default in `Config::default()` (`Config` already uses `#[serde(default)]` for backwards compatibility)
2. Display it in `Commands::Settings` in `src/cli.rs`
3. Expose CLI flags/subcommand or wizard prompt if user-configurable
4. Add serialization/default tests

### Updating Dependencies

Update versions in `Cargo.toml`, then run:
```bash
cargo update
cargo clippy --all-targets -- -D warnings -W clippy::pedantic
cargo test
```

---

## CI/CD & Automatic Versioning

- **CI (`.github/workflows/ci.yml`)**: Runs `cargo fmt -- --check`, `cargo clippy --all-targets -- -D warnings -W clippy::pedantic`, cross-platform tests (Ubuntu, Windows, macOS), and `cargo-audit`.
- **Auto Version & Release (`.github/workflows/auto-version.yml` + `release.yml`)**:
  - Uses **Conventional Commits** on pushes to `main`:
    - `feat!:` / `fix!:` / `BREAKING CHANGE:` → **Major** bump (`X.0.0`)
    - `feat:` → **Minor** bump (`x.Y.0`)
    - `fix:` / `perf:` / `refactor:` → **Patch** bump (`x.y.Z`)
  - Automatically updates `Cargo.toml` and `Cargo.lock`, commits `chore(release): bump version to X.Y.Z`, creates and pushes tag `X.Y.Z`, and triggers `.github/workflows/release.yml` to build and publish Windows (`.exe` + `.msi`), macOS, and Linux binaries.
  - Because `build.rs` and `src/main.rs` read `CARGO_PKG_VERSION`, no manual version edits are needed outside `Cargo.toml`.
