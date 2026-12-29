use crate::models::ScrapeSnapshot;
use regex::Regex;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;
use std::time::Duration;
use url::Url;

static STOPWORDS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    [
        "the", "and", "for", "that", "this", "with", "from", "your", "you", "are", "was", "were",
        "have", "has", "had", "not", "but", "what", "all", "can", "will", "just", "more", "about",
        "into", "over", "after", "out", "use", "using", "how", "why", "who", "when", "where",
        "which", "their", "they", "them", "our", "its", "also", "than", "then", "there", "here",
        "been", "being", "some", "most", "very", "like", "make", "made", "new", "one", "two",
        "get", "got", "see", "now", "way", "may", "only", "other", "such", "each", "even", "any",
        "back", "much", "many", "well", "first", "still", "because", "could", "should", "would",
        "http", "https", "www", "com", "org", "net", "html", "php", "utm", "ref", "true", "false",
        "null", "undefined", "click", "read", "view", "sign", "login", "privacy", "terms", "cookie",
        "cookies", "menu", "search", "home", "page", "next", "prev", "share", "comment", "comments",
    ]
    .into_iter()
    .collect()
});

static RE_SCRIPT_STYLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)<script[^>]*>.*?</script>|<style[^>]*>.*?</style>|<noscript[^>]*>.*?</noscript>|<svg[^>]*>.*?</svg>|<template[^>]*>.*?</template>")
        .expect("valid strip regex")
});
static RE_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?is)<[^>]+>").expect("tag regex"));
static RE_TITLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<title[^>]*>(.*?)</title>").expect("title regex"));
static RE_META: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<meta\s+([^>]+)>").expect("meta regex"));
static RE_HEADING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<(h[1-3])[^>]*>(.*?)</h[1-3]>").expect("heading regex"));
static RE_JSONLD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?is)<script[^>]+type=["']application/ld\+json["'][^>]*>(.*?)</script>"#)
        .expect("jsonld regex")
});
static RE_TABLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<table[^>]*>(.*?)</table>").expect("table regex"));
static RE_TR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<tr[^>]*>(.*?)</tr>").expect("tr regex"));
static RE_CELL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<(th|td)[^>]*>(.*?)</t[hd]>").expect("cell regex"));
static RE_LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?is)<a[^>]+href=["']([^"']+)["'][^>]*>(.*?)</a>"#).expect("link regex")
});
static RE_IMG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?is)<img[^>]+src=["']([^"']+)["'][^>]*>"#).expect("img regex")
});
static RE_METRIC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(\$\s?\d[\d,.]*(?:\s?[KMB])?|\b\d+(?:\.\d+)?%|\b\d+(?:\.\d+)?\s?[KMB]\+?\s?(?:views|likes|followers|subscribers|stars|upvotes|downloads|comments|shares|posts)?)",
    )
    .expect("metric regex")
});
static RE_HASHTAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"#[A-Za-z][A-Za-z0-9_]{1,30}").expect("hashtag regex"));
static RE_HANDLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|[\s(])(@[A-Za-z0-9_.]{2,30})").expect("handle regex"));

