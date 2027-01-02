//! Multi-Source Zero-API-Key B-Roll Video Scraper, Downloader & AI Script Matcher.
//!
//! Concurrently queries 4 keyless public stock/archive video engines (Mixkit, Coverr,
//! Wikimedia Commons MediaWiki Video API, Internet Archive Public Domain Footage) PLUS
//! optional Pexels / Pixabay official APIs (when user supplies a free key in OS Credential Manager)
//! AND direct webpage/URL video scraping!

use crate::db::Database;
use crate::editor::apply_timeline_operations;
use crate::llm::LocalLlmManager;
use crate::mcp::McpManager;
use crate::models::{
    BrollImportResult, BrollSearchResponse, BrollSuggestionSlot, BrollVideoItem,
};
use crate::vault::AssetVault;
use regex::Regex;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::LazyLock;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use uuid::Uuid;

fn resolve_user_downloads_dir() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    let dl = PathBuf::from(home).join("Downloads");
    Some(dl)
}

const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

static RE_MIXKIT_MP4: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"https://assets\.mixkit\.co/videos/(\d+)/\d+-(1080|720|360)\.mp4"#).unwrap()
});
static RE_COVERR_MP4: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"https://cdn\.coverr\.co/videos/([a-zA-Z0-9_-]+)/(1080p|720p|360p|preview)\.mp4"#)
        .unwrap()
});
static RE_GENERIC_VIDEO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"https?://[^\s"'<>\\]+?\.(?:mp4|webm|mov)(?:\?[^\s"'<>\\]*)?"#).unwrap()
});
static RE_OG_VIDEO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)property=["']og:video(?::secure_url)?["'][^>]+content=["']([^"']+)["']"#)
        .unwrap()
});
static RE_MIXKIT_TITLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?s)alt="([^"]{3,110})".{0,450}?assets\.mixkit\.co/videos/(\d+)/"#).unwrap()
});

