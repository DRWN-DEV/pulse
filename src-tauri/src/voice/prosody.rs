//! Dynamic Affective Prosody & Human Speech Cadence Engine (Pure Rust, <0.05 ms/clause).
//! Gives DARWIN genuine emotional nuance, dry British wit, natural breathing rhythm,
//! and studio baritone presence — with ZERO GPU cost and ZERO latency overhead.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VocalEmotion {
    /// Warm, welcoming, poised British butler tone (greetings, completions, reassurance)
    Warm,
    /// Dry understated British wit, playful irony, subtle amusement
    Wry,
    /// Crisp, urgent, authoritative focus (alerts, errors, deadlines, warnings)
    Tactical,
    /// Measured, reflective, unhurried cadence (questions, deep analysis, caveats)
    Thoughtful,
    /// Signature composed, velvety British AI butler poise
    Composed,
}

#[derive(Debug, Clone, Copy)]
pub struct ProsodyPlan {
    pub emotion: VocalEmotion,
    /// Pocket TTS FlowLM sampling temperature (higher = richer pitch inflection & emotional sweep)
    pub temperature: f32,
    /// Subtle cadence multiplier applied on top of user's base speed (0.96 - 1.04)
    pub speed_bias: f32,
    /// Dynamic chest body EQ trim (dB) added to HoloStudioDsp v2 for emotional weight
    pub chest_body_db: f32,
    /// Natural human breath pause (ms) appended cleanly after this clause
    pub post_pause_ms: u32,
}

/// Analyze a spoken English clause in <50 microseconds and produce an affective prosody plan.
pub fn plan_clause_prosody(text: &str, expressive: bool) -> ProsodyPlan {
    if !expressive {
        return ProsodyPlan {
            emotion: VocalEmotion::Composed,
            temperature: 0.46,
            speed_bias: 1.0,
            chest_body_db: 0.6,
            post_pause_ms: 130,
        };
    }

    let trimmed = text.trim();
    let lower = trimmed.to_ascii_lowercase();

    // 1. Tactical / Urgent / Warning register (crisp, focused, zero pitch drift)
    let tactical_hits = [
        "warning",
        "alert",
        "critical",
        "error",
        "failed",
        "failure",
        "overdue",
        "urgent",
        "immediately",
        "caution",
        "attention",
        "unable to",
        "blocked",
        "offline",
        "crashed",
        "red alert",
    ];
    if tactical_hits.iter().any(|k| lower.contains(k)) {
        return ProsodyPlan {
            emotion: VocalEmotion::Tactical,
            temperature: 0.46,
            speed_bias: 1.0,
            chest_body_db: 0.5,
            post_pause_ms: 110,
        };
    }

    // 2. Dry British Wit / Playful Amusement register (subtle lift, capped <= 0.60 so zero stutters/pitch jumps!)
    let wry_hits = [
        "i do try",
        "if i may",
        "as always",
        "naturally",
        "presumably",
        "one might say",
        "rather ",
        "quite ",
        "splendid",
        "fascinating",
        "bold choice",
        "ambitious",
        "shall we",
        "dare i say",
        "against my better",
        "for once",
        "charming",
        "clever",
        "brilliant",
    ];
    if wry_hits.iter().any(|k| lower.contains(k))
        || trimmed.contains("...")
        || trimmed.ends_with('!')
    {
        return ProsodyPlan {
            emotion: VocalEmotion::Wry,
            temperature: 0.54,
            speed_bias: 1.0,
            chest_body_db: 0.8,
            post_pause_ms: 165,
        };
    }

    // 3. Warm / Welcoming / Gracious Butler register
    let warm_hits = [
        "good morning",
        "good afternoon",
        "good evening",
        "welcome back",
        "at your service",
        "very good",
        "right away",
        "consider it done",
        "pleasure",
        "gladly",
        "certainly",
        "all set",
        "done, sir",
        "online and",
        "ready, sir",
        "standing by",
        "taken care of",
    ];
    if warm_hits.iter().any(|k| lower.contains(k)) {
        return ProsodyPlan {
            emotion: VocalEmotion::Warm,
            temperature: 0.52,
            speed_bias: 1.0,
            chest_body_db: 0.9,
            post_pause_ms: 155,
        };
    }

    // 4. Thoughtful / Reflective / Analytical register
    let thoughtful_hits = [
        "however",
        "actually",
        "interestingly",
        "worth noting",
        "keep in mind",
        "on the other hand",
        "i'm afraid",
        "it appears",
        "it seems",
        "let me check",
        "perhaps",
        "recommend",
        "suggest",
    ];
    if trimmed.ends_with('?') || thoughtful_hits.iter().any(|k| lower.contains(k)) {
        return ProsodyPlan {
            emotion: VocalEmotion::Thoughtful,
            temperature: 0.50,
            speed_bias: 1.0,
            chest_body_db: 0.7,
            post_pause_ms: 175,
        };
    }

    // 5. Default: Composed, crisp, pitch-locked authentic Paul Bettany J.A.R.V.I.S. poise
    ProsodyPlan {
        emotion: VocalEmotion::Composed,
        temperature: 0.50,
        speed_bias: 1.0,
        chest_body_db: 0.7,
        post_pause_ms: 145,
    }
}