/// Builds a CSP-immune JavaScript collector executed inside the live rendered WebView2 DOM.
/// Extracts structured analytics, trending cards, tables, JSON-LD, links, media, hashtags,
/// metrics, and optional custom CSS selector matches, then posts them straight to Rust via
/// `window.chrome.webview.postMessage(...)`.
pub fn build_live_dom_scrape_script(request_id: &str, custom_selector: Option<&str>) -> String {
    let req_json = serde_json::to_string(request_id).unwrap_or_else(|_| "\"req\"".to_string());
    let sel_json = serde_json::to_string(custom_selector.unwrap_or("")).unwrap_or_else(|_| "\"\"".to_string());
    format!(
        r#"
        (() => {{
            const REQUEST_ID = {req_json};
            const CUSTOM_SELECTOR = {sel_json}.trim();
            const send = (payload, error) => {{
                try {{
                    if (window.chrome && window.chrome.webview && typeof window.chrome.webview.postMessage === 'function') {{
                        window.chrome.webview.postMessage(JSON.stringify({{
                            __pulse_browser_msg: 'scrape_result',
                            request_id: REQUEST_ID,
                            error: error || null,
                            payload: payload || null
                        }}));
                    }}
                }} catch (_) {{}}
            }};

            try {{
                const clean = (s) => (s || '').replace(/\s+/g, ' ').trim();
                const url = location.href;
                const domain = location.hostname.replace(/^www\./, '');
                const title = clean(document.title) || domain;

                // 1. Meta tags & OpenGraph
                const meta = {{}};
                document.querySelectorAll('meta[name], meta[property]').forEach((m) => {{
                    const k = (m.getAttribute('property') || m.getAttribute('name') || '').toLowerCase();
                    const v = clean(m.getAttribute('content'));
                    if (k && v && !meta[k]) meta[k] = v.slice(0, 400);
                }});
                const canonicalEl = document.querySelector('link[rel="canonical"]');
                const canonical = canonicalEl ? canonicalEl.href : url;

                // 2. Headings outline
                const headings = [];
                document.querySelectorAll('h1, h2, h3').forEach((h) => {{
                    if (headings.length >= 40) return;
                    const txt = clean(h.innerText);
                    if (txt.length >= 2) headings.push({{ level: h.tagName.toLowerCase(), text: txt.slice(0, 220) }});
                }});

                // 3. Readable body text
                const mainNode = document.querySelector('main, article, [role="main"]') || document.body;
                const rawText = clean((mainNode && mainNode.innerText) || (document.body && document.body.innerText) || '');
                const words = rawText ? rawText.split(/\s+/).filter(Boolean) : [];
                const wordCount = words.length;
                const readingMins = Math.max(1, Math.round(wordCount / 220));

                // 4. JSON-LD structured data
                const jsonLd = [];
                document.querySelectorAll('script[type="application/ld+json"]').forEach((sc) => {{
                    if (jsonLd.length >= 8) return;
                    try {{
                        const parsed = JSON.parse(sc.textContent || '');
                        jsonLd.push(parsed);
                    }} catch (_) {{}}
                }});

                // 5. HTML Tables
                const tables = [];
                document.querySelectorAll('table').forEach((tbl, tIdx) => {{
                    if (tables.length >= 8) return;
                    const rows = [];
                    tbl.querySelectorAll('tr').forEach((tr) => {{
                        if (rows.length >= 60) return;
                        const cells = Array.from(tr.querySelectorAll('th, td')).map((c) => clean(c.innerText).slice(0, 200));
                        if (cells.some(Boolean)) rows.push(cells);
                    }});
                    if (rows.length >= 2) {{
                        const headers = rows[0];
                        tables.push({{ name: 'Table ' + (tIdx + 1), headers, rows: rows.slice(1, 51) }});
                    }}
                }});

                // 6. Auto-Detected Repeated Cards / Trending Feeds (or Custom CSS Selector!)
                const items = [];
                const seenItemTitles = new Set();
                const pushItem = (el) => {{
                    if (items.length >= 80) return;
                    const text = clean(el.innerText);
                    if (!text || text.length < 4) return;
                    const heading = el.querySelector('h1,h2,h3,h4,[role="heading"],a');
                    const itemTitle = clean((heading && heading.innerText) || text.split('\n')[0]).slice(0, 180);
                    if (!itemTitle || seenItemTitles.has(itemTitle.toLowerCase())) return;
                    seenItemTitles.add(itemTitle.toLowerCase());
                    const a = el.tagName === 'A' ? el : el.querySelector('a[href]');
                    const img = el.querySelector('img[src]');
                    const metricMatch = text.match(/(\$\s?\d[\d,.]*(?:\s?[KMB])?|\b\d+(?:\.\d+)?\s?[KMB]\+?\s?(?:views|likes|followers|stars|upvotes|comments|shares)?|\b\d+(?:\.\d+)?%)/i);
                    items.push({{
                        title: itemTitle,
                        url: a ? a.href : '',
                        metric: metricMatch ? metricMatch[0] : '',
                        snippet: text.slice(0, 260),
                        image: img ? img.src : ''
                    }});
                }};

                if (CUSTOM_SELECTOR) {{
                    try {{
                        document.querySelectorAll(CUSTOM_SELECTOR).forEach(pushItem);
                    }} catch (selErr) {{
                        // Invalid selector surfaced cleanly in summary
                        meta['_selector_error'] = String(selErr);
                    }}
                }} else {{
                    // Smart multi-platform trend & feed card selectors
                    const cardSelectors = [
                        'article',
                        '[data-e2e="search_top-item"]',
                        '[data-e2e="user-post-item"]',
                        'ytd-video-renderer, ytd-rich-item-renderer, ytd-grid-video-renderer',
                        'shreddit-post, [data-testid="post-container"]',
                        '[data-testid="tweet"]',
                        'tr.athing',
                        '.Box-row',
                        '[data-component-type="s-search-result"]',
                        '[class*="card" i], [class*="item" i], [class*="product" i], [class*="post" i]'
                    ];
                    for (const sel of cardSelectors) {{
                        const nodes = document.querySelectorAll(sel);
                        if (nodes.length >= 2) {{
                            nodes.forEach(pushItem);
                            if (items.length >= 15) break;
                        }}
                    }}
                }}

                // 7. Links & Media
                const links = [];
                const seenLinks = new Set();
                document.querySelectorAll('a[href]').forEach((a) => {{
                    if (links.length >= 100) return;
                    const href = a.href;
                    if (!href || !/^https?:\/\//i.test(href) || seenLinks.has(href)) return;
                    seenLinks.add(href);
                    const lbl = clean(a.innerText) || a.getAttribute('aria-label') || href;
                    const external = !href.includes(domain);
                    links.push({{ text: lbl.slice(0, 120), url: href, external }});
                }});

                const images = [];
                const seenImgs = new Set();
                document.querySelectorAll('img[src]').forEach((img) => {{
                    if (images.length >= 50) return;
                    const src = img.currentSrc || img.src;
                    if (!src || !/^https?:\/\//i.test(src) || seenImgs.has(src)) return;
                    if ((img.naturalWidth && img.naturalWidth < 48) || (img.naturalHeight && img.naturalHeight < 48)) return;
                    seenImgs.add(src);
                    images.push({{ url: src, alt: clean(img.alt).slice(0, 120), width: img.naturalWidth || 0, height: img.naturalHeight || 0 }});
                }});

                const feeds = [];
                document.querySelectorAll('link[type*="rss"], link[type*="atom"]').forEach((f) => {{
                    if (f.href) feeds.push({{ title: f.title || 'Feed', url: f.href }});
                }});

                send({{
                    source: 'live_dom',
                    url,
                    domain,
                    canonical,
                    title,
                    description: meta['description'] || meta['og:description'] || meta['twitter:description'] || '',
                    og_image: meta['og:image'] || meta['twitter:image'] || '',
                    author: meta['author'] || meta['article:author'] || '',
                    published_at: meta['article:published_time'] || meta['date'] || '',
                    meta,
                    headings,
                    word_count: wordCount,
                    reading_mins: readingMins,
                    excerpt: rawText.slice(0, 4500),
                    json_ld: jsonLd,
                    tables,
                    items,
                    links,
                    images,
                    feeds,
                    selector_used: CUSTOM_SELECTOR
                }}, null);
            }} catch (err) {{
                send(null, String(err));
            }}
        }})();
        "#
    )
}

/// Enriches raw scraped payload (from either Live DOM or Headless Rust scraper) with
/// Rust-computed trending keyword frequencies, metrics/price signals, hashtags, and @handles.
pub fn enrich_scrape_payload(mut payload: Value) -> Value {
    let title = payload
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let desc = payload
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let excerpt = payload
        .get("excerpt")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let items_text: String = payload
        .get("items")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|it| it.get("title").and_then(|t| t.as_str()))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default();

    let combined = format!("{title} {title} {desc} {items_text} {excerpt}");
    let top_keywords = extract_top_keywords(&combined, 18);
    let metrics = extract_metrics(&combined, 24);
    let hashtags = extract_regex_unique(&RE_HASHTAG, &combined, 24);
    let handles = extract_handles(&combined, 20);

    if let Some(obj) = payload.as_object_mut() {
        obj.insert("top_keywords".to_string(), json!(top_keywords));
        obj.insert("metrics".to_string(), json!(metrics));
        obj.insert("hashtags".to_string(), json!(hashtags));
        obj.insert("handles".to_string(), json!(handles));
    }
    payload
}

/// Pure-Rust high-speed headless web scraper (`reqwest` + structured HTML/JSON-LD/Table extractor).
/// Used by Automations (`scrape_url`), Local/Cloud AI, MCP Server, and background trend monitors.
pub async fn scrape_url_headless(
    raw_url: &str,
    custom_selector: Option<&str>,
) -> Result<Value, String> {
    let normalized = normalize_http_url(raw_url)?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(18))
        .redirect(reqwest::redirect::Policy::limited(6))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/136.0.0.0 Safari/537.36")
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let resp = client
        .get(&normalized)
        .header("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8")
        .header("Accept-Language", "en-US,en;q=0.9")
        .send()
        .await
        .map_err(|e| format!("Failed fetching {normalized}: {e}"))?;

    let status = resp.status().as_u16();
    let final_url = resp.url().to_string();
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();

    if status >= 400 {
        return Err(format!("HTTP {status} returned by {final_url}"));
    }

    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Failed reading response body: {e}"))?;
    let capped = &bytes[..bytes.len().min(3 * 1024 * 1024)];
    let body = String::from_utf8_lossy(capped).to_string();

    // If the endpoint returned JSON directly (e.g., Reddit `.json`, APIs, feeds), structure it cleanly!
    if content_type.contains("application/json") || body.trim_start().starts_with('{') || body.trim_start().starts_with('[') {
        if let Ok(parsed_json) = serde_json::from_str::<Value>(&body) {
            let domain = Url::parse(&final_url)
                .ok()
                .and_then(|u| u.host_str().map(|h| h.trim_start_matches("www.").to_string()))
                .unwrap_or_default();
            let preview: String = body.chars().take(4500).collect();
            let payload = json!({
                "source": "rust_headless_json",
                "url": final_url,
                "domain": domain,
                "canonical": final_url,
                "title": format!("JSON Data · {domain}"),
                "description": format!("Structured JSON payload ({} bytes)", bytes.len()),
                "word_count": preview.split_whitespace().count(),
                "reading_mins": 1,
                "excerpt": preview,
                "json_ld": [parsed_json],
                "headings": [],
                "tables": [],
                "items": [],
                "links": [],
                "images": [],
                "feeds": [],
                "selector_used": custom_selector.unwrap_or("")
            });
            return Ok(enrich_scrape_payload(payload));
        }
    }

    Ok(extract_from_html(&final_url, &body, custom_selector))
}

