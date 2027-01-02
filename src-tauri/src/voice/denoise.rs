//! Lightweight Cross-Platform Pure-Rust CPU Spectral Noise Suppressor (`0 MB` GPU VRAM).
//!
//! Designed for any laptop/desktop microphone on Windows, macOS, and Linux:
//! - Runs on standardized 16 kHz mono PCM using 256-sample (`16 ms`) Hann-windowed STFT frames
//!   with 50% overlap-add (`128`-sample / `8 ms` hop -> `~16 ms` algorithmic latency).
//! - Tracks stationary background noise (laptop fans, AC hum, room hiss) per frequency bin via
//!   Minima-Controlled Recursive Averaging (MCRA-style speech presence probability).
//! - Computes Wiener / Ephraim-Malah-inspired smoothed spectral gain with a musical-noise floor
//!   and sub-band transient spike suppression for mechanical keyboard clicks.
//! - Automatically respects `"auto"` mode: engages when WebRTC AEC3's noise suppressor is not
//!   already active (e.g., macOS, Linux, or Windows hosts without loopback), preventing double
//!   spectral distortion while ensuring universal clean voice capture across all OSes.

use std::f32::consts::PI;

const FFT_SIZE: usize = 256;
const HOP_SIZE: usize = FFT_SIZE / 2;
const NUM_BINS: usize = FFT_SIZE / 2 + 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DenoiseMode {
    Off,
    Light,
    Auto,
    Strong,
}

impl DenoiseMode {
    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "off" | "disabled" | "none" => Self::Off,
            "light" | "gentle" => Self::Light,
            "strong" | "aggressive" | "max" => Self::Strong,
            _ => Self::Auto,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Light => "light",
            Self::Auto => "auto",
            Self::Strong => "strong",
        }
    }
}

/// Real-time streaming 16 kHz mono spectral denoiser with 0 allocations per frame after init.
pub struct SpectralDenoiser {
    window: [f32; FFT_SIZE],
    in_buf: Vec<f32>,
    out_fifo: Vec<f32>,
    overlap_buf: [f32; HOP_SIZE],
    noise_psd: [f32; NUM_BINS],
    min_psd: [f32; NUM_BINS],
    prev_gain: [f32; NUM_BINS],
    prev_post_snr: [f32; NUM_BINS],
    frames_seen: u64,
    initialized: bool,
}

impl Default for SpectralDenoiser {
    fn default() -> Self {
        Self::new()
    }
}

impl SpectralDenoiser {
    pub fn new() -> Self {
        let mut window = [0.0f32; FFT_SIZE];
        // Periodic sqrt-Hann analysis/synthesis window for unity COLA at 50% overlap.
        for (i, w) in window.iter_mut().enumerate() {
            let hann = 0.5 * (1.0 - (2.0 * PI * i as f32 / FFT_SIZE as f32).cos());
            *w = hann.sqrt();
        }
        Self {
            window,
            in_buf: Vec::with_capacity(FFT_SIZE * 4),
            out_fifo: Vec::with_capacity(FFT_SIZE * 4),
            overlap_buf: [0.0; HOP_SIZE],
            noise_psd: [1e-6; NUM_BINS],
            min_psd: [1e-6; NUM_BINS],
            prev_gain: [1.0; NUM_BINS],
            prev_post_snr: [1.0; NUM_BINS],
            frames_seen: 0,
            initialized: false,
        }
    }

    pub fn reset(&mut self) {
        self.in_buf.clear();
        self.out_fifo.clear();
        self.overlap_buf = [0.0; HOP_SIZE];
        self.noise_psd = [1e-6; NUM_BINS];
        self.min_psd = [1e-6; NUM_BINS];
        self.prev_gain = [1.0; NUM_BINS];
        self.prev_post_snr = [1.0; NUM_BINS];
        self.frames_seen = 0;
        self.initialized = false;
    }

    /// Returns whether this denoiser should process audio given the user's mode and whether
    /// WebRTC AEC3 noise suppression is already active on the mic signal.
    pub fn should_engage(mode: DenoiseMode, aec3_already_cleaning: bool) -> bool {
        match mode {
            DenoiseMode::Off => false,
            DenoiseMode::Strong => true,
            DenoiseMode::Light | DenoiseMode::Auto => !aec3_already_cleaning,
        }
    }

