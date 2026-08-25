import { useEffect, useRef } from 'react';
import { DspSnapshot } from '../types';

interface Props {
  snapshot: DspSnapshot | null;
  history: { t: number; focus: number }[];
}

const BAND_META: { key: keyof DspSnapshot['band_powers']; label: string; color: string; hue: string }[] = [
  { key: 'delta', label: 'Delta', color: '#6366F1', hue: 'indigo' },
  { key: 'theta', label: 'Theta', color: '#A78BFA', hue: 'violet' },
  { key: 'alpha', label: 'Alpha', color: '#2DD4BF', hue: 'teal' },
  { key: 'beta',  label: 'Beta',  color: '#86EFAC', hue: 'emerald' },
  { key: 'gamma', label: 'Gamma', color: '#FCD34D', hue: 'amber' },
];

function mindStateAccent(s: DspSnapshot['mind_state'] | null) {
  switch (s) {
    case 'Active':  return { text: 'text-emerald-300', bg: 'bg-emerald-400/15 border-emerald-400/40', label: 'ACTIVE / FOCUSED' };
    case 'Calm':    return { text: 'text-sky-300',     bg: 'bg-sky-400/15 border-sky-400/40',         label: 'CALM / RELAXED' };
    case 'Neutral': return { text: 'text-slate-300',   bg: 'bg-slate-400/15 border-slate-400/40',     label: 'NEUTRAL' };
    default:        return { text: 'text-slate-500',   bg: 'bg-slate-800/40 border-slate-700',        label: 'NO SIGNAL' };
  }
}

