//! Speech Boundary Pre-Roll & Adaptive Smart End-of-Turn Controller (`0 MB` GPU VRAM).
//!
//! Solves two classic local voice-assistant failure modes:
//! 1. **Clipped opening syllables:** Maintains a rolling 400 ms (`6,400` samples @ 16 kHz)
//!    pre-roll circular buffer during active listening/standby so speech spoken right before
//!    Silero VAD fires is prepended cleanly without duplicating audio.
//! 2. **Mid-sentence thinking pause cutoffs:** Replaces rigid 550 ms silence cutoffs with
//!    an adaptive semantic + acoustic turn controller:
//!    - `"fast"`: crisp ~450 ms finalization for rapid-fire commands.
//!    - `"patient"`: generous ~1,400 ms hold for deliberate dictation.
//!    - `"smart"` (default): stitches multi-clause utterances across natural thinking pauses!
//!      When Silero VAD emits a segment, if acoustic cadence or a lightweight linguistic check
//!      indicates the user paused mid-thought (trailing conjunction/preposition/verb like
//!      *"create a storyboard about..."*, *"remind me to..."*, *"search for..."*), we hold the
//!      pending speech buffer open up to `1,450 ms` to seamlessly join the continuation; whereas
//!      complete crisp commands (*"open Telegram"*, *"stop"*, *"go to studio"*) fire immediately!
//!    - Also probes the models directory for an optional drop-in `smart-turn-v3.2-cpu.onnx`
//!      model file for offline diagnostics/reporting.

use std::path::Path;
use std::time::{Duration, Instant};

/// 400 ms of 16 kHz mono PCM pre-roll so opening consonants ("s", "f", "t", "p") never clip.
pub const LISTEN_PREROLL_SAMPLES: usize = 6_400; // 400 ms @ 16 kHz

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnDetectionMode {
    Smart,
    Fast,
    Patient,
}

impl TurnDetectionMode {
    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "fast" | "snappy" | "short" => Self::Fast,
            "patient" | "long" | "dictation" => Self::Patient,
            _ => Self::Smart,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Smart => "smart",
            Self::Fast => "fast",
            Self::Patient => "patient",
        }
    }

    /// Base Silero VAD silence duration in seconds for this mode.
    pub fn vad_min_silence_secs(self) -> f32 {
        match self {
            Self::Fast => 0.42,
            Self::Smart => 0.48,
            Self::Patient => 0.95,
        }
    }
}

/// Checks whether a local user-supplied Pipecat Smart Turn v3 ONNX model exists in `models_dir`.
pub fn detect_smart_turn_onnx(models_dir: &Path) -> bool {
    for candidate in [
        "smart-turn-v3.2-cpu.onnx",
        "smart-turn-v3-cpu.onnx",
        "smart_turn_v3.onnx",
    ] {
        if models_dir.join(candidate).exists() {
            return true;
        }
    }
    false
}

/// Trailing words that strongly indicate the speaker paused mid-thought rather than finishing a turn.
/// Supports English plus common high-frequency Spanish/French/German/Tagalog connectors so
/// multilingual users benefit from pause tolerance too.
const INCOMPLETE_TRAILING_WORDS: &[&str] = &[
    // English prepositions, conjunctions, articles, auxiliary & open-command verbs
    "a", "an", "the", "to", "for", "of", "in", "on", "at", "by", "from", "with", "about",
    "into", "onto", "over", "under", "through", "around", "between", "against", "without",
    "and", "or", "but", "so", "because", "since", "while", "when", "where", "if", "unless",
    "that", "which", "who", "whose", "called", "named", "titled", "saying", "like", "as",
    "than", "then", "my", "your", "our", "their", "this", "these", "those", "some", "any",
    "open", "create", "make", "add", "delete", "remove", "search", "find", "check", "run",
    "start", "launch", "schedule", "remind", "draft", "write", "send", "research", "tell",
    "ask", "show", "switch", "go", "click", "type", "set", "change", "update", "uh", "um",
    "er", "hmm",
    // Multilingual connectors (ES / FR / DE / TL)
    "y", "o", "para", "con", "sobre", "de", "del", "el", "la", "los", "las", "un", "una",
    "et", "ou", "pour", "avec", "sur", "dans", "le", "les", "des", "du",
    "und", "oder", "für", "mit", "über", "von", "zu", "zum", "zur", "der", "die", "das",
    "at", "ng", "sa", "para", "tungkol", "ang", "mga",
];