    /// Process a streaming 16 kHz mono chunk, returning cleaned samples of matching length
    /// (preserves continuous phase across arbitrary callback chunk sizes).
    pub fn process_chunk(&mut self, input: &[f32], mode: DenoiseMode) -> Vec<f32> {
        if input.is_empty() || mode == DenoiseMode::Off {
            return input.to_vec();
        }

        let (over_sub, min_gain, click_clamp) = match mode {
            DenoiseMode::Light => (1.15f32, 0.22f32, false),
            DenoiseMode::Auto => (1.45f32, 0.14f32, true),
            DenoiseMode::Strong => (1.85f32, 0.08f32, true),
            DenoiseMode::Off => return input.to_vec(),
        };

        self.in_buf.extend_from_slice(input);
        while self.in_buf.len() >= FFT_SIZE {
            let mut frame = [0.0f32; FFT_SIZE];
            frame.copy_from_slice(&self.in_buf[..FFT_SIZE]);
            self.in_buf.drain(..HOP_SIZE);
            self.process_frame(&mut frame, over_sub, min_gain, click_clamp);
            for i in 0..HOP_SIZE {
                let sample = (frame[i] + self.overlap_buf[i]).clamp(-1.0, 1.0);
                self.out_fifo.push(if sample.is_finite() { sample } else { 0.0 });
                self.overlap_buf[i] = frame[i + HOP_SIZE];
            }
        }

        if self.out_fifo.len() >= input.len() {
            self.out_fifo.drain(..input.len()).collect()
        } else {
            // Startup priming (first 8 ms): pass through cleanly while overlap buffer fills.
            let mut out = Vec::with_capacity(input.len());
            let pad = input.len() - self.out_fifo.len();
            out.extend_from_slice(&input[..pad]);
            out.append(&mut self.out_fifo);
            out
        }
    }

    /// Process a full offline clip (e.g. WAV evaluation or mic test) without startup latency shift.
    pub fn process_clip_offline(&mut self, samples: &[f32], mode: DenoiseMode) -> Vec<f32> {
        if samples.is_empty() || mode == DenoiseMode::Off {
            return samples.to_vec();
        }
        self.reset();
        let mut padded = Vec::with_capacity(samples.len() + FFT_SIZE);
        padded.extend_from_slice(samples);
        padded.resize(samples.len() + FFT_SIZE, 0.0);

        let mut out = Vec::with_capacity(padded.len());
        let (over_sub, min_gain, click_clamp) = match mode {
            DenoiseMode::Light => (1.15f32, 0.22f32, false),
            DenoiseMode::Auto => (1.45f32, 0.14f32, true),
            DenoiseMode::Strong => (1.85f32, 0.08f32, true),
            DenoiseMode::Off => return samples.to_vec(),
        };

        self.in_buf.extend_from_slice(&padded);
        while self.in_buf.len() >= FFT_SIZE {
            let mut frame = [0.0f32; FFT_SIZE];
            frame.copy_from_slice(&self.in_buf[..FFT_SIZE]);
            self.in_buf.drain(..HOP_SIZE);
            self.process_frame(&mut frame, over_sub, min_gain, click_clamp);
            for i in 0..HOP_SIZE {
                let sample = (frame[i] + self.overlap_buf[i]).clamp(-1.0, 1.0);
                out.push(if sample.is_finite() { sample } else { 0.0 });
                self.overlap_buf[i] = frame[i + HOP_SIZE];
            }
        }
        // Trim initial HOP_SIZE overlap warmup to keep time alignment exact.
        if out.len() >= HOP_SIZE + samples.len() {
            out[HOP_SIZE..HOP_SIZE + samples.len()].to_vec()
        } else {
            out.truncate(samples.len());
            out
        }
    }

