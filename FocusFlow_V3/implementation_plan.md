# FocusFlow V3 — What's Next

A working to-do list for the V3 rewrite. Last updated 2026-08-25.

## Recently finished (you are here)

- [x] Bootstrapped Tauri 2 + React 19 + TypeScript + Vite project
- [x] `HeadsetProvider` trait + Muse 2 BLE connector (`btleplug`)
- [x] DSP pipeline in Rust:
  - [x] Stateful DF-II biquad IIR filters (cascaded for 4th-order bandpass)
  - [x] NLMS adaptive notch with death-lock reset
  - [x] Common Average Reference across 4 channels
  - [x] Artifact detection: EMG cross-correlation, adaptive blinks, powerline antenna
  - [x] Welch PSD + IAF + IAF-personalized bands
  - [x] TBR + z-scored focus metric (with correct sign: low TBR = high focus)
  - [x] 30-second baseline calibration
  - [x] 30-second AASM sleep-staging pipeline
- [x] React dashboard: Monitor / Sensors / Settings tabs with live focus trend canvas
- [x] Tauri IPC commands: `greet`, `get_system_status`, `get_dsp_config`, `scan_muse`, `connect_muse`
- [x] Browser demo mode for frontend work without hardware
- [x] Fixed the inverted focus-metric z-score bug
- [x] Wired NLMS and CAR into the live SignalProcessor path (they were previously
      implemented but never called)

## Next up (priority order)

### Week 1 — Make V3 demonstrable end-to-end on hardware
- [ ] Run `cargo tauri dev` on Windows with a real Muse 2, verify scan/connect
- [ ] Add a live raw-EEG waveform canvas to the React Sensors tab (wire a
      high-rate `eeg-chunk` event from Rust, ~60 Hz throttled)
- [ ] Wire blink zones into the PSD path (mask blink samples before FFT)
- [ ] Verify Butterworth coefficients against `scipy.signal.butter`; hardcode
      correct coefficients if the cookbook design is off
- [ ] Calibrate NLMS `mu` and `deriv_thresh` with real headset recordings

### Week 2 — Persistence
- [ ] Initialize `sqlx` SQLite pool on app startup in `%LocalAppData%/FocusFlow/`
- [ ] Insert a row into `sessions` when user clicks "Start", into `epochs`
      for each DspSnapshot
- [ ] Add a Sessions tab to the React UI (list past sessions + focus trend)

### Week 3 — Features
- [ ] Wire `sleep_pipeline.rs` into the event loop, emit `sleep-snapshot`
      events every 30 seconds
- [ ] Wire `windows` crate to `screen_tracker.rs` for real foreground-window
      logging on Windows
- [ ] Add CSV export for session data

### Week 4 — Polish & distribution
- [ ] Code-sign the MSI (see Tauri docs on Windows signing)
- [ ] Test installer size target < 20 MB
- [ ] Write a 1-page operator guide for clinicians/students (sensor placement,
      15-second calibration, jaw/eye artifacts)
- [ ] Replace Tailwind CDN with proper `tailwindcss` + PostCSS setup for
      production (faster load, no network dependency)

## Backlog / later
- [ ] OpenBCI Cyton serial parser (`serialport` crate)
- [ ] Neurosity Crown WiFi connector
- [ ] Supabase cloud sync (needs `reqwest`, JWT auth, conflict resolution)
- [ ] Multi-tenant RLS (if we ever go to multi-clinic deployments)
- [ ] Admin web portal (Next.js)
- [ ] True overlapped Welch periodogram (split buffer into 50%-overlap subwindows)
- [ ] Spike-rejection filter (CAR already removes a lot, but ±100µV z-score
      clip on input would help)

## How to run

```bash
cd FocusFlow_V3
npm install
npm run dev              # browser demo at http://localhost:1420/
npm run tauri dev        # native Tauri window (needs Rust + Muse 2)
cargo test -p focusflow-v3-lib   # run DSP unit tests
```