fn build_http_client(timeout_secs: u64) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(BROWSER_UA)
        .timeout(Duration::from_secs(timeout_secs))
        .redirect(reqwest::redirect::Policy::limited(6))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn slugify_keyword(s: &str) -> String {
    s.trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

fn humanize_slug(slug: &str) -> String {
    slug.replace("coverr-", "")
        .replace("premium-", "")
        .split(['-', '_'])
        .filter(|w| !w.is_empty() && !w.chars().all(|c| c.is_ascii_digit()))
        .map(|w| {
            let mut ch = w.chars();
            match ch.next() {
                Some(first) => format!("{}{}", first.to_ascii_uppercase(), ch.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Concurrently search & scrape B-Roll videos across Mixkit, Coverr, Wikimedia Commons,
/// Internet Archive, optional Pexels/Pixabay APIs, OR a direct pasted URL!
pub async fn search_broll_videos(
    query: &str,
    orientation: Option<&str>,
    source_filter: Option<&str>,
    limit: usize,
) -> Result<BrollSearchResponse, String> {
    let started = Instant::now();
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Err("Enter a B-Roll keyword (e.g. 'city night', 'coding laptop', 'ocean waves') or paste a webpage URL.".to_string());
    }
    let cap = limit.clamp(6, 48);
    let orient_req = orientation
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_else(|| "all".to_string());
    let src_filter = source_filter
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_else(|| "all".to_string());

    let pexels_key = crate::system::load_provider_api_key("pexels_broll")
        .filter(|k| !k.trim().is_empty());
    let pixabay_key = crate::system::load_provider_api_key("pixabay_broll")
        .filter(|k| !k.trim().is_empty());
    let has_pexels_key = pexels_key.is_some();
    let has_pixabay_key = pixabay_key.is_some();

    let client = build_http_client(10)?;

    // Special path: User pasted a direct URL to scrape embedded videos from any webpage!
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        let items = scrape_broll_from_url(&client, trimmed).await?;
        let mut counts = HashMap::new();
        counts.insert("custom_url".to_string(), items.len());
        return Ok(BrollSearchResponse {
            query: trimmed.to_string(),
            items,
            sources_queried: vec!["custom_url".to_string()],
            source_counts: counts,
            elapsed_ms: started.elapsed().as_millis() as u64,
            has_pexels_key,
            has_pixabay_key,
        });
    }

    let want = |name: &str| src_filter == "all" || src_filter == name;

    let f_mixkit = async {
        if want("mixkit") {
            scrape_mixkit(&client, trimmed, 14).await.unwrap_or_default()
        } else {
            Vec::new()
        }
    };
    let f_coverr = async {
        if want("coverr") {
            scrape_coverr(&client, trimmed, 12).await.unwrap_or_default()
        } else {
            Vec::new()
        }
    };
    let f_wiki = async {
        if want("wikimedia") {
            fetch_wikimedia_videos(&client, trimmed, 10)
                .await
                .unwrap_or_default()
        } else {
            Vec::new()
        }
    };
    let f_archive = async {
        if want("archive") {
            fetch_archive_videos(&client, trimmed, 6)
                .await
                .unwrap_or_default()
        } else {
            Vec::new()
        }
    };
    let f_pexels = async {
        if want("pexels") {
            if let Some(ref key) = pexels_key {
                fetch_pexels_videos(&client, key, trimmed, &orient_req, 12)
                    .await
                    .unwrap_or_default()
            } else {
                Vec::new()
            }
        } else {
            Vec::new()
        }
    };
    let f_pixabay = async {
        if want("pixabay") {
            if let Some(ref key) = pixabay_key {
                fetch_pixabay_videos(&client, key, trimmed, 12)
                    .await
                    .unwrap_or_default()
            } else {
                Vec::new()
            }
        } else {
            Vec::new()
        }
    };

    let (mixkit, coverr, wiki, archive, pexels, pixabay) =
        tokio::join!(f_mixkit, f_coverr, f_wiki, f_archive, f_pexels, f_pixabay);

    let mut sources_queried = vec![
        "mixkit".to_string(),
        "coverr".to_string(),
        "wikimedia".to_string(),
        "archive".to_string(),
    ];
    if has_pexels_key {
        sources_queried.push("pexels".to_string());
    }
    if has_pixabay_key {
        sources_queried.push("pixabay".to_string());
    }

    // Interleave results round-robin so the user sees diverse high-quality clips at the top!
    let mut buckets: Vec<Vec<BrollVideoItem>> = vec![pexels, pixabay, mixkit, coverr, wiki, archive];
    let mut merged: Vec<BrollVideoItem> = Vec::new();
    let mut seen_urls: HashSet<String> = HashSet::new();

    for round in 0..16 {
        let mut pushed_any = false;
        for b in &mut buckets {
            if round < b.len() {
                let item = b[round].clone();
                if seen_urls.insert(item.download_url.clone()) {
                    merged.push(item);
                    pushed_any = true;
                }
            }
        }
        if !pushed_any || merged.len() >= cap * 2 {
            break;
        }
    }

    // Orientation filter when requested
    if orient_req == "portrait" || orient_req == "landscape" {
        let filtered: Vec<BrollVideoItem> = merged
            .iter()
            .filter(|i| i.orientation == orient_req)
            .cloned()
            .collect();
        if !filtered.is_empty() {
            merged = filtered;
        }
    }

    merged.truncate(cap);

    let mut source_counts: HashMap<String, usize> = HashMap::new();
    for item in &merged {
        *source_counts.entry(item.source.clone()).or_insert(0) += 1;
    }

    Ok(BrollSearchResponse {
        query: trimmed.to_string(),
        items: merged,
        sources_queried,
        source_counts,
        elapsed_ms: started.elapsed().as_millis() as u64,
        has_pexels_key,
        has_pixabay_key,
    })
}

async fn scrape_mixkit(
    client: &reqwest::Client,
    query: &str,
    limit: usize,
) -> Result<Vec<BrollVideoItem>, String> {
    let slug = slugify_keyword(query);
    if slug.is_empty() {
        return Ok(Vec::new());
    }
    let mut urls_to_try = vec![format!("https://mixkit.co/free-stock-video/{slug}/")];
    if let Some(first_word) = slug.split('-').next() {
        if first_word != slug && first_word.len() >= 3 {
            urls_to_try.push(format!("https://mixkit.co/free-stock-video/{first_word}/"));
        }
    }

    let mut html = String::new();
    for u in urls_to_try {
        if let Ok(resp) = client
            .get(&u)
            .header("Accept", "text/html,application/xhtml+xml")
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(body) = resp.text().await {
                    if RE_MIXKIT_MP4.is_match(&body) {
                        html = body;
                        break;
                    }
                }
            }
        }
    }
    if html.is_empty() {
        return Ok(Vec::new());
    }

    let mut titles_by_id: HashMap<String, String> = HashMap::new();
    for cap in RE_MIXKIT_TITLE.captures_iter(&html) {
        if let (Some(t), Some(id)) = (cap.get(1), cap.get(2)) {
            titles_by_id
                .entry(id.as_str().to_string())
                .or_insert_with(|| t.as_str().trim().to_string());
        }
    }

    let mut seen_ids = HashSet::new();
    let mut out = Vec::new();
    for cap in RE_MIXKIT_MP4.captures_iter(&html) {
        let Some(id_m) = cap.get(1) else {
            continue;
        };
        let vid_id = id_m.as_str().to_string();
        if !seen_ids.insert(vid_id.clone()) {
            continue;
        }
        let title = titles_by_id
            .get(&vid_id)
            .cloned()
            .unwrap_or_else(|| format!("{} B-Roll #{vid_id}", humanize_slug(query)));
        out.push(BrollVideoItem {
            id: format!("mixkit-{vid_id}"),
            title,
            source: "mixkit".to_string(),
            preview_url: format!("https://assets.mixkit.co/videos/{vid_id}/{vid_id}-360.mp4"),
            download_url: format!("https://assets.mixkit.co/videos/{vid_id}/{vid_id}-1080.mp4"),
            thumbnail_url: Some(format!(
                "https://assets.mixkit.co/videos/{vid_id}/{vid_id}-thumb-1080-0.jpg"
            )),
            page_url: Some(format!("https://mixkit.co/free-stock-video/{slug}/")),
            duration_secs: None,
            width: Some(1920),
            height: Some(1080),
            orientation: "landscape".to_string(),
            license: "Mixkit Royalty-Free".to_string(),
            author: "Mixkit".to_string(),
            tags: query
                .split_whitespace()
                .map(|w| w.to_ascii_lowercase())
                .collect(),
        });
        if out.len() >= limit {
            break;
        }
    }
    Ok(out)
}

async fn scrape_coverr(
    client: &reqwest::Client,
    query: &str,
    limit: usize,
) -> Result<Vec<BrollVideoItem>, String> {
    let url = format!("https://coverr.co/s?q={}", url_encode(query));
    let resp = client
        .get(&url)
        .header("Accept", "text/html,application/xhtml+xml")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Ok(Vec::new());
    }
    let html = resp.text().await.unwrap_or_default();
    let mut seen_slugs = HashSet::new();
    let mut out = Vec::new();
    for cap in RE_COVERR_MP4.captures_iter(&html) {
        let Some(slug_m) = cap.get(1) else {
            continue;
        };
        let slug = slug_m.as_str();
        let low = slug.to_ascii_lowercase();
        if low.contains("watermarked") || low.contains("temp-") || low.contains("premium-") {
            continue;
        }
        if !seen_slugs.insert(slug.to_string()) {
            continue;
        }
        let title = humanize_slug(slug);
        let display_title = if title.is_empty() {
            format!("{} Clip", humanize_slug(query))
        } else {
            title
        };
        out.push(BrollVideoItem {
            id: format!("coverr-{slug}"),
            title: display_title,
            source: "coverr".to_string(),
            preview_url: format!("https://cdn.coverr.co/videos/{slug}/360p.mp4"),
            download_url: format!("https://cdn.coverr.co/videos/{slug}/1080p.mp4"),
            thumbnail_url: Some(format!("https://cdn.coverr.co/videos/{slug}/thumbnail.jpg")),
            page_url: Some(format!("https://coverr.co/videos/{slug}")),
            duration_secs: None,
            width: Some(1920),
            height: Some(1080),
            orientation: "landscape".to_string(),
            license: "Coverr Free License".to_string(),
            author: "Coverr".to_string(),
            tags: query
                .split_whitespace()
                .map(|w| w.to_ascii_lowercase())
                .collect(),
        });
        if out.len() >= limit {
            break;
        }
    }
    Ok(out)
}

async fn fetch_wikimedia_videos(
    client: &reqwest::Client,
    query: &str,
    limit: usize,
) -> Result<Vec<BrollVideoItem>, String> {
    let url = format!(
        "https://commons.wikimedia.org/w/api.php?action=query&generator=search&gsrnamespace=6&gsrsearch=filetype:video%20{}&gsrlimit={}&prop=videoinfo&viprop=url|size|mime|thumburl|extmetadata&viurlwidth=480&format=json",
        url_encode(query),
        limit.min(15)
    );
    let resp = client
        .get(&url)
        .header("User-Agent", "PulseDesktopNLE/4.1 (https://github.com/DRWN-DEV/pulse)")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Ok(Vec::new());
    }
    let val: Value = resp.json().await.map_err(|e| e.to_string())?;
    let Some(pages) = val.pointer("/query/pages").and_then(|v| v.as_object()) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for (page_id, page) in pages {
        let Some(vi) = page.pointer("/videoinfo/0") else {
            continue;
        };
        let Some(video_url) = vi.get("url").and_then(|v| v.as_str()) else {
            continue;
        };
        let mime = vi.get("mime").and_then(|v| v.as_str()).unwrap_or("");
        if !mime.contains("video/") && !video_url.contains(".webm") && !video_url.contains(".mp4") {
            continue;
        }
        let raw_title = page
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("Wikimedia Clip")
            .trim_start_matches("File:")
            .replace('_', " ");
        let clean_title = raw_title
            .trim_end_matches(".webm")
            .trim_end_matches(".mp4")
            .trim_end_matches(".ogv")
            .to_string();
        let w = vi.get("width").and_then(|v| v.as_i64()).map(|n| n as i32);
        let h = vi.get("height").and_then(|v| v.as_i64()).map(|n| n as i32);
        let dur = vi.get("duration").and_then(|v| v.as_f64());
        let orientation = match (w, h) {
            (Some(ww), Some(hh)) if hh > ww => "portrait",
            (Some(ww), Some(hh)) if (ww - hh).abs() < 40 => "square",
            _ => "landscape",
        };
        let thumb = vi.get("thumburl").and_then(|v| v.as_str()).map(str::to_string);
        let license = vi
            .pointer("/extmetadata/LicenseShortName/value")
            .and_then(|v| v.as_str())
            .unwrap_or("CC / Public Domain")
            .to_string();
        out.push(BrollVideoItem {
            id: format!("wiki-{page_id}"),
            title: clean_title,
            source: "wikimedia".to_string(),
            preview_url: video_url.to_string(),
            download_url: video_url.to_string(),
            thumbnail_url: thumb,
            page_url: Some(format!("https://commons.wikimedia.org/?curid={page_id}")),
            duration_secs: dur,
            width: w,
            height: h,
            orientation: orientation.to_string(),
            license,
            author: "Wikimedia Commons".to_string(),
            tags: query
                .split_whitespace()
                .map(|w| w.to_ascii_lowercase())
                .collect(),
        });
    }
    Ok(out)
}

