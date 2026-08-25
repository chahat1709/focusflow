# FocusFlow V3 — Real-Time Brain-Computer Interface

> **Status:** 🚧 Active student project · Rust/Tauri rewrite in progress
>
> A desktop app that reads raw EEG from an **InteraXon Muse 2** headband over
> Bluetooth Low Energy, runs a custom DSP pipeline, and shows a live "focus
> metric" — built for learning about signal processing and BCI systems.

## What this actually does (honest version)

FocusFlow connects to a Muse 2 headband and streams 4 channels of raw EEG at
256 Hz. Each sample goes through a signal-processing pipeline I built while
learning DSP:

1. **NLMS adaptive notch filter** — tracks and cancels 50 Hz (India/EU) or
   60 Hz (US/Japan) mains hum with 6 harmonics. Includes a "death-lock" timeout
   that resets the weights if the filter freezes during a transient (like a
   blink).
2. **4th-order Butterworth bandpass (1–45 Hz)** — implemented as two cascaded
   Direct-Form-II Transposed biquads per channel, with persistent state so
   chunk boundaries don't cause filter glitches.
3. **Common Average Reference (CAR)** — subtracts the mean across all 4
   electrodes to cancel global noise that hits every sensor equally.
4. **Welch power spectral density** with a Hanning window (nfft=1024 → 0.25 Hz
   resolution) over a 4-second rolling window.
5. **Individual Alpha Frequency (IAF)** — finds your personal alpha peak
   (7–13 Hz) and shifts θ/α/β band boundaries around it instead of using
   one-size-fits-all ranges.
6. **Artifact detection**:
   - **EMG cross-correlation** — flags jaw-clench "fake focus" by checking for
     simultaneous spikes in 20–30 Hz (β bleed) and 40–100 Hz (pure muscle).
   - **Powerline-antenna check** — if >60% of the power is in the 50/60 Hz
     bins, the headband is off the head.
   - **Adaptive blink detector** — uses a running std on AF7+AF8 with an EMA
     that adapts to each person.
7. **Theta/Beta Ratio (TBR)** with EMG gating, then a **30-second rolling
   z-score baseline** that maps TBR into a 0–95% focus score.

The frontend is **React + Tauri**, with a glassmorphic dark-mode dashboard
(see screenshots). It runs at ~1 Hz update rate for the metrics to keep the UI
smooth.

## Research context

I'm testing a hypothesis that rolling z-score calibration + IAF-personalized
bands gives more stable long-term focus scores than the Muse SDK's default
metrics, which reportedly drift >30% over 20 minutes. Target latency: <50 ms
end-to-end. (This is an ongoing learning project, not peer-reviewed.)

## Project layout

```
focusflow/
├── production_server.py     # V2.3 Python prototype (works, but PyInstaller
├── muse_ble.py              #   builds a 280MB AV-flagged EXE — kept for reference)
├── database.py, reporting.py
├── dashboard.html           # V2 frontend (vanilla JS + Chart.js)
├── dashboard_therapeutic.js
│
└── FocusFlow_V3/            # ★ Active V3 rewrite (Rust/Tauri/React)
    ├── src/                 # React frontend
    │   ├── App.tsx
    │   ├── main.tsx
    │   ├── types.ts
    │   └── components/
    │       ├── Sidebar.tsx
    │       ├── Monitor.tsx
    │       └── ConnectModal.tsx
    ├── src-tauri/           # Rust backend
    │   └── src/
    │       ├── lib.rs               # Tauri wiring, IPC commands
    │       ├── hardware/
    │       │   ├── mod.rs           # HeadsetProvider trait (vendor-agnostic)
    │       │   └── muse.rs          # btleplug BLE connector for Muse 2
    │       ├── dsp/
    │       │   ├── mod.rs           # Stateful SignalProcessor
    │       │   ├── filters.rs       # Biquad IIR + Butterworth bandpass
    │       │   ├── nlms.rs          # NLMS adaptive notch + death lock
    │       │   ├── artifacts.rs     # EMG, blinks, headband-off, IMU mask
    │       │   ├── features.rs      # Welch PSD, IAF, TBR, z-score
    │       │   └── sleep_pipeline.rs# 30s AASM sleep staging (N1/N2/N3/REM)
    │       ├── database/            # SQLite + planned Supabase sync
    │       └── screen_tracker.rs    # Win32 foreground window logger
    ├── index.html
    ├── package.json
    └── vite.config.ts
```

## Tech stack

**V3 (current):**
- Backend: Rust 2021, Tauri 2, `btleplug` (BLE), `rustfft`, `ndarray`, `tokio`, `sqlx`
- Frontend: React 19, TypeScript 5.8, Vite 7, Tailwind (via CDN for zero-config)
- Build target: Windows MSI/NSIS installer (~15 MB expected)

**V2 (reference prototype):**
- Python 3.11, `aiohttp`, `bleak`, `numpy`, `scipy`, `numba` for JIT, `pylsl`
- PyInstaller single-EXE distribution

## How to run V3

```bash
cd FocusFlow_V3
npm install

# Browser preview (demo mode with simulated data, no hardware needed):
npm run dev
# → open http://localhost:1420/

# Full Tauri desktop app (requires Rust toolchain + Muse 2 headset):
npm run tauri dev
```

If you open it in a browser without Tauri, it runs in **demo mode** with a
synthetic focus waveform so you can see the UI. When run via `tauri dev`, it
connects to a real Muse 2 headset over BLE.

## Status

Working in V3:
- ✅ Rust BLE connector for Muse 2 (scan/connect/subscribe/parse 12-bit packets)
- ✅ Stateful biquad bandpass (causal, chunk-boundary safe)
- ✅ NLMS adaptive notch filter (6 harmonics, derivative-gated, death-lock reset)
- ✅ Common Average Reference
- ✅ Welch PSD + IAF detection + band powers
- ✅ EMG / blink / headband-off artifact detection
- ✅ Z-score baseline calibration → focus metric
- ✅ Sleep staging pipeline (AASM heuristic classifier)
- ✅ React dashboard (monitor, sensors, settings tabs) with live focus trend
- ✅ Tauri IPC commands: `scan_muse`, `connect_muse`, `get_system_status`, `get_dsp_config`
- ✅ Browser demo mode for frontend work without hardware

Not yet done:
- 🚧 React frontend doesn't yet listen to raw EEG waveforms (only snapshots)
- 🚧 `sqlx` SQLite integration (types and schema are ready, writes aren't wired)
- 🚧 Supabase sync daemon (scaffolded, needs `reqwest` for HTTP)
- 🚧 OpenBCI Cyton serial connector (trait implemented, parser is a stub)
- 🚧 Windows screen tracker (core logic done, `windows-rs` FFI not yet wired)
- 🚧 Code signing for Windows MSI
- 🚧 Comprehensive correctness tests against `scipy` (in progress)

## About me

I'm a 5th-semester Diploma student in ICT. I started this project to learn
about BCI, DSP, and Rust — I used AI (Claude/ChatGPT/Copilot) extensively as a
tutor and code assistant, especially for the parts I hadn't learned yet (BLE
protocols, adaptive filters, Rust FFI). My workflow is: get something working
with AI help, then go back and understand each line, verify it against `scipy`,
and fix bugs I find. The sign error in my first z-score mapping (focus went
down when I concentrated) is a good example of something I only caught by
*thinking about the math* after the code compiled.

This is a learning project, not a commercial product. Bug reports, questions,
and suggestions are very welcome.

## License

MIT — see `LICENSE`.
