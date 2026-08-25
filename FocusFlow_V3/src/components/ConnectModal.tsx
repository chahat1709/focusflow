interface Props {
  devices: string[];
  scanning: boolean;
  onClose: () => void;
  onConnect: (id: string) => void;
  onRescan: () => void;
}

export default function ConnectModal({ devices, scanning, onClose, onConnect, onRescan }: Props) {
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 backdrop-blur-md"
         onClick={onClose}>
      <div className="glass w-[90%] max-w-md p-0 overflow-hidden"
           onClick={e => e.stopPropagation()}>
        <div className="flex items-center justify-between p-5 border-b border-white/5">
          <h3 className="font-semibold text-lg">Select Muse Device</h3>
          <button onClick={onClose} className="text-[color:var(--text-secondary)] hover:text-white text-2xl leading-none">
            &times;
          </button>
        </div>
        <div className="p-5 max-h-80 overflow-y-auto">
          {scanning ? (
            <div className="text-center py-10 text-[color:var(--text-secondary)]">
              <div className="inline-block w-8 h-8 border-2 border-[color:var(--teal)] border-t-transparent rounded-full animate-spin mb-3"></div>
              <div>Searching for nearby Muse 2 headsets…</div>
              <div className="text-xs mt-2 opacity-70">Make sure your Muse is turned on and within range.</div>
            </div>
          ) : devices.length === 0 ? (
            <div className="text-center py-6 text-[color:var(--text-secondary)]">
              <div className="text-4xl mb-3">🎧</div>
              <div className="mb-3">No Muse devices found.</div>
              <button onClick={onRescan} className="btn-primary">Scan Again</button>
            </div>
          ) : (
            <div className="space-y-2">
              {devices.map(d => (
                <button key={d}
                        onClick={() => onConnect(d)}
                        className="w-full text-left p-4 rounded-xl bg-white/5 hover:bg-[color:var(--teal)]/10 hover:border-[color:var(--teal)]/40 border border-transparent transition-all group">
                  <div className="flex items-center justify-between">
                    <div>
                      <div className="font-semibold group-hover:text-[color:var(--teal)] transition-colors">
                        🧠 {d}
                      </div>
                      <div className="text-xs text-[color:var(--text-secondary)] font-mono mt-0.5">
                        4 channels · 256 Hz · BLE
                      </div>
                    </div>
                    <span className="text-[color:var(--teal)] opacity-0 group-hover:opacity-100 transition">→</span>
                  </div>
                </button>
              ))}
            </div>
          )}
        </div>
        {!scanning && devices.length > 0 && (
          <div className="p-4 border-t border-white/5 flex justify-between items-center text-xs text-[color:var(--text-secondary)]">
            <span>Found {devices.length} device{devices.length > 1 ? 's' : ''}</span>
            <button onClick={onRescan} className="btn-ghost !py-1.5 !px-3 !text-xs">↻ Rescan</button>
          </div>
        )}
      </div>
    </div>
  );
}
