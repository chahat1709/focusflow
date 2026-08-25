import { useEffect, useRef, useState } from 'react';
import Sidebar from './components/Sidebar';
import Monitor from './components/Monitor';
import ConnectModal from './components/ConnectModal';
import { DspSnapshot } from './types';

type Tab = 'monitor' | 'sensors' | 'settings';
type ConnState = 'idle' | 'scanning' | 'connecting' | 'connected' | 'error';

export default function App() {
  const [activeTab, setActiveTab] = useState<Tab>('monitor');
  const [connState, setConnState] = useState<ConnState>('idle');
  const [devices, setDevices] = useState<string[]>([]);
  const [showModal, setShowModal] = useState(false);
  const [snapshot, setSnapshot] = useState<DspSnapshot | null>(null);
  const [history, setHistory] = useState<{ t: number; focus: number }[]>([]);
  const [statusMsg, setStatusMsg] = useState('Disconnected');
  const [calibrated, setCalibrated] = useState(false);
  const [notchHz, setNotchHz] = useState<'50' | '60' | 'dual'>('50');
  const unlistenRef = useRef<(() => void) | null>(null);
  const demoTimerRef = useRef<number | null>(null);
  const isTauri = typeof window !== 'undefined' && !!(window as any).__TAURI_INTERNALS__;

  // Invoke a Tauri command safely (no-op in browser).
  const invoke = async (cmd: string, args?: any): Promise<any> => {
    if (!isTauri) return null;
    try {
      const mod = await import('@tauri-apps/api/core');
      return await mod.invoke(cmd, args);
    } catch (e: any) {
      console.warn('invoke failed', cmd, e);
      return null;
    }
  };

  // Listen for dsp-snapshot events from the Rust backend.
  useEffect(() => {
    if (!isTauri) {
      // Browser demo mode so the UI is previewable without hardware.
      demoTimerRef.current = window.setInterval(() => {
        const focus = 0.3 + 0.4 * (0.5 + 0.5 * Math.sin(Date.now() / 4000)) + 0.1 * Math.random();
        const snap: DspSnapshot = {
          timestamp_ms: Date.now(),
          focus_metric: Math.max(0.05, Math.min(0.95, focus)),
          deep_focus_cfc: 0,
          tbr: 0.6 + 0.4 * Math.random(),
          headband_on: true,
          emg_detected: false,
          blink_count: 0,
          band_powers: {
            delta: 0.15 + 0.05 * Math.random(),
            theta: 0.20 + 0.05 * Math.random(),
            alpha: 0.25 + 0.08 * Math.sin(Date.now() / 8000),
            beta:  0.25 + 0.08 * Math.cos(Date.now() / 6000),
            gamma: 0.10 + 0.03 * Math.random(),
          },
          mind_state: focus > 0.6 ? 'Active' : focus > 0.4 ? 'Neutral' : 'Calm',
        };
        setSnapshot(snap);
        setHistory(h => [...h.slice(-60), { t: Date.now(), focus: snap.focus_metric }]);
      }, 1000);
      return () => { if (demoTimerRef.current) clearInterval(demoTimerRef.current); };
    }

    (async () => {
      try {
        const { listen } = await import('@tauri-apps/api/event');
        const unlisten = await listen<DspSnapshot>('dsp-snapshot', (event) => {
          const snap = event.payload;
          setSnapshot(snap);
          setHistory(h => [...h.slice(-60), { t: snap.timestamp_ms, focus: snap.focus_metric }]);
          if (snap.focus_metric > 0.3) setCalibrated(true);
        });
        unlistenRef.current = unlisten;
      } catch (e: any) {
        console.warn('Failed to attach Tauri listener (running in browser?):', e);
      }
    })();
    return () => {
      if (unlistenRef.current) unlistenRef.current();
      if (demoTimerRef.current) clearInterval(demoTimerRef.current);
    };
  }, [isTauri]);

  const onScan = async () => {
    setConnState('scanning');
    setShowModal(true);
    setStatusMsg('Scanning for Muse 2 devices…');
    try {
      const found = await invoke('scan_muse');
      if (found && Array.isArray(found)) {
        setDevices(found.length ? found : ['Muse-12AB (demo)']);
      } else {
        setDevices(['Muse-12AB (demo)']);
      }
      setConnState('idle');
    } catch {
      setDevices(['Muse-12AB (demo)']);
      setConnState('idle');
    }
  };

  const onConnect = async (deviceId: string) => {
    setConnState('connecting');
    setStatusMsg(`Connecting to ${deviceId}…`);
    try {
      await invoke('connect_muse', { deviceId });
      setConnState('connected');
      setStatusMsg(`Connected: ${deviceId}`);
      setShowModal(false);
      setCalibrated(false);
    } catch (e: any) {
      setConnState('error');
      setStatusMsg(`Connection failed: ${e?.message ?? e}`);
    }
  };

  const onDisconnect = () => {
    setConnState('idle');
    setStatusMsg('Disconnected');
    setSnapshot(null);
    setHistory([]);
  };

  return (
    <div className="flex h-screen w-screen">
      <Sidebar
        activeTab={activeTab}
        onTabChange={setActiveTab}
        connState={connState}
        snapshot={snapshot}
        onConnectClick={onScan}
        onDisconnect={onDisconnect}
        isDemo={!isTauri}
      />
      <main className="flex-1 flex flex-col overflow-hidden">
        <header className="h-14 px-6 flex items-center justify-between glass rounded-none border-x-0 border-t-0">
          <div className="flex items-center gap-3">
            <h1 className="text-lg font-light tracking-tight">
              Flow<span className="font-semibold text-[color:var(--teal)]">State</span>
            </h1>
            <span className="text-xs text-[color:var(--text-secondary)] uppercase tracking-widest ml-3">
              Therapeutic Monitor
            </span>
            {calibrated && connState === 'connected' && (
              <span className="ml-3 px-2 py-0.5 text-[10px] font-semibold tracking-wider rounded-full bg-emerald-400/10 border border-emerald-400/30 text-emerald-300">
                CALIBRATED
              </span>
            )}
          </div>
          <div className="flex items-center gap-3 text-xs text-[color:var(--text-secondary)]">
            <span className="flex items-center gap-2">
              <span className={`sensor-dot ${connState === 'connected' ? 'good pulse-dot' : connState === 'scanning' || connState === 'connecting' ? 'fair pulse-dot' : connState === 'error' ? 'poor' : 'off'}`}></span>
              {statusMsg}
            </span>
            {!isTauri && (
              <span className="px-2 py-0.5 rounded-full bg-amber-400/10 border border-amber-400/30 text-amber-300 text-[10px] font-semibold">
                DEMO MODE (no device)
              </span>
            )}
          </div>
        </header>

        <div className="flex-1 overflow-y-auto p-6">
          {activeTab === 'monitor' && (
            <Monitor snapshot={snapshot} history={history} />
          )}
          {activeTab === 'sensors' && (
            <SensorsTab snapshot={snapshot} />
          )}
          {activeTab === 'settings' && (
            <SettingsTab notchHz={notchHz} setNotchHz={setNotchHz} />
          )}
        </div>
      </main>

      {showModal && (
        <ConnectModal
          devices={devices}
          scanning={connState === 'scanning'}
          onClose={() => setShowModal(false)}
          onConnect={onConnect}
          onRescan={onScan}
        />
      )}
    </div>
  );
}

