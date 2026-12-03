<div align="center">

# 🖼️ Wallp

[![CI](https://github.com/joaocastilho/wallp/actions/workflows/ci.yml/badge.svg)](https://github.com/joaocastilho/wallp/actions/workflows/ci.yml)
[![Release](https://github.com/joaocastilho/wallp/actions/workflows/release.yml/badge.svg)](https://github.com/joaocastilho/wallp/releases)
[![Rust](https://img.shields.io/badge/Rust-000000?style=flat&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![License](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Platform](https://img.shields.io/badge/Platform-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey.svg)]()

### 🎨 A lightweight, seasonally aware, cross-platform wallpaper manager for your desktop

</div>

Wallp is a fast, minimal CLI and System Tray application built in **Rust** that automatically curates and cycles desktop wallpapers from Unsplash. It adapts to your current season and time of day, filters out low-resolution or off-season photos, remembers what you dislike, and stays out of your way.

---

## ✨ Features

| Feature | Description |
|---------|-------------|
| 🖥️ **Native GUI Windows** | Clean cross-platform **Settings**, **Wallpaper Info** (with live preview & quick controls), and **About** windows accessible from the system tray |
| ❄️ **Seasonal Awareness** | Hemisphere-aware seasonal queries (Winter, Spring, Summer, Autumn) with off-season keyword filtering (e.g., no tropical beaches in winter) |
| 🌗 **Time-of-Day & Mood Matching** | Automatically prefers darker, low-glare wallpapers at night and brighter ones during the day (`auto`, `dark`, `bright`, `any`) |
| 🎯 **Smart Batch Scoring** | Fetches a candidate batch in a single API call and scores by resolution, 16:9 widescreen aspect ratio, luminance, likes, and seasonal fit |
| ⚖️ **Balanced Variety** | Configurable seasonal-to-evergreen ratio (default 70% seasonal / 30% your collections) |
| ⚡ **Optimized Downloads** | Uses Unsplash Imgix sizing (`w=3840&q=85&fm=jpg`) for sharp 4K wallpapers without bloated raw files |
| 🎛️ **System Tray** | Control wallpapers, pause scheduling, or open Settings/Info/About directly from your taskbar |
| ⏪ **Smart History** | Navigate backward and forward through previous wallpapers with session persistence |
| 🔒 **LockScreen Sync** | Optionally sync desktop wallpaper to the Windows lock screen (Windows only) |
| 🚀 **Auto-Start & Single Binary** | Zero runtime dependencies, native Windows/macOS/Linux support, silent launch on login |

---

## 📥 Download

Get the latest pre-built binaries from [GitHub Releases](https://github.com/joaocastilho/wallp/releases/latest):

| Platform | Download | Arch |
|----------|----------|------|
| 🪟 **Windows** | [wallp-windows-x64](https://github.com/joaocastilho/wallp/releases/latest) (or `.msi` installer) | x64 |
| 🍎 **macOS** | [wallp-macos-arm64](https://github.com/joaocastilho/wallp/releases/latest/download/wallp-macos-arm64) | Apple Silicon |
| 🐧 **Linux** | [wallp-linux-x64](https://github.com/joaocastilho/wallp/releases/latest/download/wallp-linux-x64) | x64 |

Or build and install from source:

```bash
cargo install --git https://github.com/joaocastilho/wallp
```

---

## 🚀 Quick Start

### First-Time Setup

Run `wallp` (or `wallp setup`) to launch the interactive setup wizard:

```bash
wallp setup
```

The wizard configures:
1. 🔑 Your Unsplash Access Key ([get one free](https://unsplash.com/oauth/applications))
2. ⏱️ Update interval (minimum 30m, e.g. `1d`, `12h`, `30m`)
3. 🎯 Curated & custom Unsplash collections
4. 💾 Wallpaper retention policy (days to keep, `0` to delete immediately, or empty for forever)
5. 🔒 Windows LockScreen sync
6. 🚀 Autostart on login and PATH integration

### Upgrading an Existing Windows Installation

If Wallp is already running in your system tray:

1. **Stop the running tray app**: Right-click the Wallp tray icon → **Quit** (or run `taskkill /F /IM wallp.exe`).
2. **Replace the binary**: Copy the new `wallp.exe` over `%LOCALAPPDATA%\wallp\wallp.exe` (or run the new `.msi` installer).
3. **Start it again**: Launch `%LOCALAPPDATA%\wallp\wallp.exe` (your existing `wallp.json`, API key, collections, and history are preserved automatically—new seasonal/mood defaults apply immediately).

---

## 📋 CLI Commands

| Command | Description | Example |
|---------|-------------|---------|
| `wallp` | Start the System Tray app (or print help in terminal / run setup on first use) | `wallp` |
| `wallp new` | Fetch and set a new smart-selected wallpaper | `wallp new` |
| `wallp next` | Advance to the next wallpaper in history (or fetch a new one) | `wallp next` |
| `wallp prev` | Go back to the previous wallpaper | `wallp prev` |
| `wallp info` | Show title, author, and Unsplash link for the current wallpaper | `wallp info` |
| `wallp ui <page>` | Open the native GUI window (`setup`, `info`, or `about`) | `wallp ui setup` |
| `wallp set [index]` | Set a wallpaper from history (`0` is most recent) | `wallp set 2` |
| `wallp status` | Show scheduler status, next/last run, and current wallpaper | `wallp status` |
| `wallp list` | List recent wallpaper history | `wallp list` |
| `wallp settings` | Show current configuration, season, mood, and blocked count | `wallp settings` |
| `wallp folder` | Open the local wallpapers folder in your file manager | `wallp folder` |
| `wallp config` | Open `wallp.json` in your default editor | `wallp config` |
| `wallp setup` | Run the interactive setup wizard | `wallp setup` |
| `wallp seasonal` | Configure seasonal mode, hemisphere, ratio, and mood | `wallp seasonal --hemisphere north --ratio 70 --mood auto` |
| `wallp lockscreen` | Manage Windows lock screen sync | `wallp lockscreen on` / `off` / `status` |
| `wallp uninstall` | Stop Wallp and remove all installed files, autostart, and PATH entries | `wallp uninstall` |

### Seasonal & Mood Examples

```bash
# View current seasonal and mood settings
wallp seasonal status

# Set Southern Hemisphere, 80% seasonal mix, and always dark wallpapers
wallp seasonal on --hemisphere south --ratio 80 --mood dark

# Disable seasonal mode (use only your configured collections)
wallp seasonal off
```

---

## 🎛️ System Tray Menu

Right-click the Wallp icon in your system tray:

| Menu Item | Action |
|-----------|--------|
| **New Wallpaper** | Fetch and apply a new wallpaper |
| **Next** | Navigate forward in history (or fetch new) |
| **Previous** | Navigate backward in history |
| **Info** | Open the native **Current Wallpaper** window with live preview & controls |
| **Pause Scheduler** | Toggle automatic background cycling |
| **Open Folder** | Open the downloaded wallpapers folder |
| **Open Config** | Open `wallp.json` in your default editor |
| **Setup** | Open the native **Wallp Settings** configuration window |
| **Run at Startup** | Toggle automatic launch on login |
| **About** | Open the **About Wallp** window with version and GitHub links |
| **Quit** | Exit the background tray app |

---

## ⚙️ Configuration

Configuration is stored in JSON format (written atomically):

| Platform | Config Path |
|----------|-------------|
| 🪟 **Windows** | `%LOCALAPPDATA%\wallp\wallp.json` |
| 🐧 **Linux** | `~/.config/wallp/wallp.json` |
| 🍎 **macOS** | `~/Library/Application Support/wallp/wallp.json` |

### Example `wallp.json`

```json
{
  "config": {
    "unsplash_access_key": "YOUR_UNSPLASH_ACCESS_KEY",
    "collections": ["1065976", "3330448", "894"],
    "custom_collections": [],
    "interval_minutes": 1440,
    "retention_days": 7,
    "lockscreen_enabled": true,
    "lockscreen_collections": [],
    "seasonal_enabled": true,
    "hemisphere": "north",
    "seasonal_ratio": 70,
    "mood": "auto",
    "min_width": 1920
  },
  "state": {
    "is_running": true,
    "next_run_at": "2026-12-03T12:00:00Z",
    "last_run_at": "2026-12-02T12:00:00Z",
    "current_wallpaper_id": null,
    "current_history_index": 0
  },
  "history": [],
  "blocked_ids": []
}
```

### Configuration Options

| Option | Type | Default | Description |
|--------|------|---------|-------------|
| `unsplash_access_key` | string | `""` | Your Unsplash API access key (required) |
| `collections` | array | `["1065976", "3330448", "894"]` | Fallback/evergreen Unsplash collection IDs |
| `custom_collections` | array | `[]` | Custom `(id, label)` collection pairs added via setup |
| `interval_minutes` | integer | `1440` | Auto-cycle interval in minutes (minimum 30 via setup) |
| `retention_days` | integer \| null | `7` | Days to keep wallpapers (`0` = delete old immediately, `null` = keep forever) |
| `lockscreen_enabled` | bool | `true` | Sync wallpaper to Windows lock screen |
| `lockscreen_collections` | array | `[]` | Optional lock screen collection IDs |
| `seasonal_enabled` | bool | `true` | Enable seasonal queries and off-season keyword filtering |
| `hemisphere` | string | `"north"` | `"north"` or `"south"` for season calculation |
| `seasonal_ratio` | integer | `70` | Percentage (`0`–`100`) of fetches using seasonal queries vs. evergreen collections |
| `mood` | string | `"auto"` | `"auto"` (dark at night, bright during day), `"dark"`, `"bright"`, or `"any"` |
| `min_width` | integer | `1920` | Minimum preferred image width in pixels |
| `blocked_ids` | array | `[]` | Permanently blocked Unsplash photo IDs (managed by `wallp dislike`) |

---

## 🛠️ Development

### Prerequisites

- **Rust** (Edition 2024, latest stable via [rustup](https://rustup.rs/))

| Platform | Dependencies |
|----------|--------------|
| 🪟 **Windows** | Visual Studio C++ Build Tools |
| 🐧 **Linux** | `libgtk-3-dev`, `libappindicator3-dev`, `xdotool`, `libxdo-dev` |
| 🍎 **macOS** | Xcode Command Line Tools, `libnotify` (optional) |

### Commands

```bash
cargo build --release
cargo test
cargo clippy --all-targets -- -D warnings -W clippy::pedantic
cargo fmt -- --check
```

### Automatic Releases

Pushes to `main` using [Conventional Commits](https://www.conventionalcommits.org/) automatically bump the version in `Cargo.toml` & `Cargo.lock`, tag the release, and publish cross-platform binaries:
- `feat!:` / `BREAKING CHANGE:` → Major (`X.0.0`)
- `feat:` → Minor (`x.Y.0`)
- `fix:` / `perf:` / `refactor:` → Patch (`x.y.Z`)

---

## 📄 License

This project is licensed under the MIT License — see [LICENSE](LICENSE) for details.
