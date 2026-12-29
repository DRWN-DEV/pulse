use crate::db::Database;
use crate::models::{AssetRecord, BackupInfo};
use chrono::Utc;
use image::ImageFormat;
use sha2::{Digest, Sha256};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter};

const KEYRING_SERVICE: &str = "com.pulse.command";

#[derive(Clone)]
pub struct AssetVault {
    pub root: PathBuf,
    pub blobs_dir: PathBuf,
    pub thumbs_dir: PathBuf,
    pub backups_dir: PathBuf,
    pub exports_dir: PathBuf,
}

impl AssetVault {
    pub fn init(app_data_dir: &Path) -> Result<Self, String> {
        let root = app_data_dir.join("vault");
        let blobs_dir = root.join("blobs");
        let thumbs_dir = root.join("thumbs");
        let backups_dir = app_data_dir.join("backups");
        let exports_dir = app_data_dir.join("exports");

        for d in [&root, &blobs_dir, &thumbs_dir, &backups_dir, &exports_dir] {
            std::fs::create_dir_all(d)
                .map_err(|e| format!("Failed creating vault directory {}: {e}", d.display()))?;
        }

        Ok(Self {
            root,
            blobs_dir,
            thumbs_dir,
            backups_dir,
            exports_dir,
        })
    }

    /// Deduplicated SHA-256 content-addressed media ingest + async thumbnail generation.
    pub fn ingest_bytes(
        &self,
        db: &Database,
        bytes: &[u8],
        file_name: &str,
        mime_hint: Option<&str>,
    ) -> Result<AssetRecord, String> {
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        let hash = hex::encode(hasher.finalize());

        // Deduplication fast path: if blob already exists in DB & disk, return immediately!
        if let Some(existing) = db.get_asset(&hash)? {
            if Path::new(&existing.file_path).exists() {
                return Ok(existing);
            }
        }

        let ext = guess_extension(file_name, mime_hint);
        let mime = mime_hint
            .filter(|m| !m.trim().is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| mime_for_ext(&ext).to_string());
        let media_kind = if mime.starts_with("image/") {
            "image"
        } else if mime.starts_with("video/") {
            "video"
        } else if mime.starts_with("audio/") {
            "audio"
        } else {
            "file"
        };

        let blob_path = self.blobs_dir.join(format!("{hash}.{ext}"));
        if !blob_path.exists() {
            std::fs::write(&blob_path, bytes)
                .map_err(|e| format!("Failed writing vault blob: {e}"))?;
        }

        let (mut width, mut height): (Option<i64>, Option<i64>) = (None, None);
        if media_kind == "image" {
            if let Ok(reader) = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format() {
                if let Ok((w, h)) = reader.into_dimensions() {
                    width = Some(w as i64);
                    height = Some(h as i64);
                }
            }
        }

        let record = db.upsert_asset(
            &hash,
            file_name,
            &mime,
            media_kind,
            bytes.len() as i64,
            width,
            height,
            None,
            &blob_path.display().to_string(),
            None,
        )?;

        // Background thumbnail generation for images so massive boards stay instant
        if media_kind == "image" {
            let db_bg = db.clone();
            let thumbs_dir = self.thumbs_dir.clone();
            let hash_bg = hash.clone();
            let raw_bytes = bytes.to_vec();
            std::thread::spawn(move || {
                if let Ok(img) = image::load_from_memory(&raw_bytes) {
                    let thumb = img.thumbnail(480, 480);
                    let thumb_path = thumbs_dir.join(format!("{hash_bg}.jpg"));
                    if thumb.to_rgb8().save_with_format(&thumb_path, ImageFormat::Jpeg).is_ok() {
                        let _ = db_bg.update_asset_thumb(&hash_bg, &thumb_path.display().to_string());
                    }
                }
            });
        }

        Ok(record)
    }