async fn fetch_archive_videos(
    client: &reqwest::Client,
    query: &str,
    limit: usize,
) -> Result<Vec<BrollVideoItem>, String> {
    let q_encoded = url_encode(&format!("mediatype:movies AND ({query})"));
    let search_url = format!(
        "https://archive.org/advancedsearch.php?q={q_encoded}&fl[]=identifier&fl[]=title&fl[]=creator&sort[]=downloads+desc&rows={}&output=json",
        limit.min(8)
    );
    let resp = client.get(&search_url).send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Ok(Vec::new());
    }
    let val: Value = resp.json().await.map_err(|e| e.to_string())?;
    let Some(docs) = val.pointer("/response/docs").and_then(|v| v.as_array()) else {
        return Ok(Vec::new());
    };

    let mut futs = Vec::new();
    for doc in docs.iter().take(limit.min(6)) {
        let Some(ident) = doc.get("identifier").and_then(|v| v.as_str()) else {
            continue;
        };
        let title = doc
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or(ident)
            .to_string();
        let author = doc
            .get("creator")
            .and_then(|v| v.as_str())
            .unwrap_or("Internet Archive")
            .to_string();
        let ident_s = ident.to_string();
        let c = client.clone();
        let q_tags: Vec<String> = query
            .split_whitespace()
            .map(|w| w.to_ascii_lowercase())
            .collect();
        futs.push(async move {
            let meta_url = format!("https://archive.org/metadata/{ident_s}/files");
            let r = c.get(&meta_url).send().await.ok()?;
            let mval: Value = r.json().await.ok()?;
            let files = mval.get("result").and_then(|v| v.as_array())?;
            let mp4 = files.iter().find(|f| {
                let name = f.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let fmt = f.get("format").and_then(|v| v.as_str()).unwrap_or("");
                let size_mb = f
                    .get("size")
                    .and_then(|v| v.as_str())
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(0)
                    / 1_048_576;
                name.ends_with(".mp4")
                    && (fmt.contains("MPEG4") || fmt.contains("h.264") || fmt.contains("MP4"))
                    && size_mb < 180
            })?;
            let fname = mp4.get("name")?.as_str()?;
            let dl_url = format!(
                "https://archive.org/download/{}/{}",
                ident_s,
                url_encode(fname)
            );
            let dur = mp4
                .get("length")
                .and_then(|v| v.as_str())
                .and_then(|s| s.parse::<f64>().ok());
            Some(BrollVideoItem {
                id: format!("archive-{ident_s}"),
                title,
                source: "archive".to_string(),
                preview_url: dl_url.clone(),
                download_url: dl_url,
                thumbnail_url: Some(format!("https://archive.org/services/img/{ident_s}")),
                page_url: Some(format!("https://archive.org/details/{ident_s}")),
                duration_secs: dur,
                width: mp4
                    .get("width")
                    .and_then(|v| v.as_str())
                    .and_then(|s| s.parse::<i32>().ok()),
                height: mp4
                    .get("height")
                    .and_then(|v| v.as_str())
                    .and_then(|s| s.parse::<i32>().ok()),
                orientation: "landscape".to_string(),
                license: "Public Domain / Archive".to_string(),
                author,
                tags: q_tags,
            })
        });
    }

    let results = futures_util::future::join_all(futs).await;
    Ok(results.into_iter().flatten().collect())
}

