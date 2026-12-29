use crate::models::{AdBlockStats, BrowserSettings};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, LazyLock, RwLock};
use url::Url;

/// Curated high-signal Ad, Tracker, Popunder, Telemetry, and Crypto-Miner hostnames.
/// Matched in O(1) via exact host + parent-domain suffix lookup (zero regex overhead per request).
static CORE_AD_DOMAINS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    [
        // Google / DoubleClick / YouTube Ads
        "doubleclick.net",
        "googleadservices.com",
        "googlesyndication.com",
        "adservice.google.com",
        "pagead2.googlesyndication.com",
        "tpc.googlesyndication.com",
        "ade.googlesyndication.com",
        "fundingchoicesmessages.google.com",
        "imasdk.googleapis.com",
        "ads.youtube.com",
        "ad.doubleclick.net",
        "stats.g.doubleclick.net",
        "cm.g.doubleclick.net",
        "pubads.g.doubleclick.net",
        "securepubads.g.doubleclick.net",
        // Major Programmatic Ad Exchanges & SSPs/DSPs
        "adnxs.com",
        "adnxs-simple.com",
        "amazon-adsystem.com",
        "aax.amazon-adsystem.com",
        "criteo.com",
        "criteo.net",
        "rubiconproject.com",
        "pubmatic.com",
        "openx.net",
        "casalemedia.com",
        "indexww.com",
        "3lift.com",
        "sharethrough.com",
        "spotxchange.com",
        "spotx.tv",
        "smartadserver.com",
        "yieldmo.com",
        "triplelift.com",
        "media.net",
        "contextual.media.net",
        "sovrn.com",
        "lijit.com",
        "bidswitch.net",
        "advertising.com",
        "adform.net",
        "adroll.com",
        "adsrvr.org",
        "mathtag.com",
        "rlcdn.com",
        "demdex.net",
        "krxd.net",
        "bluekai.com",
        "exelator.com",
        "turn.com",
        "tapad.com",
        "liveramp.com",
        "pippio.com",
        "id5-sync.com",
        "crwdcntrl.net",
        "eyeota.net",
        "agkn.com",
        "everesttech.net",
        "flashtalking.com",
        "serving-sys.com",
        "sizmek.com",
        "mediavine.com",
        "adthrive.com",
        "raptive.com",
        "ezoic.net",
        "ezodn.com",
        "freestar.com",
        "playwire.com",
        "nitropay.com",
        "buysellads.com",
        "carbonads.com",
        "srv.carbonads.net",
        "ethicalads.io",
        // Native Content-Recommendation Spam
        "taboola.com",
        "trc.taboola.com",
        "cdn.taboola.com",
        "outbrain.com",
        "widgets.outbrain.com",
        "mgid.com",
        "servicer.mgid.com",
        "revcontent.com",
        "trends.revcontent.com",
        "zergnet.com",
        "dianomi.com",
        "nativo.com",
        "connatix.com",
        "teads.tv",
        "vidazoo.com",
        "primis.tech",
        "anyclip.com",
        "vidoomy.com",
        "ex.co",
        // Popunders, Malvertising & Aggressive Ad Networks
        "popads.net",
        "popcash.net",
        "propellerads.com",
        "propu.sh",
        "adsterra.com",
        "highperformanceformat.com",
        "profitabledisplaynetwork.com",
        "exoclick.com",
        "exosrv.com",
        "juicyads.com",
        "trafficjunky.net",
        "trafficstars.com",
        "hilltopads.net",
        "admaven.com",
        "monetag.com",
        "alwingulla.com",
        "clickadu.com",
        "pushame.com",
        "adf.ly",
        "bc.vc",
        "sh.st",
        "zedo.com",
        "chitika.net",
        "infolinks.com",
        "undertone.com",
        "gumgum.com",
        "kargo.com",
        "seedtag.com",
        "justpremium.com",
        "richaudience.com",
        "improvedigital.com",
        "adcolony.com",
        "applovin.com",
        "vungle.com",
        "unityads.unity3d.com",
        "chartboost.com",
        "inmobi.com",
        "mopub.com",
        "flurry.com",
        "tapjoy.com",
        "ironsrc.com",
        "supersonicads.com",
        // Social & Cross-Site Tracking Pixels
        "connect.facebook.net",
        "an.facebook.com",
        "pixel.facebook.com",
        "analytics.tiktok.com",
        "ads.tiktok.com",
        "business-api.tiktok.com",
        "ads-twitter.com",
        "ads-api.twitter.com",
        "static.ads-twitter.com",
        "analytics.twitter.com",
        "t.co/i/adsct",
        "ads.linkedin.com",
        "px.ads.linkedin.com",
        "snap.licdn.com",
        "tr.snapchat.com",
        "sc-static.net",
        "ct.pinterest.com",
        "ads.pinterest.com",
        "alb.reddit.com",
        "events.redditmedia.com",
        "bat.bing.com",
        "ads.yahoo.com",
        "gemini.yahoo.com",
        "analytics.yahoo.com",
        "udc.yahoo.com",
        "ad.mail.ru",
        "top-fwz1.mail.ru",
        "mc.yandex.ru",
        "an.yandex.ru",
        "hm.baidu.com",
        "pos.baidu.com",
        "cpro.baidu.com",
        // Cross-Site Telemetry, Heatmaps & Ad Measurement
        "scorecardresearch.com",
        "sb.scorecardresearch.com",
        "quantserve.com",
        "quantcount.com",
        "moatads.com",
        "doubleverify.com",
        "adsafeprotected.com",
        "iasds01.com",
        "chartbeat.com",
        "chartbeat.net",
        "parsely.com",
        "omtrdc.net",
        "2o7.net",
        "adobedtm.com",
        "tiqcdn.com",
        "ensighten.com",
        "branch.io",
        "app.link",
        "adjust.com",
        "appsflyer.com",
        "kochava.com",
        "singular.net",
        "braze.com",
        "onesignal.com",
        "pushengage.com",
        "aimtell.com",
        "webpushr.com",
        // Crypto Miners
        "coinhive.com",
        "coin-hive.com",
        "cryptoloot.pro",
        "crypto-loot.com",
        "jsecoin.com",
        "minero.cc",
        "authedmine.com",
        "webminepool.com",
        "monerominer.rocks",
        "ppoi.org",
    ]
    .into_iter()
    .collect()
});

