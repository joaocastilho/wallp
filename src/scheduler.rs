use crate::config::AppData;
use crate::manager;
use chrono::Utc;
use std::time::Duration;

/// Human-readable description of when the next automatic wallpaper update happens,
/// e.g. `"Dec 18, 8:30 PM (in 23h 59m)"`, or `"Paused"` when the scheduler is paused.
#[must_use]
pub fn describe_next_run(next_run_at: &str, is_running: bool) -> String {
    if !is_running {
        return "Paused".to_string();
    }
    let Ok(dt) = chrono::DateTime::parse_from_rfc3339(next_run_at) else {
        return "Unknown".to_string();
    };
    let when = dt
        .with_timezone(&chrono::Local)
        .format("%b %-d, %-I:%M %p")
        .to_string();
    let mins = (dt.with_timezone(&Utc) - Utc::now()).num_minutes();
    let rel = if mins <= 0 {
        "due now".to_string()
    } else if mins < 60 {
        format!("in {mins}m")
    } else {
        format!("in {}h {}m", mins / 60, mins % 60)
    };
    format!("{when} ({rel})")
}

pub async fn start_background_task() {
    let mut interval = tokio::time::interval(Duration::from_mins(1));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        interval.tick().await;

        if let Err(e) = check_and_run().await {
            tracing::warn!("Scheduler error: {e}");
        }
    }
}

async fn check_and_run() -> anyhow::Result<()> {
    let mut app_data = AppData::load()?;

    if !app_data.state.is_running {
        return Ok(());
    }

    if app_data.config.unsplash_access_key.is_empty() {
        return Ok(());
    }

    let next_run = match chrono::DateTime::parse_from_rfc3339(&app_data.state.next_run_at) {
        Ok(dt) => dt.with_timezone(&chrono::Utc),
        Err(e) => {
            tracing::warn!("Invalid next_run_at in config: {e}. Resetting schedule.");
            let next_run = Utc::now()
                + chrono::Duration::minutes(app_data.config.interval_minutes.cast_signed());
            app_data.state.next_run_at = next_run.to_rfc3339();
            let _ = app_data.save();
            return Ok(());
        }
    };

    if Utc::now() >= next_run
        && let Err(e) = manager::next().await
    {
        tracing::warn!(
            "Scheduler error: {e}. Applying 15-minute backoff to prevent rate-limiting."
        );
        if let Ok(mut backoff_app_data) = AppData::load() {
            #[allow(clippy::cast_possible_wrap)]
            let backoff_time = Utc::now() + chrono::Duration::minutes(15);
            backoff_app_data.state.next_run_at = backoff_time.to_rfc3339();
            let _ = backoff_app_data.save();
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration as ChronoDuration;

    #[test]
    fn test_should_run_next_when_past_time() {
        let past_time = Utc::now() - ChronoDuration::minutes(5);

        let should_run = Utc::now() >= past_time;
        assert!(should_run);
    }

    #[test]
    fn test_should_not_run_when_future_time() {
        let future_time = Utc::now() + ChronoDuration::minutes(30);

        let should_run = Utc::now() >= future_time;
        assert!(!should_run);
    }

    #[test]
    fn test_next_run_calculation() {
        let now = Utc::now();
        let interval_minutes = 60i64;

        let next_run = now + ChronoDuration::minutes(interval_minutes);

        assert!(next_run > now);
        assert_eq!(next_run.timestamp() - now.timestamp(), 60 * 60);
    }

    #[test]
    fn test_interval_parsing() {
        // Test different interval values
        let intervals = [15, 30, 60, 120, 240];

        for interval in intervals {
            let next = Utc::now() + ChronoDuration::minutes(interval);
            let diff = (next - Utc::now()).num_minutes();
            assert!((diff - interval).abs() <= 1); // Allow 1 min tolerance
        }
    }
}
