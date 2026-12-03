fn main() {
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();

    if target_os == "windows" {
        let mut res = winres::WindowsResource::new();
        if std::path::Path::new("icon.ico").exists() {
            res.set_icon("icon.ico");
        }

        res.set("FileDescription", "Wallp - Wallpaper Changer");
        res.set("ProductName", "Wallp - Wallpaper Changer");
        res.set("CompanyName", "Joao Castilho");
        res.set("LegalCopyright", "Copyright (c) 2026 Joao Castilho");
        res.set("InternalName", "wallp.exe");
        res.set("OriginalFilename", "wallp.exe");
        let pkg_version =
            std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".to_string());
        let win_version = format!("{pkg_version}.0");
        res.set("FileVersion", &win_version);
        res.set("ProductVersion", &win_version);
        res.set_language(0x0409);

        #[cfg(not(windows))]
        {
            if std::env::var("WINDRES").is_err()
                && std::process::Command::new("x86_64-w64-mingw32-windres")
                    .arg("--version")
                    .output()
                    .is_ok()
            {
                res.set_windres_path("x86_64-w64-mingw32-windres");
            }
            if std::env::var("AR").is_err()
                && std::process::Command::new("x86_64-w64-mingw32-ar")
                    .arg("--version")
                    .output()
                    .is_ok()
            {
                res.set_ar_path("x86_64-w64-mingw32-ar");
            }
        }

        if let Err(e) = res.compile() {
            eprintln!("Warning: Failed to compile Windows resources: {e}");
        } else {
            let out_dir = std::env::var("OUT_DIR").unwrap_or_default();
            let resource_lib = std::path::Path::new(&out_dir).join("resource.lib");
            if resource_lib.exists() {
                println!("cargo:rustc-link-arg-bins={}", resource_lib.display());
            }
            #[cfg(not(windows))]
            {
                let resource_o = std::path::Path::new(&out_dir).join("resource.o");
                if resource_o.exists() {
                    println!("cargo:rustc-link-arg={}", resource_o.display());
                }
            }
        }
    }

    check_formatting();
    set_build_timestamp();
}

fn check_formatting() {
    // Only check formatting in non-release builds or when explicitly requested
    // to avoid slowing down production builds in CI (where it's already checked)
    if std::env::var("PROFILE").unwrap_or_default() == "release" {
        return;
    }

    let output = std::process::Command::new("cargo")
        .args(["fmt", "--", "--check"])
        .output();

    match output {
        Ok(out) if !out.status.success() => {
            let _stderr = String::from_utf8_lossy(&out.stderr);
            println!(
                "cargo:warning=❌ Code is not formatted! Please run 'cargo fmt' before committing."
            );
            // We don't exit with 1 here to avoid breaking the IDE's background cargo check,
            // but the warning will be visible in the build output.
            // For harder enforcement, we'd exit(1), but since we have a pre-commit hook,
            // a warning here is a good balance for developer experience.
        }
        Err(e) => {
            println!("cargo:warning=⚠️ Failed to run rustfmt: {e}");
        }
        _ => {}
    }
}

fn set_build_timestamp() {
    use std::time::SystemTime;
    let timestamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    // Format as human-readable date/time (UTC)
    let datetime = format_timestamp(timestamp);
    println!("cargo:rustc-env=BUILD_DATETIME={datetime}");
}

fn format_timestamp(timestamp: u64) -> String {
    // Manual formatting of Unix timestamp to avoid dependencies
    const SECONDS_PER_DAY: u64 = 86400;

    let days_since_epoch = timestamp / SECONDS_PER_DAY;
    let seconds_of_day = timestamp % SECONDS_PER_DAY;

    // Calculate year, month, day (simplified algorithm)
    let mut year = 1970;
    let mut days_remaining = days_since_epoch;

    // Account for leap years
    loop {
        let days_in_year = if is_leap_year(year) { 366 } else { 365 };
        if days_remaining < days_in_year {
            break;
        }
        days_remaining -= days_in_year;
        year += 1;
    }

    let (month, day) = days_to_month_day(days_remaining, is_leap_year(year));

    // Calculate hours, minutes, seconds
    let hours = seconds_of_day / 3600;
    let minutes = (seconds_of_day % 3600) / 60;
    let seconds = seconds_of_day % 60;

    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02} UTC",
        year,
        month,
        day + 1,
        hours,
        minutes,
        seconds
    )
}

const fn is_leap_year(year: u64) -> bool {
    (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400)
}

fn days_to_month_day(days: u64, is_leap: bool) -> (u64, u64) {
    let month_lengths = if is_leap {
        [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
    } else {
        [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
    };

    let mut days_remaining = days;
    for (month_idx, &days_in_month) in month_lengths.iter().enumerate() {
        if days_remaining < days_in_month {
            return ((month_idx + 1) as u64, days_remaining);
        }
        days_remaining -= days_in_month;
    }
    (12, days_remaining)
}