async fn fetch_pexels_videos(
    client: &reqwest::Client,
    api_key: &str,
    query: &str,
    orientation: &str,
    limit: usize,
) -> Result<Vec<BrollVideoItem>, String> {
    let mut url = format!(
        "https://api.pexels.com/videos/search?query={}&per_page={}",
        url_encode(query),
        limit.min(20)
    );
    if orientation == "portrait" || orientation == "landscape" {
        url.push_str(&format!("&orientation={orientation}"));
    }
    let resp = client
        .get(&url)
        .header("Authorization", api_key.trim())
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Ok(Vec::new());
    }
    let val: Value = resp.json().await.map_err(|e| e.to_string())?;
    let Some(videos) = val.get("videos").and_then(|v| v.as_array()) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for v in videos {
        let Some(files) = v.get("video_files").and_then(|f| f.as_array()) else {
            continue;
        };
        let hd = files
            .iter()
            .filter(|f| f.get("file_type").and_then(|t| t.as_str()) == Some("video/mp4"))
            .max_by_key(|f| {
                let w = f.get("width").and_then(|x| x.as_i64()).unwrap_or(0);
                if w <= 1920 { w } else { 1900 }
            });
        let sd = files
            .iter()
            .filter(|f| f.get("file_type").and_then(|t| t.as_str()) == Some("video/mp4"))
            .min_by_key(|f| f.get("width").and_then(|x| x.as_i64()).unwrap_or(9999));
        let Some(dl_url) = hd.and_then(|f| f.get("link").and_then(|s| s.as_str())) else {
            continue;
        };
        let prev_url = sd
            .and_then(|f| f.get("link").and_then(|s| s.as_str()))
            .unwrap_or(dl_url);
        let id = v.get("id").and_then(|x| x.as_u64()).unwrap_or(0);
        let w = v.get("width").and_then(|x| x.as_i64()).map(|n| n as i32);
        let h = v.get("height").and_then(|x| x.as_i64()).map(|n| n as i32);
        let orient = match (w, h) {
            (Some(ww), Some(hh)) if hh > ww => "portrait",
            (Some(ww), Some(hh)) if (ww - hh).abs() < 40 => "square",
            _ => "landscape",
        };
        let author = v
            .pointer("/user/name")
            .and_then(|x| x.as_str())
            .unwrap_or("Pexels Creator")
            .to_string();
        let page = v.get("url").and_then(|x| x.as_str()).map(str::to_string);
        let slug_title = page
            .as_deref()
            .and_then(|u| u.trim_end_matches('/').rsplit('/').next())
            .map(humanize_slug)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("{} #{id}", humanize_slug(query)));
        out.push(BrollVideoItem {
            id: format!("pexels-{id}"),
            title: slug_title,
            source: "pexels".to_string(),
            preview_url: prev_url.to_string(),
            download_url: dl_url.to_string(),
            thumbnail_url: v.get("image").and_then(|x| x.as_str()).map(str::to_string),
            page_url: page,
            duration_secs: v.get("duration").and_then(|x| x.as_f64()),
            width: w,
            height: h,
            orientation: orient.to_string(),
            license: "Pexels Free License".to_string(),
            author,
            tags: query
                .split_whitespace()
                .map(|w| w.to_ascii_lowercase())
                .collect(),
        });
    }
    Ok(out)
}

