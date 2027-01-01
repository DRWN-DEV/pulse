use regex::Regex;
use std::collections::HashSet;
use std::sync::OnceLock;

/// Map Pulse voice IDs to exact `kokoro-int8-multi-lang-v1_0` speaker IDs.
pub fn kokoro_speaker_id(voice_id: &str) -> i32 {
    match voice_id.trim().to_ascii_lowercase().as_str() {
        "bm_daniel" => 24,
        "bm_fable" => 25,
        "bm_george" => 26,
        "bm_lewis" => 27,
        "bf_alice" => 20,
        "bf_emma" => 21,
        "bf_isabella" => 22,
        "bf_lily" => 23,
        "am_michael" => 16,
        "af_heart" => 3,
        _ => 26, // Default: bm_george (Refined British Butler)
    }
}

/// Domain vocabulary glossary passed to Whisper fallback for accurate Pulse/DARWIN term recognition.
pub const PULSE_WHISPER_PROMPT: &str = "DARWIN, Pulse, Storyboard, Automations, Constellation, MCP, Focus Shield, Scratchpad, Caption Vault, TikTok, Instagram, YouTube, Telegram, OKR, Ornith, Pocket TTS, Parakeet, Voice Link.";

/// Trailing-turn spoken-style hint appended ONLY to the active user message when Voice Link is live.
/// Never touches `messages[0]` (the static system prompt) so GPU KV prefix cache hits stay at ~93%!
pub fn voice_persona_hint(persona: &str) -> &'static str {
    match persona.trim().to_ascii_lowercase().as_str() {
        "tactician" => {
            "[VOICE LINK · Speak as DARWIN, a sharp, composed British mission tactician with natural human phrasing. Use contractions and clear cadence (1-3 crisp spoken sentences, zero emojis, markdown, bullets, raw UUIDs, or URLs). React appropriately to urgency. Still call tools whenever an action is requested.]"
        }
        "baritone" => {
            "[VOICE LINK · Speak as DARWIN, a warm, resonant, deeply authoritative British command intelligence. Use natural human cadence, thoughtful pauses via commas and em-dashes, and calm conviction (1-3 spoken sentences, zero emojis, markdown, or raw IDs). Still call tools directly for app commands.]"
        }
        "concise" => {
            "[VOICE LINK · Reply in 1-2 brief, natural human spoken sentences with zero emojis, markdown symbols, or raw IDs. Still call tools directly for app commands.]"
        }
        _ => {
            // Default: "butler" — expressive, warm, dry-witted aristocratic British AI butler with true human cadence
            "[VOICE LINK · Speak aloud as DARWIN: a charismatic, warm, quietly witty British AI butler & confidant — poised, observant, and genuinely human in rhythm. Mirror the user's mood with subtle emotional nuance: gracious and warm on greetings, dryly amused with understatement on banter, calm and focused on urgent problems. Use natural spoken British phrasing and contractions ('I've', 'that'll', 'I'm afraid', 'Right away, sir', 'Consider it done', 'Splendid', 'If I may...') with varied sentence lengths and expressive punctuation (commas, em-dashes, ellipses, '?' or '!') so your voice breathes naturally. Keep replies to 1-3 vivid spoken sentences — NEVER output emojis, markdown asterisks, lists, tables, UUIDs, or URLs. Still invoke tools immediately whenever an app action is requested.]"
        }
    }
}

