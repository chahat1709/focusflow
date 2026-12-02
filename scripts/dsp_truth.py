"""
Canonical DSP truth source for the FocusFlow project.

Single source of truth for every number the landing page publishes.
Self-validating: the filter design implemented here is checked against
scipy.signal.butter / scipy.signal.sosfreqz before it is used to certify
the Rust implementation in FocusFlow_V3/src-tauri/src/dsp/filters.rs.

Algorithm (mirrors scipy.signal.iirfilter exactly):
  1. analog Butterworth prototype poles (unit cutoff)
  2. lowpass -> bandpass pole transform on pre-warped edges
  3. bilinear transform to the digital domain
  4. pair conjugate poles into real biquad sections
  5. zeros: N at z=+1 (DC) and N at z=-1 (Nyquist) => numerator (1 - z^-2)
  6. one global gain

Outputs: docs/assets/filter_response.json
"""

import cmath
import json
import math
import os

import numpy as np
from scipy import signal

FS = 256.0
LO, HI = 1.0, 45.0
ORDER = 4  # scipy convention: butter(4, band) => 8 digital poles => 4 biquads

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.normpath(
    os.path.join(HERE, "..", "docs", "assets", "filter_response.json")
)


# ══ design ═════════════════════════════════════════════════════════════════
def design_butterworth_bandpass_sections(lowcut, highcut, fs, order=ORDER):
    """Return [(b, a), ...] — one biquad per section of a digital Butterworth bandpass."""
    if order % 2 != 0:
        raise ValueError("only even orders are supported (keeps zero pairing exact)")

    # 1. analog Butterworth prototype: buttap(N)
    #    p = -exp(j*pi*m/(2N)), m = -N+1, -N+3, ..., N-1
    proto = [
        -cmath.exp(1j * math.pi * m / (2 * order))
        for m in range(-order + 1, order, 2)
    ]

    # 2. pre-warp the digital band edges into the analog domain
    w_low = 2.0 * fs * math.tan(math.pi * lowcut / fs)
    w_high = 2.0 * fs * math.tan(math.pi * highcut / fs)
    bw = w_high - w_low
    wo = math.sqrt(w_low * w_high)

    # 3. lowpass -> bandpass pole transform (scipy lp2bp_zpk)
    #    p_lp = p*bw/2 ; p_bp = p_lp +/- sqrt(p_lp^2 - wo^2)
    p_lp = [p * (bw / 2.0) for p in proto]
    p_bp = []
    for p in p_lp:
        root = cmath.sqrt(p * p - wo * wo)
        p_bp.append(p + root)
        p_bp.append(p - root)

    #    degree zeros move to the origin (s = 0); gain compensates for scaling
    z_bp = [0j] * order
    k_bp = bw ** order

    # 4. bilinear transform (scipy bilinear_zpk)
    fs2 = 2.0 * fs
    z_z = [(fs2 + z) / (fs2 - z) for z in z_bp]        # -> +1
    p_z = [(fs2 + p) / (fs2 - p) for p in p_bp]
    z_z += [-1 + 0j] * order                            # infinity -> Nyquist
    num = complex(1.0)
    den = complex(1.0)
    for z in z_bp:
        num *= fs2 - z
    for p in p_bp:
        den *= fs2 - p
    k_z = k_bp * (num / den).real

    # 5. pair conjugate poles into real biquad denominators
    used = [False] * len(p_z)
    sections = []
    for i, p in enumerate(p_z):
        if used[i]:
            continue
        partner = min(
            (j for j in range(len(p_z)) if not used[j] and j != i),
            key=lambda j: abs(p_z[j] - p.conjugate()),
        )
        used[i] = used[partner] = True
        a = [1.0, -(p + p_z[partner]).real, abs(p) ** 2]
        sections.append(a)

    # 6. one (1 - z^-2) numerator per section + the single global gain
    gain = k_z
    out = []
    for idx, a in enumerate(sections):
        b = [gain, 0.0, -gain] if idx == 0 else [1.0, 0.0, -1.0]
        out.append((b, a))

    return out


def notch_coefficients(notch_freq, fs, q):
    """RBJ notch — identical to Rust filters.rs :: notch_filter_iir."""
    w0 = 2.0 * math.pi * notch_freq / fs
    alpha = math.sin(w0) / (2.0 * q)
    a0 = 1.0 + alpha
    a1 = -2.0 * math.cos(w0)
    a2 = 1.0 - alpha
    return ([1.0 / a0, a1 / a0, 1.0 / a0], [1.0, a1 / a0, a2 / a0])


