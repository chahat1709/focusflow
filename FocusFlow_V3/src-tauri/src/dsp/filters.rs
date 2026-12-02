// ═══════════════════════════════════════════════════════════════
//  FocusFlow V3 — DSP Filters Module
//  Pure Rust implementations of Butterworth bandpass, notch,
//  z-score clip, and Savitzky-Golay smoothing.
//  Translated from V2.3 Python production_server.py.
// ═══════════════════════════════════════════════════════════════

use std::f64::consts::PI;

/// Z-score threshold clip — replaces outlier samples (> z_thresh σ)
/// with the channel median. NOT ASR (Artifact Subspace Reconstruction).
/// Direct translation from V2.3 `_zscore_clip()` (line 810).
pub fn zscore_clip(data: &mut [f64], z_thresh: f64) {
    if data.is_empty() {
        return;
    }

    // Compute median (simple sort-based)
    let mut sorted = data.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median = if sorted.len() % 2 == 0 {
        (sorted[sorted.len() / 2 - 1] + sorted[sorted.len() / 2]) / 2.0
    } else {
        sorted[sorted.len() / 2]
    };

    // Compute std
    let mean: f64 = data.iter().sum::<f64>() / data.len() as f64;
    let variance: f64 = data.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / data.len() as f64;
    let std_dev = variance.sqrt();

    if std_dev < 0.01 {
        return; // Flatline, skip
    }

    // Replace outliers
    for sample in data.iter_mut() {
        let z = ((*sample - median) / std_dev).abs();
        if z > z_thresh {
            *sample = median;
        }
    }
}

/// Remove DC offset by subtracting the mean from all samples.
pub fn demean(data: &mut [f64]) {
    if data.is_empty() {
        return;
    }
    let mean: f64 = data.iter().sum::<f64>() / data.len() as f64;
    for sample in data.iter_mut() {
        *sample -= mean;
    }
}

// ── Minimal complex arithmetic (no external dependency) ────────
/// Complex number used by the Butterworth filter design.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Cplx {
    re: f64,
    im: f64,
}

impl Cplx {
    fn new(re: f64, im: f64) -> Self {
        Cplx { re, im }
    }

    fn add(self, o: Cplx) -> Cplx {
        Cplx::new(self.re + o.re, self.im + o.im)
    }

    fn sub(self, o: Cplx) -> Cplx {
        Cplx::new(self.re - o.re, self.im - o.im)
    }

    fn mul(self, o: Cplx) -> Cplx {
        Cplx::new(
            self.re * o.re - self.im * o.im,
            self.re * o.im + self.im * o.re,
        )
    }

    fn div(self, o: Cplx) -> Cplx {
        let d = o.re * o.re + o.im * o.im;
        Cplx::new(
            (self.re * o.re + self.im * o.im) / d,
            (self.im * o.re - self.re * o.im) / d,
        )
    }

    fn scale(self, s: f64) -> Cplx {
        Cplx::new(self.re * s, self.im * s)
    }

    fn abs(self) -> f64 {
        (self.re * self.re + self.im * self.im).sqrt()
    }

    fn conj(self) -> Cplx {
        Cplx::new(self.re, -self.im)
    }

    /// Principal branch square root (matches numpy/cmath).
    fn sqrt(self) -> Cplx {
        let r = self.abs();
        let u = ((r + self.re) / 2.0).sqrt();
        if u > 0.0 {
            Cplx::new(u, self.im / (2.0 * u))
        } else {
            // z lies on the negative real axis
            let v = ((r - self.re) / 2.0).sqrt();
            Cplx::new(0.0, if self.im.is_sign_negative() { -v } else { v })
        }
    }
}

/// Polynomial convolution (coefficients in ascending powers of z^-1).
fn convolve(a: &[f64], b: &[f64]) -> Vec<f64> {
    let mut out = vec![0.0; a.len() + b.len() - 1];
    for (i, &ai) in a.iter().enumerate() {
        for (j, &bj) in b.iter().enumerate() {
            out[i + j] += ai * bj;
        }
    }
    out
}

