// Live mixer-volume fader positions for -70 dB through +6 dB in 1 dB steps.
// Derived from Live's own `M4L.api.dB2Value` table, inverted into fader positions.
import steps from "../../../design/volume.json";

export function volumeDb(value: number): number {
  if (value <= 0) {
    return Number.NEGATIVE_INFINITY;
  }
  const position = Math.min(1, Math.max(0, value));
  let low = 0;
  let high = steps.length - 1;
  while (low <= high) {
    const middle = (low + high) >> 1;
    const step = steps[middle];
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
  if (low >= steps.length) {
    return 6;
  }
  const lower = steps[high];
  const upper = steps[low];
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