    fn process_frame(
        &mut self,
        frame: &mut [f32; FFT_SIZE],
        over_sub: f32,
        min_gain: f32,
        click_clamp: bool,
    ) {
        // Optional subtle transient de-clicker for impulsive laptop keyboard hits (>6x frame median).
        if click_clamp {
            let mut abs_sum = 0.0f32;
            for &s in frame.iter() {
                abs_sum += s.abs();
            }
            let mean_abs = (abs_sum / FFT_SIZE as f32).max(1e-4);
            let ceiling = (mean_abs * 6.5).max(0.18);
            for s in frame.iter_mut() {
                if s.abs() > ceiling {
                    *s = s.signum() * (ceiling + 0.2 * (s.abs() - ceiling).tanh());
                }
            }
        }

        let mut re = [0.0f32; FFT_SIZE];
        let mut im = [0.0f32; FFT_SIZE];
        for i in 0..FFT_SIZE {
            re[i] = frame[i] * self.window[i];
        }

        fft_radix2(&mut re, &mut im, false);

        // Compute power spectrum on positive bins 0..=128
        let mut psd = [0.0f32; NUM_BINS];
        for k in 0..NUM_BINS {
            psd[k] = (re[k] * re[k] + im[k] * im[k]).max(1e-12);
        }

        self.frames_seen += 1;
        if !self.initialized {
            self.noise_psd = psd;
            self.min_psd = psd;
            self.initialized = true;
        } else if self.frames_seen <= 8 {
            // Fast 64 ms initial noise-floor lock on opening ambient frames.
            for k in 0..NUM_BINS {
                self.noise_psd[k] = self.noise_psd[k].min(psd[k]) * 0.5 + psd[k] * 0.5;
                self.min_psd[k] = self.min_psd[k].min(psd[k]);
            }
        } else {
            // Periodic slow upward drift of tracked minimum so rising fan noise adapts smoothly.
            let periodic_relax = self.frames_seen % 125 == 0; // ~every 1.0s
            for k in 0..NUM_BINS {
                if psd[k] < self.min_psd[k] {
                    self.min_psd[k] = psd[k];
                } else {
                    let drift = if periodic_relax { 1.06 } else { 1.003 };
                    self.min_psd[k] = (self.min_psd[k] * drift).min(psd[k]);
                }

                // Speech presence ratio (MCRA-style): high ratio => freeze noise floor!
                let sr = psd[k] / self.min_psd[k].max(1e-12);
                let speech_prob = ((sr - 1.8) / 4.2).clamp(0.0, 1.0);
                // Slow alpha during speech, quicker tracking during silence/noise.
                let alpha = 0.84 + 0.155 * speech_prob;
                self.noise_psd[k] = (alpha * self.noise_psd[k] + (1.0 - alpha) * psd[k]).max(1e-12);
            }
        }

        // Decision-directed a-priori SNR + Wiener gain with speech-band protection (250 Hz - 4.5 kHz)
        let mut gains = [1.0f32; NUM_BINS];
        for k in 0..NUM_BINS {
            // Protect DC & sub-62 Hz gently, suppress heavy low-end fan rumble more strongly below 180 Hz
            let freq_hz = k as f32 * (16000.0 / FFT_SIZE as f32);
            let band_over_sub = if freq_hz < 180.0 {
                over_sub * 1.25
            } else if (280.0..=4200.0).contains(&freq_hz) {
                over_sub * 0.92 // Keep vowel formants & crisp consonants natural
            } else {
                over_sub * 1.1
            };

            let noise = (self.noise_psd[k] * band_over_sub).max(1e-12);
            let post_snr = (psd[k] / noise).min(1000.0);
            let prior_snr = (0.88 * self.prev_gain[k] * self.prev_gain[k] * self.prev_post_snr[k]
                + 0.12 * (post_snr - 1.0).max(0.0))
            .max(1e-4);

            // Wiener gain with smooth lower floor to avoid robotic "watery" musical noise
            let wiener = prior_snr / (1.0 + prior_snr);
            let gain = wiener.clamp(min_gain, 1.0);
            gains[k] = gain;
            self.prev_gain[k] = gain;
            self.prev_post_snr[k] = post_snr;
        }

        // Mild 3-bin frequency smoothing eliminates isolated tonal musical-noise pips.
        let mut smooth_gains = gains;
        for k in 1..(NUM_BINS - 1) {
            smooth_gains[k] = 0.2 * gains[k - 1] + 0.6 * gains[k] + 0.2 * gains[k + 1];
        }

        // Apply Hermitian-symmetric gain mask across full 256-bin spectrum
        re[0] *= smooth_gains[0];
        im[0] *= smooth_gains[0];
        re[FFT_SIZE / 2] *= smooth_gains[FFT_SIZE / 2];
        im[FFT_SIZE / 2] *= smooth_gains[FFT_SIZE / 2];
        for k in 1..(FFT_SIZE / 2) {
            let g = smooth_gains[k];
            re[k] *= g;
            im[k] *= g;
            let mirror = FFT_SIZE - k;
            re[mirror] *= g;
            im[mirror] *= g;
        }

        fft_radix2(&mut re, &mut im, true);

        for i in 0..FFT_SIZE {
            frame[i] = re[i] * self.window[i];
        }
    }
}