    /// Zero-RAM-spike streaming ingest from a local disk file (64KB chunked SHA-256 + copy).
    pub fn ingest_local_file(&self, db: &Database, path_str: &str) -> Result<AssetRecord, String> {
        let p = Path::new(path_str);
        let mut f = std::fs::File::open(p)
            .map_err(|e| format!("Failed opening `{path_str}`: {e}"))?;
        let mut hasher = Sha256::new();
        let mut buf = [0u8; 65536];
        let mut total_bytes: u64 = 0;
        loop {
            let n = f
                .read(&mut buf)
                .map_err(|e| format!("Failed reading `{path_str}`: {e}"))?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            total_bytes += n as u64;
        }
        let hash = hex::encode(hasher.finalize());
        if let Some(existing) = db.get_asset(&hash)? {
            if Path::new(&existing.file_path).exists() {
                return Ok(existing);
            }
        }
        let fname = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("asset.bin");
        let ext = guess_extension(fname, None);
        let mime = mime_for_ext(&ext).to_string();
        let media_kind = media_kind_from_mime(&mime);
        let blob_path = self.blobs_dir.join(format!("{hash}.{ext}"));
        if !blob_path.exists() {
            std::fs::copy(p, &blob_path)
                .map_err(|e| format!("Failed copying vault blob: {e}"))?;
        }
        self.register_blob_record(db, &hash, fname, &mime, media_kind, total_bytes as i64, &blob_path)
    }

    /// Finalize an already-streamed HTTP upload temp file into the SHA-256 deduplicated vault
    /// using an O(1) filesystem rename (zero memory copy even for 2GB+ 4K videos!).
    pub fn finalize_streamed_temp(
        &self,
        db: &Database,
        temp_path: &Path,
        hash: &str,
        size_bytes: u64,
        file_name: &str,
        mime_hint: Option<&str>,
    ) -> Result<AssetRecord, String> {
        if let Some(existing) = db.get_asset(hash)? {
            if Path::new(&existing.file_path).exists() {
                let _ = std::fs::remove_file(temp_path);
                return Ok(existing);
            }
        }
        let ext = guess_extension(file_name, mime_hint);
        let mime = mime_hint
            .filter(|m| !m.trim().is_empty() && *m != "application/octet-stream")
            .map(|s| s.to_string())
            .unwrap_or_else(|| mime_for_ext(&ext).to_string());
        let media_kind = media_kind_from_mime(&mime);
        let blob_path = self.blobs_dir.join(format!("{hash}.{ext}"));
        if !blob_path.exists() {
            if std::fs::rename(temp_path, &blob_path).is_err() {
                std::fs::copy(temp_path, &blob_path)
                    .map_err(|e| format!("Failed moving streamed blob: {e}"))?;
                let _ = std::fs::remove_file(temp_path);
            }
        } else {
            let _ = std::fs::remove_file(temp_path);
        }
        self.register_blob_record(db, hash, file_name, &mime, media_kind, size_bytes as i64, &blob_path)
    }

    #[allow(clippy::too_many_arguments)]
    fn register_blob_record(
        &self,
        db: &Database,
        hash: &str,
        file_name: &str,
        mime: &str,
        media_kind: &str,
        size_bytes: i64,
        blob_path: &Path,
    ) -> Result<AssetRecord, String> {
        let (mut width, mut height): (Option<i64>, Option<i64>) = (None, None);
        if media_kind == "image" {
            if let Ok(reader) =
                image::ImageReader::open(blob_path).and_then(|r| r.with_guessed_format())
            {
                if let Ok((w, h)) = reader.into_dimensions() {
                    width = Some(w as i64);
                    height = Some(h as i64);
                }
            }
        }
        let record = db.upsert_asset(
            hash,
            file_name,
            mime,
            media_kind,
            size_bytes,
            width,
            height,
            None,
            &blob_path.display().to_string(),
            None,
        )?;
        if media_kind == "image" {
            let db_bg = db.clone();
            let thumbs_dir = self.thumbs_dir.clone();
            let hash_bg = hash.to_string();
            let blob_bg = blob_path.to_path_buf();
            std::thread::spawn(move || {
                if let Ok(img) = image::open(&blob_bg) {
                    let thumb = img.thumbnail(480, 480);
                    let thumb_path = thumbs_dir.join(format!("{hash_bg}.jpg"));
                    if thumb.to_rgb8().save_with_format(&thumb_path, ImageFormat::Jpeg).is_ok() {
                        let _ =
                            db_bg.update_asset_thumb(&hash_bg, &thumb_path.display().to_string());
                    }
                }
            });
        }
        Ok(record)
    }

