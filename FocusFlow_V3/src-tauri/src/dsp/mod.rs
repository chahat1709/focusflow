// ═══════════════════════════════════════════════════════════════
//  FocusFlow V3 — Stateful DSP Engine
//
//  Signal chain (per sample, per channel):
//    raw µV → NLMS adaptive notch (50/60Hz) → 4th-order Butterworth
//          → Common Average Reference (CAR) across 4 channels
//          → rolling 4-second window
//
//  Every ~1 second (when AF7 accumulates 256 new samples) we:
//    - run Welch PSD on the CAR-cleaned average of all 4 channels
//    - detect IAF, extract personalized band powers
//    - run artifact detection (EMG, headband-off, blinks)
//    - compute TBR and z-scored focus metric
//    - emit a DspSnapshot
// ═══════════════════════════════════════════════════════════════

pub mod filters;
pub mod nlms;
pub mod artifacts;
pub mod features;
pub mod sleep_pipeline;

use std::collections::{HashMap, VecDeque};
use serde::{Deserialize, Serialize};
use crate::hardware::BrainChunk;

/// Universal channel naming for Muse 2 (4 electrodes + AUX).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Channel {
    TP9,
    AF7,
    AF8,
    TP10,
    AUX,
}

impl Channel {
    /// The four EEG channels used in the CAR reference and PSD math.
    pub const EEG: [Channel; 4] = [Channel::TP9, Channel::AF7, Channel::AF8, Channel::TP10];
}

/// Frequency band definitions (personalized around detected IAF at runtime).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrequencyBands {
    pub delta: (f64, f64),
    pub theta: (f64, f64),
    pub alpha: (f64, f64),
    pub beta:  (f64, f64),
    pub gamma: (f64, f64),
}

impl Default for FrequencyBands {
    fn default() -> Self {
        Self {
            delta: (0.5, 4.0),
            theta: (4.0, 8.0),
            alpha: (8.0, 13.0),
            beta:  (13.0, 30.0),
            gamma: (30.0, 50.0),
        }
    }
}

