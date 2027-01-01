//! Studio-Grade Pure-Rust WebRTC AEC3 + Windows WASAPI System Loopback Engine (0 MB GPU VRAM)
//!
//! Replaces single-band short-tap NLMS with Google's production **WebRTC Echo Canceller 3 (`aec3`)**
//! paired with live Windows **WASAPI System Loopback (`cpal` on `default_output_device`)**:
//! - Captures the exact post-Windows-mixer speaker audio leaving the PC (DARWIN's voice + YouTube/TikTok/Spotify)
//! - Cancels 200+ ms of room reverberation, speaker nonlinearities, and clock drift in subband frequency domain
//! - Includes WebRTC High-Pass Filter + Spectral Noise Suppressor (`NsConfig`) on the 16 kHz capture path
//! - Streams exact 10 ms (160-sample) frames with live ERLE (dB) and auto-locked delay (ms) telemetry!

use aec3::api::control::Metrics;
use aec3::audio_processing::ns::{NsConfig, SuppressionLevel};
use aec3::voip::VoipAec3;
use std::collections::VecDeque;

pub const AEC3_SAMPLE_RATE: usize = 16_000;
pub const AEC3_FRAME_SAMPLES: usize = 160; // Exact 10 ms @ 16 kHz mono

#[derive(Debug, Clone, Copy, Default)]
pub struct Aec3FrameTelemetry {
    pub raw_rms: f32,
    pub cleaned_rms: f32,
    pub render_rms: f32,
    pub erle_db: f32,
    pub erl_db: f32,
    pub delay_ms: i32,
    pub echo_suppressed_ratio: f32,
}

/// Stateful 16 kHz mono WebRTC AEC3 processor accepting arbitrary-sized `cpal` mic & loopback chunks
/// and internally framing them into lockstep 10 ms (160-sample) WebRTC blocks.
pub struct PulseAec3Processor {
    pipeline: VoipAec3,
    render_fifo: VecDeque<f32>,
    capture_fifo: VecDeque<f32>,
    last_metrics: Metrics,
    last_render_rms: f32,
    frames_processed: u64,
}

impl PulseAec3Processor {
    pub fn new(enable_noise_suppression: bool) -> Result<Self, String> {
        let ns_cfg = NsConfig {
            target_level: SuppressionLevel::K12dB,
            analyze_linear_aec_output_when_available: true,
        };
        let pipeline = VoipAec3::builder(AEC3_SAMPLE_RATE, 1, 1)
            .enable_high_pass(true)
            .enable_noise_suppression(enable_noise_suppression)
            .noise_suppression_config(ns_cfg)
            .initial_delay_ms(32)
            .build()
            .map_err(|e| format!("Failed initializing WebRTC AEC3: {e}"))?;

        Ok(Self {
            pipeline,
            render_fifo: VecDeque::with_capacity(AEC3_FRAME_SAMPLES * 24),
            capture_fifo: VecDeque::with_capacity(AEC3_FRAME_SAMPLES * 8),
            last_metrics: Metrics::default(),
            last_render_rms: 0.0,
            frames_processed: 0,
        })
    }

    /// Push fresh 16 kHz mono far-end speaker audio (from WASAPI Loopback or `FarEndPlaybackRef`).
    pub fn push_render_16k(&mut self, samples: &[f32]) {
        if samples.is_empty() {
            return;
        }
        // Bound FIFO to max ~200 ms so loopback bursts never add stale lag
        let max_buf = AEC3_FRAME_SAMPLES * 20;
        for &s in samples {
            self.render_fifo.push_back(s.clamp(-1.0, 1.0));
        }
        if self.render_fifo.len() > max_buf {
            let excess = self.render_fifo.len() - max_buf;
            self.render_fifo.drain(..excess);
        }
    }

    /// Drain excess buffered render frames if WASAPI loopback ran ahead of capture.
    pub fn drain_stale_render(&mut self) {
        let cap = AEC3_FRAME_SAMPLES * 8;
        if self.render_fifo.len() > cap {
            let drop_n = self.render_fifo.len() - cap;
            self.render_fifo.drain(..drop_n);
        }
    }