/// Trailing multi-word open stems that almost always precede an entity/argument after a short pause.
const INCOMPLETE_TRAILING_PHRASES: &[&str] = &[
    "remind me",
    "set a",
    "create a",
    "make a",
    "new storyboard",
    "new task",
    "new note",
    "search the web",
    "look up",
    "switch to",
    "go to",
    "i want",
    "i need",
    "can you",
    "could you",
    "please",
    "hey darwin",
];

/// Lightweight `<50 us` linguistic completeness heuristic used by Smart Turn mode.
/// Returns `true` when the spoken utterance clearly trails off mid-clause (e.g., *"create a task for..."*).
pub fn is_utterance_linguistically_incomplete(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    // Strip trailing punctuation except ellipsis/comma which themselves signal continuation
    if trimmed.ends_with(',') || trimmed.ends_with("...") || trimmed.ends_with('…') || trimmed.ends_with('-') {
        return true;
    }

    let cleaned: String = trimmed
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c.is_whitespace() || c == '\'' {
                c.to_lowercase().next().unwrap_or(c)
            } else {
                ' '
            }
        })
        .collect();
    let words: Vec<&str> = cleaned.split_whitespace().collect();
    if words.is_empty() {
        return false;
    }

    // Check trailing 2-word open phrases first
    if words.len() >= 2 {
        let last_two = format!("{} {}", words[words.len() - 2], words[words.len() - 1]);
        if INCOMPLETE_TRAILING_PHRASES.contains(&last_two.as_str()) {
            return true;
        }
    }

    let last = *words.last().unwrap_or(&"");
    INCOMPLETE_TRAILING_WORDS.contains(&last)
}

/// Checks trailing 160 ms acoustic energy & contour to detect whether the speaker's voice
/// cut off mid-syllable/rising rather than tapering naturally into silence.
pub fn has_abrupt_or_trailing_voice_energy(samples: &[f32]) -> bool {
    if samples.len() < 4_800 {
        return false;
    }
    let body_rms = compute_rms(&samples[..samples.len() - 1_600]);
    let tail_rms = compute_rms(&samples[samples.len() - 1_600..]);
    if body_rms < 0.008 {
        return false;
    }
    // Still significant energy right at the tail boundary -> likely mid-clause pause!
    tail_rms > body_rms * 0.42
}

fn compute_rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
}

/// Rolling pre-roll buffer + multi-segment turn stitcher for active listening.
pub struct SmartTurnController {
    preroll_ring: Vec<f32>,
    preroll_cap: usize,
    /// Active stitched speech segments waiting for semantic turn completion.
    pending_segments: Vec<Vec<f32>>,
    /// Timestamp when the last VAD speech segment ended.
    last_segment_ended_at: Option<Instant>,
    /// Required quiet hold duration before finalizing `pending_segments`.
    required_hold: Duration,
    /// True once pre-roll has been captured for the current speech onset.
    onset_captured: bool,
    /// Captured pre-roll snapshot taken right at speech onset.
    captured_onset_preroll: Vec<f32>,
    /// Maximum total buffered speech samples (~18 s @ 16 kHz) to prevent runaway holds.
    max_turn_samples: usize,
}

impl Default for SmartTurnController {
    fn default() -> Self {
        Self::new()
    }
}