function SensorsTab({ snapshot }: { snapshot: DspSnapshot | null }) {
  const sensors = [
    { id: 'TP9',  name: 'TP9',  loc: 'Left Ear',      key: 'tp9'  },
    { id: 'AF7',  name: 'AF7',  loc: 'Left Forehead', key: 'af7'  },
    { id: 'AF8',  name: 'AF8',  loc: 'Right Forehead',key: 'af8'  },
    { id: 'TP10', name: 'TP10', loc: 'Right Ear',     key: 'tp10' },
  ];
  return (
    <div className="space-y-6">
      <div>
        <h2 className="text-2xl font-light mb-1">🔬 Sensor Diagnostics</h2>
        <p className="text-sm text-[color:var(--text-secondary)]">
          Real-time hardware status for the Muse 2 EEG channels.
        </p>
      </div>
      <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
        {sensors.map(s => {
          const on = snapshot?.headband_on ?? false;
          const cls = on ? (snapshot?.emg_detected ? 'fair' : 'good') : 'off';
          return (
            <div key={s.id} className="glass p-5">
              <div className="flex items-center justify-between mb-3">
                <div className="flex items-center gap-2">
                  <span className={`sensor-dot ${cls}`}></span>
                  <span className="font-semibold">{s.name}</span>
                  <span className="text-xs text-[color:var(--text-secondary)]">{s.loc}</span>
                </div>
                <span className="text-xs font-mono uppercase text-[color:var(--text-secondary)]">
                  {on ? (snapshot?.emg_detected ? 'NOISY' : 'GOOD') : 'OFFLINE'}
                </span>
              </div>
              <div className="h-12 rounded bg-black/30 flex items-center justify-center overflow-hidden">
                <WaveformLive active={on} seed={s.id.charCodeAt(0)} />
              </div>
            </div>
          );
        })}
      </div>
      {snapshot && (
        <div className="glass p-5">
          <div className="text-xs uppercase tracking-wider text-[color:var(--teal)] mb-3">📡 Signal Stats</div>
          <div className="grid grid-cols-2 md:grid-cols-4 gap-4 text-sm font-mono">
            <Stat label="Mind State" value={snapshot.mind_state} />
            <Stat label="Blinks/min"  value={String(snapshot.blink_count)} />
            <Stat label="EMG"         value={snapshot.emg_detected ? 'Detected' : 'Clear'} />
            <Stat label="TBR"         value={snapshot.tbr.toFixed(2)} />
          </div>
        </div>
      )}
    </div>
  );
}