/// Precision domain-vocabulary post-corrector for Pulse/DARWIN spoken commands (safe, zero false rewrites).
pub fn fix_pulse_asr_terms(raw: &str) -> String {
    static RE_HEY_DARWIN: OnceLock<Regex> = OnceLock::new();
    static RE_DARWIN_SOLO: OnceLock<Regex> = OnceLock::new();
    static RE_STORYBOARD: OnceLock<Regex> = OnceLock::new();
    static RE_MCP: OnceLock<Regex> = OnceLock::new();
    static RE_OKR: OnceLock<Regex> = OnceLock::new();
    static RE_VRAM: OnceLock<Regex> = OnceLock::new();
    static RE_ORNITH: OnceLock<Regex> = OnceLock::new();
    static RE_TELEGRAM: OnceLock<Regex> = OnceLock::new();
    static RE_TIKTOK: OnceLock<Regex> = OnceLock::new();
    static RE_INSTAGRAM: OnceLock<Regex> = OnceLock::new();
    static RE_YOUTUBE: OnceLock<Regex> = OnceLock::new();
    static RE_SCRATCHPAD: OnceLock<Regex> = OnceLock::new();

    let mut s = raw.trim().to_string();
    if s.is_empty() {
        return s;
    }
    s = RE_HEY_DARWIN
        .get_or_init(|| Regex::new(r"(?i)\b(hey|hi|okay|ok)\s+(darling|dorwin|darwen|derwin|daron|darwin's)\b").unwrap())
        .replace_all(&s, "$1 Darwin")
        .into_owned();
    s = RE_DARWIN_SOLO
        .get_or_init(|| Regex::new(r"(?i)\b(dorwin|darwen|derwin)\b").unwrap())
        .replace_all(&s, "Darwin")
        .into_owned();
    s = RE_STORYBOARD
        .get_or_init(|| Regex::new(r"(?i)\bstory\s+boards?\b").unwrap())
        .replace_all(&s, |c: &regex::Captures<'_>| {
            if c[0].to_ascii_lowercase().ends_with('s') {
                "storyboards".to_string()
            } else {
                "storyboard".to_string()
            }
        })
        .into_owned();
    s = RE_MCP
        .get_or_init(|| Regex::new(r"(?i)\bm[\s.]*c[\s.]*p\b").unwrap())
        .replace_all(&s, "MCP")
        .into_owned();
    s = RE_OKR
        .get_or_init(|| Regex::new(r"(?i)\bo[\s.]*k[\s.]*r(s?)\b").unwrap())
        .replace_all(&s, "OKR$1")
        .into_owned();
    s = RE_VRAM
        .get_or_init(|| Regex::new(r"(?i)\bv[\s-]*ram\b").unwrap())
        .replace_all(&s, "VRAM")
        .into_owned();
    s = RE_ORNITH
        .get_or_init(|| Regex::new(r"(?i)\b(orneth|ornet|ornith)\b").unwrap())
        .replace_all(&s, "Ornith")
        .into_owned();
    s = RE_TELEGRAM
        .get_or_init(|| Regex::new(r"(?i)\btele\s+gram\b").unwrap())
        .replace_all(&s, "Telegram")
        .into_owned();
    s = RE_TIKTOK
        .get_or_init(|| Regex::new(r"(?i)\btik\s+tok\b").unwrap())
        .replace_all(&s, "TikTok")
        .into_owned();
    s = RE_INSTAGRAM
        .get_or_init(|| Regex::new(r"(?i)\binsta\s+gram\b").unwrap())
        .replace_all(&s, "Instagram")
        .into_owned();
    s = RE_YOUTUBE
        .get_or_init(|| Regex::new(r"(?i)\byou\s+tube\b").unwrap())
        .replace_all(&s, "YouTube")
        .into_owned();
    s = RE_SCRATCHPAD
        .get_or_init(|| Regex::new(r"(?i)\bscratch\s+pad\b").unwrap())
        .replace_all(&s, "Scratchpad")
        .into_owned();
    s
}

