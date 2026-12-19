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

/// Curated EasyList-syntax baseline rules for advertising and tracking domains.
const BASELINE_AD_RULES: &[&str] = &[
    "||doubleclick.net^$third-party",
    "||googlesyndication.com^$third-party",
    "||googleadservices.com^$third-party",
    "||adservice.google.com^$third-party",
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
}

impl CompiledShield {
    pub fn build(mode: ShieldMode, custom_rules: &[String], extra_rules: &[String]) -> Self {
        let mut ad_fs = FilterSet::new(false);
        ad_fs.add_filter_list(BASELINE_AD_RULES.join("\n"), ParseOptions::default());
        if !custom_rules.is_empty() {
            ad_fs.add_filter_list(custom_rules.join("\n"), ParseOptions::default());
        }
        if !extra_rules.is_empty() {
            ad_fs.add_filter_list(extra_rules.join("\n"), ParseOptions::default());
        }

        let mut tr_fs = FilterSet::new(false);
        tr_fs.add_filter_list(BASELINE_TRACKER_RULES.join("\n"), ParseOptions::default());

        let strict_engine = if mode == ShieldMode::Strict {
            let mut st_fs = FilterSet::new(false);
            st_fs.add_filter_list(STRICT_EXTRA_RULES.join("\n"), ParseOptions::default());
            Some(Engine::new_with_filter_set(st_fs))
        } else {
            None
        };

        Self {
            ad_engine: Engine::new_with_filter_set(ad_fs),
            tracker_engine: Engine::new_with_filter_set(tr_fs),
            strict_engine,
        }
    }

    pub fn check(
        &self,
        request_url: &str,
        source_url: &str,
        resource_type: &str,
    ) -> ShieldDecision {
        let Ok(req) = Request::new(request_url, source_url, resource_type, "GET") else {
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
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ShieldMetrics {
    pub total_checked: u64,
    pub total_blocked_ads: u64,
    pub total_blocked_trackers: u64,
    pub total_match_ns: u64,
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
        }
    }

    #[allow(clippy::arc_with_non_send_sync)]
    pub fn new_arc(config: ShieldConfig) -> Arc<Self> {
        Arc::new(Self::new(config))
    }

    #[allow(clippy::arc_with_non_send_sync)]
    pub fn update_config(&self, config: ShieldConfig) {
        let compiled = Arc::new(CompiledShield::build(
            config.mode,
            &config.custom_rules,
            &[],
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
        let (mode, custom) = {
            let cfg = self.config.read().unwrap();
            (cfg.mode, cfg.custom_rules.clone())
        };
        let compiled = Arc::new(CompiledShield::build(mode, &custom, &extra_rules));
        if let Ok(mut guard) = self.snapshot.write() {
            *guard = compiled;
        }
    }

    pub fn evaluate_request(
        &self,
        tab_id: TabId,
        request_url: &str,
        source_url: &str,
        resource_type: &str,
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
        let decision = snap.check(request_url, source_url, resource_type);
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

    pub fn tab_counts(&self, tab_id: TabId) -> TabShieldCounts {
        self.per_tab
            .read()
            .ok()
            .and_then(|m| m.get(&tab_id).copied())
            .unwrap_or_default()
    }

    #[allow(dead_code)]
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
        assert_eq!(
            strict.evaluate_request(
                TabId(1),
                "https://connect.facebook.net/en_US/fbevents.js",
                "https://news.example/",
                "script"
            ),
            ShieldDecision::Block(BlockCategory::Tracking)
        );
    }
}