pub fn extract_from_html(url: &str, html: &str, custom_selector: Option<&str>) -> Value {
    let parsed_base = Url::parse(url).ok();
    let domain = parsed_base
        .as_ref()
        .and_then(|u| u.host_str())
        .map(|h| h.trim_start_matches("www.").to_string())
        .unwrap_or_default();

    let title = RE_TITLE
        .captures(html)
        .and_then(|c| c.get(1))
        .map(|m| decode_entities(&clean_ws(m.as_str())))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| domain.clone());

    let mut meta: HashMap<String, String> = HashMap::new();
    for cap in RE_META.captures_iter(html).take(80) {
        if let Some(attrs) = cap.get(1).map(|m| m.as_str()) {
            let key = extract_attr(attrs, "property")
                .or_else(|| extract_attr(attrs, "name"))
                .map(|s| s.to_ascii_lowercase());
            let val = extract_attr(attrs, "content").map(|s| decode_entities(&clean_ws(&s)));
            if let (Some(k), Some(v)) = (key, val) {
                if !v.is_empty() && !meta.contains_key(&k) {
                    let clipped: String = v.chars().take(400).collect();
                    meta.insert(k, clipped);
                }
            }
        }
    }

    let mut json_ld = Vec::new();
    for cap in RE_JSONLD.captures_iter(html).take(8) {
        if let Some(raw) = cap.get(1).map(|m| m.as_str().trim()) {
            if let Ok(v) = serde_json::from_str::<Value>(raw) {
                json_ld.push(v);
            }
        }
    }

    let stripped = RE_SCRIPT_STYLE.replace_all(html, " ");

    let mut headings = Vec::new();
    for cap in RE_HEADING.captures_iter(&stripped).take(40) {
        let lvl = cap.get(1).map(|m| m.as_str().to_ascii_lowercase()).unwrap_or_default();
        let inner = cap.get(2).map(|m| m.as_str()).unwrap_or("");
        let txt = decode_entities(&clean_ws(&RE_TAG.replace_all(inner, " ")));
        if txt.chars().count() >= 2 {
            let clipped: String = txt.chars().take(220).collect();
            headings.push(json!({ "level": lvl, "text": clipped }));
        }
    }

    let mut tables = Vec::new();
    for (t_idx, t_cap) in RE_TABLE.captures_iter(&stripped).take(8).enumerate() {
        let body = t_cap.get(1).map(|m| m.as_str()).unwrap_or("");
        let mut rows: Vec<Vec<String>> = Vec::new();
        for tr_cap in RE_TR.captures_iter(body).take(60) {
            let tr_body = tr_cap.get(1).map(|m| m.as_str()).unwrap_or("");
            let cells: Vec<String> = RE_CELL
                .captures_iter(tr_body)
                .map(|c| {
                    let raw_cell = c.get(2).map(|m| m.as_str()).unwrap_or("");
                    let t = decode_entities(&clean_ws(&RE_TAG.replace_all(raw_cell, " ")));
                    t.chars().take(200).collect::<String>()
                })
                .collect();
            if cells.iter().any(|c| !c.is_empty()) {
                rows.push(cells);
            }
        }
        if rows.len() >= 2 {
            let headers = rows.remove(0);
            tables.push(json!({
                "name": format!("Table {}", t_idx + 1),
                "headers": headers,
                "rows": rows.into_iter().take(50).collect::<Vec<_>>()
            }));
        }
    }

    let mut links = Vec::new();
    let mut seen_links = HashSet::new();
    for cap in RE_LINK.captures_iter(&stripped) {
        if links.len() >= 100 {
            break;
        }
        let raw_href = cap.get(1).map(|m| m.as_str().trim()).unwrap_or("");
        let resolved = resolve_url(parsed_base.as_ref(), raw_href);
        let Some(href) = resolved else { continue };
        if !seen_links.insert(href.clone()) {
            continue;
        }
        let inner = cap.get(2).map(|m| m.as_str()).unwrap_or("");
        let label = decode_entities(&clean_ws(&RE_TAG.replace_all(inner, " ")));
        let text: String = if label.is_empty() {
            href.chars().take(120).collect()
        } else {
            label.chars().take(120).collect()
        };
        let external = !domain.is_empty() && !href.contains(&domain);
        links.push(json!({ "text": text, "url": href, "external": external }));
    }

    let mut images = Vec::new();
    let mut seen_imgs = HashSet::new();
    for cap in RE_IMG.captures_iter(&stripped) {
        if images.len() >= 40 {
            break;
        }
        let raw_src = cap.get(1).map(|m| m.as_str().trim()).unwrap_or("");
        let Some(src) = resolve_url(parsed_base.as_ref(), raw_src) else {
            continue;
        };
        if !seen_imgs.insert(src.clone()) {
            continue;
        }
        let alt = extract_attr(cap.get(0).map(|m| m.as_str()).unwrap_or(""), "alt")
            .map(|s| decode_entities(&clean_ws(&s)))
            .unwrap_or_default();
        images.push(json!({ "url": src, "alt": alt.chars().take(120).collect::<String>(), "width": 0, "height": 0 }));
    }

    // Build structured items from headings + prominent links (gives immediate analytics table even headlessly)
    let mut items = Vec::new();
    let mut seen_item = HashSet::new();
    for l in &links {
        if items.len() >= 40 {
            break;
        }
        let text = l.get("text").and_then(|v| v.as_str()).unwrap_or("");
        let href = l.get("url").and_then(|v| v.as_str()).unwrap_or("");
        if text.chars().count() >= 18 && seen_item.insert(text.to_ascii_lowercase()) {
            let metric = RE_METRIC
                .find(text)
                .map(|m| m.as_str().to_string())
                .unwrap_or_default();
            items.push(json!({
                "title": text,
                "url": href,
                "metric": metric,
                "snippet": text,
                "image": ""
            }));
        }
    }

    let plain_text = decode_entities(&clean_ws(&RE_TAG.replace_all(&stripped, " ")));
    let word_count = plain_text.split_whitespace().count();
    let reading_mins = (word_count / 220).max(1);
    let excerpt: String = plain_text.chars().take(4500).collect();

    let desc = meta
        .get("description")
        .or_else(|| meta.get("og:description"))
        .or_else(|| meta.get("twitter:description"))
        .cloned()
        .unwrap_or_default();
    let og_image = meta
        .get("og:image")
        .or_else(|| meta.get("twitter:image"))
        .cloned()
        .unwrap_or_default();
    let author = meta
        .get("author")
        .or_else(|| meta.get("article:author"))
        .cloned()
        .unwrap_or_default();
    let published_at = meta
        .get("article:published_time")
        .or_else(|| meta.get("date"))
        .cloned()
        .unwrap_or_default();

    let payload = json!({
        "source": "rust_headless",
        "url": url,
        "domain": domain,
        "canonical": url,
        "title": title,
        "description": desc,
        "og_image": og_image,
        "author": author,
        "published_at": published_at,
        "meta": meta,
        "headings": headings,
        "word_count": word_count,
        "reading_mins": reading_mins,
        "excerpt": excerpt,
        "json_ld": json_ld,
        "tables": tables,
        "items": items,
        "links": links,
        "images": images,
        "feeds": [],
        "selector_used": custom_selector.unwrap_or("")
    });

    enrich_scrape_payload(payload)
}