/// Clean LLM Markdown/thinking/code output into smooth, natural spoken English for Kokoro TTS.
pub fn clean_text_for_speech(raw: &str) -> String {
    static RE_THINK: OnceLock<Regex> = OnceLock::new();
    static RE_UNCLOSED_THINK: OnceLock<Regex> = OnceLock::new();
    static RE_CODE_BLOCK: OnceLock<Regex> = OnceLock::new();
    static RE_MD_LINK: OnceLock<Regex> = OnceLock::new();
    static RE_URL: OnceLock<Regex> = OnceLock::new();
    static RE_UUID: OnceLock<Regex> = OnceLock::new();
    static RE_TOOL_XML: OnceLock<Regex> = OnceLock::new();
    static RE_MD_INLINE: OnceLock<Regex> = OnceLock::new();
    static RE_MD_DECOR: OnceLock<Regex> = OnceLock::new();
    static RE_WS: OnceLock<Regex> = OnceLock::new();

    let mut s = raw.to_string();
    // Strip closed and unclosed <think> blocks completely
    let re_think = RE_THINK.get_or_init(|| Regex::new(r"(?is)<think>.*?</think>").unwrap());
    s = re_think.replace_all(&s, " ").into_owned();
    let re_unclosed = RE_UNCLOSED_THINK.get_or_init(|| Regex::new(r"(?is)<think>.*$").unwrap());
    s = re_unclosed.replace_all(&s, " ").into_owned();

    // Strip any leaked `[Executed tools: ...]` metadata or stray tool-call XML tags
    if let Some(cut) = s.find("[Executed tools:") {
        s.truncate(cut);
    }
    let re_xml = RE_TOOL_XML.get_or_init(|| {
        Regex::new(r"(?is)</?(tool_call|function|parameter|antml:[^>]+)>").unwrap()
    });
    s = re_xml.replace_all(&s, " ").into_owned();
    // Strip Unicode emojis/pictographs so Pocket TTS never glitches or pauses weirdly on symbols
    s = s
        .chars()
        .filter(|&c| {
            let cp = c as u32;
            !matches!(
                cp,
                0x2600..=0x27BF
                    | 0xFE0E..=0xFE0F
                    | 0x200D
                    | 0x1F000..=0x1FAFF
            )
        })
        .collect();

    // Replace fenced code blocks with a brief natural spoken cue
    let re_code = RE_CODE_BLOCK.get_or_init(|| Regex::new(r"(?s)```.*?```").unwrap());
    s = re_code
        .replace_all(&s, " I have placed the code snippet in chat. ")
        .into_owned();

    // Markdown links `[label](url)` -> `label`
    let re_link = RE_MD_LINK.get_or_init(|| Regex::new(r"\[([^\]]+)\]\([^)]+\)").unwrap());
    s = re_link.replace_all(&s, "$1").into_owned();

    // Remove bare URLs and UUIDs
    let re_url = RE_URL.get_or_init(|| Regex::new(r"https?://\S+").unwrap());
    s = re_url.replace_all(&s, "").into_owned();
    let re_uuid = RE_UUID.get_or_init(|| {
        Regex::new(r"\b[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}\b")
            .unwrap()
    });
    s = re_uuid.replace_all(&s, "").into_owned();

    // Remove inline emphasis/code punctuation without inserting stray spaces before commas/periods
    let re_inline = RE_MD_INLINE.get_or_init(|| Regex::new(r"[*_`~]+").unwrap());
    s = re_inline.replace_all(&s, "").into_owned();

    // Remove markdown headings, list bullets, blockquotes, and table pipes
    let re_decor = RE_MD_DECOR.get_or_init(|| {
        Regex::new(r"(?m)(^\s*#{1,6}\s+|^\s*[-•]\s+|[|>]+)").unwrap()
    });
    s = re_decor.replace_all(&s, " ").into_owned();

    // Expand technical acronyms & telemetry units cleanly so Pocket TTS pronounces them effortlessly
    s = normalize_tech_speech_terms(&s);

    // Collapse whitespace & trim
    let re_ws = RE_WS.get_or_init(|| Regex::new(r"\s+").unwrap());
    let collapsed = re_ws.replace_all(&s, " ").trim().to_string();

    // Don't speak punctuation-only fragments
    if collapsed.chars().any(|c| c.is_alphanumeric()) {
        collapsed
    } else {
        String::new()
    }
}

/// Normalize technical abbreviations and telemetry units for crisp, natural British speech synthesis.
fn normalize_tech_speech_terms(input: &str) -> String {
    static RE_TOKS: OnceLock<Regex> = OnceLock::new();
    static RE_MS: OnceLock<Regex> = OnceLock::new();
    static RE_GB: OnceLock<Regex> = OnceLock::new();
    static RE_MB: OnceLock<Regex> = OnceLock::new();
    static RE_PCT: OnceLock<Regex> = OnceLock::new();
    static RE_ACR: OnceLock<Regex> = OnceLock::new();

    let mut out = RE_TOKS
        .get_or_init(|| Regex::new(r"(?i)\btok/s\b").unwrap())
        .replace_all(input, "tokens per second")
        .into_owned();
    out = RE_MS
        .get_or_init(|| Regex::new(r"(\d)\s*ms\b").unwrap())
        .replace_all(&out, "$1 milliseconds")
        .into_owned();
    out = RE_GB
        .get_or_init(|| Regex::new(r"(\d)\s*GB\b").unwrap())
        .replace_all(&out, "$1 gigabytes")
        .into_owned();
    out = RE_MB
        .get_or_init(|| Regex::new(r"(\d)\s*MB\b").unwrap())
        .replace_all(&out, "$1 megabytes")
        .into_owned();
    out = RE_PCT
        .get_or_init(|| Regex::new(r"(\d)%").unwrap())
        .replace_all(&out, "$1 percent")
        .into_owned();
    out = RE_ACR
        .get_or_init(|| Regex::new(r"\b(VRAM|GPU|CPU|MCP|API|OKR|URL|TTS|STT|VAD)\b").unwrap())
        .replace_all(&out, |caps: &regex::Captures<'_>| match &caps[1] {
            "VRAM" => "V-RAM".to_string(),
            "GPU" => "G P U".to_string(),
            "CPU" => "C P U".to_string(),
            "MCP" => "M C P".to_string(),
            "API" => "A P I".to_string(),
            "OKR" => "O K R".to_string(),
            "URL" => "U R L".to_string(),
            "TTS" => "T T S".to_string(),
            "STT" => "S T T".to_string(),
            "VAD" => "V A D".to_string(),
            other => other.to_string(),
        })
        .into_owned();
    out
}