/// DSP output snapshot (≈1 Hz, sent to the frontend via Tauri event).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DspSnapshot {
    pub timestamp_ms: u64,
    pub focus_metric: f64,
    pub deep_focus_cfc: f64,
    pub tbr: f64,
    pub headband_on: bool,
    pub emg_detected: bool,
    pub blink_count: usize,
    pub band_powers: BandPowers,
    pub mind_state: MindState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BandPowers {
    pub delta: f64,
    pub theta: f64,
    pub alpha: f64,
    pub beta:  f64,
    pub gamma: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MindState {
    Active,
    Neutral,
    Calm,
}

// ── NLMS tuning constants ─────────────────────────────────────
// 6 harmonics × 2 taps = 12 adaptive weights per channel.
// mu = 0.1 gives stable convergence without overshoot.
// deriv_thresh = 50 µV/sample freezes the weights on large
//   transients (blinks, movement) so they don't get corrupted.
const NLMS_HARMONICS: usize = 6;
const NLMS_TAPS: usize = 2;
const NLMS_MU: f64 = 0.1;
const NLMS_DERIV_THRESH: f64 = 50.0;
const POWERLINE_FREQ: f64 = 50.0; // Hz; TODO auto-detect 50 vs 60 from region

/// The stateful DSP engine.
///
/// Persists filter state, NLMS weights, rolling windows, blink
/// adaptation, and baseline calibration across calls — this is
/// what makes the pipeline causal (no look-ahead) and free of
/// chunk-boundary transients.
pub struct SignalProcessor {
    pub fs: f64,
    pub window_size: usize,

    // ── Per-channel state ──
    /// Two cascaded biquad IIR sections → 4th-order Butterworth 1–45 Hz.
    pub filters: HashMap<Channel, (filters::IirFilter, filters::IirFilter)>,
    /// Persistent NLMS adaptive weights (keyed by channel).
    pub nlms_states: HashMap<Channel, nlms::NlmsState>,
    /// Persistent NLMS reference-sinusoid phases (for phase continuity).
    pub nlms_phases: HashMap<Channel, Vec<f64>>,
    /// Final cleaned rolling window per channel (after NLMS+BP+CAR).
    pub windows: HashMap<Channel, VecDeque<f64>>,
    /// Count of new cleaned samples per channel since the last snapshot.
    pub samples_since_snapshot: HashMap<Channel, usize>,

    pub bands: FrequencyBands,
    pub blink_state: artifacts::BlinkDetectorState,
    pub last_snapshot: Option<DspSnapshot>,
    pub baseline: BaselineState,
}

/// 30-second rolling baseline for z-score calibration.
pub struct BaselineState {
    pub tbr_samples: Vec<f64>,
    pub calibrated: bool,
    pub mean: f64,
    pub std: f64,
    /// 30 snapshots × ~1 Hz = 30 seconds of calibration data.
    pub required_samples: usize,
}

impl BaselineState {
    pub fn new() -> Self {
        Self {
            tbr_samples: Vec::with_capacity(30),
            calibrated: false,
            // Sensible pre-calibration defaults (TBR ≈ 1.5 ± 0.5 is
            // typical for a resting adult on Muse 2).
            mean: 1.5,
            std: 0.5,
            required_samples: 30,
        }
    }

    /// Record one TBR observation. Returns true if calibration
    /// just completed on this call.
    pub fn observe(&mut self, tbr: f64) -> bool {
        if self.calibrated || tbr <= 0.0 {
            return false;
        }
        self.tbr_samples.push(tbr);
        if self.tbr_samples.len() >= self.required_samples {
            self.finalize();
            return true;
        }
        false
    }

    fn finalize(&mut self) {
        let n = self.tbr_samples.len() as f64;
        if n < 2.0 { return; }
        self.mean = self.tbr_samples.iter().sum::<f64>() / n;
        let variance = self.tbr_samples.iter()
            .map(|x| (x - self.mean).powi(2))
            .sum::<f64>() / n;
        self.std = variance.sqrt().max(0.01);
        self.calibrated = true;
    }
}

impl SignalProcessor {
    pub fn new(fs: f64, window_size: usize) -> Self {
        let mut filters = HashMap::new();
        let mut nlms_states = HashMap::new();
        let mut nlms_phases = HashMap::new();
        let mut windows = HashMap::new();
        let mut samples_since = HashMap::new();

        for ch in Channel::EEG.iter() {
            filters.insert(*ch, filters::make_bandpass_pair(1.0, 45.0, fs));
            nlms_states.insert(*ch, nlms::NlmsState::new(NLMS_HARMONICS, NLMS_TAPS));
            nlms_phases.insert(*ch, vec![0.0; NLMS_HARMONICS]);
            windows.insert(*ch, VecDeque::with_capacity(window_size));
            samples_since.insert(*ch, 0usize);
        }

        Self {
            fs,
            window_size,
            filters,
            nlms_states,
            nlms_phases,
            windows,
            samples_since_snapshot: samples_since,
            bands: FrequencyBands::default(),
            blink_state: artifacts::BlinkDetectorState::new(),
            last_snapshot: None,
            baseline: BaselineState::new(),
        }
    }

    /// Process one BrainChunk (samples from a single channel)
    /// through the full filter chain. Returns a DspSnapshot
    /// roughly once per second when enough new data is available.
    pub fn process_chunk(&mut self, chunk: BrainChunk) -> Option<DspSnapshot> {
        let dsp_ch = match chunk.channel {
            crate::hardware::Channel::TP9  => Channel::TP9,
            crate::hardware::Channel::AF7  => Channel::AF7,
            crate::hardware::Channel::AF8  => Channel::AF8,
            crate::hardware::Channel::TP10 => Channel::TP10,
            _ => return self.last_snapshot.clone(), // ignore AUX etc.
        };

        // ── Step 1: NLMS adaptive notch (remove 50/60Hz hum) ──
        // Generate the sinusoidal reference for this chunk and
        // run the adaptive kernel. Weights and ref-history are
        // persisted in `self.nlms_states` so the filter keeps
        // learning across chunk boundaries.
        let cleaned_this_ch: Vec<f64> = {
            let state = self.nlms_states.get_mut(&dsp_ch)?;
            let phases = self.nlms_phases.get_mut(&dsp_ch)?;
            let ref_matrix = nlms::generate_ref_matrix(
                chunk.samples_uv.len(), POWERLINE_FREQ, self.fs,
                NLMS_HARMONICS, phases,
            );
            let result = nlms::nlms_adaptive_kernel(
                &chunk.samples_uv, &ref_matrix, &state.ref_history,
                NLMS_TAPS, NLMS_MU, NLMS_DERIV_THRESH, &state.weights,
            );
            state.weights = result.final_weights;
            state.ref_history = result.new_ref_history;
            nlms::check_death_lock(state, result.frozen_count);
            result.cleaned
        };

        // ── Step 2: 4th-order Butterworth bandpass (1–45 Hz) ──
        // Each channel has two cascaded stateful IIR biquads
        // whose internal state persists across chunks.
        let filtered_this_ch: Vec<f64> = {
            let (f1, f2) = self.filters.get_mut(&dsp_ch)?;
            cleaned_this_ch.iter().map(|&s| f2.process_sample(f1.process_sample(s))).collect()
        };

        // ── Step 3: Common Average Reference (CAR) ──
        // Noise that hits all four electrodes equally (e.g.
        // far-field EMI, movement artifacts, 60Hz bleed that
        // NLMS missed) cancels out when we subtract the mean
        // across channels at each sample.
        //
        // Because chunks arrive per-channel, we approximate
        // "instantaneous" CAR by subtracting the mean of the
        // *latest available sample* from each of the 4 channels.
        let n = filtered_this_ch.len();
        let mut car_applied = Vec::with_capacity(n);

        // Build a snapshot of the latest value on every channel
        // (including the one we just received) for the mean.
        let mut latest: Vec<f64> = Vec::with_capacity(4);
        for c in Channel::EEG.iter() {
            if *c == dsp_ch {
                // Use the *last* sample of the freshly filtered chunk
                // for this channel's contribution.
                if let Some(&last) = filtered_this_ch.last() {
                    latest.push(last);
                }
            } else if let Some(win) = self.windows.get(c) {
                if let Some(last) = win.back() {
                    latest.push(*last);
                }
            }
        }
        let common_avg = if !latest.is_empty() {
            latest.iter().sum::<f64>() / latest.len() as f64
        } else {
            0.0
        };

        for &s in &filtered_this_ch {
            car_applied.push(s - common_avg);
        }

        // ── Step 4: Append to rolling window ──
        if let Some(win) = self.windows.get_mut(&dsp_ch) {
            for &s in &car_applied {
                win.push_back(s);
                while win.len() > self.window_size {
                    win.pop_front();
                }
            }
        }
        if let Some(c) = self.samples_since_snapshot.get_mut(&dsp_ch) {
            *c += n;
        }

        // ── Step 5: Throttle FFT to ~1 Hz (AF7-driven) ──
        let af7_new = self.samples_since_snapshot.get(&Channel::AF7).copied().unwrap_or(0);
        if af7_new < 256 {
            return self.last_snapshot.clone();
        }
        // Reset counters for all channels so we don't drift
        for c in Channel::EEG.iter() {
            if let Some(cnt) = self.samples_since_snapshot.get_mut(c) {
                *cnt = 0;
            }
        }

        // ── Step 6: Check all 4 windows are populated enough ──
        for c in Channel::EEG.iter() {
            let win = self.windows.get(c)?;
            if win.len() < 256 { return self.last_snapshot.clone(); }
        }

        // ── Step 7: Build a CAR-cleaned montage average ──
        // Instead of using just AF7, average the 4 channels'
        // windows to reduce single-electrode noise.
        let min_len = Channel::EEG.iter()
            .filter_map(|c| self.windows.get(c).map(|w| w.len()))
            .min()
            .unwrap_or(0);
        let use_len = min_len.min(self.window_size);

        let mut montage = vec![0.0f64; use_len];
        for c in Channel::EEG.iter() {
            if let Some(win) = self.windows.get(c) {
                let offset = win.len() - use_len;
                for (i, m) in montage.iter_mut().enumerate() {
                    *m += win[offset + i];
                }
            }
        }
        let n_ch = Channel::EEG.len() as f64;
        for m in montage.iter_mut() { *m /= n_ch; }

        // ── Step 8: Welch PSD over the montage ──
        let (freqs, psd) = features::welch_psd(&montage, self.fs, 1024);
        if psd.is_empty() {
            return self.last_snapshot.clone();
        }

        // ── Step 9: IAF + personalized band powers ──
        let iaf = features::find_iaf(&freqs, &psd);
        let bands = features::get_iaf_bands(iaf);

        let delta_p = features::band_power(&psd, &freqs, bands.delta.0, bands.delta.1);
        let theta_p = features::band_power(&psd, &freqs, bands.theta.0, bands.theta.1);
        let alpha_p = features::band_power(&psd, &freqs, bands.alpha.0, bands.alpha.1);
        let beta_p  = features::band_power(&psd, &freqs, bands.beta.0,  bands.beta.1);
        let gamma_p = features::band_power(&psd, &freqs, bands.gamma.0, bands.gamma.1);
        let total_power = delta_p + theta_p + alpha_p + beta_p + gamma_p + 1e-10;

        // ── Step 10: Artifact detection ──
        let emg_result = artifacts::detect_emg(&psd, &freqs);
        let headband_on = !artifacts::powerline_antenna_check(&psd, &freqs);

        // Blinks are detected from the two frontal channels (AF7+AF8).
        let af7_vec: Vec<f64> = self.windows.get(&Channel::AF7)
            .map(|w| w.iter().rev().take(1024).rev().cloned().collect())
            .unwrap_or_default();
        let af8_vec: Vec<f64> = self.windows.get(&Channel::AF8)
            .map(|w| w.iter().rev().take(1024).rev().cloned().collect())
            .unwrap_or_default();
        let blink_zones = artifacts::detect_blinks(&af7_vec, &af8_vec, &mut self.blink_state);

        // ── Step 11: TBR + z-scored focus ──
        let tbr = features::compute_tbr(theta_p, beta_p, emg_result.emg_detected);
        self.baseline.observe(tbr);
        let focus = features::tbr_to_focus(tbr, self.baseline.mean, self.baseline.std);

        // ── Step 12: Mind-state classification (uses normalized ratios) ──
        let dr = delta_p / total_power;
        let tr = theta_p / total_power;
        let ar = alpha_p / total_power;
        let br = beta_p  / total_power;

        let mind_state = if !headband_on {
            MindState::Neutral
        } else if br > ar && br > tr && br > dr {
            MindState::Active      // beta dominant → focused/thinking
        } else if ar > br && ar > tr {
            MindState::Calm        // alpha dominant → relaxed/eyes closed
        } else {
            MindState::Neutral
        };

        let snapshot = DspSnapshot {
            timestamp_ms: chunk.timestamp_us / 1000,
            focus_metric: focus,
            deep_focus_cfc: 0.0,
            tbr,
            headband_on,
            emg_detected: emg_result.emg_detected,
            blink_count: blink_zones.len(),
            band_powers: BandPowers {
                delta: dr, theta: tr, alpha: ar, beta: br,
                gamma: gamma_p / total_power,
            },
            mind_state,
        };

        self.last_snapshot = Some(snapshot.clone());
        Some(snapshot)
    }
}