/// Computes a structured trend diff comparing a newly scraped payload against the most recent
/// prior snapshot of the same URL/domain.
pub fn compute_scrape_diff(prev: Option<&ScrapeSnapshot>, next_payload: &Value) -> Value {
    let Some(prev_snap) = prev else {
        return json!({
            "has_previous": false,
            "summary": "First baseline snapshot captured — re-scrape later to track trend changes."
        });
    };
    let prev_payload: Value = serde_json::from_str(&prev_snap.payload_json).unwrap_or(Value::Null);

    let prev_items_set: HashSet<String> = prev_payload
        .get("items")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|it| it.get("title").and_then(|t| t.as_str()))
                .map(|s| s.trim().to_ascii_lowercase())
                .collect()
        })
        .unwrap_or_default();

    let new_items: Vec<String> = next_payload
        .get("items")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|it| it.get("title").and_then(|t| t.as_str()))
                .filter(|t| !prev_items_set.contains(&t.trim().to_ascii_lowercase()))
                .take(12)
                .map(|s| s.to_string())
                .collect()
        })
        .unwrap_or_default();

    let prev_kw: HashMap<String, i64> = prev_payload
        .get("top_keywords")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|k| {
                    Some((
                        k.get("word")?.as_str()?.to_string(),
                        k.get("count")?.as_i64()?,
                    ))
                })
                .collect()
        })
        .unwrap_or_default();

    let mut rising_keywords = Vec::new();
    if let Some(arr) = next_payload.get("top_keywords").and_then(|v| v.as_array()) {
        for k in arr {
            if let (Some(w), Some(c)) = (
                k.get("word").and_then(|v| v.as_str()),
                k.get("count").and_then(|v| v.as_i64()),
            ) {
                let before = prev_kw.get(w).copied().unwrap_or(0);
                if c > before {
                    rising_keywords.push(json!({ "word": w, "before": before, "now": c, "delta": c - before }));
                }
            }
        }
    }
    rising_keywords.truncate(8);

    let next_words = next_payload
        .get("word_count")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let next_items = next_payload
        .get("items")
        .and_then(|v| v.as_array())
        .map(|a| a.len() as i64)
        .unwrap_or(0);

    let word_delta = next_words - prev_snap.word_count;
    let items_delta = next_items - prev_snap.items_count;

    let summary = if !new_items.is_empty() {
        format!(
            "{} new item(s) detected since {} (words {:+}, items {:+})",
            new_items.len(),
            prev_snap.created_at.chars().take(16).collect::<String>(),
            word_delta,
            items_delta
        )
    } else if word_delta != 0 || items_delta != 0 {
        format!("Content shifted (words {word_delta:+}, items {items_delta:+})")
    } else {
        "No structural changes detected since previous snapshot.".to_string()
    };

    json!({
        "has_previous": true,
        "previous_snapshot_id": prev_snap.id,
        "previous_at": prev_snap.created_at,
        "word_delta": word_delta,
        "items_delta": items_delta,
        "new_items": new_items,
        "rising_keywords": rising_keywords,
        "summary": summary
    })
}

