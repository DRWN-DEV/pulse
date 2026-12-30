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
            temperature: 0.60,
            speed_bias: 1.0,
            chest_body_db: 0.8,
            post_pause_ms: 130,
        };
    }

    let trimmed = text.trim();
    let lower = trimmed.to_ascii_lowercase();

    // 1. Tactical / Urgent / Warning register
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
            temperature: 0.58,
            speed_bias: 1.03,
            chest_body_db: 0.6,
            post_pause_ms: 110,
        };
    }

    // 2. Dry British Wit / Playful Amusement register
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
            temperature: 0.69,
            speed_bias: 0.99,
            chest_body_db: 1.0,
            post_pause_ms: 175,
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
            temperature: 0.66,
            speed_bias: 0.99,
            chest_body_db: 1.2,
            post_pause_ms: 165,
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
            temperature: 0.64,
            speed_bias: 1.0,
            chest_body_db: 0.9,
            post_pause_ms: 190,
        };
    }

    // 5. Default: Composed, crisp, authentic J.A.R.V.I.S. poise (tight speaker-identity lock!)
    ProsodyPlan {
        emotion: VocalEmotion::Composed,
        temperature: 0.63,
        speed_bias: 1.0,
        chest_body_db: 0.9,
        post_pause_ms: 150,
    }
}

/// Shape written clause punctuation slightly so Pocket TTS produces organic human micro-pauses
/// and expressive vocal inflection instead of rushed monotonic reading.
pub fn shape_human_speech_cadence(clause: &str) -> String {
    let mut s = clause.trim().to_string();
    if s.is_empty() {
        return s;
    }
    // Em-dashes & spaced hyphens -> comma-pause rhythm Pocket TTS phrases naturally with subtle pitch lift
    s = s.replace(" — ", ", ").replace("—", ", ").replace(" – ", ", ");
    // Semicolons become clean breath pauses
    s = s.replace("; ", ", ");
    // Ensure a crisp terminal cadence mark so Pocket TTS lands with natural falling/rising intonation
    if !matches!(s.chars().last(), Some('.' | '!' | '?' | ',' | ':')) {
        s.push('.');
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_butler_emotions_and_temperatures_cleanly() {
        let warm = plan_clause_prosody("Good evening, sir. Consider it done.", true);
        assert_eq!(warm.emotion, VocalEmotion::Warm);
        assert!(warm.temperature >= 0.64);
        assert!(warm.chest_body_db >= 1.0);

        let wry = plan_clause_prosody("If I may say so, sir, that's a rather ambitious schedule!", true);
        assert_eq!(wry.emotion, VocalEmotion::Wry);
        assert!(wry.temperature >= 0.67);

        let tactical = plan_clause_prosody("Warning: two high-priority tasks are overdue.", true);
        assert_eq!(tactical.emotion, VocalEmotion::Tactical);
        assert!(tactical.temperature < 0.61);
        assert!(tactical.speed_bias > 1.0);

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
    }
}