// ── Butterworth Bandpass Filter ────────────────────────────────
/// Design a digital Butterworth bandpass as a cascade of biquad sections.
///
/// Uses the classic signal-processing pipeline, identical to
/// `scipy.signal.butter(order, [lowcut, highcut], btype='band', fs=fs)`:
///
/// 1. analog Butterworth prototype poles (unit cutoff)
/// 2. lowpass → bandpass pole transform on pre-warped edges
/// 3. bilinear transform into the digital domain
/// 4. pair conjugate poles into real biquad sections
/// 5. zeros: `order` at z = +1 (DC) and `order` at z = -1 (Nyquist),
///    giving a `(1 - z^-2)` numerator per section
/// 6. one global gain
///
/// `order` is the number of biquad sections, so `order = 4` is a 4th-order
/// Butterworth bandpass (8 digital poles), matching the Python V2.3
/// reference in `production_server.py`.
///
/// Returns one `(b, a)` pair per section, in cascade order.
pub fn butter_bandpass_sections(
    lowcut: f64,
    highcut: f64,
    fs: f64,
    order: usize,
) -> Vec<(Vec<f64>, Vec<f64>)> {
    assert!(order >= 2 && order % 2 == 0, "order must be an even number >= 2");
    assert!(lowcut > 0.0, "lowcut must be positive");
    assert!(highcut > lowcut, "highcut must exceed lowcut");
    assert!(highcut < fs / 2.0, "highcut must be below Nyquist");

    // 1. Analog Butterworth prototype: p = -exp(j*pi*m/(2N)), m = -N+1 .. N-1
    let mut proto = Vec::with_capacity(order);
    let mut m = -(order as i64) + 1;
    while m < order as i64 {
        let theta = PI * m as f64 / (2.0 * order as f64);
        proto.push(Cplx::new(-theta.cos(), -theta.sin()));
        m += 2;
    }

    // 2. Pre-warp the digital band edges into the analog domain
    let w_low = 2.0 * fs * (PI * lowcut / fs).tan();
    let w_high = 2.0 * fs * (PI * highcut / fs).tan();
    let bw = w_high - w_low;
    let wo = (w_low * w_high).sqrt();

    // 3. Lowpass → bandpass pole transform
    let mut p_bp = Vec::with_capacity(order * 2);
    for p in &proto {
        let p_lp = p.scale(bw / 2.0);
        let root = p_lp.mul(p_lp).sub(Cplx::new(wo * wo, 0.0)).sqrt();
        p_bp.push(p_lp.add(root));
        p_bp.push(p_lp.sub(root));
    }

    // 4. Bilinear transform (zeros at s = 0 → z = +1; poles → digital poles)
    let fs2 = 2.0 * fs;
    let mut p_z = Vec::with_capacity(p_bp.len());
    for p in &p_bp {
        p_z.push(Cplx::new(fs2, 0.0).add(*p).div(Cplx::new(fs2, 0.0).sub(*p)));
    }

    // Gain: compensate for the frequency scaling and the bilinear transform.
    // (zeros at the origin contribute fs2^order to the numerator product.)
    let mut num_prod = Cplx::new(1.0, 0.0);
    for _ in 0..order {
        num_prod = num_prod.mul(Cplx::new(fs2, 0.0));
    }
    let mut den_prod = Cplx::new(1.0, 0.0);
    for p in &p_bp {
        den_prod = den_prod.mul(Cplx::new(fs2, 0.0).sub(*p));
    }
    let k_z = bw.powi(order as i32) * num_prod.div(den_prod).re;

    // 5. Pair conjugate poles into real biquad denominators
    let mut used = vec![false; p_z.len()];
    let mut sections: Vec<Vec<f64>> = Vec::with_capacity(order);
    for i in 0..p_z.len() {
        if used[i] {
            continue;
        }
        let mut best = usize::MAX;
        let mut best_d = f64::INFINITY;
        for j in 0..p_z.len() {
            if used[j] || j == i {
                continue;
            }
            let d = p_z[j].sub(p_z[i].conj()).abs();
            if d < best_d {
                best_d = d;
                best = j;
            }
        }
        used[i] = true;
        used[best] = true;
        let p = p_z[i];
        let q = p_z[best];
        sections.push(vec![1.0, -(p.re + q.re), p.abs() * p.abs()]);
    }

    // 6. One (1 - z^-2) numerator per section + a single global gain
    sections
        .into_iter()
        .enumerate()
        .map(|(idx, a)| {
            let b = if idx == 0 {
                vec![k_z, 0.0, -k_z]
            } else {
                vec![1.0, 0.0, -1.0]
            };
            (b, a)
        })
        .collect()
}

