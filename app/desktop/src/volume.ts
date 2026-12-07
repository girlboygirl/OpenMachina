// Live mixer-volume fader positions for -70 dB through +6 dB in 1 dB steps.
// Derived from Live's own `M4L.api.dB2Value` table, inverted into fader positions.
const LIVE_FADER_STEPS = [
  0.0, 0.002778, 0.005556, 0.008333, 0.011322, 0.014626, 0.01793, 0.021522, 0.025598, 0.029674,
  0.034894, 0.040217, 0.045652, 0.051111, 0.056667, 0.062273, 0.067955, 0.073721, 0.079535,
  0.085476, 0.091463, 0.097561, 0.10375, 0.11, 0.11641, 0.122895, 0.129474, 0.136216, 0.143056,
  0.15, 0.157143, 0.164412, 0.171818, 0.179394, 0.187188, 0.195161, 0.203333, 0.211724, 0.220357,
  0.229286, 0.238518, 0.248077, 0.258, 0.268333, 0.27913, 0.290476, 0.3025, 0.315263, 0.328889,
  0.34375, 0.36, 0.378461, 0.4, 0.425, 0.45, 0.475, 0.5, 0.525, 0.55, 0.575, 0.6, 0.625, 0.65,
  0.675, 0.7, 0.725, 0.75, 0.775, 0.8, 0.825, 0.85, 0.875, 0.9, 0.925, 0.95, 0.975, 1.0,
];

export function volumeDb(value: number): number {
  if (value <= 0) {
    return Number.NEGATIVE_INFINITY;
  }
  const position = Math.min(1, Math.max(0, value));
  let low = 0;
  let high = LIVE_FADER_STEPS.length - 1;
  while (low <= high) {
    const middle = (low + high) >> 1;
    const step = LIVE_FADER_STEPS[middle];
    if (position < step) {
      high = middle - 1;
    } else if (position > step) {
      low = middle + 1;
    } else {
      return middle - 70;
    }
  }
  if (high < 0) {
    return Number.NEGATIVE_INFINITY;
  }
  if (low >= LIVE_FADER_STEPS.length) {
    return 6;
  }
  const lower = LIVE_FADER_STEPS[high];
  const upper = LIVE_FADER_STEPS[low];
  const fraction = upper > lower ? (position - lower) / (upper - lower) : 0;
  return high - 70 + fraction;
}

export function volumeLabel(value: number): string {
  if (value <= 0) {
    return "-inf dB";
  }
  const db = volumeDb(value);
  if (db <= -69.5) {
    return "-inf dB";
  }
  if (Math.abs(db) < 0.05) {
    return "0.0 dB";
  }
  return `${db > 0 ? "+" : ""}${db.toFixed(1)} dB`;
}

export function volumeReadout(value: number): string {
  const label = volumeLabel(value);
  if (label === "-inf dB") {
    return " -inf dB";
  }
  return `${label.slice(0, -3).padStart(5)} dB`;
}