    /// Capture an exact physical screen rectangle natively on Windows via Win32 GDI BitBlt,
    /// encode to PNG, and store deduplicated in the Local Asset Vault.
    pub fn capture_screen_rect(
        &self,
        db: &Database,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        label: &str,
    ) -> Result<AssetRecord, String> {
        let w = width.clamp(16, 7680);
        let h = height.clamp(16, 4320);
        let rgba = capture_screen_rgba(x, y, w, h)?;
        let img = image::RgbaImage::from_raw(w as u32, h as u32, rgba)
            .ok_or_else(|| "Failed assembling captured RGBA image".to_string())?;
        let mut png_bytes = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
            .map_err(|e| format!("PNG encode failed: {e}"))?;
        let fname = format!("{label}_{}.png", Utc::now().format("%Y%m%d_%H%M%S"));
        self.ingest_bytes(db, &png_bytes, &fname, Some("image/png"))
    }

    /// Create a hot SQLite snapshot via `VACUUM INTO` inside backups_dir.
    pub fn create_backup_snapshot(&self, db: &Database) -> Result<BackupInfo, String> {
        let stamp = Utc::now().format("%Y%m%d_%H%M%S");
        let fname = format!("pulse_backup_{stamp}.db");
        let dest = self.backups_dir.join(&fname);
        let escaped = dest.display().to_string().replace('\'', "''");
        {
            let conn = db.conn.lock().map_err(|e| e.to_string())?;
            conn.execute(&format!("VACUUM INTO '{escaped}'"), [])
                .map_err(|e| format!("SQLite snapshot failed: {e}"))?;
        }
        let meta = std::fs::metadata(&dest).map_err(|e| e.to_string())?;

        // Retain latest 15 automatic snapshots
        if let Ok(mut list) = self.list_backups() {
            if list.len() > 15 {
                for old in list.drain(15..) {
                    let _ = std::fs::remove_file(old.file_path);
                }
            }
        }

        Ok(BackupInfo {
            file_name: fname,
            file_path: dest.display().to_string(),
            size_bytes: meta.len(),
            created_at: Utc::now().to_rfc3339(),
        })
    }

    pub fn list_backups(&self) -> Result<Vec<BackupInfo>, String> {
        let mut out = Vec::new();
        let entries = std::fs::read_dir(&self.backups_dir).map_err(|e| e.to_string())?;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("db") {
                continue;
            }
            if let Ok(meta) = entry.metadata() {
                let modified = meta
                    .modified()
                    .ok()
                    .map(|t| chrono::DateTime::<Utc>::from(t).to_rfc3339())
                    .unwrap_or_else(|| Utc::now().to_rfc3339());
                out.push(BackupInfo {
                    file_name: path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("backup.db")
                        .to_string(),
                    file_path: path.display().to_string(),
                    size_bytes: meta.len(),
                    created_at: modified,
                });
            }
        }
        out.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        Ok(out)
    }

    /// One-click ZIP export containing SQLite hot snapshot + Markdown export of all tasks, goals, notes, drafts, storyboards.
    pub fn export_workspace_zip(&self, db: &Database) -> Result<String, String> {
        let stamp = Utc::now().format("%Y%m%d_%H%M%S");
        let zip_path = self.exports_dir.join(format!("pulse_export_{stamp}.zip"));
        let file = std::fs::File::create(&zip_path)
            .map_err(|e| format!("Failed creating export zip: {e}"))?;
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);

        // 1. Fresh SQLite snapshot
        let snap = self.create_backup_snapshot(db)?;
        if let Ok(db_bytes) = std::fs::read(&snap.file_path) {
            zip.start_file("pulse.db", opts).map_err(|e| e.to_string())?;
            zip.write_all(&db_bytes).map_err(|e| e.to_string())?;
        }

        // 2. Markdown exports
        let md_bundle = build_markdown_export(db)?;
        for (name, content) in md_bundle {
            zip.start_file(format!("markdown/{name}"), opts)
                .map_err(|e| e.to_string())?;
            zip.write_all(content.as_bytes()).map_err(|e| e.to_string())?;
        }

        zip.finish().map_err(|e| e.to_string())?;
        Ok(zip_path.display().to_string())
    }

    /// One-click Markdown export folder containing clean .md files for Obsidian/Notion/Git.
    pub fn export_workspace_markdown(&self, db: &Database) -> Result<String, String> {
        let stamp = Utc::now().format("%Y%m%d_%H%M%S");
        let dir = self.exports_dir.join(format!("pulse_markdown_{stamp}"));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let bundle = build_markdown_export(db)?;
        for (name, content) in bundle {
            std::fs::write(dir.join(name), content).map_err(|e| e.to_string())?;
        }
        Ok(dir.display().to_string())
    }
}

