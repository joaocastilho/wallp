use crate::config::{Hemisphere, Mood, Orientation, SortBy};
use crate::unsplash::UnsplashPhoto;
use chrono::{Datelike, Timelike};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Season {
    Winter,
    Spring,
    Summer,
    Autumn,
}

impl std::fmt::Display for Season {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Winter => write!(f, "Winter"),
            Self::Spring => write!(f, "Spring"),
            Self::Summer => write!(f, "Summer"),
            Self::Autumn => write!(f, "Autumn"),
        }
    }
}

impl Season {
    /// Determine the meteorological season from a 1-based month (`1..=12`) and hemisphere.
    #[must_use]
    pub const fn from_month(month: u32, hemisphere: Hemisphere) -> Self {
        let north = match month {
            3..=5 => Self::Spring,
            6..=8 => Self::Summer,
            9..=11 => Self::Autumn,
            _ => Self::Winter,
        };

        match hemisphere {
            Hemisphere::North => north,
            Hemisphere::South => match north {
                Self::Winter => Self::Summer,
                Self::Spring => Self::Autumn,
                Self::Summer => Self::Winter,
                Self::Autumn => Self::Spring,
            },
        }
    }

    /// Determine the current season based on local system time.
    #[must_use]
    pub fn current(hemisphere: Hemisphere) -> Self {
        Self::from_month(chrono::Local::now().month(), hemisphere)
    }

    /// Curated Unsplash search queries tailored to this season.
    #[must_use]
    pub const fn queries(self) -> &'static [&'static str] {
        match self {
            Self::Winter => &[
                "winter mountain snow",
                "frosted pine forest",
                "snowy landscape",
                "aurora borealis night",
                "cozy winter cabin",
                "misty winter peaks",
                "frozen lake winter",
                "winter twilight snow",
            ],
            Self::Spring => &[
                "spring blossom landscape",
                "green meadow spring",
                "cherry blossom nature",
                "misty spring forest",
                "spring waterfall valley",
                "wildflower field sunrise",
            ],
            Self::Summer => &[
                "summer mountain lake",
                "golden hour landscape",
                "ocean coastline sunset",
                "alpine valley summer",
                "warm sunset horizon",
                "clear sky mountains",
            ],
            Self::Autumn => &[
                "autumn forest foliage",
                "fall mountain landscape",
                "foggy autumn road",
                "amber sunset forest",
                "golden autumn trees",
                "misty fall valley",
            ],
        }
    }

    /// Off-season keywords that should be filtered out during this season.
    #[must_use]
    pub const fn blocked_keywords(self) -> &'static [&'static str] {
        match self {
            Self::Winter => &[
                "beach",
                "beaches",
                "tropical",
                "palm",
                "palms",
                "surf",
                "surfer",
                "surfing",
                "bikini",
                "swimsuit",
                "swimming",
                "poolside",
                "sunbathing",
                "summer",
                "sandcastle",
                "flamingo",
                "coconut",
                "snorkel",
                "snorkeling",
                "coral reef",
                "desert dune",
                "cactus",
                "seaside",
                "sunshine coast",
            ],
            Self::Spring => &[
                "blizzard",
                "christmas",
                "snowman",
                "skiing",
                "snowboard",
                "icicle",
                "frozen tundra",
            ],
            Self::Summer => &[
                "snow",
                "snowy",
                "blizzard",
                "winter",
                "christmas",
                "snowman",
                "frost",
                "frosted",
                "icicle",
                "glacier",
                "skiing",
                "snowboard",
                "sleigh",
            ],
            Self::Autumn => &[
                "bikini",
                "swimsuit",
                "sunbath",
                "tropical beach",
                "christmas",
                "snowman",
                "sandcastle",
                "palm tree",
            ],
        }
    }

    /// Positive keywords that align well with this season.
    #[must_use]
    pub const fn preferred_keywords(self) -> &'static [&'static str] {
        match self {
            Self::Winter => &[
                "winter", "snow", "frost", "ice", "pine", "aurora", "cabin", "mist", "mountain",
                "cold", "glacier", "frozen", "fog", "twilight",
            ],
            Self::Spring => &[
                "spring",
                "blossom",
                "bloom",
                "flower",
                "meadow",
                "cherry",
                "fresh",
                "green",
                "waterfall",
                "sunrise",
            ],
            Self::Summer => &[
                "summer", "sun", "golden", "lake", "ocean", "coast", "beach", "warm", "sky",
                "alpine", "sunset",
            ],
            Self::Autumn => &[
                "autumn", "fall", "foliage", "amber", "maple", "fog", "mist", "orange", "leaf",
                "leaves", "golden",
            ],
        }
    }
}