# ══ measurement ════════════════════════════════════════════════════════════
def cascade(sections):
    num, den = [1.0], [1.0]
    for b, a in sections:
        num = np.convolve(num, b)
        den = np.convolve(den, a)
    return num, den


def response_db(num, den, freqs, fs=FS):
    """H(e^jw) in dB. num/den are polynomials in z^-1: [c0, c1, c2, ...]."""
    out = []
    for f in freqs:
        z = cmath.exp(-2j * math.pi * f / fs)
        n = sum(c * z ** k for k, c in enumerate(num))
        d = sum(c * z ** k for k, c in enumerate(den))
        out.append(20 * math.log10(abs(n / d) + 1e-300))
    return out


def crossing(freqs, db, target):
    """Interpolate the frequencies where the response crosses `target` dB."""
    hits = []
    for i in range(1, len(freqs)):
        a, b = db[i - 1], db[i]
        if (a < target <= b) or (a > target >= b):
            t = (target - a) / (b - a)
            hits.append(freqs[i - 1] + t * (freqs[i] - freqs[i - 1]))
    return hits


def validate_against_scipy(sections):
    """The design must be numerically identical to scipy.signal.butter."""
    sos = signal.butter(ORDER, [LO, HI], btype="band", fs=FS, output="sos")

    # (a) the equivalent transfer function must match coefficient-for-coefficient
    my_num, my_den = cascade(sections)
    ref_num, ref_den = signal.sos2tf(sos)
    num_err = float(np.abs(my_num - ref_num).max())
    den_err = float(np.abs(my_den - ref_den).max())
    assert num_err < 1e-12, f"numerator differs from scipy by {num_err}"
    assert den_err < 1e-12, f"denominator differs from scipy by {den_err}"
    print(f"[validate] transfer function == scipy to {max(num_err, den_err):.2e}   OK")

    # (b) the frequency response must match through scipy's own stable SOS path
    my_sos = np.array([b + a for b, a in sections])
    w = 2 * np.pi * np.linspace(0.5, 120, 600) / FS
    _, h_ref = signal.sosfreqz(sos, worN=w)
    _, h_mine = signal.sosfreqz(my_sos, worN=w)
    err = float(np.abs(20 * np.log10(np.abs(h_ref) + 1e-300)
                        - 20 * np.log10(np.abs(h_mine) + 1e-300)).max())
    assert err < 1e-9, f"response disagrees with scipy by {err} dB"
    print(f"[validate] response == scipy.butter({ORDER}, band) to {err:.2e} dB   OK")

    # stability: every section pole strictly inside the unit circle
    for _, a in sections:
        roots = np.roots(a)
        assert all(abs(r) < 1.0 for r in roots), f"unstable section {a}: {roots}"
    print(f"[validate] all {len(sections)} sections stable                    OK")
    return sos


