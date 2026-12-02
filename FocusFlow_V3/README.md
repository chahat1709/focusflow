# FocusFlow V3 — Rust + Tauri application

The V3 rewrite moves the DSP and BLE layers out of Python and into native Rust, with a
Tauri 2 shell around a framework-free frontend.

> **Frontend:** vanilla ES6 + Vite 7 + TypeScript 5.8 build tooling.
> Chart.js, Tailwind and Three.js are vendored under `public/assets/libs/` — no runtime CDN.
> The project was scaffolded with `create-tauri-app --template react-ts`, but the dashboard was
> written as plain DOM — **no React component exists in this tree**, and the unused React
> dependency has been removed.

## Layout

```
FocusFlow_V3/
├── index.html                  dashboard entry (vanilla ES6)
├── dashboard_therapeutic.js    dashboard logic
├── package.json                Vite + Tauri 2 tooling
├── vite.config.ts
├── tsconfig.json
├── public/assets/libs/         chart.min.js · tailwind.js · three.min.js (vendored)
└── src-tauri/
    ├── Cargo.toml
    ├── tauri.conf.json
    └── src/
        ├── main.rs · lib.rs
        ├── dsp/                filters · nlms · features · artifacts · sleep_pipeline · mod
        ├── hardware/           muse · openbci
        ├── database/           mod · schema · sync
        └── screen_tracker.rs
```

## Rust modules

| Module | Responsibility |
|---|---|
| `dsp/filters.rs` | Z-score clip, de-mean, Butterworth bandpass (4× cascaded biquads = 4th order, 1–45 Hz, designed via analog-prototype → bandpass pole transform → bilinear transform and verified against `scipy.signal.butter`), IIR notch, dual 50/60 Hz notch |
| `dsp/nlms.rs` | Adaptive NLMS powerline rejection — 6 harmonics, persistent state across chunks, derivative-gate freeze, 2.5 s death-lock timeout |
| `dsp/features.rs` | Welch PSD (Hanning, nfft=1024 → 0.25 Hz), band power, IAF detection, Theta/Beta ratio, baseline-normalized focus score |
| `dsp/artifacts.rs` | EMG detection, blink detection, mains/antenna artifact check, IMU motion mask |
| `dsp/sleep_pipeline.rs` | Epoch-wise sleep scoring (`SleepPipeline`, `EpochResult`) |
| `dsp/mod.rs` | `SignalProcessor` — stateful per-channel engine producing `DspSnapshot` / `BandPowers` and a `MindState` classification |
| `hardware/muse.rs` | Muse 2 GATT client: service/characteristic UUIDs, `s`/`h`/`p21` commands, 20-byte packet → 12 × 12-bit µV samples, 256 Hz |
| `hardware/openbci.rs` | OpenBCI provider trait — **serial transport not implemented yet** |
| `database/schema.rs` | SQLite schema: `organizations`, `users`, `sessions`, `epochs` |
| `database/sync.rs` | Offline-first sync cycle — **HTTP call not implemented yet** |
| `screen_tracker.rs` | Screen-activity tracking — **scaffold, Windows API calls not wired** |

## Key dependencies

`tauri` 2 · `btleplug` 0.11 (BLE) · `rustfft` 6 · `ndarray` 0.16 · `tokio` · `sqlx` 0.8 (SQLite) ·
`serialport` 4 (OpenBCI, unused so far) · `serde` / `serde_json` · `env_logger` · `uuid`

## Build and test

```bash
npm install

npm run tauri dev        # development build
npm run tauri build      # production bundle

# unit tests (30 #[test] functions across the Rust tree)
cargo test --manifest-path src-tauri/Cargo.toml
```

## Reference implementation

The V2.3 Python pipeline this replaces lives at the repository root (`production_server.py`,
`muse_ble.py`). The Rust modules were ported from it and each file documents the original
function and line it was translated from.

See the [repository README](../README.md) for the full pipeline description, testing matrix and
current status.