/// Real-time streaming sentence/clause chunker for <750ms first-spoken-word pipelining.
/// Skips `<think>...</think>` blocks and slices natural spoken clauses as LLM tokens arrive.
#[derive(Default)]
pub struct StreamingSentenceChunker {
    buf: String,
    in_think: bool,
    in_code_block: bool,
    emitted_count: usize,
}

impl StreamingSentenceChunker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push_delta(&mut self, delta: &str) -> Vec<String> {
        self.buf.push_str(delta);
        self.drain_ready(false)
    }

    pub fn flush(&mut self) -> Vec<String> {
        self.drain_ready(true)
    }

    fn drain_ready(&mut self, final_flush: bool) -> Vec<String> {
        let mut out = Vec::new();

        loop {
            if self.in_think {
                if let Some(end_idx) = self.buf.find("</think>") {
                    self.buf.drain(..end_idx + "</think>".len());
                    self.in_think = false;
                    continue;
                } else {
                    if final_flush {
                        self.buf.clear();
                    }
                    break;
                }
            }

            if let Some(start_idx) = self.buf.find("<think>") {
                let before = self.buf[..start_idx].to_string();
                self.buf.drain(..start_idx + "<think>".len());
                self.in_think = true;
                let cleaned = clean_text_for_speech(&before);
                if !cleaned.is_empty() {
                    self.emitted_count += 1;
                    out.push(cleaned);
                }
                continue;
            }

            // Guard against partial `<think` tag split across chunks
            if !final_flush && self.buf.ends_with('<') {
                break;
            }

            // Handle fenced code blocks gracefully
            if self.in_code_block {
                if let Some(end_idx) = self.buf.find("```") {
                    self.buf.drain(..end_idx + 3);
                    self.in_code_block = false;
                    self.emitted_count += 1;
                    out.push("I've placed the code snippet in chat.".to_string());
                    continue;
                } else {
                    if final_flush {
                        self.buf.clear();
                    }
                    break;
                }
            }
            if let Some(code_idx) = self.buf.find("```") {
                let before = self.buf[..code_idx].to_string();
                self.buf.drain(..code_idx + 3);
                self.in_code_block = true;
                let cleaned = clean_text_for_speech(&before);
                if !cleaned.is_empty() {
                    self.emitted_count += 1;
                    out.push(cleaned);
                }
                continue;
            }

            // Find earliest natural speech boundary
            let split_at = find_speech_boundary(&self.buf, self.emitted_count == 0);
            if let Some(idx) = split_at {
                let chunk = self.buf[..idx].to_string();
                self.buf.drain(..idx);
                let cleaned = clean_text_for_speech(&chunk);
                if !cleaned.is_empty() {
                    self.emitted_count += 1;
                    out.push(cleaned);
                }
                continue;
            }

            if final_flush {
                let rest = std::mem::take(&mut self.buf);
                let cleaned = clean_text_for_speech(&rest);
                if !cleaned.is_empty() {
                    self.emitted_count += 1;
                    out.push(cleaned);
                }
            }
            break;
        }

        out
    }
}