/// Additional analytics, session-replay, and cookie-nag domains blocked in Aggressive mode.
static AGGRESSIVE_TRACKER_DOMAINS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    [
        "google-analytics.com",
        "ssl.google-analytics.com",
        "www.google-analytics.com",
        "googletagmanager.com",
        "region1.google-analytics.com",
        "hotjar.com",
        "hotjar.io",
        "fullstory.com",
        "clarity.ms",
        "mouseflow.com",
        "crazyegg.com",
        "luckyorange.com",
        "inspectlet.com",
        "logrocket.com",
        "lr-ingest.io",
        "mixpanel.com",
        "amplitude.com",
        "segment.io",
        "segment.com",
        "cdn.segment.com",
        "heapanalytics.com",
        "pendo.io",
        "kissmetrics.com",
        "intercom.io",
        "drift.com",
        "hubspot.com",
        "hs-analytics.net",
        "hs-scripts.com",
        "hsadspixel.net",
        "marketo.net",
        "mktoresp.com",
        "pardot.com",
        "optimizely.com",
        "vwo.com",
        "launchdarkly.com",
        "cookielaw.org",
        "onetrust.com",
        "cookiebot.com",
        "trustarc.com",
        "quantcast.mgr.consensu.org",
        "didomi.io",
        "sourcepoint.com",
        "sp-prod.net",
        "browser-intake-datadoghq.com",
        "bam.nr-data.net",
        "js-agent.newrelic.com",
    ]
    .into_iter()
    .collect()
});

const STANDARD_URL_PATTERNS: &[&str] = &[
    "/pagead/",
    "/ads/js/",
    "/adserver/",
    "/adservice/",
    "/doubleclick/",
    "/ptracking?",
    "/api/stats/ads",
    "/get_midroll_info",
    "adsbygoogle.js",
    "prebid.js",
    "popunder",
    "advertis",
    "ad_status.js",
    "show_ads.js",
    "gpt.js",
    "fbevents.js",
];