pub fn normalize_http_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("URL cannot be empty".to_string());
    }
    let with_scheme = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    let parsed = Url::parse(&with_scheme).map_err(|e| format!("Invalid URL `{trimmed}`: {e}"))?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err(format!("Unsupported URL scheme `{}`", parsed.scheme()));
    }
    Ok(parsed.to_string())
}

fn resolve_url(base: Option<&Url>, href: &str) -> Option<String> {
    if href.is_empty() || href.starts_with('#') || href.starts_with("javascript:") || href.starts_with("mailto:") || href.starts_with("data:") {
        return None;
    }
    let joined = match Url::parse(href) {
        Ok(u) => u,
        Err(_) => base?.join(href).ok()?,
    };
    if joined.scheme() == "http" || joined.scheme() == "https" {
        Some(joined.to_string())
    } else {
        None
    }
}

fn extract_attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let needle_eq = format!("{name}=");
    let pos = lower.find(&needle_eq)?;
    let rest = tag.get(pos + needle_eq.len()..)?.trim_start();
    let quote = rest.chars().next()?;
    if quote == '"' || quote == '\'' {
        let after = rest.get(1..)?;
        let end = after.find(quote)?;
        return Some(after[..end].to_string());
    }
    let end = rest
        .find(|c: char| c.is_whitespace() || c == '>')
        .unwrap_or(rest.len());
    Some(rest[..end].to_string())
}