/// Context used to filter and rank candidate wallpapers.
#[derive(Debug, Clone)]
pub struct SelectionContext {
    pub seasonal_enabled: bool,
    pub season: Season,
    pub mood: Mood,
    pub orientation: Orientation,
    pub sort_by: Option<SortBy>,
    pub min_width: u32,
    pub history_ids: HashSet<String>,
    pub blocked_ids: HashSet<String>,
}

/// Mix timestamp and history state with a `SplitMix64` step so the resulting seed is well-distributed
/// across all platforms (including Windows where `timestamp_subsec_nanos` is a multiple of 100).
#[must_use]
pub const fn mix_seed(timestamp_secs: i64, subsec_nanos: u32, history_len: usize) -> u64 {
    let mut z = timestamp_secs.cast_unsigned()
        ^ (subsec_nanos as u64).rotate_left(17)
        ^ (history_len as u64).rotate_left(33);
    z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// Decide whether this fetch should use a seasonal query vs. evergreen user collections.
/// `roll` should be in `0..100`.
#[must_use]
pub fn should_use_seasonal(seasonal_enabled: bool, seasonal_ratio: u8, roll: u8) -> bool {
    seasonal_enabled && roll < seasonal_ratio.min(100)
}

/// Pick a seasonal query using a deterministic or time-derived seed.
#[must_use]
pub fn pick_seasonal_query(season: Season, seed: usize) -> &'static str {
    let queries = season.queries();
    queries[seed % queries.len()]
}

/// Resolve `Mood::Auto` into a concrete mood based on local hour (`0..=23`).
#[must_use]
pub const fn resolve_mood(mood: Mood, hour: u32) -> Mood {
    match mood {
        Mood::Auto => {
            if hour >= 20 || hour < 6 {
                Mood::Dark
            } else if hour >= 7 && hour <= 16 {
                Mood::Bright
            } else {
                Mood::Any
            }
        }
        other => other,
    }
}

/// Resolve `Mood::Auto` using the current local clock hour.
#[must_use]
pub fn current_resolved_mood(mood: Mood) -> Mood {
    resolve_mood(mood, chrono::Local::now().hour())
}

/// Convert a `#RRGGBB` (or `RRGGBB`) hex color string to perceived luminance in `0.0..=1.0`.
#[must_use]
pub fn hex_to_luminance(hex: &str) -> Option<f64> {
    let stripped = hex.trim().trim_start_matches('#');
    if stripped.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&stripped[0..2], 16).ok()?;
    let g = u8::from_str_radix(&stripped[2..4], 16).ok()?;
    let b = u8::from_str_radix(&stripped[4..6], 16).ok()?;

    Some((0.299 * f64::from(r) + 0.587 * f64::from(g) + 0.114 * f64::from(b)) / 255.0)
}

fn photo_searchable_text(photo: &UnsplashPhoto) -> String {
    let mut parts = Vec::with_capacity(3);
    if let Some(desc) = &photo.description {
        parts.push(desc.as_str());
    }
    if let Some(alt) = &photo.alt_description {
        parts.push(alt.as_str());
    }
    if let Some(slug) = &photo.slug {
        parts.push(slug.as_str());
    }
    parts.join(" ").to_lowercase()
}