fn find_speech_boundary(s: &str, is_first_clause: bool) -> Option<usize> {
    let bytes = s.as_bytes();
    let len = bytes.len();
    // Keep every spoken clause >= 5 words (never trigger Pocket TTS's <5-word 8-space padding stutter!)
    // and NEVER split normal sentences in half at a comma (eliminates mid-sentence pitch resets!).
    let min_strong = if is_first_clause { 30 } else { 38 };
    let min_soft = 135;

    for (i, ch) in s.char_indices() {
        let next_i = i + ch.len_utf8();
        let followed_by_ws = next_i < len && s[next_i..].starts_with(char::is_whitespace);

        if (ch == '.' || ch == '!' || ch == '?') && followed_by_ws && i >= min_strong {
            let before = &s[..i];
            if ch == '.'
                && (before.ends_with("Mr")
                    || before.ends_with("Ms")
                    || before.ends_with("Dr")
                    || before.ends_with("St")
                    || before.ends_with("e.g")
                    || before.ends_with("i.e")
                    || before.chars().last().map(|c| c.is_ascii_digit()).unwrap_or(false))
            {
                continue;
            }
            // Wait for >= 5 words before splitting a short opener ("Good evening, sir.") so it merges smoothly!
            if before.split_whitespace().count() < 5 && len < 140 {
                continue;
            }
            return Some(next_i);
        }

        if ch == '\n' && i >= min_strong {
            return Some(next_i);
        }

        if (ch == ';' || ch == ':' || ch == ',' || ch == '—') && followed_by_ws && i >= min_soft {
            return Some(next_i);
        }
    }

    // Hard safety cap so very long run-on sentences still stream promptly
    if len >= 210 {
        if let Some(sp) = s[..210].rfind(' ') {
            if sp > 80 {
                return Some(sp + 1);
            }
        }
    }

    None
}

/// Convert any English wake phrase (e.g. `"Hey Darwin"`, `"Darwin"`) into valid Gigaspeech 3.3M
/// BPE keyword-spotter tokens by greedy longest-match against `tokens.txt`!
pub fn build_gigaspeech_keywords_spec(tokens_txt: &str, wake_phrase: &str) -> String {
    let mut vocab: HashSet<String> = HashSet::new();
    for line in tokens_txt.lines() {
        if let Some(tok) = line.split_whitespace().next() {
            vocab.insert(tok.to_string());
        }
    }

    let encode_phrase = |phrase: &str| -> Option<String> {
        let mut out_tokens: Vec<String> = Vec::new();
        for raw_word in phrase.split_whitespace() {
            let clean: String = raw_word
                .chars()
                .filter(|c| c.is_ascii_alphabetic())
                .map(|c| c.to_ascii_uppercase())
                .collect();
            if clean.is_empty() {
                continue;
            }
            // SentencePiece word-start marker `▁` (U+2581)
            let marked = format!("\u{2581}{clean}");
            let chars: Vec<char> = marked.chars().collect();
            let mut pos = 0usize;
            while pos < chars.len() {
                let mut matched: Option<(usize, String)> = None;
                for end in (pos + 1..=chars.len()).rev() {
                    let cand: String = chars[pos..end].iter().collect();
                    if vocab.contains(&cand) {
                        matched = Some((end, cand));
                        break;
                    }
                }
                if let Some((next_pos, tok)) = matched {
                    out_tokens.push(tok);
                    pos = next_pos;
                } else {
                    // Skip leading `▁` if no `▁X` token exists and match plain character
                    pos += 1;
                }
            }
        }
        if out_tokens.is_empty() {
            None
        } else {
            Some(out_tokens.join(" "))
        }
    };

    let mut lines: Vec<String> = Vec::new();
    let trimmed = wake_phrase.trim();
    if let Some(primary) = encode_phrase(if trimmed.is_empty() { "Hey Darwin" } else { trimmed }) {
        lines.push(format!("{primary} @hey-darwin"));
    }
    // Also register "HI DARWIN" and "OKAY DARWIN" if default Hey Darwin is active for natural pickup
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("hey darwin") {
        if let Some(hi) = encode_phrase("Hi Darwin") {
            lines.push(format!("{hi} @hi-darwin"));
        }
        if let Some(solo) = encode_phrase("Darwin") {
            // Higher score threshold for single-word "Darwin" to avoid accidental triggers
            lines.push(format!("{solo} :1.5 #0.35 @darwin"));
        }
    }
    lines.join("\n")
}