impl SmartTurnController {
    pub fn new() -> Self {
        Self {
            preroll_ring: Vec::with_capacity(LISTEN_PREROLL_SAMPLES * 2),
            preroll_cap: LISTEN_PREROLL_SAMPLES,
            pending_segments: Vec::new(),
            last_segment_ended_at: None,
            required_hold: Duration::from_millis(0),
            onset_captured: false,
            captured_onset_preroll: Vec::new(),
            max_turn_samples: 16_000 * 18,
        }
    }

    pub fn reset(&mut self) {
        self.preroll_ring.clear();
        self.pending_segments.clear();
        self.last_segment_ended_at = None;
        self.required_hold = Duration::from_millis(0);
        self.onset_captured = false;
        self.captured_onset_preroll.clear();
    }

    pub fn has_pending(&self) -> bool {
        !self.pending_segments.is_empty()
    }

    /// Feed every live 16 kHz mono chunk while in `"listening"` or `"standby"`.
    /// When `vad_speech_active` transitions false -> true, freezes the last 400 ms pre-roll
    /// so opening consonants are never lost!
    pub fn observe_audio(&mut self, chunk: &[f32], vad_speech_active: bool) {
        if vad_speech_active {
            if !self.onset_captured {
                self.onset_captured = true;
                // Snapshot up to 240 ms of clean lead-in right before VAD triggered.
                // (Silero VAD itself keeps ~160 ms lookback; capping at 240 ms avoids overlap echo
                // while guaranteeing crisp unclipped opening plosives like "P", "T", "K", "S".)
                let take = self.preroll_ring.len().min(3_840);
                if take > 0 {
                    let start = self.preroll_ring.len() - take;
                    self.captured_onset_preroll = self.preroll_ring[start..].to_vec();
                } else {
                    self.captured_onset_preroll.clear();
                }
            }
        } else {
            self.onset_captured = false;
            self.preroll_ring.extend_from_slice(chunk);
            if self.preroll_ring.len() > self.preroll_cap {
                let excess = self.preroll_ring.len() - self.preroll_cap;
                self.preroll_ring.drain(..excess);
            }
        }
    }

    /// Ingest newly popped Silero VAD segments and decide whether to finalize immediately
    /// or hold briefly for a mid-sentence continuation.
    ///
    /// Returns `Some(all_segments)` when the turn is complete and ready for final dispatch,
    /// or `None` if holding open for the speaker's next clause.
    pub fn ingest_segments(
        &mut self,
        mut new_segments: Vec<Vec<f32>>,
        mode: TurnDetectionMode,
        interim_hint_text: Option<&str>,
    ) -> Option<Vec<Vec<f32>>> {
        if new_segments.is_empty() {
            return None;
        }

        // Prepend captured pre-roll ONLY onto the very first segment of a fresh turn,
        // and only when the segment itself doesn't already start with substantial quiet lead-in.
        if self.pending_segments.is_empty() && !self.captured_onset_preroll.is_empty() {
            if let Some(first) = new_segments.first_mut() {
                let head_rms = compute_rms(&first[..first.len().min(640)]);
                // If Silero clipped right onto a loud onset (>0.015 RMS in first 40ms), prepend pre-roll!
                if head_rms > 0.015 {
                    let mut combined =
                        Vec::with_capacity(self.captured_onset_preroll.len() + first.len());
                    combined.extend_from_slice(&self.captured_onset_preroll);
                    combined.extend_from_slice(first);
                    *first = combined;
                }
            }
            self.captured_onset_preroll.clear();
        }

        self.pending_segments.extend(new_segments);
        self.onset_captured = false;

        let total_samples: usize = self.pending_segments.iter().map(|s| s.len()).sum();
        if total_samples >= self.max_turn_samples {
            return Some(self.take_pending());
        }

        // Compute adaptive hold window based on mode + acoustic/linguistic completeness.
        let hold_ms = match mode {
            TurnDetectionMode::Fast => 0u64,
            TurnDetectionMode::Patient => 650u64,
            TurnDetectionMode::Smart => {
                let last_seg = self.pending_segments.last().map(|v| v.as_slice()).unwrap_or(&[]);
                let linguistically_open = interim_hint_text
                    .map(is_utterance_linguistically_incomplete)
                    .unwrap_or(false);
                let acoustically_open = has_abrupt_or_trailing_voice_energy(last_seg);

                if linguistically_open {
                    // Speaker paused after "create a storyboard about..." -> hold 950 ms extra
                    // (on top of Silero's 480 ms silence -> ~1,430 ms total natural thinking pause!)
                    950u64
                } else if acoustically_open && total_samples < 16_000 * 6 {
                    // Voice cut off abruptly mid-phrase -> short 380 ms continuation window
                    380u64
                } else {
                    // Crisp completed utterance -> finalize immediately with zero extra lag!
                    0u64
                }
            }
        };

        if hold_ms == 0 {
            Some(self.take_pending())
        } else {
            self.last_segment_ended_at = Some(Instant::now());
            self.required_hold = Duration::from_millis(hold_ms);
            None
        }
    }