/// Check whether `keyword` matches `text`.
/// Multi-word phrases match as substrings; single words match on ASCII alphanumeric word boundaries
/// so e.g. `"surf"` does not falsely reject `"frozen lake surface"`.
fn matches_keyword(text: &str, words: &[&str], keyword: &str) -> bool {
    if keyword.contains(' ') {
        text.contains(keyword)
    } else {
        words.contains(&keyword)
    }
}

fn tokenize_words(text: &str) -> Vec<&str> {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect()
}

/// Returns `true` if the photo metadata mentions off-season keywords for `season`.
#[must_use]
pub fn is_off_season(photo: &UnsplashPhoto, season: Season) -> bool {
    let text = photo_searchable_text(photo);
    if text.is_empty() {
        return false;
    }
    let words = tokenize_words(&text);
    season
        .blocked_keywords()
        .iter()
        .any(|kw| matches_keyword(&text, &words, kw))
}

/// Score a candidate photo based on resolution, aspect ratio, mood/luminance, likes, and seasonal fit.
#[must_use]
pub fn score_photo(photo: &UnsplashPhoto, ctx: &SelectionContext) -> f64 {
    let mut score = 0.0;

    // 1. Resolution check (compare longest target dimension against min_width)
    let primary_dim = match ctx.orientation {
        Orientation::Portrait => photo.height.or(photo.width),
        Orientation::Landscape | Orientation::Squarish | Orientation::Any => photo.width,
    };
    if let Some(dim) = primary_dim {
        if dim >= ctx.min_width {
            score += 20.0;
            if dim >= 3840 {
                score += 5.0;
            }
        } else {
            score -= 30.0;
        }
    }

    // 2. Orientation-aware aspect ratio preference
    if let (Some(width), Some(height)) = (photo.width, photo.height)
        && height > 0
    {
        let aspect = f64::from(width) / f64::from(height);
        match ctx.orientation {
            Orientation::Landscape => {
                // Widescreen preference centered around 16:9 ≈ 1.778
                if (1.45..=2.45).contains(&aspect) {
                    score += 20.0 - (aspect - 1.778).abs() * 10.0;
                } else if aspect > 1.0 {
                    score -= 15.0;
                } else {
                    score -= 50.0;
                }
            }
            Orientation::Portrait => {
                // Vertical preference centered around 9:16 = 0.5625
                if (0.40..=0.80).contains(&aspect) {
                    score += 20.0 - (aspect - 0.5625).abs() * 25.0;
                } else if aspect < 1.0 {
                    score -= 15.0;
                } else {
                    score -= 50.0;
                }
            }
            Orientation::Squarish => {
                if (0.80..=1.25).contains(&aspect) {
                    score += 20.0 - (aspect - 1.0).abs() * 20.0;
                } else {
                    score -= 20.0;
                }
            }
            Orientation::Any => {}
        }
    }

    // 3. Color / Mood luminance alignment
    if let Some(hex) = &photo.color
        && let Some(lum) = hex_to_luminance(hex)
    {
        match ctx.mood {
            Mood::Dark => {
                let closeness = (1.0 - (lum - 0.22).abs()).clamp(0.0, 1.0);
                score += closeness * 20.0;
                if lum > 0.65 {
                    score -= 15.0;
                }
            }
            Mood::Bright => {
                let closeness = (1.0 - (lum - 0.65).abs()).clamp(0.0, 1.0);
                score += closeness * 20.0;
                if lum < 0.20 {
                    score -= 10.0;
                }
            }
            Mood::Any | Mood::Auto => {}
        }
    }

    // 4. Community quality / engagement (log-scaled so viral hits don't monopolize;
    // skipped for `SortBy::Latest` where newly uploaded photos naturally have few likes)
    if ctx.sort_by != Some(SortBy::Latest)
        && let Some(likes) = photo.likes
    {
        let likes_bonus = (f64::from(likes) + 1.0).ln() * 2.5;
        score += likes_bonus.min(15.0);
    }

    // 5. Seasonal keyword affinity bonus
    if ctx.seasonal_enabled {
        let text = photo_searchable_text(photo);
        if !text.is_empty() {
            let words = tokenize_words(&text);
            let matches = ctx
                .season
                .preferred_keywords()
                .iter()
                .filter(|kw| matches_keyword(&text, &words, kw))
                .count();
            #[allow(clippy::cast_precision_loss)]
            let bonus = (matches as f64 * 8.0).min(24.0);
            score += bonus;
        }
    }

    score
}

