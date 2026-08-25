export type MindState = 'Active' | 'Neutral' | 'Calm';

export interface BandPowers {
  delta: number;
  theta: number;
  alpha: number;
  beta: number;
  gamma: number;
}

export interface DspSnapshot {
  timestamp_ms: number;
  focus_metric: number;
  deep_focus_cfc: number;
  tbr: number;
  headband_on: boolean;
  emg_detected: boolean;
  blink_count: number;
  band_powers: BandPowers;
  mind_state: MindState;
}