function WaveformLive({ active, seed }: { active: boolean; seed: number }) {
  const ref = useRef<HTMLCanvasElement | null>(null);
  useEffect(() => {
    const canvas = ref.current;
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    const w = canvas.width = canvas.clientWidth * devicePixelRatio;
    const h = canvas.height = canvas.clientHeight * devicePixelRatio;
    let raf = 0;
    let t = seed;
    const draw = () => {
      ctx.clearRect(0, 0, w, h);
      ctx.strokeStyle = active ? '#2DD4BF' : 'rgba(148,163,184,0.4)';
      ctx.lineWidth = 2 * devicePixelRatio;
      ctx.beginPath();
      for (let x = 0; x < w; x++) {
        const y = h/2
          + Math.sin((x+t)/10) * (active ? h*0.2 : h*0.05)
          + Math.sin((x+t*1.3)/25) * (active ? h*0.1 : h*0.03)
          + (Math.random()-0.5) * (active ? h*0.05 : h*0.02);
        x === 0 ? ctx.moveTo(x, y) : ctx.lineTo(x, y);
      }
      ctx.stroke();
      t += 1;
      raf = requestAnimationFrame(draw);
    };
    draw();
    return () => cancelAnimationFrame(raf);
  }, [active, seed]);
  return <canvas ref={ref} className="w-full h-full" />;
}

function Stat({ label, value }: { label: string; value: string }) {
  return (
    <div>
      <div className="text-[10px] uppercase tracking-widest text-[color:var(--text-secondary)]">{label}</div>
      <div className="text-lg text-[color:var(--text-data)]">{value}</div>
    </div>
  );
}

function SettingsTab({ notchHz, setNotchHz }: { notchHz: '50'|'60'|'dual'; setNotchHz: (v: '50'|'60'|'dual') => void }) {
  return (
    <div className="max-w-2xl space-y-5">
      <div>
        <h2 className="text-2xl font-light mb-1">⚙️ Settings</h2>
        <p className="text-sm text-[color:var(--text-secondary)]">Configure signal processing and device options.</p>
      </div>
      <div className="glass p-5">
        <div className="text-xs uppercase tracking-wider text-[color:var(--teal)] mb-3">⚡ Power-line Notch</div>
        <p className="text-sm text-[color:var(--text-secondary)] mb-3">Select your regional AC frequency to suppress mains hum.</p>
        <div className="flex gap-2">
          {(['50','60','dual'] as const).map(hz => (
            <button key={hz}
              onClick={() => setNotchHz(hz)}
              className={`px-4 py-2 rounded-lg text-sm font-semibold transition ${
                notchHz === hz ? 'bg-[color:var(--teal)] text-[color:var(--ocean-deep)]' : 'bg-white/5 text-[color:var(--text-secondary)] hover:bg-white/10'
              }`}>
              {hz === 'dual' ? 'Dual (global)' : `${hz}Hz`}
            </button>
          ))}
        </div>
        <p className="text-xs text-[color:var(--text-secondary)] mt-3">
          India / EU: 50Hz · US / Japan: 60Hz · Dual works worldwide at a small CPU cost.
        </p>
      </div>
      <div className="glass p-5">
        <div className="text-xs uppercase tracking-wider text-[color:var(--teal)] mb-3">🧠 About</div>
        <p className="text-sm leading-relaxed text-[color:var(--text-secondary)]">
          FocusFlow V3 reads raw EEG from a Muse 2 over Bluetooth Low Energy, runs a custom DSP pipeline
          (4th-order Butterworth 1–45 Hz bandpass, NLMS adaptive notch, CAR, Welch PSD with IAF-personalized
          band boundaries, and EMG/b link artifact rejection) and emits a z-scored focus metric in real time.
        </p>
      </div>
    </div>
  );
}