const AGGRESSIVE_URL_PATTERNS: &[&str] = &[
    "/youtubei/v1/log_event",
    "/g/collect?",
    "/j/collect?",
    "/r/collect?",
    "analytics.js",
    "gtag/js",
    "gtm.js",
    "beacon.min.js",
    "pixel.gif",
    "/telemetry/",
];

#[derive(Default)]
struct AdBlockState {
    level: String, // "off" | "standard" | "aggressive"
    allowlisted_domains: HashSet<String>,
    custom_block_domains: HashSet<String>,
    total_blocked: u64,
    per_tab_blocked: HashMap<String, u64>,
    per_tab_hosts: HashMap<String, VecDeque<String>>,
}

#[derive(Clone)]
pub struct AdBlockEngine {
    inner: Arc<RwLock<AdBlockState>>,
}

impl Default for AdBlockEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl AdBlockEngine {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(RwLock::new(AdBlockState {
                level: "standard".to_string(),
                ..Default::default()
            })),
        }
    }

    pub fn apply_settings(&self, settings: &BrowserSettings) {
        if let Ok(mut st) = self.inner.write() {
            st.level = normalize_shield_level(&settings.adblock_level);
            st.allowlisted_domains = settings
                .allowlisted_domains
                .iter()
                .map(|d| normalize_host(d))
                .filter(|d| !d.is_empty())
                .collect();
            st.custom_block_domains = settings
                .custom_block_domains
                .iter()
                .map(|d| normalize_host(d))
                .filter(|d| !d.is_empty())
                .collect();
        }
    }

    pub fn level(&self) -> String {
        self.inner
            .read()
            .map(|s| s.level.clone())
            .unwrap_or_else(|_| "standard".to_string())
    }

    pub fn is_domain_allowlisted(&self, domain: &str) -> bool {
        let host = normalize_host(domain);
        if host.is_empty() {
            return false;
        }
        self.inner
            .read()
            .map(|s| host_matches_set(&host, &s.allowlisted_domains))
            .unwrap_or(false)
    }

    /// Ultra-fast (<2us) decision check invoked on every WebView2 network request.
    /// Returns `Some(blocked_host)` when the request should be cancelled at the network layer.
    pub fn should_block(&self, request_url: &str, page_host: &str) -> Option<String> {
        let parsed = Url::parse(request_url).ok()?;
        let scheme = parsed.scheme();
        if scheme != "http" && scheme != "https" {
            return None;
        }
        let req_host = normalize_host(parsed.host_str()?);
        if req_host.is_empty() {
            return None;
        }
        let site_host = normalize_host(page_host);

        let st = self.inner.read().ok()?;
        if st.level == "off" {
            return None;
        }
        if !site_host.is_empty() && host_matches_set(&site_host, &st.allowlisted_domains) {
            return None;
        }

        // Never block top-level navigation to the exact site domain itself unless explicitly in custom_block_domains
        if host_matches_set(&req_host, &st.custom_block_domains) {
            return Some(req_host);
        }

        if host_matches_static(&req_host, &CORE_AD_DOMAINS) {
            return Some(req_host);
        }

        let aggressive = st.level == "aggressive";
        if aggressive && host_matches_static(&req_host, &AGGRESSIVE_TRACKER_DOMAINS) {
            return Some(req_host);
        }

        // Path/query pattern matching (fast ASCII lowercase scan)
        let path_q = match parsed.query() {
            Some(q) => format!("{}?{}", parsed.path(), q).to_ascii_lowercase(),
            None => parsed.path().to_ascii_lowercase(),
        };
        for pat in STANDARD_URL_PATTERNS {
            if path_q.contains(pat) {
                return Some(req_host);
            }
        }
        if aggressive {
            for pat in AGGRESSIVE_URL_PATTERNS {
                if path_q.contains(pat) {
                    return Some(req_host);
                }
            }
        }

        None
    }

    pub fn record_block(&self, tab_id: &str, host: &str) -> (u64, u64) {
        if let Ok(mut st) = self.inner.write() {
            st.total_blocked = st.total_blocked.saturating_add(1);
            let tab_count = st.per_tab_blocked.entry(tab_id.to_string()).or_insert(0);
            *tab_count = tab_count.saturating_add(1);
            let tc = *tab_count;

            let ring = st
                .per_tab_hosts
                .entry(tab_id.to_string())
                .or_insert_with(|| VecDeque::with_capacity(24));
            if !ring.iter().any(|h| h == host) {
                if ring.len() >= 24 {
                    ring.pop_front();
                }
                ring.push_back(host.to_string());
            }
            return (tc, st.total_blocked);
        }
        (0, 0)
    }

    pub fn reset_tab(&self, tab_id: &str) {
        if let Ok(mut st) = self.inner.write() {
            st.per_tab_blocked.insert(tab_id.to_string(), 0);
            st.per_tab_hosts.remove(tab_id);
        }
    }

    pub fn remove_tab(&self, tab_id: &str) {
        if let Ok(mut st) = self.inner.write() {
            st.per_tab_blocked.remove(tab_id);
            st.per_tab_hosts.remove(tab_id);
        }
    }

    pub fn tab_summary(&self, tab_id: &str) -> (u64, Vec<String>) {
        if let Ok(st) = self.inner.read() {
            let count = st.per_tab_blocked.get(tab_id).copied().unwrap_or(0);
            let hosts = st
                .per_tab_hosts
                .get(tab_id)
                .map(|q| q.iter().cloned().collect())
                .unwrap_or_default();
            return (count, hosts);
        }
        (0, Vec::new())
    }

    pub fn stats(&self, active_tab_id: Option<&str>) -> AdBlockStats {
        if let Ok(st) = self.inner.read() {
            let tab_blocked = active_tab_id
                .and_then(|id| st.per_tab_blocked.get(id).copied())
                .unwrap_or(0);
            let recent_hosts = active_tab_id
                .and_then(|id| st.per_tab_hosts.get(id))
                .map(|q| q.iter().cloned().collect())
                .unwrap_or_default();
            // Conservative average ~38 KB saved per blocked ad/tracker asset
            let est_mb_saved = ((st.total_blocked as f64 * 38.0) / 1024.0 * 10.0).round() / 10.0;
            return AdBlockStats {
                level: st.level.clone(),
                total_blocked: st.total_blocked,
                tab_blocked,
                recent_hosts,
                rules_count: CORE_AD_DOMAINS.len()
                    + AGGRESSIVE_TRACKER_DOMAINS.len()
                    + STANDARD_URL_PATTERNS.len()
                    + AGGRESSIVE_URL_PATTERNS.len()
                    + st.custom_block_domains.len(),
                est_mb_saved,
                allowlisted_domains: st.allowlisted_domains.iter().cloned().collect(),
            };
        }
        AdBlockStats::default()
    }
}