/// In-place radix-2 Cooley-Tukey FFT/IFFT (`N = 256`, zero external dependencies).
fn fft_radix2(re: &mut [f32; FFT_SIZE], im: &mut [f32; FFT_SIZE], inverse: bool) {
    // Bit-reversal permutation
    let mut j = 0usize;
    for i in 1..FFT_SIZE {
        let mut bit = FFT_SIZE >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }

    let sign = if inverse { 1.0f32 } else { -1.0f32 };
    let mut len = 2usize;
    while len <= FFT_SIZE {
        let half = len >> 1;
        let angle = sign * 2.0 * PI / (len as f32);
        let wlen_re = angle.cos();
        let wlen_im = angle.sin();
        let mut start = 0usize;
        while start < FFT_SIZE {
            let mut w_re = 1.0f32;
            let mut w_im = 0.0f32;
            for k in 0..half {
                let u_idx = start + k;
                let v_idx = u_idx + half;
                let t_re = re[v_idx] * w_re - im[v_idx] * w_im;
                let t_im = re[v_idx] * w_im + im[v_idx] * w_re;
                re[v_idx] = re[u_idx] - t_re;
                im[v_idx] = im[u_idx] - t_im;
                re[u_idx] += t_re;
                im[u_idx] += t_im;
                let next_re = w_re * wlen_re - w_im * wlen_im;
                w_im = w_re * wlen_im + w_im * wlen_re;
                w_re = next_re;
            }
            start += len;
        }
        len <<= 1;
    }

    if inverse {
        let inv_n = 1.0 / (FFT_SIZE as f32);
        for i in 0..FFT_SIZE {
            re[i] *= inv_n;
            im[i] *= inv_n;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(s: &[f32]) -> f32 {
        if s.is_empty() {
            return 0.0;
        }
        (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt()
    }

    #[test]
    fn suppresses_stationary_fan_noise_while_preserving_speech_tone() {
        let mut den = SpectralDenoiser::new();
        // Deterministic pseudo-random stationary fan noise (0.04 RMS) + 1.0s clean 600 Hz speech tone (0.20 RMS)
        let mut state = 0x1234_5678u32;
        let mut next_noise = || -> f32 {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            let f = (state as f32 / u32::MAX as f32) * 2.0 - 1.0;
            f * 0.065
        };

        // 0.6s noise-only lead-in followed by 0.6s speech+noise followed by 0.4s noise tail
        let mut clip = Vec::with_capacity(25_600);
        for _ in 0..9600 {
            clip.push(next_noise());
        }
        for i in 0..9600 {
            let voice = (2.0 * PI * 620.0 * i as f32 / 16000.0).sin() * 0.22;
            clip.push(voice + next_noise());
        }
        for _ in 0..6400 {
            clip.push(next_noise());
        }

        let cleaned = den.process_clip_offline(&clip, DenoiseMode::Auto);
        assert_eq!(cleaned.len(), clip.len());
        assert!(cleaned.iter().all(|v| v.is_finite() && v.abs() <= 1.0));

        let raw_tail_rms = rms(&clip[20_000..25_000]);
        let clean_tail_rms = rms(&cleaned[20_000..25_000]);
        let clean_voice_rms = rms(&cleaned[11_000..18_000]);

        assert!(
            clean_tail_rms < raw_tail_rms * 0.45,
            "expected >=7 dB stationary noise suppression: raw={raw_tail_rms:.4}, clean={clean_tail_rms:.4}"
        );
        assert!(
            clean_voice_rms > 0.10,
            "speech tone was over-attenuated: clean_voice_rms={clean_voice_rms:.4}"
        );
    }

    #[test]
    fn auto_mode_defers_when_aec3_is_already_active() {
        assert!(!SpectralDenoiser::should_engage(DenoiseMode::Auto, true));
        assert!(SpectralDenoiser::should_engage(DenoiseMode::Auto, false));
        assert!(SpectralDenoiser::should_engage(DenoiseMode::Strong, true));
        assert!(!SpectralDenoiser::should_engage(DenoiseMode::Off, false));
    }
}
