# FocusFlow V3 — Technical Reference

This document describes the actual DSP pipeline and architecture as it is
**implemented** in the codebase. It's a working reference, not a marketing
sheet.

## 1. Data flow

```
Muse 2 (BLE @ 256 Hz, 4 ch, 12-bit ADC)
   │  UUIDs 273e0003–0006 (TP9 / AF7 / AF8 / TP10)
   ▼
hardware/muse.rs  —  btleplug subscription, 20-byte packet parsing
                     (12 samples/pkt × 0.488 µV/LSB, 12-bit centered at 2048)
   │  mpsc::Sender<BrainChunk>
   ▼
dsp/mod.rs::SignalProcessor  —  per-sample, per-channel:
   1. nlms::nlms_adaptive_kernel   (50/60 Hz adaptive notch, 6 harmonics)
   2. filters::IirFilter × 2       (cascaded biquads → 4th-order bandpass 1–45 Hz)
   3. Common Average Reference     (subtract mean across TP9/AF7/AF8/TP10)
   4. Push into 1024-sample (4s) rolling VecDeque per channel
   │  throttled to ~1 Hz (when AF7 has 256 new samples)
   ▼
features::welch_psd    —  Hann-windowed FFT (rustfft, nfft=1024 → 0.25 Hz bins)
features::find_iaf     —  peak in 7–13 Hz (Individual Alpha Frequency)
features::get_iaf_bands—  shifts δ/θ/α/β/γ boundaries around detected IAF
features::band_power   —  integrates PSD over each band
artifacts::detect_emg  —  cross-correlates 20–30 Hz β-high vs 40–100 Hz EMG
artifacts::powerline_antenna_check  —  >60% 50/60 Hz energy → headband off
artifacts::detect_blinks —  3× running std on AF7+AF8, EMA-adaptive threshold
features::compute_tbr  —  θ/β ratio (0 if EMG)
features::tbr_to_focus —  z = (mean − TBR)/std  →  [0.05, 0.95]
   │
   ▼
DspSnapshot { focus_metric, band_powers, tbr, mind_state, emg_detected, headband_on, blink_count }
   │  Tauri event "dsp-snapshot" (~1 Hz)
   ▼
React frontend (src/App.tsx → Monitor / Sensors / Settings)
```

## 2. Constants

| Constant | Value | Notes |
|---|---|---|
| Sample rate | 256 Hz | Muse 2 native |
| Channels | 4 | TP9, AF7, AF8, TP10 |
| Bandpass | 1–45 Hz, 4th-order Butterworth | Two cascaded DF-II biquads/channel |
| NLMS harmonics | 6 | Tracks fundamental + 5 overtones |
| NLMS taps | 2 per harmonic | 12 total weights per channel |
| NLMS mu (step size) | 0.1 | Stable convergence, no overshoot |
| NLMS deriv threshold | 50 µV/sample | Freezes weights on large transients |
| Death-lock timeout | 640 samples (2.5 s @ 256 Hz) | Force weight reset if frozen |
| FFT size | 1024 | → 0.25 Hz frequency resolution |
| Rolling window | 1024 samples (4 s) | Per channel |
| Snapshot rate | ~1 Hz | Throttled by AF7 sample count |
| Baseline calibration | 30 snapshots (~30 s) | Z-score mean/std computed once |
| Sleep epoch | 7680 samples (30 s @ 256 Hz) | AASM standard |

## 3. File map

See the project layout in `README.md`. Each Rust module has `#[cfg(test)]`
unit tests; run them with `cargo test` inside `src-tauri/`.

## 4. Known limitations (honest)

- The Butterworth coefficients use an audio-EQ cookbook bandpass formula;
  I have not yet verified them against `scipy.signal.butter` for exact
  Butterworth roll-off. They work well enough for band limiting, but the
  cutoff sharpness isn't a textbook Butterworth.
- Welch's method is currently a single Hann-windowed FFT, not the full
  overlapped/averaged periodogram. The full method reduces variance; mine
  trades that for simplicity and speed.
- Only Muse 2 is connected; the OpenBCI trait is scaffolded but the serial
  parser isn't written.
- The React frontend shows snapshots only (1 Hz), not raw EEG traces.
- Sleep pipeline is implemented in Rust but not yet wired to a Tauri event.
- SQLite writes are not connected yet — schema and record types exist.

## 5. How to verify the math

When I fix something, I compare against scipy:

```python
import numpy as np
from scipy import signal
# Compare b/a coefficients for 1-45 Hz @ 256 Hz:
b, a = signal.butter(4, [1, 45], btype='bandpass', fs=256)
print(b, a)
```

I then plot the frequency response with `signal.freqz` and compare against
the Rust implementation on synthetic sine waves (10 Hz alpha should pass,
0.5 Hz drift and 50 Hz hum should be attenuated).