# ══ main ═══════════════════════════════════════════════════════════════════
def main():
    sections = design_butterworth_bandpass_sections(LO, HI, FS, ORDER)
    validate_against_scipy(sections)

    freqs = [round(0.25 * i, 4) for i in range(513)]

    num, den = cascade(sections)
    bp_db = response_db(num, den, freqs)
    bp_peak = max(bp_db)
    bp_rel = [v - bp_peak for v in bp_db]
    bp_c3 = crossing(freqs, bp_rel, -3.0)

    print("\n[Butterworth bandpass 1-45 Hz @ 256 Hz, 4th order]")
    print(f"  peak gain         {bp_peak:+.4f} dB")
    print(f"  -3 dB band        {bp_c3[0]:.3f} .. {bp_c3[-1]:.3f} Hz")
    for f in (1, 5, 10, 20, 30, 45, 50, 60):
        print(f"    {f:>3} Hz : {bp_db[freqs.index(float(f))]:+8.2f} dB")
    print("  sections:")
    for b, a in sections:
        print(f"    b = [{b[0]:.15g}, {b[1]:.15g}, {b[2]:.15g}]")
        print(f"    a = [{a[0]:.15g}, {a[1]:.15g}, {a[2]:.15g}]")

    # ── notch ───────────────────────────────────────────────────────────────
    nb, na = notch_coefficients(50.0, FS, 30.0)
    n6b, n6a = notch_coefficients(60.0, FS, 30.0)
    full_num, full_den = cascade(sections + [(nb, na), (n6b, n6a)])
    full_db = response_db(full_num, full_den, freqs)
    full_peak = max(full_db)
    full_rel = [v - full_peak for v in full_db]

    n50_f = [f / 100.0 for f in range(4000, 6001)]
    n50_db = response_db(nb, na, n50_f)
    n50_c3 = crossing(n50_f, n50_db, -3.0)
    n60_f = [f / 100.0 for f in range(5000, 7001)]
    n60_db = response_db(n6b, n6a, n60_f)
    n60_c3 = crossing(n60_f, n60_db, -3.0)

    print("\n[bandpass + dual notch (50/60 Hz, Q=30)]")
    print(f"  peak gain         {full_peak:+.4f} dB")
    print(f"  at 50 Hz          {full_db[freqs.index(50.0)]:+.2f} dB")
    print(f"  at 60 Hz          {full_db[freqs.index(60.0)]:+.2f} dB")
    print(f"  50 Hz notch -3 dB {n50_c3[0]:.2f} .. {n50_c3[-1]:.2f} Hz")
    print(f"  60 Hz notch -3 dB {n60_c3[0]:.2f} .. {n60_c3[-1]:.2f} Hz")

    # ── time-domain rejection through the full chain ────────────────────────
    def make_chain(sec_list):
        state = [[0.0] * 3 for _ in sec_list]

        def run(x):
            for k, (b, a) in enumerate(sec_list):
                out = b[0] * x + state[k][0]
                b1 = b[1] if len(b) > 1 else 0.0
                b2 = b[2] if len(b) > 2 else 0.0
                state[k][0] = b1 * x - a[1] * out + state[k][1]
                state[k][1] = b2 * x - a[2] * out
                x = out
            return x

        return run

    def rejection_db(chain, f0, n=8192):
        y = [chain(math.sin(2 * math.pi * f0 * i / FS)) for i in range(n)]
        tail = y[n // 2:]
        re = sum(v * math.cos(2 * math.pi * f0 * i / FS)
                 for i, v in enumerate(tail))
        im = sum(v * math.sin(2 * math.pi * f0 * i / FS)
                 for i, v in enumerate(tail))
        return 20 * math.log10(2 * math.hypot(re, im) / len(tail) + 1e-300)

    chain = make_chain(sections + [(nb, na), (n6b, n6a)])
    r50 = rejection_db(chain, 50.0)
    r60 = rejection_db(chain, 60.0)
    r10 = rejection_db(chain, 10.0)
    print("\n[time-domain, 8192-sample sine, full chain]")
    print(f"  10 Hz             {r10:+8.2f} dB   (passband)")
    print(f"  50 Hz             {r50:+8.2f} dB")
    print(f"  60 Hz             {r60:+8.2f} dB")

    # ── emit the JSON the browser uses ──────────────────────────────────────
    out = {
        "fs": FS,
        "lowcut": LO,
        "highcut": HI,
        "order": ORDER,
        "frequencies": freqs,
        "bandpass_db": [round(v - bp_peak, 3) for v in bp_db],
        "full_chain_db": [round(v - full_peak, 3) for v in full_db],
        "bandpass_peak_db": round(bp_peak, 4),
        "bandpass_minus3db": {
            "low_hz": round(bp_c3[0], 3),
            "high_hz": round(bp_c3[-1], 3),
        },
        "notch50_minus3db_hz": [round(n50_c3[0], 2), round(n50_c3[-1], 2)],
        "notch60_minus3db_hz": [round(n60_c3[0], 2), round(n60_c3[-1], 2)],
        "rejection_db": {
            "10hz": round(r10, 2),
            "50hz": round(r50, 2),
            "60hz": round(r60, 2),
        },
        "sections": [{"b": b, "a": a} for b, a in sections],
        "notch50": {"b": nb, "a": na},
        "notch60": {"b": n6b, "a": n6a},
    }
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    with open(OUT, "w", encoding="utf-8") as fh:
        json.dump(out, fh, separators=(",", ":"))
    print(f"\nwrote {OUT} ({os.path.getsize(OUT)} bytes)")


if __name__ == "__main__":
    main()