/// Cascaded transfer-function coefficients for the Butterworth bandpass.
///
/// Convenience wrapper around [`butter_bandpass_sections`] that multiplies the
/// sections into a single `(b, a)` pair. For streaming use prefer the
/// second-order-section cascade, which is numerically better conditioned.
pub fn butter_bandpass_coefficients(
    lowcut: f64,
    highcut: f64,
    fs: f64,
    order: usize,
) -> (Vec<f64>, Vec<f64>) {
    let sections = butter_bandpass_sections(lowcut, highcut, fs, order);
    let mut num = vec![1.0];
    let mut den = vec![1.0];
    for (b, a) in &sections {
        num = convolve(&num, b);
        den = convolve(&den, a);
    }
    (num, den)
}

/// Stateful IIR Filter using Direct Form II Transposed.
/// This preserves state across multiple calls to `apply()`,
/// making it suitable for real-time streaming without chunk-boundary transients.
#[derive(Debug, Clone)]
pub struct IirFilter {
    b: Vec<f64>,
    a: Vec<f64>,
    state: Vec<f64>,
}

impl IirFilter {
    pub fn new(b: Vec<f64>, a: Vec<f64>) -> Self {
        let order = b.len().max(a.len());
        Self {
            b,
            a,
            state: vec![0.0; order],
        }
    }

    /// Reset the filter state to zeros.
    pub fn reset(&mut self) {
        for s in self.state.iter_mut() {
            *s = 0.0;
        }
    }

    /// Apply the filter to a single sample, updating internal state.
    pub fn process_sample(&mut self, sample: f64) -> f64 {
        let output = self.b[0] * sample + self.state[0];
        
        let nb = self.b.len();
        let na = self.a.len();
        let order = nb.max(na);

        for j in 1..order {
            let b_val = if j < nb { self.b[j] } else { 0.0 };
            let a_val = if j < na { self.a[j] } else { 0.0 };
            
            if j < order - 1 {
                self.state[j - 1] = b_val * sample - a_val * output + self.state[j];
            } else {
                self.state[j - 1] = b_val * sample - a_val * output;
            }
        }
        output
    }

    /// Apply the filter to a slice of samples in-place.
    pub fn process_block(&mut self, data: &mut [f64]) {
        for val in data.iter_mut() {
            *val = self.process_sample(*val);
        }
    }
}

/// Create the biquad cascade for a 4th-order Butterworth bandpass.
/// Returns one stateful [`IirFilter`] per section; apply them in order.
pub fn make_bandpass(lowcut: f64, highcut: f64, fs: f64) -> Vec<IirFilter> {
    butter_bandpass_sections(lowcut, highcut, fs, 4)
        .into_iter()
        .map(|(b, a)| IirFilter::new(b, a))
        .collect()
}

/// Bandpass filter: 1-45Hz, 4th-order Butterworth (four cascaded biquads).
/// This is CAUSAL and stateful.
pub fn bandpass_filter(data: &mut [f64], lowcut: f64, highcut: f64, fs: f64) {
    for mut section in make_bandpass(lowcut, highcut, fs) {
        section.process_block(data);
    }
}