#[allow(clippy::cast_precision_loss)]
fn search_rank_bonus(orig_index: usize, total: usize, sort_by: Option<SortBy>) -> f64 {
    let weight = match sort_by {
        Some(SortBy::Latest) => 28.0,
        Some(SortBy::Relevant | SortBy::Curated) => 14.0,
        None => return 0.0,
    };
    if total <= 1 {
        return weight;
    }
    let denom = (total - 1) as f64;
    let remaining = (total - 1).saturating_sub(orig_index) as f64;
    (remaining / denom) * weight
}

/// Filter and pick the highest-scoring wallpaper from a batch of Unsplash candidates.
#[must_use]
pub fn select_best_photo(
    candidates: Vec<UnsplashPhoto>,
    ctx: &SelectionContext,
) -> Option<UnsplashPhoto> {
    let total = candidates.len();

    // Hard filter: exclude blocked IDs and photos already in history, preserving original API rank
    let fresh: Vec<(usize, UnsplashPhoto)> = candidates
        .into_iter()
        .enumerate()
        .filter(|(_, p)| !ctx.blocked_ids.contains(&p.id) && !ctx.history_ids.contains(&p.id))
        .collect();

    if fresh.is_empty() {
        return None;
    }

    // Filter out off-season photos when seasonal mode is active
    let pool = if ctx.seasonal_enabled {
        let in_season: Vec<(usize, UnsplashPhoto)> = fresh
            .iter()
            .filter(|(_, p)| !is_off_season(p, ctx.season))
            .cloned()
            .collect();
        if in_season.is_empty() {
            tracing::warn!(
                "All {} candidates matched off-season keywords for {}; falling back to unfiltered batch",
                fresh.len(),
                ctx.season
            );
            fresh
        } else {
            in_season
        }
    } else {
        fresh
    };

    pool.into_iter()
        .max_by(|(idx_a, a), (idx_b, b)| {
            let sa = score_photo(a, ctx) + search_rank_bonus(*idx_a, total, ctx.sort_by);
            let sb = score_photo(b, ctx) + search_rank_bonus(*idx_b, total, ctx.sort_by);
            sa.total_cmp(&sb)
        })
        .map(|(_, photo)| photo)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::unsplash::{UnsplashLinks, UnsplashUrls, UnsplashUser};

    fn make_photo(
        id: &str,
        desc: Option<&str>,
        alt: Option<&str>,
        width: Option<u32>,
        height: Option<u32>,
        color: Option<&str>,
        likes: Option<u32>,
    ) -> UnsplashPhoto {
        UnsplashPhoto {
            id: id.to_string(),
            slug: None,
            description: desc.map(String::from),
            alt_description: alt.map(String::from),
            width,
            height,
            color: color.map(String::from),
            likes,
            urls: UnsplashUrls {
                full: format!("https://example.com/{id}/full.jpg"),
                raw: Some(format!("https://example.com/{id}/raw.jpg")),
            },
            user: UnsplashUser {
                name: "Photographer".to_string(),
            },
            links: UnsplashLinks {
                html: format!("https://unsplash.com/photos/{id}"),
            },
        }
    }

    #[test]
    fn test_season_from_month_hemispheres() {
        assert_eq!(Season::from_month(12, Hemisphere::North), Season::Winter);
        assert_eq!(Season::from_month(1, Hemisphere::North), Season::Winter);
        assert_eq!(Season::from_month(4, Hemisphere::North), Season::Spring);
        assert_eq!(Season::from_month(7, Hemisphere::North), Season::Summer);
        assert_eq!(Season::from_month(10, Hemisphere::North), Season::Autumn);

        assert_eq!(Season::from_month(12, Hemisphere::South), Season::Summer);
        assert_eq!(Season::from_month(7, Hemisphere::South), Season::Winter);
        assert_eq!(Season::from_month(4, Hemisphere::South), Season::Autumn);
        assert_eq!(Season::from_month(10, Hemisphere::South), Season::Spring);
    }

    #[test]
    fn test_hex_to_luminance() {
        assert!((hex_to_luminance("#000000").unwrap_or(1.0) - 0.0).abs() < 1e-6);
        assert!((hex_to_luminance("#FFFFFF").unwrap_or(0.0) - 1.0).abs() < 1e-6);
        let dark = hex_to_luminance("#1a2b3c").unwrap_or(1.0);
        let bright = hex_to_luminance("#e8f0f8").unwrap_or(0.0);
        assert!(dark < 0.3);
        assert!(bright > 0.8);
        assert!(hex_to_luminance("invalid").is_none());
    }

    #[test]
    fn test_resolve_mood_auto() {
        assert_eq!(resolve_mood(Mood::Auto, 22), Mood::Dark);
        assert_eq!(resolve_mood(Mood::Auto, 3), Mood::Dark);
        assert_eq!(resolve_mood(Mood::Auto, 12), Mood::Bright);
        assert_eq!(resolve_mood(Mood::Auto, 18), Mood::Any);
        assert_eq!(resolve_mood(Mood::Dark, 12), Mood::Dark);
        assert_eq!(resolve_mood(Mood::Bright, 23), Mood::Bright);
    }

    #[test]
    fn test_should_use_seasonal() {
        assert!(should_use_seasonal(true, 70, 0));
        assert!(should_use_seasonal(true, 70, 69));
        assert!(!should_use_seasonal(true, 70, 70));
        assert!(!should_use_seasonal(false, 100, 0));
        assert!(should_use_seasonal(true, 100, 99));
        assert!(!should_use_seasonal(true, 0, 0));
    }

    #[test]
    fn test_winter_filters_out_beach_and_picks_snow() {
        let beach = make_photo(
            "beach_1",
            Some("Sunny tropical beach with palm trees"),
            None,
            Some(3840),
            Some(2160),
            Some("#87ceeb"),
            Some(5000),
        );
        let snow = make_photo(
            "snow_1",
            Some("Snowy pine forest in winter mountains"),
            None,
            Some(3840),
            Some(2160),
            Some("#203040"),
            Some(200),
        );

        let ctx = SelectionContext {
            seasonal_enabled: true,
            season: Season::Winter,
            mood: Mood::Dark,
            orientation: Orientation::Landscape,
            sort_by: None,
            min_width: 1920,
            history_ids: HashSet::new(),
            blocked_ids: HashSet::new(),
        };

        let chosen = select_best_photo(vec![beach, snow], &ctx);
        assert_eq!(chosen.map(|p| p.id), Some("snow_1".to_string()));
    }

    #[test]
    fn test_excludes_blocked_and_history_ids() {
        let p1 = make_photo(
            "blocked_id",
            Some("Snowy mountain"),
            None,
            Some(3840),
            Some(2160),
            Some("#111111"),
            Some(9999),
        );
        let p2 = make_photo(
            "history_id",
            Some("Snowy forest"),
            None,
            Some(3840),
            Some(2160),
            Some("#111111"),
            Some(9999),
        );
        let p3 = make_photo(
            "fresh_id",
            Some("Winter peaks"),
            None,
            Some(2560),
            Some(1440),
            Some("#222222"),
            Some(50),
        );

        let ctx = SelectionContext {
            seasonal_enabled: true,
            season: Season::Winter,
            mood: Mood::Any,
            orientation: Orientation::Landscape,
            sort_by: None,
            min_width: 1920,
            history_ids: HashSet::from(["history_id".to_string()]),
            blocked_ids: HashSet::from(["blocked_id".to_string()]),
        };

        let chosen = select_best_photo(vec![p1, p2, p3], &ctx);
        assert_eq!(chosen.map(|p| p.id), Some("fresh_id".to_string()));
    }

    #[test]
    fn test_prefers_high_res_widescreen_and_dark_mood() {
        let low_res = make_photo(
            "low_res",
            Some("Mountain"),
            None,
            Some(1024),
            Some(900),
            Some("#111111"),
            Some(100),
        );
        let bright_hd = make_photo(
            "bright_hd",
            Some("Mountain"),
            None,
            Some(3840),
            Some(2160),
            Some("#f5f5f5"),
            Some(100),
        );
        let dark_hd = make_photo(
            "dark_hd",
            Some("Mountain"),
            None,
            Some(3840),
            Some(2160),
            Some("#1c2430"),
            Some(100),
        );

        let ctx = SelectionContext {
            seasonal_enabled: false,
            season: Season::Winter,
            mood: Mood::Dark,
            orientation: Orientation::Landscape,
            sort_by: None,
            min_width: 1920,
            history_ids: HashSet::new(),
            blocked_ids: HashSet::new(),
        };

        let chosen = select_best_photo(vec![low_res, bright_hd, dark_hd], &ctx);
        assert_eq!(chosen.map(|p| p.id), Some("dark_hd".to_string()));
    }

    #[test]
    fn test_word_boundary_does_not_reject_frozen_surface_in_winter() {
        let frozen_surface = make_photo(
            "ice_surface",
            Some("Frozen lake surface in winter mountains"),
            None,
            Some(3840),
            Some(2160),
            Some("#203040"),
            Some(100),
        );
        assert!(!is_off_season(&frozen_surface, Season::Winter));

        let surfer = make_photo(
            "surfer",
            Some("Person surfing ocean waves"),
            None,
            Some(3840),
            Some(2160),
            Some("#203040"),
            Some(100),
        );
        assert!(is_off_season(&surfer, Season::Winter));
    }

    #[test]
    fn test_mix_seed_distributes_windows_100ns_ticks() {
        let mut rolls = HashSet::new();
        for i in 0..50u32 {
            // Simulate Windows 100ns FILETIME multiples
            let seed = mix_seed(1_700_000_000 + i64::from(i), i * 100, i as usize);
            rolls.insert(seed % 100);
        }
        // Should cover many distinct buckets, never stuck at 0
        assert!(rolls.len() > 25);
    }

    #[test]
    fn test_portrait_orientation_prefers_vertical_photo() {
        let landscape = make_photo(
            "land",
            Some("OLED wallpaper"),
            None,
            Some(3840),
            Some(2160),
            Some("#101010"),
            Some(500),
        );
        let portrait = make_photo(
            "port",
            Some("OLED wallpaper"),
            None,
            Some(2160),
            Some(3840),
            Some("#101010"),
            Some(50),
        );

        let ctx = SelectionContext {
            seasonal_enabled: false,
            season: Season::Winter,
            mood: Mood::Any,
            orientation: Orientation::Portrait,
            sort_by: Some(SortBy::Relevant),
            min_width: 1920,
            history_ids: HashSet::new(),
            blocked_ids: HashSet::new(),
        };

        let chosen = select_best_photo(vec![landscape, portrait], &ctx);
        assert_eq!(chosen.map(|p| p.id), Some("port".to_string()));
    }

    #[test]
    fn test_latest_sort_favors_newest_top_result() {
        let newest = make_photo(
            "newest",
            Some("OLED 4k"),
            None,
            Some(3840),
            Some(2160),
            Some("#101010"),
            Some(0),
        );
        let older_viral = make_photo(
            "older_viral",
            Some("OLED 4k"),
            None,
            Some(3840),
            Some(2160),
            Some("#101010"),
            Some(5000),
        );

        let ctx = SelectionContext {
            seasonal_enabled: false,
            season: Season::Winter,
            mood: Mood::Any,
            orientation: Orientation::Landscape,
            sort_by: Some(SortBy::Latest),
            min_width: 1920,
            history_ids: HashSet::new(),
            blocked_ids: HashSet::new(),
        };

        let chosen = select_best_photo(vec![newest, older_viral], &ctx);
        assert_eq!(chosen.map(|p| p.id), Some("newest".to_string()));
    }
}