async fn fetch_pixabay_videos(
    client: &reqwest::Client,
    api_key: &str,
    query: &str,
    limit: usize,
) -> Result<Vec<BrollVideoItem>, String> {
    let url = format!(
        "https://pixabay.com/api/videos/?key={}&q={}&per_page={}",
        url_encode(api_key.trim()),
        url_encode(query),
        limit.min(20)
    );
    let resp = client.get(&url).send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Ok(Vec::new());
    }
    let val: Value = resp.json().await.map_err(|e| e.to_string())?;
    let Some(hits) = val.get("hits").and_then(|v| v.as_array()) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for h in hits {
        let dl = h
            .pointer("/videos/large/url")
            .or_else(|| h.pointer("/videos/medium/url"))
            .and_then(|x| x.as_str())
            .filter(|s| !s.is_empty());
        let Some(dl_url) = dl else { continue };
        let prev = h
            .pointer("/videos/tiny/url")
            .or_else(|| h.pointer("/videos/small/url"))
            .and_then(|x| x.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(dl_url);
        let id = h.get("id").and_then(|x| x.as_u64()).unwrap_or(0);
        let tags_str = h.get("tags").and_then(|x| x.as_str()).unwrap_or("");
        let title = if tags_str.is_empty() {
            format!("{} #{id}", humanize_slug(query))
        } else {
            tags_str
                .split(',')
                .take(3)
                .map(|s| s.trim())
                .collect::<Vec<_>>()
                .join(" · ")
        };
        let thumb = h
            .pointer("/videos/medium/thumbnail")
            .or_else(|| h.pointer("/videos/tiny/thumbnail"))
            .and_then(|x| x.as_str())
            .map(str::to_string);
        let w = h
            .pointer("/videos/large/width")
            .and_then(|x| x.as_i64())
            .map(|n| n as i32);
        let ht = h
            .pointer("/videos/large/height")
            .and_then(|x| x.as_i64())
            .map(|n| n as i32);
        let orient = match (w, ht) {
            (Some(ww), Some(hh)) if hh > ww => "portrait",
            _ => "landscape",
        };
        out.push(BrollVideoItem {
            id: format!("pixabay-{id}"),
            title,
            source: "pixabay".to_string(),
            preview_url: prev.to_string(),
            download_url: dl_url.to_string(),
            thumbnail_url: thumb,
            page_url: h.get("pageURL").and_then(|x| x.as_str()).map(str::to_string),
            duration_secs: h.get("duration").and_then(|x| x.as_f64()),
            width: w,
            height: ht,
            orientation: orient.to_string(),
            license: "Pixabay Content License".to_string(),
            author: h
                .get("user")
                .and_then(|x| x.as_str())
                .unwrap_or("Pixabay")
                .to_string(),
            tags: tags_str
                .split(',')
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty())
                .collect(),
        });
    }
    Ok(out)
}