// ── Notch Filter (Static IIR Fallback) ────────────────────────
/// Second-order IIR notch filter coefficients at a specific frequency
/// (Audio EQ Cookbook form, Q = quality factor).
pub fn notch_coefficients(notch_freq: f64, fs: f64, q: f64) -> (Vec<f64>, Vec<f64>) {
    let w0 = 2.0 * PI * notch_freq / fs;
    let alpha = w0.sin() / (2.0 * q);

    let b0 = 1.0;
    let b1 = -2.0 * w0.cos();
    let b2 = 1.0;
    let a0 = 1.0 + alpha;
    let a1 = -2.0 * w0.cos();
    let a2 = 1.0 - alpha;

    let b = vec![b0 / a0, b1 / a0, b2 / a0];
    let a = vec![1.0, a1 / a0, a2 / a0];

    (b, a)
}

/// 2nd-order IIR notch filter at a specific frequency.
/// This is CAUSAL and stateful.
pub fn notch_filter_iir(data: &mut [f64], notch_freq: f64, fs: f64, q: f64) {
    let (b, a) = notch_coefficients(notch_freq, fs, q);
    let mut filter = IirFilter::new(b, a);
    filter.process_block(data);
}

/// Apply dual notch filter at 50Hz and 60Hz.
pub fn dual_notch(data: &mut [f64], fs: f64) {
    notch_filter_iir(data, 50.0, fs, 30.0);
    notch_filter_iir(data, 60.0, fs, 30.0);
}

// ── Unit Tests ─────────────────────────────────────────────────
#[cfg(test)]
mod tests {
    use super::*;

    /// Magnitude response |H(e^jw)| of a biquad cascade, in dB.
    fn response_db(sections: &[(Vec<f64>, Vec<f64>)], freq: f64, fs: f64) -> f64 {
        let w = 2.0 * PI * freq / fs;
        let z1 = Cplx::new(w.cos(), -w.sin());
        let z2 = z1.mul(z1);
        let mut h = Cplx::new(1.0, 0.0);
        for (b, a) in sections {
            let num = Cplx::new(b[0], 0.0)
                .add(Cplx::new(b[1], 0.0).mul(z1))
                .add(Cplx::new(b[2], 0.0).mul(z2));
            let den = Cplx::new(a[0], 0.0)
                .add(Cplx::new(a[1], 0.0).mul(z1))
                .add(Cplx::new(a[2], 0.0).mul(z2));
            h = h.mul(num.div(den));
        }
        20.0 * h.abs().log10()
    }

    /// Scan for the frequencies where the cascade crosses `target` dB.
    fn crossings(sections: &[(Vec<f64>, Vec<f64>)], target: f64, fs: f64) -> Vec<f64> {
        let mut hits = Vec::new();
        let step = 0.01;
        let mut f = 0.01;
        let mut prev = response_db(sections, f, fs);
        while f < fs / 2.0 - step {
            f += step;
            let cur = response_db(sections, f, fs);
            if (prev < target && cur >= target) || (prev > target && cur <= target) {
                let t = (target - prev) / (cur - prev);
                hits.push(f - step + t * step);
            }
            prev = cur;
        }
        hits
    }