fn build_markdown_export(db: &Database) -> Result<Vec<(String, String)>, String> {
    let mut files = Vec::new();

    // Tasks.md
    let tasks = db.list_tasks()?;
    let mut tmd = String::from("# Pulse Tasks Export\n\n");
    for t in &tasks {
        let box_s = if t.status == "done" { "x" } else { " " };
        tmd.push_str(&format!(
            "- [{box_s}] **{}** (`@{}`{}{})\n",
            t.title,
            t.horizon,
            t.due_date.as_deref().map(|d| format!(" due:{d}")).unwrap_or_default(),
            if t.priority > 0 { format!(" P{}", 4 - t.priority) } else { String::new() }
        ));
        if !t.notes_md.trim().is_empty() {
            tmd.push_str(&format!("  > {}\n", t.notes_md.replace('\n', "\n  > ")));
        }
    }
    files.push(("tasks.md".to_string(), tmd));

    // Goals.md
    let goals = db.list_goals()?;
    let mut gmd = String::from("# Pulse Quarterly & Yearly OKRs\n\n");
    for g in &goals {
        gmd.push_str(&format!(
            "## {} ({} · {})\n- Progress: **{:.1}%** ({}/{}{})\n- {}\n\n",
            g.title, g.horizon, g.period_label, g.progress_pct, g.current_value, g.target_value, g.unit, g.description
        ));
    }
    files.push(("goals.md".to_string(), gmd));

    // Notes.md
    let notes = db.list_notes()?;
    let mut nmd = String::from("# Pulse Scratchpad Notes\n\n");
    for n in &notes {
        nmd.push_str(&format!("## {}\n\n{}\n\n---\n\n", n.title, n.content_md));
    }
    files.push(("notes.md".to_string(), nmd));

    // Drafts.md
    let drafts = db.list_content_drafts()?;
    let mut dmd = String::from("# Content Drafts & Caption Vault\n\n");
    for d in &drafts {
        dmd.push_str(&format!(
            "## {} ({} · {})\n**Hook:** {}\n\n{}\n\n{}\n\n---\n\n",
            d.title,
            d.platform,
            d.status,
            d.hook,
            d.caption,
            d.hashtags.join(" ")
        ));
    }
    files.push(("content_drafts.md".to_string(), dmd));

    // Storyboards.md
    let boards = db.list_storyboards()?;
    let mut smd = String::from("# Pulse Storyboards\n\n");
    for b in &boards {
        smd.push_str(&format!(
            "## {} ({}, {:.1}s total)\n{}\n\n",
            b.name, b.aspect_ratio, b.total_duration_secs, b.description
        ));
        if let Ok(cards) = db.list_storyboard_cards(&b.id) {
            for (idx, c) in cards.iter().enumerate() {
                smd.push_str(&format!(
                    "{}. **[{} · {:.1}s] {}**\n",
                    idx + 1,
                    c.card_type,
                    c.duration_secs,
                    c.title
                ));
            }
        }
        smd.push('\n');
    }
    files.push(("storyboards.md".to_string(), smd));

    Ok(files)
}