    /// Poll during silence frames; once the adaptive hold expires without renewed speech
    /// (OR hard 2.2s cap expires so ambient noise can NEVER deadlock a pending turn!), flushes cleanly!
    pub fn poll_ready(&mut self, vad_speech_active: bool) -> Option<Vec<Vec<f32>>> {
        if self.pending_segments.is_empty() {
            return None;
        }
        if let Some(ended_at) = self.last_segment_ended_at {
            let elapsed = ended_at.elapsed();
            if (!vad_speech_active && elapsed >= self.required_hold)
                || elapsed >= Duration::from_millis(2_200)
            {
                return Some(self.take_pending());
            }
        }
        None
    }

    fn take_pending(&mut self) -> Vec<Vec<f32>> {
        self.last_segment_ended_at = None;
        self.required_hold = Duration::from_millis(0);
        std::mem::take(&mut self.pending_segments)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_incomplete_vs_complete_commands() {
        assert!(is_utterance_linguistically_incomplete("Create a storyboard about"));
        assert!(is_utterance_linguistically_incomplete("Remind me to"));
        assert!(is_utterance_linguistically_incomplete("Open the"));
        assert!(is_utterance_linguistically_incomplete("Search for AI news and"));
        assert!(is_utterance_linguistically_incomplete("Crear una tarea para"));

        assert!(!is_utterance_linguistically_incomplete("Open Telegram"));
        assert!(!is_utterance_linguistically_incomplete("Stop talking"));
        assert!(!is_utterance_linguistically_incomplete("Show my inbox tasks."));
        assert!(!is_utterance_linguistically_incomplete("Volume up"));
    }

    #[test]
    fn prepends_preroll_when_onset_is_clipped_and_holds_incomplete_turns() {
        let mut ctrl = SmartTurnController::new();
        // Feed 300 ms of quiet lead-in audio before speech onset
        ctrl.observe_audio(&vec![0.005f32; 4_800], false);
        // VAD fires on speech onset
        ctrl.observe_audio(&vec![0.10f32; 512], true);

        // Segment starts immediately loud (clipped onset) + incomplete linguistic hint
        let seg1 = vec![0.12f32; 8_000];
        let out1 = ctrl.ingest_segments(
            vec![seg1],
            TurnDetectionMode::Smart,
            Some("Create a storyboard about"),
        );
        // Must hold open rather than cutting off mid-thought!
        assert!(out1.is_none());
        assert!(ctrl.has_pending());

        // User finishes thought: "local AI voice engines"
        let seg2 = vec![0.001f32; 8_000]; // natural quiet taper at end
        let out2 = ctrl.ingest_segments(
            vec![seg2],
            TurnDetectionMode::Smart,
            Some("Create a storyboard about local AI voice engines"),
        );
        let finalized = out2.expect("expected completed turn to finalize immediately");
        assert_eq!(finalized.len(), 2);
        // First segment must contain prepended pre-roll (> 8,000 samples)
        assert!(
            finalized[0].len() > 8_000,
            "expected pre-roll to be prepended, got len={}",
            finalized[0].len()
        );
    }
}