fn clean_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn decode_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
}

fn extract_top_keywords(text: &str, limit: usize) -> Vec<Value> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for raw in text.to_lowercase().split(|c: char| !c.is_alphanumeric()) {
        if raw.chars().count() < 3 || raw.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if STOPWORDS.contains(raw) {
            continue;
        }
        *counts.entry(raw.to_string()).or_insert(0) += 1;
    }
    let mut ranked: Vec<(String, usize)> = counts.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    ranked
        .into_iter()
        .take(limit)
        .map(|(word, count)| json!({ "word": word, "count": count }))
        .collect()
}

fn extract_metrics(text: &str, limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for m in RE_METRIC.find_iter(text) {
        let s = m.as_str().trim().to_string();
        if s.len() >= 2 && seen.insert(s.to_ascii_lowercase()) {
            out.push(s);
            if out.len() >= limit {
                break;
            }
        }
    }
    out
}

fn extract_regex_unique(re: &Regex, text: &str, limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for m in re.find_iter(text) {
        let s = m.as_str().trim().to_string();
        if seen.insert(s.to_ascii_lowercase()) {
            out.push(s);
            if out.len() >= limit {
                break;
            }
        }
    }
    out
}

fn extract_handles(text: &str, limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for cap in RE_HANDLE.captures_iter(text) {
        if let Some(m) = cap.get(1) {
            let s = m.as_str().trim().to_string();
            if seen.insert(s.to_ascii_lowercase()) {
                out.push(s);
                if out.len() >= limit {
                    break;
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_structured_metadata_tables_jsonld_and_keywords_from_html() {
        let html = r#"
        <html>
          <head>
            <title>AI Video Trends 2026 — Analytics Report</title>
            <meta name="description" content="Top creator trends and viral short-form benchmarks." />
            <script type="application/ld+json">{"@type":"Article","headline":"AI Video Trends"}</script>
          </head>
          <body>
            <h1>AI Video Trends 2026</h1>
            <p>Short-form Rust workflows grew 145% with $29 creator plans and 1.4M views #aivideo @drwn</p>
            <table>
              <tr><th>Platform</th><th>Growth</th></tr>
              <tr><td>TikTok</td><td>+62%</td></tr>
              <tr><td>YouTube Shorts</td><td>+48%</td></tr>
            </table>
            <a href="/report/full-breakdown">Read the full short-form video creator benchmark report</a>
          </body>
        </html>"#;

        let extracted = extract_from_html("https://trends.example.com/2026", html, None);
        assert_eq!(extracted["title"], "AI Video Trends 2026 — Analytics Report");
        assert_eq!(extracted["tables"].as_array().unwrap().len(), 1);
        assert_eq!(extracted["json_ld"].as_array().unwrap().len(), 1);
        assert!(!extracted["top_keywords"].as_array().unwrap().is_empty());
        assert!(extracted["hashtags"].as_array().unwrap().iter().any(|h| h == "#aivideo"));
        assert!(extracted["metrics"].as_array().unwrap().iter().any(|m| m.as_str().unwrap_or("").contains("145%")));
    }

    #[test]
    fn computes_trend_diff_between_snapshots() {
        let prev = ScrapeSnapshot {
            id: "snap-1".into(),
            url: "https://example.com".into(),
            domain: "example.com".into(),
            title: "Trends".into(),
            recipe_name: "".into(),
            word_count: 100,
            links_count: 5,
            images_count: 2,
            tables_count: 0,
            items_count: 1,
            summary_json: "{}".into(),
            payload_json: json!({
                "items": [{ "title": "Old Trend" }],
                "top_keywords": [{ "word": "rust", "count": 2 }]
            })
            .to_string(),
            diff_json: "{}".into(),
            created_at: "2026-12-29T00:00:00Z".into(),
        };
        let next = json!({
            "word_count": 180,
            "items": [{ "title": "Old Trend" }, { "title": "Breakout AI Agent" }],
            "top_keywords": [{ "word": "rust", "count": 5 }]
        });
        let diff = compute_scrape_diff(Some(&prev), &next);
        assert_eq!(diff["has_previous"], true);
        assert_eq!(diff["word_delta"], 80);
        assert_eq!(diff["items_delta"], 1);
        assert_eq!(diff["new_items"].as_array().unwrap()[0], "Breakout AI Agent");
    }
}