/// Named secret token storage in Windows Credential Manager (for MCP tokens, webhooks, API keys).
pub fn save_vault_secret(db: &Database, key_name: &str, secret_val: &str) -> Result<(), String> {
    let clean = key_name.trim();
    if clean.is_empty() {
        return Err("Secret name cannot be empty".to_string());
    }
    let entry = keyring::Entry::new(KEYRING_SERVICE, &format!("vault_{clean}"))
        .map_err(|e| format!("Keychain error: {e}"))?;
    let mut names = list_vault_secret_names(db);
    if secret_val.trim().is_empty() {
        let _ = entry.delete_credential();
        names.retain(|n| n != clean);
    } else {
        entry
            .set_password(secret_val.trim())
            .map_err(|e| format!("Failed saving secret to OS Keychain: {e}"))?;
        if !names.iter().any(|n| n == clean) {
            names.push(clean.to_string());
        }
    }
    let json = serde_json::to_string(&names).unwrap_or_else(|_| "[]".to_string());
    db.set_setting("vault_secret_names", &json)
}

pub fn list_vault_secret_names(db: &Database) -> Vec<String> {
    db.get_setting("vault_secret_names")
        .ok()
        .flatten()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn read_vault_secret(key_name: &str) -> Option<String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, &format!("vault_{}", key_name.trim())).ok()?;
    entry.get_password().ok().filter(|s| !s.is_empty())
}

/// Write text back to system clipboard natively via `arboard`.
pub fn write_clipboard_text(text: &str) -> Result<(), String> {
    let mut cb = arboard::Clipboard::new().map_err(|e| format!("Clipboard unavailable: {e}"))?;
    cb.set_text(text.to_string())
        .map_err(|e| format!("Failed setting clipboard text: {e}"))
}

/// Read current clipboard image (if any) and ingest straight into Asset Vault!
pub fn ingest_clipboard_image_now(db: &Database, vault: &AssetVault) -> Result<AssetRecord, String> {
    let mut cb = arboard::Clipboard::new().map_err(|e| format!("Clipboard unavailable: {e}"))?;
    let img_data = cb
        .get_image()
        .map_err(|_| "No image currently on the Windows clipboard".to_string())?;
    let rgba = img_data.bytes.into_owned();
    let img = image::RgbaImage::from_raw(img_data.width as u32, img_data.height as u32, rgba)
        .ok_or_else(|| "Invalid clipboard image buffer".to_string())?;
    let mut png_bytes = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
        .map_err(|e| format!("Clipboard PNG encode failed: {e}"))?;
    let fname = format!("clipboard_{}.png", Utc::now().format("%Y%m%d_%H%M%S"));
    vault.ingest_bytes(db, &png_bytes, &fname, Some("image/png"))
}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn GetClipboardSequenceNumber() -> u32;
}