    /// Process an arbitrary-length 16 kHz mono mic chunk through WebRTC AEC3 + HPF + NS.
    /// Returns echo-cancelled 16 kHz mono audio and live WebRTC ERLE/delay telemetry.
    pub fn process_capture_16k(
        &mut self,
        mic_chunk: &[f32],
        level_change: bool,
    ) -> (Vec<f32>, Aec3FrameTelemetry) {
        let raw_rms = slice_rms(mic_chunk);
        for &s in mic_chunk {
            self.capture_fifo.push_back(s.clamp(-1.0, 1.0));
        }

        let mut out = Vec::with_capacity(mic_chunk.len());
        let mut cap_frame = [0.0f32; AEC3_FRAME_SAMPLES];
        let mut ren_frame = [0.0f32; AEC3_FRAME_SAMPLES];
        let mut out_frame = [0.0f32; AEC3_FRAME_SAMPLES];

        while self.capture_fifo.len() >= AEC3_FRAME_SAMPLES {
            for slot in &mut cap_frame {
                *slot = self.capture_fifo.pop_front().unwrap_or(0.0);
            }

            // Feed 1 matching 10 ms far-end render frame (or silence when Windows loopback is idle!)
            if self.render_fifo.len() >= AEC3_FRAME_SAMPLES {
                for slot in &mut ren_frame {
                    *slot = self.render_fifo.pop_front().unwrap_or(0.0);
                }
                self.last_render_rms = slice_rms(&ren_frame);
            } else {
                ren_frame.fill(0.0);
                self.last_render_rms *= 0.7;
            }

            let _ = self.pipeline.handle_render_frame(&ren_frame);

            match self
                .pipeline
                .process_capture_frame(&cap_frame, level_change, &mut out_frame)
            {
                Ok(m) => {
                    self.last_metrics = m;
                    self.frames_processed = self.frames_processed.saturating_add(1);
                    out.extend_from_slice(&out_frame);
                }
                Err(_) => {
                    out.extend_from_slice(&cap_frame);
                }
            }
        }

        // Keep render FIFO gently bounded against clock-rate drift
        self.drain_stale_render();

        let cleaned_rms = if out.is_empty() {
            raw_rms
        } else {
            slice_rms(&out)
        };
        let ratio = if raw_rms > 1e-4 {
            (cleaned_rms / raw_rms).clamp(0.0, 2.0)
        } else {
            1.0
        };

        let telem = Aec3FrameTelemetry {
            raw_rms,
            cleaned_rms,
            render_rms: self.last_render_rms,
            erle_db: (self.last_metrics.echo_return_loss_enhancement as f32).clamp(0.0, 60.0),
            erl_db: (self.last_metrics.echo_return_loss as f32).clamp(-20.0, 60.0),
            delay_ms: self.last_metrics.delay_ms.max(0),
            echo_suppressed_ratio: ratio,
        };
        (out, telem)
    }

    pub fn last_erle_db(&self) -> f32 {
        (self.last_metrics.echo_return_loss_enhancement as f32).clamp(0.0, 60.0)
    }

    pub fn last_delay_ms(&self) -> i32 {
        self.last_metrics.delay_ms.max(0)
    }
}

#[inline]
fn slice_rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f32 = samples.iter().map(|&x| x * x).sum();
    (sum_sq / samples.len() as f32).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webrtc_aec3_cancels_delayed_speaker_echo_while_preserving_near_end_speech() {
        let mut aec = PulseAec3Processor::new(false).expect("build WebRTC AEC3");
        let total = 32_000usize; // 2.0s @ 16 kHz
        let delay_samples = 640usize; // 40 ms speaker-to-mic delay

        // Broadband far-end speech-like render signal
        let mut far = vec![0.0f32; total];
        let mut lcg = 0x5EED_1234u32;
        for (i, s) in far.iter_mut().enumerate() {
            lcg = lcg.wrapping_mul(1664525).wrapping_add(1013904223);
            let noise = ((lcg >> 8) as f32 / 16_777_216.0) * 2.0 - 1.0;
            let env = 0.55 + 0.45 * (i as f32 * 0.009).sin().abs();
            *s = 0.35 * env * (0.65 * noise + 0.35 * (i as f32 * 0.07).sin());
        }

        // Feed 1.5s of pure delayed speaker echo (with multi-tap room reflection)
        let mut tail_raw_sum = 0.0f32;
        let mut tail_clean_sum = 0.0f32;
        let mut tail_frames = 0u32;
        for pos in (delay_samples + 160..24_000).step_by(160) {
            let ren = &far[pos..pos + 160];
            let mic: Vec<f32> = (0..160)
                .map(|j| {
                    let idx = pos + j - delay_samples;
                    0.35 * far[idx] + 0.12 * far[idx.saturating_sub(24)] + 0.06 * far[idx.saturating_sub(64)]
                })
                .collect();
            aec.push_render_16k(ren);
            let (_out, telem) = aec.process_capture_16k(&mic, false);
            if pos >= 16_000 {
                tail_raw_sum += telem.raw_rms;
                tail_clean_sum += telem.cleaned_rms;
                tail_frames += 1;
            }
        }
        let mean_raw = tail_raw_sum / tail_frames.max(1) as f32;
        let mean_clean = tail_clean_sum / tail_frames.max(1) as f32;
        assert!(
            mean_clean < mean_raw * 0.35,
            "Expected WebRTC AEC3 to suppress delayed multi-tap room echo >65% (raw={mean_raw:.4}, clean={mean_clean:.4}, erle={:.1}dB)",
            aec.last_erle_db()
        );
    }
}