/// Scrape direct `.mp4` / `.webm` / `og:video` links from ANY pasted webpage URL!
async fn scrape_broll_from_url(
    client: &reqwest::Client,
    url: &str,
) -> Result<Vec<BrollVideoItem>, String> {
    let low = url.to_ascii_lowercase();
    if low.ends_with(".mp4") || low.ends_with(".webm") || low.ends_with(".mov") {
        let fname = url
            .rsplit('/')
            .next()
            .unwrap_or("Direct Video")
            .split('?')
            .next()
            .unwrap_or("Direct Video");
        return Ok(vec![BrollVideoItem {
            id: format!("url-{}", &Uuid::new_v4().to_string()[..8]),
            title: humanize_slug(fname.trim_end_matches(".mp4").trim_end_matches(".webm")),
            source: "custom_url".to_string(),
            preview_url: url.to_string(),
            download_url: url.to_string(),
            thumbnail_url: None,
            page_url: Some(url.to_string()),
            duration_secs: None,
            width: None,
            height: None,
            orientation: "landscape".to_string(),
            license: "Direct URL".to_string(),
            author: "Web Source".to_string(),
            tags: vec!["url".to_string()],
        }]);
    }

    let resp = client.get(url).send().await.map_err(|e| format!("Failed fetching URL: {e}"))?;
    let html = resp.text().await.map_err(|e| e.to_string())?;
    let mut seen = HashSet::new();
    let mut out = Vec::new();

    for cap in RE_OG_VIDEO.captures_iter(&html) {
        if let Some(m) = cap.get(1) {
            let vurl = m.as_str().replace("&amp;", "&");
            if seen.insert(vurl.clone()) {
                out.push(BrollVideoItem {
                    id: format!("url-{}", &Uuid::new_v4().to_string()[..8]),
                    title: format!("Page Video #{}", out.len() + 1),
                    source: "custom_url".to_string(),
                    preview_url: vurl.clone(),
                    download_url: vurl,
                    thumbnail_url: None,
                    page_url: Some(url.to_string()),
                    duration_secs: None,
                    width: None,
                    height: None,
                    orientation: "landscape".to_string(),
                    license: "Scraped Page Video".to_string(),
                    author: "Web Source".to_string(),
                    tags: vec!["scraped".to_string()],
                });
            }
        }
    }

    for m in RE_GENERIC_VIDEO.find_iter(&html) {
        let vurl = m.as_str().replace("\\u002F", "/").replace("\\/", "/");
        if vurl.contains("watermarked") || vurl.contains("temp-") {
            continue;
        }
        if seen.insert(vurl.clone()) {
            let slug_name = vurl
                .rsplit('/')
                .next()
                .unwrap_or("clip")
                .split('?')
                .next()
                .unwrap_or("clip");
            let label = humanize_slug(
                slug_name
                    .trim_end_matches(".mp4")
                    .trim_end_matches(".webm")
                    .trim_end_matches(".mov"),
            );
            out.push(BrollVideoItem {
                id: format!("url-{}", &Uuid::new_v4().to_string()[..8]),
                title: if label.is_empty() {
                    format!("Scraped Video #{}", out.len() + 1)
                } else {
                    label
                },
                source: "custom_url".to_string(),
                preview_url: vurl.clone(),
                download_url: vurl,
                thumbnail_url: None,
                page_url: Some(url.to_string()),
                duration_secs: None,
                width: None,
                height: None,
                orientation: "landscape".to_string(),
                license: "Scraped Page Video".to_string(),
                author: "Web Source".to_string(),
                tags: vec!["scraped".to_string()],
            });
            if out.len() >= 18 {
                break;
            }
        }
    }
    Ok(out)
}