    /// Gain of the cascade at `freq`, measured in the time domain.
    fn measured_gain_db(sections: &[(Vec<f64>, Vec<f64>)], freq: f64, fs: f64) -> f64 {
        let n = 8192usize;
        let mut state = vec![vec![0.0f64; 3]; sections.len()];
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let mut x = (2.0 * PI * freq * i as f64 / fs).sin();
            for (k, (b, a)) in sections.iter().enumerate() {
                let y = b[0] * x + state[k][0];
                state[k][0] = b[1] * x - a[1] * y + state[k][1];
                state[k][1] = b[2] * x - a[2] * y;
                x = y;
            }
            out.push(x);
        }
        // Correlate with the input tone over the settled second half.
        let tail = &out[n / 2..];
        let mut re = 0.0;
        let mut im = 0.0;
        for (i, &v) in tail.iter().enumerate() {
            let phase = 2.0 * PI * freq * i as f64 / fs;
            re += v * phase.cos();
            im += v * phase.sin();
        }
        let amplitude = 2.0 * (re * re + im * im).sqrt() / tail.len() as f64;
        20.0 * amplitude.log10()
    }

    #[test]
    fn test_zscore_clip_removes_outliers() {
        // 20 normal data points + 1 massive outlier at index 10
        let mut data = vec![1.0, 1.1, 0.9, 1.0, 0.95, 1.05, 0.98, 1.02, 0.97, 1.01,
                            500.0, // ← outlier
                            1.0, 0.99, 1.01, 0.98, 1.03, 0.96, 1.04, 0.97, 1.0, 1.02];
        zscore_clip(&mut data, 3.0);
        assert!(data[10] < 10.0, "Outlier should be clipped to median, got {}", data[10]);
    }

    #[test]
    fn test_demean() {
        let mut data = vec![10.0, 12.0, 8.0, 10.0];
        demean(&mut data);
        let mean: f64 = data.iter().sum::<f64>() / data.len() as f64;
        assert!(mean.abs() < 1e-10, "Mean should be ~0 after demeaning");
    }

    #[test]
    fn test_notch_filter_does_not_crash() {
        let mut data: Vec<f64> = (0..512).map(|i| (2.0 * PI * 50.0 * i as f64 / 256.0).sin()).collect();
        dual_notch(&mut data, 256.0);
        assert_eq!(data.len(), 512);
    }

    #[test]
    fn test_iir_filter_state_persistence() {
        let b = vec![0.5, 0.5];
        let a = vec![1.0, -0.5];
        let mut filter = IirFilter::new(b, a);

        let mut data1 = vec![1.0, 1.0];
        filter.process_block(&mut data1);

        let mut data2 = vec![1.0, 1.0];
        filter.process_block(&mut data2);

        // If state is preserved, data2 should differ from data1 (first sample of d2 uses state from d1)
        assert_ne!(data1[0], data2[0], "Filter state should persist between blocks");
    }

    // ── Butterworth bandpass: measured, not asserted from docs ──────────────

    /// The 4th-order Butterworth bandpass must measure -3 dB at 1 Hz and 45 Hz.
    #[test]
    fn test_bandpass_minus3db_points_are_1_and_45_hz() {
        let sections = butter_bandpass_sections(1.0, 45.0, 256.0, 4);
        assert_eq!(sections.len(), 4, "4th-order bandpass needs 4 biquad sections");

        let c3 = crossings(&sections, -3.0, 256.0);
        assert_eq!(c3.len(), 2, "expected exactly two -3 dB crossings, got {:?}", c3);
        assert!(
            (c3[0] - 1.0).abs() < 0.05,
            "lower -3 dB point should be 1.00 Hz, got {:.3} Hz",
            c3[0]
        );
        assert!(
            (c3[1] - 45.0).abs() < 0.05,
            "upper -3 dB point should be 45.00 Hz, got {:.3} Hz",
            c3[1]
        );
    }

    /// Passband gain must be unity (0 dB) and the stopband must roll off.
    #[test]
    fn test_bandpass_passband_gain_is_unity() {
        let sections = butter_bandpass_sections(1.0, 45.0, 256.0, 4);
        let peak = (1..=45)
            .map(|f| response_db(&sections, f as f64, 256.0))
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(
            peak.abs() < 0.01,
            "passband peak gain should be 0 dB, got {:+.4} dB",
            peak
        );

        // Alpha (10 Hz) must be essentially untouched; DC and 100 Hz must not be.
        let alpha = response_db(&sections, 10.0, 256.0);
        assert!(alpha.abs() < 0.05, "10 Hz should pass at ~0 dB, got {:+.3} dB", alpha);
        let dc = response_db(&sections, 0.25, 256.0);
        assert!(dc < -40.0, "DC should be strongly attenuated, got {:.2} dB", dc);
        let high = response_db(&sections, 100.0, 256.0);
        assert!(high < -40.0, "100 Hz should be strongly attenuated, got {:.2} dB", high);
    }

    /// The designed coefficients must reproduce the scipy reference exactly.
    #[test]
    fn test_bandpass_matches_scipy_reference_coefficients() {
        let sections = butter_bandpass_sections(1.0, 45.0, 256.0, 4);

        // scipy.signal.butter(4, [1, 45], btype='band', fs=256) — verified by
        // scripts/dsp_truth.py, which matches scipy to 3.6e-15 in transfer function.
        let expected: Vec<(Vec<f64>, Vec<f64>)> = vec![
            (
                vec![0.0287793409090982, 0.0, -0.0287793409090982],
                vec![1.0, -1.98131717672976, 0.981920666311718],
            ),
            (vec![1.0, 0.0, -1.0], vec![1.0, -0.682974744386553, 0.50445097840068]),
            (vec![1.0, 0.0, -1.0], vec![1.0, -1.95378613235815, 0.954417133304511]),
            (vec![1.0, 0.0, -1.0], vec![1.0, -0.527900336657539, 0.106930696931644]),
        ];

        assert_eq!(sections.len(), expected.len());
        for (eb, ea) in &expected {
            let found = sections.iter().any(|(b, a)| {
                b.iter().zip(eb.iter()).all(|(x, y)| (x - y).abs() < 1e-12)
                    && a.iter().zip(ea.iter()).all(|(x, y)| (x - y).abs() < 1e-12)
            });
            assert!(found, "section b={:?} a={:?} not found in design", eb, ea);
        }
    }

    /// Every section must be stable (poles strictly inside the unit circle).
    #[test]
    fn test_bandpass_sections_are_stable() {
        for (b, a) in butter_bandpass_sections(1.0, 45.0, 256.0, 4) {
            // For a real quadratic denominator, roots of z^2 + a1 z + a2 are
            // stable iff |a2| < 1 and |a1| < 1 + a2.
            assert!(a[2].abs() < 1.0, "pole radius out of unit circle: {:?}", a);
            assert!(
                a[1].abs() < 1.0 + a[2],
                "unstable biquad denominator: {:?}",
                a
            );
            assert_eq!(b.len(), 3);
            assert_eq!(a.len(), 3);
        }
    }

    /// Time-domain check: the filter really passes alpha and kills mains hum.
    #[test]
    fn test_bandpass_time_domain_gain() {
        let sections = butter_bandpass_sections(1.0, 45.0, 256.0, 4);
        let alpha = measured_gain_db(&sections, 10.0, 256.0);
        assert!(alpha.abs() < 0.1, "10 Hz should pass at ~0 dB, got {:+.3} dB", alpha);

        let low = measured_gain_db(&sections, 0.25, 256.0);
        assert!(low < -30.0, "0.25 Hz should be attenuated, got {:.2} dB", low);

        let high = measured_gain_db(&sections, 100.0, 256.0);
        assert!(high < -30.0, "100 Hz should be attenuated, got {:.2} dB", high);
    }

    /// The dual notch must remove 50 Hz and 60 Hz interference.
    #[test]
    fn test_dual_notch_rejects_mains_frequencies() {
        for freq in [50.0, 60.0] {
            let (b, a) = notch_coefficients(freq, 256.0, 30.0);
            let sections = vec![(b, a)];
            let gain = measured_gain_db(&sections, freq, 256.0);
            assert!(
                gain < -60.0,
                "{} Hz notch should reject deeply, got {:.1} dB",
                freq,
                gain
            );
        }
    }
}
