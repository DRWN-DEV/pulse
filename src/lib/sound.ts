// Crisp synthesized Web Audio sound cues (zero external audio files needed)
let audioCtx: AudioContext | null = null;

function ctx(): AudioContext | null {
  if (typeof window === "undefined") return null;
  if (!audioCtx) {
    const AudioCtor =
      window.AudioContext ||
      (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
    if (AudioCtor) audioCtx = new AudioCtor();
  }
  if (audioCtx && audioCtx.state === "suspended") {
    void audioCtx.resume();
  }
  return audioCtx;
}

export function playCompletionChime(enabled: boolean, combo = 1) {
  if (!enabled) return;
  const c = ctx();
  if (!c) return;
  const now = c.currentTime;
  const pitchBoost = Math.pow(1.06, Math.min(combo - 1, 8));
  [587.33 * pitchBoost, 880 * pitchBoost, combo >= 3 ? 1174.66 * pitchBoost : 0]
    .filter((f) => f > 0)
    .forEach((freq, idx) => {
      const osc = c.createOscillator();
      const gain = c.createGain();
      osc.type = combo >= 3 ? "triangle" : "sine";
      osc.frequency.setValueAtTime(freq, now + idx * 0.055);
      gain.gain.setValueAtTime(0.001, now + idx * 0.055);
      gain.gain.exponentialRampToValueAtTime(0.085, now + idx * 0.055 + 0.014);
      gain.gain.exponentialRampToValueAtTime(0.0001, now + idx * 0.055 + 0.28);
      osc.connect(gain);
      gain.connect(c.destination);
      osc.start(now + idx * 0.055);
      osc.stop(now + idx * 0.055 + 0.3);
    });
}

export function playFocusDoneBell(enabled: boolean) {
  if (!enabled) return;
  const c = ctx();
  if (!c) return;
  const now = c.currentTime;
  [523.25, 659.25, 783.99, 1046.5].forEach((freq, idx) => {
    const osc = c.createOscillator();
    const gain = c.createGain();
    osc.type = "triangle";
    osc.frequency.setValueAtTime(freq, now + idx * 0.09);
    gain.gain.setValueAtTime(0.001, now + idx * 0.09);
    gain.gain.exponentialRampToValueAtTime(0.09, now + idx * 0.09 + 0.02);
    gain.gain.exponentialRampToValueAtTime(0.0001, now + idx * 0.09 + 0.55);
    osc.connect(gain);
    gain.connect(c.destination);
    osc.start(now + idx * 0.09);
    osc.stop(now + idx * 0.09 + 0.6);
  });
}

// Gentle brown-noise focus ambience generator
let ambientNodes: { source: AudioBufferSourceNode; gain: GainNode } | null = null;

export function setFocusAmbience(active: boolean) {
  const c = ctx();
  if (!c) return;
  if (!active) {
    if (ambientNodes) {
      try {
        ambientNodes.gain.gain.exponentialRampToValueAtTime(0.0001, c.currentTime + 0.2);
        ambientNodes.source.stop(c.currentTime + 0.25);
      } catch {
        // ignore already stopped
      }
      ambientNodes = null;
    }
    return;
  }
  if (ambientNodes) return;
  const length = c.sampleRate * 3;
  const buffer = c.createBuffer(1, length, c.sampleRate);
  const data = buffer.getChannelData(0);
  let lastOut = 0;
  for (let i = 0; i < length; i++) {
    const white = Math.random() * 2 - 1;
    data[i] = (lastOut + 0.02 * white) / 1.02;
    lastOut = data[i];
    data[i] *= 1.8;
  }
  const source = c.createBufferSource();
  source.buffer = buffer;
  source.loop = true;
  const filter = c.createBiquadFilter();
  filter.type = "lowpass";
  filter.frequency.value = 340;
  const gain = c.createGain();
  gain.gain.value = 0.04;
  source.connect(filter);
  filter.connect(gain);
  gain.connect(c.destination);
  source.start();
  ambientNodes = { source, gain };
}