/// Spawn ultra-low-overhead background Rust clipboard history watcher (text, links, hex codes, images).
/// On Windows, uses O(1) Win32 `GetClipboardSequenceNumber()` gating so idle polling incurs ~0% CPU
/// and zero clipboard lock contention.
pub fn spawn_clipboard_watcher(
    app: AppHandle,
    db: Database,
    vault: AssetVault,
    automations: crate::automations::AutomationManager,
) {
    std::thread::spawn(move || {
        let mut last_text_hash = String::new();
        let mut last_img_hash = String::new();
        #[cfg(windows)]
        let mut last_clip_seq: u32 = unsafe { GetClipboardSequenceNumber() };

        loop {
            std::thread::sleep(std::time::Duration::from_millis(1200));
            #[cfg(windows)]
            {
                let seq = unsafe { GetClipboardSequenceNumber() };
                if seq != 0 && seq == last_clip_seq {
                    continue;
                }
                last_clip_seq = seq;
            }
            let Ok(mut cb) = arboard::Clipboard::new() else {
                continue;
            };
            if let Ok(text) = cb.get_text() {
                let trimmed = text.trim();
                if !trimmed.is_empty() && trimmed.len() <= 20_000 {
                    let h = sha256_hex(trimmed.as_bytes());
                    if h != last_text_hash {
                        last_text_hash = h.clone();
                        let kind = classify_clipboard_text(trimmed);
                        if db.record_clipboard_item(&h, kind, trimmed, None).is_ok() {
                            let _ = app.emit("pulse://clipboard-updated", ());
                            automations.emit_pulse_event(
                                "clipboard_captured",
                                serde_json::json!({
                                    "kind": kind,
                                    "content": trimmed,
                                    "hash": h,
                                }),
                            );
                        }
                    }
                    continue;
                }
            }
            if let Ok(img) = cb.get_image() {
                let raw = img.bytes.as_ref();
                if !raw.is_empty() && img.width > 0 && img.height > 0 && raw.len() <= 32 * 1024 * 1024 {
                    let h = sha256_hex(raw);
                    if h != last_img_hash {
                        last_img_hash = h.clone();
                        if let Some(rgba_img) = image::RgbaImage::from_raw(
                            img.width as u32,
                            img.height as u32,
                            raw.to_vec(),
                        ) {
                            let mut png_bytes = Vec::new();
                            if image::DynamicImage::ImageRgba8(rgba_img)
                                .write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
                                .is_ok()
                            {
                                let fname = format!("clip_{}.png", Utc::now().format("%H%M%S"));
                                if let Ok(asset) =
                                    vault.ingest_bytes(&db, &png_bytes, &fname, Some("image/png"))
                                {
                                    let label = format!("Image {}×{}", img.width, img.height);
                                    if db
                                        .record_clipboard_item(
                                            &asset.hash,
                                            "image",
                                            &label,
                                            Some(&asset.hash),
                                        )
                                        .is_ok()
                                    {
                                        let _ = app.emit("pulse://clipboard-updated", ());
                                        automations.emit_pulse_event(
                                            "clipboard_captured",
                                            serde_json::json!({
                                                "kind": "image",
                                                "content": label,
                                                "asset_hash": asset.hash,
                                                "file_path": asset.file_path,
                                            }),
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    });
}

/// Spawn scheduled auto-backup, external SQLite WAL change watcher (syncs external `--mcp-stdio`
/// edits in real time), and task time-block reminder notifications loop.
pub fn spawn_background_automations(app: AppHandle, db: Database, vault: AssetVault) {
    // Lightweight 1.5s SQLite PRAGMA data_version watcher (~0.01ms integer read)
    // Instantly syncs the GUI whenever any external OS process (like `--mcp-stdio`) commits to pulse.db.
    {
        let watch_app = app.clone();
        let watch_db = db.clone();
        tauri::async_runtime::spawn(async move {
            let mut last_ver = watch_db.data_version();
            let mut tick = tokio::time::interval(std::time::Duration::from_millis(1500));
            loop {
                tick.tick().await;
                let cur = watch_db.data_version();
                if cur != 0 && cur != last_ver {
                    last_ver = cur;
                    use tauri::Emitter;
                    let _ = watch_app.emit(
                        "pulse://sync",
                        serde_json::json!({ "domain": "all", "source": "sqlite_external" }),
                    );
                    let _ = watch_app.emit(
                        "pulse://external-data-mutated",
                        serde_json::json!({ "source": "sqlite_external" }),
                    );
                }
            }
        });
    }

    tauri::async_runtime::spawn(async move {
        let mut last_backup = std::time::Instant::now();
        let mut reminded_keys: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(30));

        loop {
            interval.tick().await;
            let settings = match db.get_app_settings(false) {
                Ok(s) => s,
                Err(_) => continue,
            };

            // 1. Periodic Auto-Backup
            let backup_secs = (settings.auto_backup_hours.max(1) as u64) * 3600;
            if last_backup.elapsed().as_secs() >= backup_secs {
                let _ = vault.create_backup_snapshot(&db);
                last_backup = std::time::Instant::now();
            }

            // 2. Scheduled Task / Reminder OS + In-App Notifications
            if settings.reminder_notifications {
                let now_local = chrono::Local::now();
                let today_iso = now_local.format("%Y-%m-%d").to_string();
                let now_hhmm = now_local.format("%H:%M").to_string();
                let prev_hhmm = (now_local - chrono::Duration::minutes(1))
                    .format("%H:%M")
                    .to_string();
                if let Ok(tasks) = db.list_tasks() {
                    for t in tasks {
                        if t.status == "done" || t.status == "archived" {
                            continue;
                        }
                        let task_date = t.scheduled_date.as_deref().or(t.due_date.as_deref());
                        if task_date == Some(today_iso.as_str()) {
                            if let Some(ref raw_start) = t.time_block_start {
                                let norm_start = crate::nlp::normalize_hhmm(raw_start)
                                    .unwrap_or_else(|| raw_start.clone());
                                if norm_start == now_hhmm || norm_start == prev_hhmm {
                                    let key = format!("{}:{}:{}", t.id, today_iso, norm_start);
                                    if reminded_keys.insert(key) {
                                        use tauri::Emitter;
                                        use tauri_plugin_notification::NotificationExt;
                                        let body = format!("Reminder ({norm_start}): {}", t.title);
                                        let _ = app
                                            .notification()
                                            .builder()
                                            .title("Pulse Reminder")
                                            .body(body.clone())
                                            .show();
                                        let _ = app.emit(
                                            "pulse://automation-toast",
                                            serde_json::json!({
                                                "title": "Pulse Reminder",
                                                "body": body
                                            }),
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    });
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    hex::encode(h.finalize())
}

fn classify_clipboard_text(s: &str) -> &'static str {
    if s.starts_with("http://") || s.starts_with("https://") {
        return "link";
    }
    if (s.len() == 7 || s.len() == 4 || s.len() == 9)
        && s.starts_with('#')
        && s[1..].chars().all(|c| c.is_ascii_hexdigit())
    {
        return "hex";
    }
    "text"
}

fn guess_extension(file_name: &str, mime_hint: Option<&str>) -> String {
    if let Some(ext) = Path::new(file_name).extension().and_then(|e| e.to_str()) {
        let lower = ext.to_ascii_lowercase();
        if !lower.is_empty() && lower.len() <= 6 {
            return lower;
        }
    }
    match mime_hint.unwrap_or("") {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        "video/quicktime" => "mov",
        "audio/mpeg" => "mp3",
        "audio/wav" => "wav",
        "audio/ogg" => "ogg",
        _ => "bin",
    }
    .to_string()
}

pub fn mime_for_ext(ext: &str) -> &'static str {
    match ext.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "m4a" => "audio/mp4",
        _ => "application/octet-stream",
    }
}

fn media_kind_from_mime(mime: &str) -> &'static str {
    if mime.starts_with("image/") {
        "image"
    } else if mime.starts_with("video/") {
        "video"
    } else if mime.starts_with("audio/") {
        "audio"
    } else {
        "file"
    }
}

#[cfg(windows)]
fn capture_screen_rgba(x: i32, y: i32, width: i32, height: i32) -> Result<Vec<u8>, String> {
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        SRCCOPY,
    };

    unsafe {
        let hdc_screen = GetDC(None);
        if hdc_screen.is_invalid() {
            return Err("Win32 GetDC failed".to_string());
        }
        let hdc_mem = CreateCompatibleDC(Some(hdc_screen));
        let hbm = CreateCompatibleBitmap(hdc_screen, width, height);
        let old = SelectObject(hdc_mem, hbm.into());

        let blt_ok = BitBlt(hdc_mem, 0, 0, width, height, Some(hdc_screen), x, y, SRCCOPY);
        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height, // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut buf = vec![0u8; (width as usize) * (height as usize) * 4];
        let lines = GetDIBits(
            hdc_mem,
            hbm,
            0,
            height as u32,
            Some(buf.as_mut_ptr() as *mut _),
            &mut bmi,
            DIB_RGB_COLORS,
        );

        SelectObject(hdc_mem, old);
        let _ = DeleteObject(hbm.into());
        let _ = DeleteDC(hdc_mem);
        let _ = ReleaseDC(None, hdc_screen);

        if blt_ok.is_err() || lines == 0 {
            return Err("Win32 BitBlt screen capture failed".to_string());
        }

        // Convert BGRA -> RGBA (force opaque alpha)
        for px in buf.chunks_exact_mut(4) {
            px.swap(0, 2);
            px[3] = 255;
        }
        Ok(buf)
    }
}

#[cfg(not(windows))]
fn capture_screen_rgba(_x: i32, _y: i32, _width: i32, _height: i32) -> Result<Vec<u8>, String> {
    Err("Native GDI capture is Windows-specific".to_string())
}