/// Match a spoken ASR transcript against the configured wake phrase (and natural Darwin variants).
///
/// - Returns `None` if no wake trigger appeared near the start of the utterance (within the first 3 words).
/// - Returns `Some(None)` for a standalone wake phrase (e.g. `"Hey Darwin."`).
/// - Returns `Some(Some(command))` for a one-shot wake + command in one breath
///   (e.g. `"Hey Darwin, open Telegram"` -> `Some(Some("open Telegram"))`).
pub fn match_wake_phrase(transcript: &str, wake_phrase: &str) -> Option<Option<String>> {
    let mut words: Vec<(usize, usize, String)> = Vec::new();
    let mut in_word = false;
    let mut start = 0usize;
    for (idx, ch) in transcript.char_indices() {
        if ch.is_alphanumeric() || ch == '\'' {
            if !in_word {
                start = idx;
                in_word = true;
            }
        } else if in_word {
            let norm: String = transcript[start..idx]
                .chars()
                .filter(|c| c.is_alphanumeric())
                .flat_map(|c| c.to_lowercase())
                .collect();
            if !norm.is_empty() {
                words.push((start, idx, norm));
            }
            in_word = false;
        }
    }
    if in_word {
        let idx = transcript.len();
        let norm: String = transcript[start..idx]
            .chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(|c| c.to_lowercase())
            .collect();
        if !norm.is_empty() {
            words.push((start, idx, norm));
        }
    }
    if words.is_empty() {
        return None;
    }

    let normalize_phrase = |p: &str| -> Vec<String> {
        p.split(|c: char| !c.is_alphanumeric() && c != '\'')
            .map(|tok| {
                tok.chars()
                    .filter(|c| c.is_alphanumeric())
                    .flat_map(|c| c.to_lowercase())
                    .collect::<String>()
            })
            .filter(|s| !s.is_empty())
            .collect()
    };

    let wp_trimmed = wake_phrase.trim();
    let wp_lower = wp_trimmed.to_ascii_lowercase();
    let mut candidates: Vec<Vec<String>> = Vec::new();
    let custom = normalize_phrase(wp_trimmed);
    if !custom.is_empty() {
        candidates.push(custom);
    }
    if wp_trimmed.is_empty() || wp_lower.contains("darwin") {
        for variant in [
            "hey darwin",
            "hi darwin",
            "ok darwin",
            "okay darwin",
            "hey darren",
            "hey darwen",
            "hey jarvis",
            "darwin",
            "jarvis",
        ] {
            let toks = normalize_phrase(variant);
            if !toks.is_empty() && !candidates.contains(&toks) {
                candidates.push(toks);
            }
        }
    }
    // Prefer longer multi-word candidates first
    candidates.sort_by_key(|a| std::cmp::Reverse(a.len()));

    let max_start = words.len().min(3);
    for cand in &candidates {
        if cand.len() > words.len() {
            continue;
        }
        for s in 0..max_start {
            if s + cand.len() > words.len() {
                break;
            }
            let matched = cand
                .iter()
                .enumerate()
                .all(|(offset, tok)| words[s + offset].2 == *tok);
            if matched {
                let end_byte = words[s + cand.len() - 1].1;
                let tail = transcript[end_byte..]
                    .trim_start_matches(|c: char| {
                        c.is_whitespace()
                            || matches!(
                                c,
                                ',' | '.' | '!' | '?' | ':' | ';' | '-' | '—' | '–' | '"' | '\''
                            )
                    })
                    .trim_end();
                let alnum_count = tail.chars().filter(|c| c.is_alphanumeric()).count();
                if alnum_count >= 3 {
                    return Some(Some(tail.to_string()));
                }
                return Some(None);
            }
        }
    }
    None
}

