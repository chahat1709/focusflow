import { DspSnapshot } from '../types';

type Tab = 'monitor' | 'sensors' | 'settings';
type ConnState = 'idle' | 'scanning' | 'connecting' | 'connected' | 'error';

interface Props {
  activeTab: Tab;
  onTabChange: (t: Tab) => void;
  connState: ConnState;
  snapshot: DspSnapshot | null;
  onConnectClick: () => void;
  onDisconnect: () => void;
  isDemo: boolean;
}

const TABS: { id: Tab; icon: string; label: string }[] = [
  { id: 'monitor',  icon: '📊', label: 'Monitor' },
  { id: 'sensors',  icon: '🔬', label: 'Sensors' },
  { id: 'settings', icon: '⚙️', label: 'Settings' },
];

export default function Sidebar({ activeTab, onTabChange, connState, snapshot, onConnectClick, onDisconnect, isDemo }: Props) {
  const statusText = {
    idle: 'OFFLINE',
    scanning: 'SCANNING…',
    connecting: 'CONNECTING…',
    connected: 'ONLINE',
    error: 'ERROR',
  }[connState];

  const statusColor = {
    idle: 'off',
    scanning: 'fair',
    connecting: 'fair',
    connected: 'good',
    error: 'poor',
  }[connState];

  return (
    <aside className="w-64 glass rounded-none border-y-0 border-l-0 flex flex-col p-4 shrink-0">
      <div className="flex items-center gap-3 mb-8 pl-2">
        <div className="brand-icon w-9 h-9 rounded-xl bg-gradient-to-br from-[color:var(--teal)] to-[color:var(--sky)] flex items-center justify-center text-lg">
          🧠
        </div>
        <div>
          <div className="font-semibold leading-tight">FocusFlow</div>
          <div className="text-[10px] uppercase tracking-widest text-[color:var(--text-secondary)]">v3.0 · Rust</div>
        </div>
      </div>

      <nav className="flex flex-col gap-1 mb-8">
        {TABS.map(t => (
          <button
            key={t.id}
            onClick={() => onTabChange(t.id)}
            className={`flex items-center gap-3 px-4 py-3 rounded-xl text-sm font-medium transition-all ${
              activeTab === t.id
                ? 'bg-gradient-to-r from-[color:var(--teal)]/15 to-[color:var(--sky)]/10 text-[color:var(--teal)] border border-[color:var(--teal)]/30 shadow-[0_0_20px_rgba(45,212,191,0.15)]'
                : 'text-[color:var(--text-secondary)] hover:bg-white/5 hover:text-[color:var(--text-primary)] border border-transparent'
            }`}
          >
            <span className="text-lg">{t.icon}</span>
            <span>{t.label}</span>
          </button>
        ))}
      </nav>

      {/* Sensor contact map */}
      <div className="glass p-4 mb-4">
        <div className="text-[10px] uppercase tracking-widest text-[color:var(--text-secondary)] mb-3">Headband Fit</div>
        <svg viewBox="0 0 120 80" className="w-full h-20">
          <path d="M60 10 C 30 10, 20 40, 20 60 C 20 75, 40 80, 60 80 C 80 80, 100 75, 100 60 C 100 40, 90 10, 60 10"
                fill="none" stroke="rgba(255,255,255,0.1)" strokeWidth="2" />
          {([
            { id: 'tp9',  cx: 22, cy: 55, label: 'TP9',  anchor: 'end' as const,   dx: -10, dy: 3 },
            { id: 'af7',  cx: 45, cy: 22, label: 'AF7',  anchor: 'middle' as const, dx: 0, dy: -8 },
            { id: 'af8',  cx: 75, cy: 22, label: 'AF8',  anchor: 'middle' as const, dx: 0, dy: -8 },
            { id: 'tp10', cx: 98, cy: 55, label: 'TP10', anchor: 'start' as const, dx: 10, dy: 3 },
          ]).map(s => (
            <g key={s.id}>
              <circle cx={s.cx} cy={s.cy} r="5"
                      className={snapshot?.headband_on ? 'sensor-dot good' : 'sensor-dot off'}
                      fill={snapshot?.headband_on ? '#86EFAC' : '#475569'} />
              <text x={s.cx + s.dx} y={s.cy + s.dy}
                    textAnchor={s.anchor} fontSize="7" fill="#64748b">{s.label}</text>
            </g>
          ))}
        </svg>
        <div className="text-[10px] italic text-center text-[color:var(--text-secondary)] mt-1">
          {snapshot?.headband_on ? 'All sensors connected' : 'Headset offline'}
        </div>
      </div>

      {/* Connection status */}
      <div className="glass p-4 mt-auto">
        <div className="flex items-center justify-between mb-2">
          <span className="text-[10px] uppercase tracking-widest text-[color:var(--text-secondary)]">Device</span>
          <span className={`sensor-dot ${statusColor} ${connState === 'scanning' || connState === 'connecting' ? 'pulse-dot' : ''}`}></span>
        </div>
        <div className="text-sm font-semibold mb-3">{statusText}</div>
        {connState === 'connected' ? (
          <button onClick={onDisconnect} className="w-full py-2 rounded-lg bg-rose-500/20 border border-rose-500/40 text-rose-300 text-xs font-semibold hover:bg-rose-500/30 transition">
            ⏹ Disconnect
          </button>
        ) : (
          <button onClick={onConnectClick} className="w-full py-2 rounded-lg bg-gradient-to-r from-[color:var(--teal)] to-[color:var(--sky)] text-[color:var(--ocean-deep)] text-xs font-semibold hover:shadow-[0_4px_16px_rgba(45,212,191,0.3)] transition disabled:opacity-50"
                  disabled={connState === 'scanning' || connState === 'connecting'}>
            🔍 {connState === 'scanning' ? 'Scanning…' : 'Connect Muse'}
          </button>
        )}
        {isDemo && (
          <div className="mt-3 text-[10px] text-amber-300 text-center">
            Running in browser demo mode
          </div>
        )}
      </div>
    </aside>
  );
}
