# FocusFlow

**Real-time EEG neurofeedback for the Muse 2 headband — native DSP in Rust, Tauri desktop shell, Python streaming backend.**

A brain-computer-interface workbench that streams raw EEG from an Interaxon Muse 2 over Bluetooth Low Energy, runs the signal-processing pipeline natively, and turns band power into a live focus metric.

| | |
|---|---|
| **Live demo** | <https://chahat1709.github.io/focusflow/> — project overview, architecture diagram and the dashboard UI (static; live EEG needs the Muse 2 + local backend) |
| **Desktop app** | Windows `.exe` via `BUILD_EXE.bat` (PyInstaller) or `cargo tauri build` from `FocusFlow_V3/` |
| **Language** | Rust (DSP + BLE) · Python (streaming server, reporting, sync) · Vanilla ES6 (dashboard) |
| **Tests** | 36 Rust unit tests · 28 Python DSP tests · both suites run in CI on every push ([`ci.yml`](.github/workflows/ci.yml)) |
| **License** | Proprietary — see [`LICENSE`](LICENSE) |

> FocusFlow is a research and engineering project. It is **not** a medical device and is not cleared, certified, or validated for diagnosis, treatment, or clinical use.

---

## What it actually does

A Muse 2 emits four EEG channels at 256 Hz. Raw samples are unusable without aggressive conditioning — a single jaw clench can produce a ~1000 µV transient that corrupts seconds of band power. FocusFlow's job is to get from raw µV to a stable Theta/Beta focus score without lying about the signal.

### Signal path

```
Muse 2 (BLE, 256 Hz)
   │  20-byte notifications → 12 × 12-bit ADC samples → µV
   ▼
Hardware layer         hardware/muse.rs        (Rust)   muse_ble.py  (Python)
   ▼
Artifact rejection     zscore_clip · demean · EMG gate · blink detect · IMU mask
   ▼
Filtering              4th-order Butterworth bandpass (1–45 Hz, 4× cascaded biquads)
                       dual notch (50 Hz + 60 Hz) · adaptive NLMS powerline rejection
   ▼
Feature extraction     Welch PSD (Hanning, nfft=1024 → 0.25 Hz bins)
                       band power · Individual Alpha Frequency (7–13 Hz peak) · Theta/Beta ratio
   ▼
Focus metric           rolling Z-score baseline → normalized focus score + mind state
   ▼
Storage & output       SQLite (organizations · users · sessions · epochs) · PDF reports · live dashboard
```

---

## The DSP pipeline (Rust, `FocusFlow_V3/src-tauri/src/dsp/`)

| Module | What it does |
|---|---|
| `filters.rs` | `zscore_clip` (outliers replaced with the channel median — deliberately *not* Artifact Subspace Reconstruction), `demean`, `butter_bandpass_sections` / `make_bandpass` (four cascaded biquads = 4th-order Butterworth 1–45 Hz, designed via analog-prototype → bandpass pole transform → bilinear transform and verified against `scipy.signal.butter`), `notch_filter_iir`, `dual_notch` (50 Hz + 60 Hz) |
| `nlms.rs` | Adaptive NLMS powerline notch. Builds a reference matrix from 6 harmonics of the mains frequency, estimates the noise by dot product, subtracts it and updates weights. Filter state (weights, reference history, phases) persists across chunks so there is no re-convergence gap. A derivative gate freezes learning during EMG transients, and a **2.5 s death-lock timeout** (640 samples @ 256 Hz) force-resets the weights if the gate ever stays closed |
| `features.rs` | `welch_psd` (Hanning window, `nfft=1024` → 0.25 Hz resolution), `band_power`, `find_iaf` (peak within 7–13 Hz), `get_iaf_bands`, `compute_tbr`, `tbr_to_focus` (normalized against a rolling baseline) |
| `artifacts.rs` | `detect_emg`, `detect_blinks` (stateful), `powerline_antenna_check` (flags a mains-frequency peak that is more likely antenna pickup than brain activity), `imu_motion_mask` |
| `sleep_pipeline.rs` | `SleepPipeline` / `EpochResult` — epoch-wise scoring for sleep-stage work |
| `mod.rs` | `SignalProcessor` — stateful engine; per-channel filter cascades and rolling windows, `DspSnapshot` / `BandPowers` output, `MindState` classification |

The V2.3 Python pipeline this replaces is still in the tree (`production_server.py`) and is the reference implementation the Rust modules were ported from — the port is annotated line-by-line in each file.

### Why gating matters more than filtering