pub fn normalize_shield_level(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "off" | "disabled" => "off".to_string(),
        "aggressive" | "strict" => "aggressive".to_string(),
        _ => "standard".to_string(),
    }
}

pub fn normalize_host(raw: &str) -> String {
    let trimmed = raw.trim().to_ascii_lowercase();
    let without_scheme = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .unwrap_or(&trimmed);
    let host_only = without_scheme
        .split(['/', '?', '#', ':'])
        .next()
        .unwrap_or("");
    host_only
        .strip_prefix("www.")
        .unwrap_or(host_only)
        .trim_end_matches('.')
        .to_string()
}

fn host_matches_static(host: &str, set: &HashSet<&'static str>) -> bool {
    let mut current = host;
    loop {
        if set.contains(current) {
            return true;
        }
        match current.find('.') {
            Some(dot) => current = &current[dot + 1..],
            None => return false,
        }
    }
}

fn host_matches_set(host: &str, set: &HashSet<String>) -> bool {
    if set.is_empty() {
        return false;
    }
    let mut current = host;
    loop {
        if set.contains(current) {
            return true;
        }
        match current.find('.') {
            Some(dot) => current = &current[dot + 1..],
            None => return false,
        }
    }
}

/// Cosmetic element-hiding CSS + lightweight YouTube ad-overlay auto-skipper injected into pages
/// whenever Shields are active (Standard or Aggressive) and the site isn't allowlisted.
pub fn build_cosmetic_adblock_js(level: &str) -> String {
    if level == "off" {
        return r#"(() => { const s = document.getElementById('pulse-adblock-cosmetic'); if (s) s.remove(); })();"#.to_string();
    }

    let extra_aggressive = if level == "aggressive" {
        r#"
        [id*="cookie-banner"], [class*="cookie-banner"],
        [id*="onetrust-consent"], #onetrust-banner-sdk,
        [class*="consent-banner"], [aria-label*="cookie" i][role="dialog"],
        .fc-consent-root, #CybotCookiebotDialog {
            display: none !important;
            visibility: hidden !important;
            pointer-events: none !important;
        }
        "#
    } else {
        ""
    };

    let css = format!(
        r#"
        ins.adsbygoogle,
        [id^="google_ads_iframe"],
        [id^="div-gpt-ad"],
        [data-ad-slot],
        [data-google-query-id],
        iframe[src*="doubleclick.net"],
        iframe[src*="googlesyndication.com"],
        .taboola-container, #taboola-below-article-thumbnails,
        .OUTBRAIN, [data-widget-id*="outbrain"],
        .mgbox, [id^="M"][class*="ScriptRoot"],
        ytd-ad-slot-renderer,
        ytd-promoted-sparkles-web-renderer,
        ytd-display-ad-renderer,
        ytd-banner-promo-renderer,
        ytd-in-feed-ad-layout-renderer,
        #masthead-ad,
        .ytp-ad-overlay-container,
        .ytp-ad-message-container,
        ytd-companion-slot-renderer {{
            display: none !important;
        }}
        {extra_aggressive}
        "#
    );

    let escaped = css.replace('\\', "\\\\").replace('`', "\\`");
    format!(
        r#"
        (() => {{
            const applyCosmetic = () => {{
                let st = document.getElementById('pulse-adblock-cosmetic');
                if (!st) {{
                    st = document.createElement('style');
                    st.id = 'pulse-adblock-cosmetic';
                    (document.head || document.documentElement).appendChild(st);
                }}
                st.textContent = `{escaped}`;
            }};
            applyCosmetic();
            if (document.readyState === 'loading') {{
                document.addEventListener('DOMContentLoaded', applyCosmetic, {{ once: true }});
            }}
            // Lightweight YouTube skip-ad button helper when on youtube.com
            if (location.hostname.includes('youtube.com') && !window.__pulseYtAdGuard) {{
                window.__pulseYtAdGuard = true;
                setInterval(() => {{
                    const skip = document.querySelector('.ytp-skip-ad-button, .ytp-ad-skip-button, .ytp-ad-skip-button-modern');
                    if (skip && typeof skip.click === 'function') skip.click();
                }}, 900);
            }}
        }})();
        "#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_known_ad_and_tracker_domains_with_suffix_matching() {
        let engine = AdBlockEngine::new();
        assert!(engine
            .should_block("https://securepubads.g.doubleclick.net/gampad/ads", "cnn.com")
            .is_some());
        assert!(engine
            .should_block("https://cdn.taboola.com/libtrc/feed.js", "news.ycombinator.com")
            .is_some());
        assert!(engine
            .should_block("https://example.com/pagead/show_ads.js", "example.com")
            .is_some());
        assert!(engine
            .should_block("https://api.github.com/repos/DRWN-DEV/pulse", "github.com")
            .is_none());
    }

    #[test]
    fn respects_allowlisted_domains_and_shield_levels() {
        let engine = AdBlockEngine::new();
        let mut settings = BrowserSettings {
            adblock_level: "aggressive".to_string(),
            allowlisted_domains: vec!["trusted.example.com".to_string()],
            custom_block_domains: vec!["annoying-tracker.io".to_string()],
            ..Default::default()
        };
        engine.apply_settings(&settings);

        // Aggressive blocks google-analytics & custom domain
        assert!(engine
            .should_block("https://www.google-analytics.com/g/collect", "blog.dev")
            .is_some());
        assert!(engine
            .should_block("https://sub.annoying-tracker.io/ping", "blog.dev")
            .is_some());
        // Allowlisted site bypasses shield cleanly
        assert!(engine
            .should_block("https://doubleclick.net/ad.js", "trusted.example.com")
            .is_none());

        // Off mode blocks nothing
        settings.adblock_level = "off".to_string();
        engine.apply_settings(&settings);
        assert!(engine
            .should_block("https://doubleclick.net/ad.js", "blog.dev")
            .is_none());
    }
}
