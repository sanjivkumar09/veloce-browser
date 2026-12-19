use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::Instant;

use adblock::lists::{FilterSet, ParseOptions};
use adblock::request::Request;
use adblock::Engine;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::core::tab::TabId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ShieldMode {
    Off,
    #[default]
    Balanced,
    Strict,
}

impl ShieldMode {
    pub const ALL: [Self; 3] = [Self::Off, Self::Balanced, Self::Strict];

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Balanced => "Balanced",
            Self::Strict => "Strict",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockCategory {
    Advertising,
    Tracking,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShieldDecision {
    Allow,
    Block(BlockCategory),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ShieldConfig {
    pub mode: ShieldMode,
    pub disabled_sites: Vec<String>,
    pub auto_update_lists: bool,
    pub last_updated_epoch_s: Option<i64>,
    pub custom_rules: Vec<String>,
}

impl Default for ShieldConfig {
    fn default() -> Self {
        Self {
            mode: ShieldMode::Balanced,
            disabled_sites: Vec::new(),
            auto_update_lists: false,
            last_updated_epoch_s: None,
            custom_rules: Vec::new(),
        }
    }
}

impl ShieldConfig {
    pub fn is_site_disabled(&self, host: &str) -> bool {
        let h = host.to_ascii_lowercase();
        self.disabled_sites
            .iter()
            .any(|s| s.eq_ignore_ascii_case(&h))
    }

    pub fn toggle_site(&mut self, host: &str) -> bool {
        let h = host.to_ascii_lowercase();
        if let Some(pos) = self
            .disabled_sites
            .iter()
            .position(|s| s.eq_ignore_ascii_case(&h))
        {
            self.disabled_sites.remove(pos);
            true // now enabled
        } else {
            self.disabled_sites.push(h);
            false // now disabled
        }
    }
}

/// Curated EasyList-syntax baseline rules for advertising and YouTube ad endpoints.
const BASELINE_AD_RULES: &[&str] = &[
    "||doubleclick.net^$third-party",
    "||googleads.g.doubleclick.net^",
    "||pubads.g.doubleclick.net^",
    "||securepubads.g.doubleclick.net^",
    "||static.doubleclick.net^",
    "||googlesyndication.com^$third-party",
    "||pagead2.googlesyndication.com^",
    "||tpc.googlesyndication.com^",
    "||googleadservices.com^$third-party",
    "||adservice.google.com^",
    "||imasdk.googleapis.com^",
    "||s0.2mdn.net^",
    "||jnn-pa.googleapis.com^",
    "||ads.pubmatic.com^$third-party",
    "||adnxs.com^$third-party",
    "||criteo.com^$third-party",
    "||outbrain.com^$third-party",
    "||taboola.com^$third-party",
    "||rubiconproject.com^$third-party",
    "||openx.net^$third-party",
    "||amazon-adsystem.com^$third-party",
    "||ads.yahoo.com^$third-party",
    "||moatads.com^$third-party",
    "||advertising.com^$third-party",
    "||media.net^$third-party",
    "||casalemedia.com^$third-party",
    "||quantserve.com^$third-party",
    "/ads/banner$script,image",
    "/adserver.$script,xhr",
    // YouTube first-party ad-break & ad-telemetry endpoints (never block video playback itself)
    "||youtube.com/youtubei/v1/player/ad_break^",
    "||youtube.com/api/stats/ads^",
    "||youtube.com/pagead/",
    "||youtube.com/ptracking^",
    "||youtube.com/get_midroll_info^",
    "||youtube.com/pcs/activeview^",
    "||youtube.com/error_204?*ad=",
    "||googlevideo.com/videoplayback?*oad=",
    "||googlevideo.com/videoplayback?*adformat=",
    "||googlevideo.com/videoplayback?*ctier=L",
];

/// Validated cosmetic selectors for YouTube ad containers (never hides player controls/comments).
const YOUTUBE_COSMETIC_SELECTORS: &[&str] = &[
    "ytd-ad-slot-renderer",
    "ytd-in-feed-ad-layout-renderer",
    "ytd-banner-promo-renderer",
    "ytd-statement-banner-renderer",
    "ytd-video-masthead-ad-v3-renderer",
    "ytd-primetime-promo-renderer",
    "#masthead-ad",
    "#player-ads",
    "ytd-companion-slot-renderer",
    "ytd-promoted-sparkles-web-renderer",
    "ytd-promoted-sparkles-text-search-renderer",
    "ytd-search-pyv-renderer",
    "ytd-display-ad-renderer",
    ".ytp-ad-module",
    ".ytp-ad-overlay-container",
    ".ytp-ad-text-overlay",
    "ytd-rich-item-renderer:has(ytd-ad-slot-renderer)",
    "ytd-reel-video-renderer:has(ytd-ad-slot-renderer)",
    "ytd-engagement-panel-section-list-renderer[target-id=\"engagement-panel-ads\"]",
];

const BASELINE_TRACKER_RULES: &[&str] = &[
    "||google-analytics.com^$third-party",
    "||googletagmanager.com/gtag/js$third-party",
    "||scorecardresearch.com^$third-party",
    "||hotjar.com^$third-party",
    "||mixpanel.com^$third-party",
    "||segment.io^$third-party",
    "||segment.com^$third-party",
    "||amplitude.com^$third-party",
    "||fullstory.com^$third-party",
    "||clarity.ms^$third-party",
    "||mouseflow.com^$third-party",
    "||nr-data.net^$third-party",
    "||omtrdc.net^$third-party",
    "||demdex.net^$third-party",
    "||krxd.net^$third-party",
    "||bluekai.com^$third-party",
    "||branch.io^$third-party",
];

const STRICT_EXTRA_RULES: &[&str] = &[
    "||connect.facebook.net^$third-party",
    "||pixel.facebook.com^$third-party",
    "||analytics.twitter.com^$third-party",
    "||ads-twitter.com^$third-party",
    "||bat.bing.com^$third-party",
    "||px.ads.linkedin.com^$third-party",
    "||analytics.tiktok.com^$third-party",
    "||sentry.io^$third-party",
    "||bugsnag.com^$third-party",
];

pub struct CompiledShield {
    ad_engine: Engine,
    tracker_engine: Engine,
    strict_engine: Option<Engine>,
    rule_count: usize,
}

impl CompiledShield {
    pub fn build(mode: ShieldMode, custom_rules: &[String], extra_rules: &[String]) -> Self {
        let mut ad_fs = FilterSet::new(false);
        ad_fs.add_filter_list(BASELINE_AD_RULES.join("\n"), ParseOptions::default());
        let mut rule_count = BASELINE_AD_RULES.len();
        if !custom_rules.is_empty() {
            ad_fs.add_filter_list(custom_rules.join("\n"), ParseOptions::default());
            rule_count += custom_rules.len();
        }
        if !extra_rules.is_empty() {
            ad_fs.add_filter_list(extra_rules.join("\n"), ParseOptions::default());
            rule_count += extra_rules.len();
        }

        let mut tr_fs = FilterSet::new(false);
        tr_fs.add_filter_list(BASELINE_TRACKER_RULES.join("\n"), ParseOptions::default());
        rule_count += BASELINE_TRACKER_RULES.len();

        let strict_engine = if mode == ShieldMode::Strict {
            let mut st_fs = FilterSet::new(false);
            st_fs.add_filter_list(STRICT_EXTRA_RULES.join("\n"), ParseOptions::default());
            rule_count += STRICT_EXTRA_RULES.len();
            Some(Engine::new_with_filter_set(st_fs))
        } else {
            None
        };

        Self {
            ad_engine: Engine::new_with_filter_set(ad_fs),
            tracker_engine: Engine::new_with_filter_set(tr_fs),
            strict_engine,
            rule_count,
        }
    }

    pub fn check(
        &self,
        request_url: &str,
        source_url: &str,
        resource_type: &str,
        method: &str,
    ) -> ShieldDecision {
        let m = if method.is_empty() { "GET" } else { method };
        let Ok(req) = Request::new(request_url, source_url, resource_type, m) else {
            return ShieldDecision::Allow;
        };
        let ad_res = self.ad_engine.check_network_request(&req);
        if ad_res.filter.is_some() && ad_res.exception.is_none() {
            return ShieldDecision::Block(BlockCategory::Advertising);
        }
        let tr_res = self.tracker_engine.check_network_request(&req);
        if tr_res.filter.is_some() && tr_res.exception.is_none() {
            return ShieldDecision::Block(BlockCategory::Tracking);
        }
        if let Some(ref st) = self.strict_engine {
            let st_res = st.check_network_request(&req);
            if st_res.filter.is_some() && st_res.exception.is_none() {
                return ShieldDecision::Block(BlockCategory::Tracking);
            }
        }
        ShieldDecision::Allow
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct TabShieldCounts {
    pub blocked_ads: u64,
    pub blocked_trackers: u64,
    pub cosmetic_applied: u64,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ShieldMetrics {
    pub total_checked: u64,
    pub total_blocked_ads: u64,
    pub total_blocked_trackers: u64,
    pub total_cosmetic_applied: u64,
    pub total_match_ns: u64,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ShieldDiagnostics {
    pub mode: ShieldMode,
    pub active_rules: usize,
    pub last_updated_epoch_s: Option<i64>,
    pub list_status: String,
    pub requests_evaluated: u64,
    pub requests_blocked: u64,
    pub cosmetic_filters_applied: u64,
    pub disabled_site_count: usize,
}

impl ShieldMetrics {
    #[allow(dead_code)]
    pub fn avg_match_us(&self) -> f64 {
        if self.total_checked == 0 {
            0.0
        } else {
            (self.total_match_ns as f64) / (self.total_checked as f64) / 1000.0
        }
    }
}

pub struct ShieldEngine {
    snapshot: Arc<RwLock<Arc<CompiledShield>>>,
    config: Arc<RwLock<ShieldConfig>>,
    per_tab: Arc<RwLock<HashMap<TabId, TabShieldCounts>>>,
    metrics: Arc<RwLock<ShieldMetrics>>,
    extra_rules: Arc<RwLock<Vec<String>>>,
    list_status: Arc<RwLock<String>>,
}

impl ShieldEngine {
    #[allow(clippy::arc_with_non_send_sync)]
    pub fn new(config: ShieldConfig) -> Self {
        let compiled = Arc::new(CompiledShield::build(
            config.mode,
            &config.custom_rules,
            &[],
        ));
        Self {
            snapshot: Arc::new(RwLock::new(compiled)),
            config: Arc::new(RwLock::new(config)),
            per_tab: Arc::new(RwLock::new(HashMap::new())),
            metrics: Arc::new(RwLock::new(ShieldMetrics::default())),
            extra_rules: Arc::new(RwLock::new(Vec::new())),
            list_status: Arc::new(RwLock::new(
                "Built-in YouTube + Ad/Tracker Rules".to_string(),
            )),
        }
    }

    #[allow(clippy::arc_with_non_send_sync)]
    pub fn new_arc(config: ShieldConfig) -> Arc<Self> {
        Arc::new(Self::new(config))
    }

    #[allow(clippy::arc_with_non_send_sync)]
    pub fn update_config(&self, config: ShieldConfig) {
        let extra = self
            .extra_rules
            .read()
            .map(|r| r.clone())
            .unwrap_or_default();
        let compiled = Arc::new(CompiledShield::build(
            config.mode,
            &config.custom_rules,
            &extra,
        ));
        if let Ok(mut guard) = self.snapshot.write() {
            *guard = compiled;
        }
        if let Ok(mut cfg) = self.config.write() {
            *cfg = config;
        }
    }

    #[allow(clippy::arc_with_non_send_sync)]
    pub fn apply_downloaded_rules(&self, extra_rules: Vec<String>) {
        if extra_rules.is_empty() {
            if let Ok(mut st) = self.list_status.write() {
                *st = "Update skipped (empty list); keeping previous rules".to_string();
            }
            return;
        }
        let (mode, custom) = {
            let cfg = self.config.read().unwrap();
            (cfg.mode, cfg.custom_rules.clone())
        };
        let compiled = Arc::new(CompiledShield::build(mode, &custom, &extra_rules));
        let count = extra_rules.len();
        if let Ok(mut er) = self.extra_rules.write() {
            *er = extra_rules;
        }
        if let Ok(mut guard) = self.snapshot.write() {
            *guard = compiled;
        }
        if let Ok(mut st) = self.list_status.write() {
            *st = format!("Active (Built-in + {count} list rules)");
        }
    }

    #[allow(dead_code)]
    pub fn evaluate_request(
        &self,
        tab_id: TabId,
        request_url: &str,
        source_url: &str,
        resource_type: &str,
    ) -> ShieldDecision {
        self.evaluate_request_with_method(tab_id, request_url, source_url, resource_type, "GET")
    }

    pub fn evaluate_request_with_method(
        &self,
        tab_id: TabId,
        request_url: &str,
        source_url: &str,
        resource_type: &str,
        method: &str,
    ) -> ShieldDecision {
        // Never block top-level document navigations in Balanced/Off modes, or internal routes.
        if resource_type == "document" && !request_url.is_empty() {
            if let Ok(cfg) = self.config.read() {
                if cfg.mode != ShieldMode::Strict {
                    return ShieldDecision::Allow;
                }
            }
        }

        let source_host = Url::parse(source_url)
            .ok()
            .and_then(|u| u.host_str().map(str::to_string))
            .unwrap_or_default();

        {
            let cfg = self.config.read().unwrap();
            if cfg.mode == ShieldMode::Off
                || (!source_host.is_empty() && cfg.is_site_disabled(&source_host))
            {
                return ShieldDecision::Allow;
            }
        }

        let snap = Arc::clone(&self.snapshot.read().unwrap());
        let t0 = Instant::now();
        let decision = snap.check(request_url, source_url, resource_type, method);
        let elapsed_ns = t0.elapsed().as_nanos() as u64;

        if let Ok(mut m) = self.metrics.write() {
            m.total_checked += 1;
            m.total_match_ns = m.total_match_ns.saturating_add(elapsed_ns);
            match decision {
                ShieldDecision::Block(BlockCategory::Advertising) => m.total_blocked_ads += 1,
                ShieldDecision::Block(BlockCategory::Tracking) => m.total_blocked_trackers += 1,
                ShieldDecision::Allow => {}
            }
        }

        if let ShieldDecision::Block(cat) = decision {
            if let Ok(mut map) = self.per_tab.write() {
                let entry = map.entry(tab_id).or_default();
                match cat {
                    BlockCategory::Advertising => entry.blocked_ads += 1,
                    BlockCategory::Tracking => entry.blocked_trackers += 1,
                }
            }
        }

        decision
    }

    pub fn cosmetic_css_for_url(&self, tab_id: TabId, page_url: &str) -> Option<(String, usize)> {
        let host = extract_host_str(page_url)?;
        {
            let cfg = self.config.read().ok()?;
            if cfg.mode == ShieldMode::Off || cfg.is_site_disabled(&host) {
                return None;
            }
        }
        let snap = Arc::clone(&*self.snapshot.read().ok()?);
        let mut selectors: Vec<String> = snap
            .ad_engine
            .url_cosmetic_resources(page_url)
            .hide_selectors
            .into_iter()
            .collect();
        if host == "youtube.com" || host.ends_with(".youtube.com") || host == "youtu.be" {
            for sel in YOUTUBE_COSMETIC_SELECTORS {
                if !selectors.iter().any(|s| s == sel) {
                    selectors.push((*sel).to_string());
                }
            }
        }
        if selectors.is_empty() {
            return None;
        }
        let count = selectors.len();
        let css = format!(
            "{} {{ display: none !important; visibility: hidden !important; }}",
            selectors.join(", ")
        );
        if let Ok(mut map) = self.per_tab.write() {
            map.entry(tab_id).or_default().cosmetic_applied += count as u64;
        }
        if let Ok(mut m) = self.metrics.write() {
            m.total_cosmetic_applied = m.total_cosmetic_applied.saturating_add(count as u64);
        }
        Some((css, count))
    }

    pub fn diagnostics(&self) -> ShieldDiagnostics {
        let cfg = self.config.read().map(|c| c.clone()).unwrap_or_default();
        let active_rules = self.snapshot.read().map(|s| s.rule_count).unwrap_or(0);
        let m = self.metrics.read().map(|x| *x).unwrap_or_default();
        let list_status = self
            .list_status
            .read()
            .map(|s| s.clone())
            .unwrap_or_default();
        ShieldDiagnostics {
            mode: cfg.mode,
            active_rules,
            last_updated_epoch_s: cfg.last_updated_epoch_s,
            list_status,
            requests_evaluated: m.total_checked,
            requests_blocked: m.total_blocked_ads + m.total_blocked_trackers,
            cosmetic_filters_applied: m.total_cosmetic_applied,
            disabled_site_count: cfg.disabled_sites.len(),
        }
    }

    pub fn tab_counts(&self, tab_id: TabId) -> TabShieldCounts {
        self.per_tab
            .read()
            .ok()
            .and_then(|m| m.get(&tab_id).copied())
            .unwrap_or_default()
    }

    pub fn reset_tab_counts(&self, tab_id: TabId) {
        if let Ok(mut m) = self.per_tab.write() {
            m.remove(&tab_id);
        }
    }

    #[allow(dead_code)]
    pub fn metrics(&self) -> ShieldMetrics {
        *self.metrics.read().unwrap()
    }
}

pub fn extract_host_str(url: &str) -> Option<String> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let host_port = rest.split(['/', '?', '#']).next()?;
    let host = host_port.split(':').next()?.trim().to_ascii_lowercase();
    if host.is_empty() {
        None
    } else {
        Some(host)
    }
}

/// Fetches an HTTPS filter list with strict TLS validation and a 10 MB cap.
/// Keeps existing rules intact if the download or parse fails.
pub fn fetch_https_filter_list(url: &str) -> Result<Vec<String>, String> {
    if !url.starts_with("https://") {
        return Err("Filter list URL must use HTTPS".to_string());
    }
    let out = std::process::Command::new("curl.exe")
        .args([
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--proto",
            "=https",
            "--tlsv1.2",
            "--max-time",
            "15",
            "--max-filesize",
            "10485760",
            url,
        ])
        .output()
        .map_err(|e| format!("Failed to invoke curl.exe: {e}"))?;

    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let rules: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('!') && !l.starts_with('['))
        .take(100_000)
        .map(str::to_string)
        .collect();
    if rules.is_empty() {
        return Err("Downloaded filter list contained no valid rules".to_string());
    }
    Ok(rules)
}

fn shield_cache_path() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(
        std::path::PathBuf::from(base)
            .join(crate::core::branding::BRANDING.data_dir_name)
            .join("shield_cache")
            .join("filter_lists.txt"),
    )
}

pub fn load_cached_filter_rules() -> Vec<String> {
    let Some(path) = shield_cache_path() else {
        return Vec::new();
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('!') && !l.starts_with('['))
        .take(200_000)
        .map(str::to_string)
        .collect()
}

pub fn save_cached_filter_rules(rules: &[String]) {
    if rules.is_empty() {
        return;
    }
    let Some(path) = shield_cache_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, rules.join("\n"));
}

/// Fetches EasyList + EasyPrivacy over HTTPS, merges valid rules, and persists
/// a last-known-good local cache.
pub fn fetch_default_filter_lists() -> Result<Vec<String>, String> {
    let mut merged = Vec::new();
    let mut last_err = None;
    for url in [
        "https://easylist.to/easylist/easylist.txt",
        "https://easylist.to/easylist/easyprivacy.txt",
    ] {
        match fetch_https_filter_list(url) {
            Ok(mut rules) => merged.append(&mut rules),
            Err(e) => last_err = Some(e),
        }
    }
    if merged.is_empty() {
        return Err(last_err.unwrap_or_else(|| "No filter rules downloaded".to_string()));
    }
    save_cached_filter_rules(&merged);
    Ok(merged)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_third_party_ads_and_trackers_and_respects_exclusions() {
        let mut cfg = ShieldConfig::default();
        let engine = ShieldEngine::new(cfg.clone());

        assert_eq!(
            engine.evaluate_request(
                TabId(1),
                "https://doubleclick.net/ad.js",
                "https://example.com/",
                "script"
            ),
            ShieldDecision::Block(BlockCategory::Advertising)
        );
        assert_eq!(
            engine.evaluate_request(
                TabId(1),
                "https://www.google-analytics.com/analytics.js",
                "https://example.com/",
                "script"
            ),
            ShieldDecision::Block(BlockCategory::Tracking)
        );
        assert_eq!(
            engine.evaluate_request(
                TabId(1),
                "https://example.com/app.js",
                "https://example.com/",
                "script"
            ),
            ShieldDecision::Allow
        );

        let counts = engine.tab_counts(TabId(1));
        assert_eq!(counts.blocked_ads, 1);
        assert_eq!(counts.blocked_trackers, 1);

        // Disable for example.com
        cfg.toggle_site("example.com");
        engine.update_config(cfg);
        assert_eq!(
            engine.evaluate_request(
                TabId(1),
                "https://doubleclick.net/ad.js",
                "https://example.com/",
                "script"
            ),
            ShieldDecision::Allow
        );
    }

    #[test]
    fn strict_mode_blocks_additional_trackers() {
        let balanced = ShieldEngine::new(ShieldConfig {
            mode: ShieldMode::Balanced,
            ..Default::default()
        });
        assert_eq!(
            balanced.evaluate_request(
                TabId(1),
                "https://connect.facebook.net/en_US/fbevents.js",
                "https://news.example/",
                "script"
            ),
            ShieldDecision::Allow
        );

        let strict = ShieldEngine::new(ShieldConfig {
            mode: ShieldMode::Strict,
            ..Default::default()
        });
        assert!(
            strict.evaluate_request(
                TabId(1),
                "https://connect.facebook.net/en_US/fbevents.js",
                "https://news.example/",
                "script"
            ) == ShieldDecision::Block(BlockCategory::Tracking)
        );
    }

    #[test]
    fn blocks_youtube_ads_and_preserves_video_playback() {
        let engine = ShieldEngine::new(ShieldConfig::default());
        assert_eq!(
            engine.evaluate_request(
                TabId(2),
                "https://www.youtube.com/youtubei/v1/player/ad_break?prettyPrint=false",
                "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
                "xhr"
            ),
            ShieldDecision::Block(BlockCategory::Advertising)
        );
        assert_eq!(
            engine.evaluate_request(
                TabId(2),
                "https://rr1---sn-abc.googlevideo.com/videoplayback?expire=123&oad=1",
                "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
                "media"
            ),
            ShieldDecision::Block(BlockCategory::Advertising)
        );
        // Legitimate video playback stream must remain allowed
        assert_eq!(
            engine.evaluate_request(
                TabId(2),
                "https://rr1---sn-abc.googlevideo.com/videoplayback?expire=123&itag=137",
                "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
                "media"
            ),
            ShieldDecision::Allow
        );
        let (css, n) = engine
            .cosmetic_css_for_url(TabId(2), "https://www.youtube.com/")
            .expect("youtube cosmetic CSS");
        assert!(n >= 10);
        assert!(css.contains("ytd-ad-slot-renderer"));
    }
}