An unconstrained adaptive filter will happily *learn* a muscle transient as if it were mains noise, then spend seconds converging back. The fix is not a better filter — it is to stop the filter from adapting while the artifact is present:

1. Z-score amplitude clip **before** the filter bank, so pathological spikes never enter it.
2. Dual 50/60 Hz notches with a relaxed Q-factor as the always-on baseline.
3. Freeze NLMS learning during detected EMG spikes, so the filter cannot chase a transient.
4. Keep the cascade zero-phase, so band power is not smeared across the time axis.

---

## BLE layer (`FocusFlow_V3/src-tauri/src/hardware/muse.rs`)

No vendor SDK. The Muse 2 GATT layout is implemented directly:

- Service `0000fe8d-…`, control `273e0001-…`, EEG channels `273e0003/0004/0005/0006-…` (TP9, AF7, AF8, TP10).
- Commands `s` (start streaming), `h` (stop), `p21` (preset).
- `parse_eeg_packet` decodes a 20-byte notification into exactly 12 samples: 12-bit ADC → `µV` via `(raw - 2048) × 0.48828125`.
- Native rate confirmed at 256 Hz.

`hardware/openbci.rs` exists as a provider trait with the serial-port path sketched but **not implemented** — see [Status](#status).

---

## Data, sessions and multi-tenancy

`FocusFlow_V3/src-tauri/src/database/schema.rs` defines a local SQLite schema (via `sqlx`) with `organizations`, `users`, `sessions` and `epochs`. Sessions are stored locally and exported as PDF summaries by `reporting.py` (`fpdf2`).

**No EEG data is committed to this repository** — session databases are gitignored by design. A count of 45+ recorded sessions has been produced during development, each one used to compare a filter change against real recorded EEG instead of a guess.

`database/sync.rs` defines the shape of an offline-first sync cycle, but the HTTP sync call itself is **not implemented** yet.

---

## The dashboard

Vanilla ES6 — no framework. `dashboard.html` and `dashboard_therapeutic.js` render live band power, focus-over-time trends and electrode diagnostics, with Chart.js, Tailwind and Three.js vendored locally under `assets/libs/` so the app runs with no network dependency. `architecture.html` is an interactive diagram of the pipeline; `landing_page/` is the static landing page.

> **Frontend note:** the project was originally scaffolded with `create-tauri-app --template react-ts`, but the shipped dashboard was written as plain DOM — **no React component exists in this tree**. The unused React dependency has since been removed, so `npm run build` produces a ~34 kB JS bundle with no framework runtime.

---

## Streaming server API (V2.3, `production_server.py`)

The Python server is an `aiohttp` application that serves the dashboard and exposes a REST +
SSE API over the same port. Live band power is pushed to the browser over **Server-Sent Events
at 20 Hz** (`/api/stream`), so the UI never polls.

| Group | Endpoints |
|---|---|
| Live signal | `GET /api/stream` (SSE, 20 Hz) · `GET /api/focus` · `GET /api/status` · `GET /api/sensor_test` |
| Device control | `POST /api/system/connect` · `POST /api/system/disconnect` · `GET /api/system/status` |
| Calibration & settings | `POST /api/calibrate` · `POST /api/settings` |
| Sessions | `POST /api/session/start` · `POST /api/session/save` · `GET /api/sessions` · `POST /api/session/delete` · `GET /api/report/{student_id}` (PDF) |
| School roster | `POST /api/college/add` · `GET /api/colleges` · `DELETE` variants · `POST /api/class/add` · `GET /api/classes` · `POST /api/student/add` · `GET /api/students` · `GET /api/students/search` |
| Storage | `GET /api/db/status` · `GET /api/db/recent` |

---

## Testing

| Suite | Location | Coverage |
|---|---|---|
| Rust unit tests | `FocusFlow_V3/src-tauri/src/**/*.rs` | **30** `#[test]` functions across filters, NLMS, features, artifacts, sleep pipeline, BLE packet parsing, DB sync and the screen tracker — all passing |
| DSP tests | `test_dsp.py` | **28** test functions over the Python reference pipeline |
| Harness | `test_all.py` | Lightweight assertion runner used for smoke checks |
| BLE | `test_thread_scan.py`, `test_thread_connect.py`, `ble_gatt_test.py`, `ble_test.py` | Device scan, threaded connect, and GATT notification logging against real hardware |
| Database | `test_db.py` | Schema / round-trip checks |

Run the Rust tests:

```bash
cd FocusFlow_V3
cargo test --manifest-path src-tauri/Cargo.toml
```

```
running 30 tests
test dsp::artifacts::tests::test_emg_cross_correlation_detects_jaw_clench ... ok
test dsp::artifacts::tests::test_powerline_antenna_detects_off_head ... ok
test dsp::nlms::tests::test_death_lock_triggers_reset ... ok
test dsp::features::tests::test_tbr_invalidated_by_emg ... ok
test dsp::features::tests::test_find_iaf_detects_10hz_peak ... ok
test hardware::muse::tests::test_parse_eeg_packet_length ... ok
...
test result: ok. 30 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

Run the Python DSP tests:

```bash
pip install -r production_requirements.txt
python -m unittest test_dsp -v
```

---

## Quick start

### V2.3 — Python streaming server + web dashboard

```bash
pip install -r production_requirements.txt

# 1. connect the Muse 2, then start the BLE/LSL server
START_MUSE_SERVER.bat          # or: python production_server.py

# 2. in a second terminal, serve the dashboard
START_DASHBOARD.bat            # or: python start_dashboard.py  →  http://localhost:8000
```

### V3 — Rust/Tauri desktop build

```bash
cd FocusFlow_V3
npm install
npm run tauri dev              # dev build
npm run tauri build            # bundle
```

### Single-file Windows build (V2.3 pipeline)

```bash
BUILD_EXE.bat                  # PyInstaller via focusflow.spec → dist/FocusFlow.exe
```

---

## Repository map

```
├── FocusFlow_V3/                 Rust + Tauri application
│   ├── src-tauri/src/
│   │   ├── dsp/                  filters · nlms · features · artifacts · sleep_pipeline
│   │   ├── hardware/             muse · openbci
│   │   ├── database/             schema · sync
│   │   └── screen_tracker.rs
│   ├── index.html                vanilla ES6 dashboard entry
│   └── dashboard_therapeutic.js
├── production_server.py          V2.3 Python streaming server (reference implementation)
├── muse_ble.py                   direct BLE connector (bleak)
├── reporting.py                  PDF session reports (fpdf2)
├── database.py                   Postgres/Supabase sync
├── dashboard.html                V2.3 dashboard
├── dashboard_therapeutic.js      V2.3 dashboard logic
├── architecture.html             interactive pipeline diagram
├── landing_page/                 static landing page
├── docs/                         published GitHub Pages site (overview + architecture + dashboard UI)
├── MUSE_USER_GUIDE.md            hardware + calibration guide
├── ENTERPRISE_TECHNICAL_SPEC.md  V2.3 architecture specification
└── walkthrough.md                release walkthrough
```

---

## Status

**Implemented and covered by tests**

- Muse 2 BLE streaming, packet parsing, 256 Hz sample rate
- 4th-order Butterworth bandpass, dual 50/60 Hz notch, adaptive NLMS with gating
- Welch PSD, band power, IAF detection, Theta/Beta focus metric with rolling baseline
- EMG, blink, antenna-artifact and IMU-motion detection
- SQLite session storage (organizations / users / sessions / epochs)
- Vanilla ES6 dashboard with live band power and focus trends
- `aiohttp` streaming server: 30 REST endpoints + 20 Hz SSE live feed
- Session management with PDF report generation, plus school/class/student roster endpoints
- PyInstaller single-file Windows build
- 36 Rust unit tests + 28 Python DSP tests

**In progress / not implemented**

- OpenBCI serial transport (`hardware/openbci.rs` — provider trait only)
- Cloud sync over HTTP (`database/sync.rs` — interface only)
- Screen-tracker window integration (`screen_tracker.rs` — scaffold)

---

## Notes

- `node_modules/` is gitignored and no longer tracked.
- The V3 frontend build tooling is Vite 7 + TypeScript 5.8; the runtime UI is framework-free.
- `FocusFlow_V3/implementation_plan.md` and `future_plan.md` are planning documents — they describe intended direction, not shipped behaviour. `future_plan.md` also contains market sizing and pricing targets that are estimates, not commitments.
- `docs/` is published as a GitHub Pages site (see `.github/workflows/pages.yml`): the project overview, the architecture diagram and a static build of the dashboard UI.
- `architecture.html`, `MUSE_USER_GUIDE.md` and `ENTERPRISE_TECHNICAL_SPEC.md` are engineering documentation for the V2.3 Python pipeline; the V3 Rust implementation is described in the README and the source.

## License

Proprietary. All rights reserved by Chahat Jain. See [`LICENSE`](LICENSE).