/// Download any B-Roll video cleanly to Pulse's local Vault (and optionally to `Downloads/Pulse B-Roll/`),
/// AND optionally drop it straight onto the active Video Editor timeline (`V2 · B-Roll` or `V1`)!
#[allow(clippy::too_many_arguments)]
pub async fn download_and_import_broll(
    db: &Database,
    vault: &AssetVault,
    app: Option<&AppHandle>,
    download_url: &str,
    fallback_preview_url: Option<&str>,
    title: &str,
    save_to_downloads: bool,
    add_to_project_id: Option<&str>,
    track: i32,
    at_sec: Option<f64>,
) -> Result<BrollImportResult, String> {
    let client = build_http_client(90)?;
    let mut urls_to_try = vec![download_url.trim().to_string()];
    if let Some(fb) = fallback_preview_url.map(str::trim).filter(|s| !s.is_empty()) {
        if fb != download_url.trim() {
            urls_to_try.push(fb.to_string());
        }
    }

    let mut bytes_opt: Option<(Vec<u8>, String)> = None;
    let mut last_err = String::new();
    for candidate in &urls_to_try {
        match client
            .get(candidate)
            .header("Accept", "video/mp4,video/webm,video/*;q=0.9,*/*;q=0.5")
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => {
                if let Some(len) = resp.content_length() {
                    if len > 260 * 1024 * 1024 {
                        last_err = "Video exceeds 260 MB download safety cap.".to_string();
                        continue;
                    }
                }
                match resp.bytes().await {
                    Ok(b) if b.len() > 4096 => {
                        let ext = if candidate.to_ascii_lowercase().contains(".webm") {
                            "webm"
                        } else if candidate.to_ascii_lowercase().contains(".mov") {
                            "mov"
                        } else {
                            "mp4"
                        };
                        bytes_opt = Some((b.to_vec(), ext.to_string()));
                        break;
                    }
                    Ok(_) => last_err = "Downloaded clip was unexpectedly empty.".to_string(),
                    Err(e) => last_err = format!("Stream read failed: {e}"),
                }
            }
            Ok(resp) => last_err = format!("Remote host returned HTTP {}", resp.status()),
            Err(e) => last_err = format!("Network error: {e}"),
        }
    }

    let (bytes, ext) = bytes_opt.ok_or_else(|| {
        format!("Could not download B-Roll video ({last_err}). Try another clip from the feed.")
    })?;

    let safe_stem: String = title
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == ' ' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim()
        .chars()
        .take(56)
        .collect();
    let stem = if safe_stem.is_empty() {
        format!("broll_{}", &Uuid::new_v4().to_string()[..6])
    } else {
        safe_stem
    };
    let filename = format!("{stem}.{ext}");

    let broll_cache_dir = vault
        .root
        .parent()
        .unwrap_or(&vault.root)
        .join("broll_cache");
    std::fs::create_dir_all(&broll_cache_dir).map_err(|e| e.to_string())?;
    let temp_path = broll_cache_dir.join(format!("{}_{}", &Uuid::new_v4().to_string()[..6], filename));
    std::fs::write(&temp_path, &bytes).map_err(|e| format!("Failed saving video file: {e}"))?;

    let downloads_path = if save_to_downloads {
        let dl_dir = resolve_user_downloads_dir()
            .unwrap_or_else(|| broll_cache_dir.clone())
            .join("Pulse B-Roll");
        let _ = std::fs::create_dir_all(&dl_dir);
        let target = dl_dir.join(&filename);
        if std::fs::copy(&temp_path, &target).is_ok() {
            Some(target.to_string_lossy().to_string())
        } else {
            None
        }
    } else {
        None
    };

    let asset = vault.ingest_local_file(db, &temp_path.to_string_lossy())?;
    let _ = std::fs::remove_file(&temp_path);
    let preview_url = format!("http://127.0.0.1:41937/vault/blob/{}", asset.hash);

    let mut updated_proj = None;
    let mut added_clip_id = None;
    if let Some(pid) = add_to_project_id.filter(|s| !s.trim().is_empty()) {
        let mut op = json!({
            "op": "add_clip",
            "path_or_hash": asset.hash,
            "label": title,
            "track": track.clamp(0, 2),
        });
        if let Some(t) = at_sec {
            op["start_sec"] = json!(t.max(0.0));
        }
        let (proj, _, _) = apply_timeline_operations(db, Some(vault), pid, &[op])?;
        added_clip_id = proj.timeline.clips.last().map(|c| c.id.clone());
        updated_proj = Some(proj);
        if let Some(app_h) = app {
            let _ = app_h.emit("pulse://editor-updated", json!({ "project_id": pid }));
            let _ = app_h.emit(
                "pulse://external-data-mutated",
                json!({ "source": "editor_broll_import" }),
            );
        }
    }

    Ok(BrollImportResult {
        title: title.to_string(),
        asset_hash: asset.hash,
        vault_path: asset.file_path,
        downloads_path,
        preview_url,
        project: updated_proj,
        clip_id: added_clip_id,
    })
}