export default function Monitor({ snapshot, history }: Props) {
  const focus = snapshot?.focus_metric ?? 0;
  const focusPct = Math.round(focus * 100);
  const accent = mindStateAccent(snapshot?.mind_state ?? null);
  const chartRef = useRef<HTMLCanvasElement | null>(null);

  // Live focus trend
  useEffect(() => {
    const canvas = chartRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    const dpr = devicePixelRatio;
    const w = canvas.width = canvas.clientWidth * dpr;
    const h = canvas.height = canvas.clientHeight * dpr;
    ctx.clearRect(0, 0, w, h);

    // Gridlines
    ctx.strokeStyle = 'rgba(148,163,184,0.1)';
    ctx.lineWidth = 1;
    for (let i = 0; i <= 4; i++) {
      const y = (i / 4) * h;
      ctx.beginPath(); ctx.moveTo(0, y); ctx.lineTo(w, y); ctx.stroke();
    }

    const data = history.slice(-60);
    if (data.length < 2) return;
    const tMin = data[0].t;
    const tMax = data[data.length - 1].t || tMin + 1;

    // Fill
    const grad = ctx.createLinearGradient(0, 0, 0, h);
    grad.addColorStop(0, 'rgba(45,212,191,0.35)');
    grad.addColorStop(1, 'rgba(45,212,191,0.0)');
    ctx.fillStyle = grad;
    ctx.beginPath();
    data.forEach((pt, i) => {
      const x = ((pt.t - tMin) / Math.max(1, tMax - tMin)) * w;
      const y = h - pt.focus * h;
      i === 0 ? ctx.moveTo(x, y) : ctx.lineTo(x, y);
    });
    ctx.lineTo(w, h); ctx.lineTo(0, h); ctx.closePath(); ctx.fill();

    // Line
    ctx.strokeStyle = '#2DD4BF';
    ctx.lineWidth = 2 * dpr;
    ctx.beginPath();
    data.forEach((pt, i) => {
      const x = ((pt.t - tMin) / Math.max(1, tMax - tMin)) * w;
      const y = h - pt.focus * h;
      i === 0 ? ctx.moveTo(x, y) : ctx.lineTo(x, y);
    });
    ctx.stroke();

    // 50% baseline
    ctx.strokeStyle = 'rgba(125,211,252,0.3)';
    ctx.setLineDash([4*dpr, 4*dpr]);
    ctx.beginPath(); ctx.moveTo(0, h/2); ctx.lineTo(w, h/2); ctx.stroke();
    ctx.setLineDash([]);
  }, [history]);

  return (
    <div className="space-y-6">
      {/* Metric cards */}
      <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-4 gap-4">
        {/* Focus */}
        <MetricCard
          label="Focus Score"
          value={`${focusPct}`}
          unit="%"
          hint={snapshot?.emg_detected ? '⚠ EMG noise' : 'Z-score normalized'}
          color="teal"
          bar={focusPct}
          barColor="#2DD4BF"
        />

        {/* Mind State */}
        <div className="glass p-5">
          <div className="text-[10px] font-semibold uppercase tracking-widest text-[color:var(--text-secondary)] mb-3">
            Mind State
          </div>
          <div className={`inline-block px-3 py-1.5 rounded-lg border text-xs font-semibold tracking-wider ${accent.bg} ${accent.text}`}>
            {accent.label}
          </div>
          <div className="mt-4 text-xs text-[color:var(--text-secondary)]">
            TBR (θ/β): <span className="font-mono text-[color:var(--text-data)]">{snapshot?.tbr.toFixed(2) ?? '--'}</span>
          </div>
        </div>

        {/* Blinks */}
        <MetricCard
          label="Blinks"
          value={snapshot ? String(snapshot.blink_count) : '--'}
          unit="/min"
          hint="Frontal EOG events"
          color="amber"
          bar={Math.min(100, (snapshot?.blink_count ?? 0) * 10)}
          barColor="#FCD34D"
        />

        {/* Headset */}
        <div className="glass p-5">
          <div className="text-[10px] font-semibold uppercase tracking-widest text-[color:var(--text-secondary)] mb-3">
            Headset
          </div>
          <div className="flex items-center gap-2">
            <span className={`sensor-dot ${snapshot?.headband_on ? 'good pulse-dot' : 'off'}`}></span>
            <span className={`text-2xl font-light font-mono ${snapshot?.headband_on ? 'text-emerald-300' : 'text-slate-500'}`}>
              {snapshot?.headband_on ? 'ON' : 'OFF'}
            </span>
          </div>
          <div className="mt-4 text-xs text-[color:var(--text-secondary)]">
            {snapshot?.emg_detected ? '⚠ Jaw tension detected — relax jaw' : 'Signal clean'}
          </div>
        </div>
      </div>

      {/* Focus Trend */}
      <div className="glass p-5">
        <div className="flex items-center justify-between mb-3">
          <div className="text-xs font-semibold uppercase tracking-widest text-[color:var(--text-secondary)]">
            Focus Trend
          </div>
          <div className="text-xs text-[color:var(--text-secondary)]">
            Last {Math.min(60, history.length)}s
          </div>
        </div>
        <div className="h-48">
          <canvas ref={chartRef} className="w-full h-full" />
        </div>
      </div>

      {/* Frequency Bands */}
      <div className="glass p-5">
        <div className="text-xs font-semibold uppercase tracking-widest text-[color:var(--text-secondary)] mb-4">
          EEG Frequency Bands (relative power)
        </div>
        <div className="space-y-4">
          {BAND_META.map(b => {
            const raw = snapshot?.band_powers?.[b.key] ?? 0;
            // Normalize to 0..100% for the bar
            const pct = Math.min(100, Math.round(raw * 100 * 2)); // scaled for visibility
            return (
              <div key={b.key}>
                <div className="flex justify-between text-sm mb-1.5">
                  <span className="font-medium" style={{ color: b.color }}>{b.label}</span>
                  <span className="font-mono text-[color:var(--text-secondary)]">
                    {(raw * 100).toFixed(1)}%
                  </span>
                </div>
                <div className="metric-bar">
                  <div className="metric-bar-fill" style={{ width: `${pct}%`, background: b.color, boxShadow: `0 0 10px ${b.color}80` }} />
                </div>
              </div>
            );
          })}
        </div>
        <div className="mt-5 text-xs text-[color:var(--text-secondary)] leading-relaxed">
          <strong className="text-[color:var(--teal)]">How to read this:</strong> When <span className="text-emerald-300">Beta</span> is dominant,
          you are actively concentrating. A rise in <span className="text-violet-300">Alpha</span> means you're relaxed
          (often seen with eyes closed). <span className="text-indigo-300">Delta</span>/<span className="text-violet-300">Theta</span>
          dominance is drowsiness. A spike in <span className="text-amber-300">Gamma</span> across all bands usually means
          muscle/jaw tension — relax your jaw.
        </div>
      </div>
    </div>
  );
}

function MetricCard({ label, value, unit, hint, color, bar, barColor }: {
  label: string; value: string; unit: string; hint: string; color: string; bar: number; barColor: string;
}) {
  const colorMap: Record<string, string> = {
    teal:    'text-[color:var(--teal)]',
    amber:   'text-[color:var(--sand)]',
    emerald: 'text-emerald-300',
    rose:    'text-rose-300',
  };
  return (
    <div className="glass p-5">
      <div className="text-[10px] font-semibold uppercase tracking-widest text-[color:var(--text-secondary)] mb-2">
        {label}
      </div>
      <div className={`text-4xl font-light font-mono ${colorMap[color] ?? 'text-[color:var(--text-data)]'}`}>
        {value}<span className="text-sm text-[color:var(--text-secondary)] ml-1">{unit}</span>
      </div>
      <div className="mt-3 metric-bar">
        <div className="metric-bar-fill" style={{ width: `${Math.max(0, Math.min(100, bar))}%`, background: barColor }} />
      </div>
      <div className="mt-2 text-xs text-[color:var(--text-secondary)]">{hint}</div>
    </div>
  );
}