/// Shape written clause punctuation so Pocket TTS produces organic human micro-pauses
/// WITHOUT tokenizer stutter triggers (ellipses, repeated punctuation, duplicate words, trailing commas).
pub fn shape_human_speech_cadence(clause: &str) -> String {
    let mut s = clause.trim().to_string();
    if s.is_empty() {
        return s;
    }
    // Ellipses, em-dashes & spaced hyphens -> clean single comma pause (prevents FlowLM attention stutters!)
    s = s
        .replace("...", ",")
        .replace('…', ",")
        .replace(" — ", ", ")
        .replace('—', ", ")
        .replace(" – ", ", ")
        .replace(" -- ", ", ")
        .replace("--", ", ");
    // Semicolons become clean breath pauses; strip quotes/parens that disrupt SentencePiece alignment
    s = s
        .replace("; ", ", ")
        .replace(['"', '“', '”', '(', ')', '[', ']'], " ");

    // Collapse accidental consecutive duplicate words ("the the" -> "the") and extra whitespace
    let mut deduped: Vec<&str> = Vec::new();
    for word in s.split_whitespace() {
        let cur_clean = word
            .trim_matches(|c: char| !c.is_alphanumeric() && c != '\'')
            .to_ascii_lowercase();
        let prev_clean = deduped
            .last()
            .map(|w| {
                w.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'')
                    .to_ascii_lowercase()
            })
            .unwrap_or_default();
        if !cur_clean.is_empty() && cur_clean == prev_clean {
            continue;
        }
        deduped.push(word);
    }
    let mut out = deduped.join(" ");
    // Clean up stray punctuation spacing (" ,", ",,", ",.")
    out = out
        .replace(" ,", ",")
        .replace(" .", ".")
        .replace(" ?", "?")
        .replace(" !", "!")
        .replace(",,", ",")
        .replace("..", ".")
        .replace(",.", ".")
        .replace(".,", ".")
        .trim()
        .to_string();
    if out.is_empty() {
        return out;
    }
    // Never end a clause on a bare comma or colon (Pocket TTS hallucinates trailing words after dangling commas!)
    if matches!(out.chars().last(), Some(',' | ':' | ';')) {
        out.pop();
        out = out.trim_end().to_string();
    }
    if !matches!(out.chars().last(), Some('.' | '!' | '?')) {
        out.push('.');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_butler_emotions_and_temperatures_cleanly() {
        let warm = plan_clause_prosody("Good evening, sir. Consider it done.", true);
        assert_eq!(warm.emotion, VocalEmotion::Warm);
        assert!(warm.temperature >= 0.50 && warm.temperature <= 0.55);
        assert!(warm.chest_body_db >= 0.8);
        assert_eq!(warm.speed_bias, 1.0);

        let wry = plan_clause_prosody("If I may say so, sir, that's a rather ambitious schedule!", true);
        assert_eq!(wry.emotion, VocalEmotion::Wry);
        assert!(wry.temperature >= 0.52 && wry.temperature <= 0.56);

        let tactical = plan_clause_prosody("Warning: two high-priority tasks are overdue.", true);
        assert_eq!(tactical.emotion, VocalEmotion::Tactical);
        assert!(tactical.temperature <= 0.48);
        assert_eq!(tactical.speed_bias, 1.0);

        let thoughtful = plan_clause_prosody("Would you like me to draft the captions as well?", true);
        assert_eq!(thoughtful.emotion, VocalEmotion::Thoughtful);
    }

    #[test]
    fn shapes_human_cadence_and_preserves_terminal_intonation() {
        assert_eq!(
            shape_human_speech_cadence("Right away — all systems are nominal"),
            "Right away, all systems are nominal."
        );
        assert_eq!(
            shape_human_speech_cadence("Shall we begin?"),
            "Shall we begin?"
        );
        assert_eq!(
            shape_human_speech_cadence("Checking the the schedule... all set,"),
            "Checking the schedule, all set."
        );
    }
}