/// AI Auto-B-Roll Script Matcher: inspects the project's Whisper transcript, kinetic captions,
/// and title to suggest exact timestamped B-Roll search terms for Track V2!
pub async fn suggest_broll_for_project(
    db: &Database,
    mcp: Option<&McpManager>,
    llm: &LocalLlmManager,
    project_id: &str,
) -> Result<Vec<BrollSuggestionSlot>, String> {
    let proj = db
        .get_video_edit_project(project_id)?
        .ok_or_else(|| format!("Project '{project_id}' not found."))?;

    // Gather timestamped narrative cues from Whisper transcript segments & text captions
    let mut cues: Vec<(f64, f64, String)> = Vec::new();
    for clip in &proj.timeline.clips {
        for seg in &clip.transcript_segments {
            if !seg.text.trim().is_empty() {
                cues.push((
                    clip.start_sec + seg.start_secs,
                    (seg.end_secs - seg.start_secs).max(2.0),
                    seg.text.trim().to_string(),
                ));
            }
        }
    }
    if cues.is_empty() {
        for txt in &proj.timeline.text_elements {
            if !txt.text.trim().is_empty() {
                cues.push((txt.start_sec, txt.duration_sec.max(2.5), txt.text.trim().to_string()));
            }
        }
    }

    // Try Local GPU / Cloud AI for creative cinematographer-grade B-Roll search queries
    if let Some(mcp_mgr) = mcp {
        let context_lines: String = if cues.is_empty() {
            format!("Project Title: {}\nDescription: {}", proj.name, proj.description)
        } else {
            cues.iter()
                .take(16)
                .map(|(t, d, s)| format!("[{:.1}s, {:.1}s] {}", t, d, s))
                .collect::<Vec<_>>()
                .join("\n")
        };
        let sys = "You are a film editor & B-Roll director. Given timestamped script/caption lines, suggest 4-6 vivid visual stock B-Roll search queries (2-3 concrete visual words each, e.g. 'neon city rain', 'typing laptop night', 'ocean drone shot'). Return ONLY JSON array: [{\"time_sec\": 0.0, \"duration_sec\": 3.0, \"context_line\": \"...\", \"search_query\": \"...\", \"reason\": \"...\"}].";
        let pref = if llm.active_endpoint_and_model().is_some() {
            Some("local")
        } else {
            Some("auto")
        };
        if let Ok((raw, _)) = crate::mcp::ai::run_intelligence_prompt(
            db,
            mcp_mgr,
            llm,
            sys,
            &context_lines,
            pref,
            None,
            40,
        )
        .await
        {
            if let Some(arr_start) = raw.find('[') {
                if let Some(arr_end) = raw.rfind(']') {
                    if let Ok(parsed) = serde_json::from_str::<Vec<BrollSuggestionSlot>>(
                        &raw[arr_start..=arr_end],
                    ) {
                        if !parsed.is_empty() {
                            return Ok(parsed.into_iter().take(8).collect());
                        }
                    }
                }
            }
        }
    }

    // Deterministic zero-latency fallback using narrative cue keywords
    let stopwords: HashSet<&str> = [
        "the", "and", "for", "with", "that", "this", "from", "have", "your", "about", "into",
        "just", "what", "when", "where", "how", "why", "will", "you", "are", "was", "were",
        "make", "here", "there", "watch", "stop", "scrolling", "wait", "part", "clip",
    ]
    .into_iter()
    .collect();

    if !cues.is_empty() {
        let mut slots = Vec::new();
        for (t, dur, line) in cues.into_iter().take(6) {
            let kws: Vec<String> = line
                .split(|c: char| !c.is_alphanumeric())
                .map(|w| w.to_ascii_lowercase())
                .filter(|w| w.len() >= 3 && !stopwords.contains(w.as_str()))
                .take(2)
                .collect();
            let q = if kws.is_empty() {
                "cinematic abstract background".to_string()
            } else {
                kws.join(" ")
            };
            slots.push(BrollSuggestionSlot {
                time_sec: (t * 10.0).round() / 10.0,
                duration_sec: dur.clamp(2.0, 5.0),
                context_line: line,
                search_query: q,
                reason: "Visual cut matched to spoken/caption beat".to_string(),
            });
        }
        return Ok(slots);
    }

    // Brand-new project starter cinematic B-Roll prompts
    let base_kw = proj
        .name
        .split(|c: char| !c.is_alphanumeric())
        .find(|w| w.len() >= 3 && !stopwords.contains(&w.to_ascii_lowercase().as_str()))
        .unwrap_or("cinematic");
    Ok(vec![
        BrollSuggestionSlot {
            time_sec: 0.0,
            duration_sec: 3.0,
            context_line: "Opening Hook Visual".to_string(),
            search_query: format!("{base_kw} dramatic"),
            reason: "Pattern-interrupt opening shot".to_string(),
        },
        BrollSuggestionSlot {
            time_sec: 3.0,
            duration_sec: 3.5,
            context_line: "Establishing Cutaway".to_string(),
            search_query: "city night aerial".to_string(),
            reason: "High-retention atmospheric cutaway".to_string(),
        },
        BrollSuggestionSlot {
            time_sec: 6.5,
            duration_sec: 3.5,
            context_line: "Detail / Action Insert".to_string(),
            search_query: "typing laptop workspace".to_string(),
            reason: "Tactile close-up visual anchor".to_string(),
        },
        BrollSuggestionSlot {
            time_sec: 10.0,
            duration_sec: 3.0,
            context_line: "Closing Payoff".to_string(),
            search_query: "abstract technology light".to_string(),
            reason: "Clean futuristic CTA backdrop".to_string(),
        },
    ])
}

pub fn save_broll_api_key(provider: &str, api_key: &str) -> Result<(), String> {
    let key_name = match provider.trim().to_ascii_lowercase().as_str() {
        "pexels" => "pexels_broll",
        "pixabay" => "pixabay_broll",
        other => return Err(format!("Unsupported B-Roll API provider: {other}")),
    };
    crate::system::save_provider_api_key(key_name, api_key.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mixkit_and_coverr_urls_and_slugs_cleanly() {
        assert_eq!(slugify_keyword("Cyberpunk City Night!!"), "cyberpunk-city-night");
        assert_eq!(
            humanize_slug("coverr-close-up-of-a-young-man-7838"),
            "Close Up Of A Young Man"
        );
        let sample_mixkit = r#"<img alt="Neon Tokyo Street Rain" src="x"><source src="https://assets.mixkit.co/videos/49845/49845-1080.mp4">"#;
        let caps = RE_MIXKIT_MP4.captures(sample_mixkit).unwrap();
        assert_eq!(&caps[1], "49845");
        let tcaps = RE_MIXKIT_TITLE.captures(sample_mixkit).unwrap();
        assert_eq!(&tcaps[1], "Neon Tokyo Street Rain");

        let sample_coverr = r#"https://cdn.coverr.co/videos/coverr-ocean-waves-crash-1234/360p.mp4"#;
        let ccaps = RE_COVERR_MP4.captures(sample_coverr).unwrap();
        assert_eq!(&ccaps[1], "coverr-ocean-waves-crash-1234");
    }

    #[test]
    fn broll_downloads_dir_resolves_safely() {
        let p: PathBuf = resolve_user_downloads_dir().unwrap_or_else(std::env::temp_dir);
        assert!(!p.as_os_str().is_empty());
    }
}