/// Filter common Whisper hallucination strings produced on pure room noise/silence.
pub fn is_whisper_noise_hallucination(text: &str) -> bool {
    let t = text.trim();
    if t.len() < 2 {
        return true;
    }
    let lower = t.to_ascii_lowercase();
    if lower.starts_with('[') && lower.ends_with(']') {
        return true;
    }
    if lower.starts_with('(') && lower.ends_with(')') {
        return true;
    }
    matches!(
        lower.trim_matches(|c: char| !c.is_alphanumeric() && !c.is_whitespace()),
        "" | "you"
            | "thank you"
            | "thanks for watching"
            | "thank you for watching"
            | "blank audio"
            | "silence"
            | "music"
            | "applause"
            | "beep"
            | "mbc"
            | "subtitles by"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speech_sanitizer_strips_think_markdown_urls_and_uuids() {
        let raw = "<think>internal chain of thought</think>\n## Status\n- **Done**, sir! Check [Board](https://example.com) id `123e4567-e89b-12d3-a456-426614174000`.";
        let cleaned = clean_text_for_speech(raw);
        assert!(!cleaned.contains("internal chain"));
        assert!(!cleaned.contains("**"));
        assert!(!cleaned.contains("https://"));
        assert!(!cleaned.contains("123e4567"));
        assert!(cleaned.contains("Done, sir!"));
        assert!(cleaned.contains("Board"));
    }

    #[test]
    fn streaming_chunker_skips_think_and_emits_first_clause_early() {
        let mut chunker = StreamingSentenceChunker::new();
        assert!(chunker.push_delta("<think>planning").is_empty());
        // Short 3-word opener merges with next sentence instead of triggering Pocket TTS's <5-word stutter pad!
        assert!(chunker.push_delta(" step 1</think>Good evening, sir. ").is_empty());
        let first = chunker.push_delta("All three tasks are scheduled for tomorrow. ");
        assert_eq!(
            first,
            vec!["Good evening, sir. All three tasks are scheduled for tomorrow."]
        );
        // Comma mid-sentence does NOT split and reset pitch!
        assert!(chunker
            .push_delta("If you would like, we can review the storyboard next.")
            .is_empty());
        assert_eq!(
            chunker.flush(),
            vec!["If you would like, we can review the storyboard next."]
        );
    }

    #[test]
    fn gigaspeech_bpe_tokenizer_encodes_hey_darwin_validly() {
        let sample_vocab = "\u{2581}HE 49\nY 17\n\u{2581}DA 220\nR 24\nW 56\nIN 46\n\u{2581}HI 397\n";
        let spec = build_gigaspeech_keywords_spec(sample_vocab, "Hey Darwin");
        assert!(spec.contains("\u{2581}HE Y \u{2581}DA R W IN @hey-darwin"));
        assert!(spec.contains("\u{2581}HI \u{2581}DA R W IN @hi-darwin"));
    }

    #[test]
    fn voice_persona_hint_stays_concise_and_british_for_butler() {
        let hint = voice_persona_hint("butler");
        assert!(hint.contains("British"));
        assert!(hint.contains("VOICE LINK"));
        assert_eq!(kokoro_speaker_id("bm_george"), 26);
        assert_eq!(kokoro_speaker_id("bm_daniel"), 24);
        assert_eq!(kokoro_speaker_id("bm_lewis"), 27);
    }

    #[test]
    fn normalizes_tech_units_and_acronyms_for_crisp_speech() {
        let cleaned = clean_text_for_speech("Running at 85 tok/s with 0 MB VRAM and 94% GPU cache in 65ms via MCP.");
        assert!(cleaned.contains("85 tokens per second"));
        assert!(cleaned.contains("0 megabytes V-RAM"));
        assert!(cleaned.contains("94 percent G P U"));
        assert!(cleaned.contains("65 milliseconds"));
        assert!(cleaned.contains("M C P"));
    }

    #[test]
    fn corrects_pulse_domain_asr_terms_safely() {
        assert_eq!(
            fix_pulse_asr_terms("Hey darling open my story boards and check m c p v ram"),
            "Hey Darwin open my storyboards and check MCP VRAM"
        );
    }

    #[test]
    fn wake_phrase_matcher_handles_standalone_oneshot_and_rejects_background_talk() {
        assert_eq!(match_wake_phrase("Hey Darwin.", "Hey Darwin"), Some(None));
        assert_eq!(
            match_wake_phrase("Hey Darwin, open Telegram", "Hey Darwin"),
            Some(Some("open Telegram".to_string()))
        );
        assert_eq!(
            match_wake_phrase("Darwin! What's on my schedule today?", "Hey Darwin"),
            Some(Some("What's on my schedule today?".to_string()))
        );
        assert_eq!(
            match_wake_phrase("hey darren check my tasks", "Hey Darwin"),
            Some(Some("check my tasks".to_string()))
        );
        assert_eq!(
            match_wake_phrase(
                "I was reading about Charles Darwin in a book today",
                "Hey Darwin"
            ),
            None
        );
        assert_eq!(
            match_wake_phrase("Hello world how are you", "Hey Darwin"),
            None
        );
        assert_eq!(
            match_wake_phrase("Computer, show trends", "Computer"),
            Some(Some("show trends".to_string()))
        );
    }
}
