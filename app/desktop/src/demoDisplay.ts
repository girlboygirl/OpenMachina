import type {
  AbletonState,
  AudioSnapshot,
  AudioState,
  DeviceState,
  LiveConfig,
  TrackState,
} from "./types";
import {
  DISPLAY_FRAME_BYTES,
  DISPLAY_HEIGHT,
  DISPLAY_WIDTH,
} from "./displayGeometry";

export type DisplayPreviewView =
  | "channel"
  | "device"
  | "mixer-tracks"
  | "mixer-levels"
  | "mixer-spectrum";

const COLORS = {
  bg: "#0b0b0d",
  panel: "#151517",
  border: "#34343a",
  text: "#f2efe9",
  muted: "#b7b0a5",
  dim: "#938b7f",
  accent: "#d99a55",
  alt: "#93a6bc",
  good: "#79c79b",
  warn: "#e5c163",
  bad: "#e07a85",
};

type Ctx = CanvasRenderingContext2D;
type Side = "left" | "right";

interface EncoderCell {
  label: string;
  value: string;
  fraction: number;
  color: string;
}

/**
 * Browser demo fallback. The native shell asks the Rust live engine for the
 * real frames; when running `npm run dev` there is no backend, so draw the
 * same 480x272 screens from the mock session instead.
 */
export function demoPreviewFrame(
  view: DisplayPreviewView,
  state: AbletonState,
  audio: AudioState,
  live: LiveConfig,
): Uint8ClampedArray {
  const left = drawScreen("left", view, state, audio, live);
  const right = drawScreen("right", view, state, audio, live);
  const frame = new Uint8ClampedArray(DISPLAY_FRAME_BYTES * 2);
  frame.set(left, 0);
  frame.set(right, DISPLAY_FRAME_BYTES);
  return frame;
}

function drawScreen(
  side: Side,
  view: DisplayPreviewView,
  state: AbletonState,
  audio: AudioState,
  live: LiveConfig,
): Uint8ClampedArray {
  const canvas = document.createElement("canvas");
  canvas.width = DISPLAY_WIDTH;
  canvas.height = DISPLAY_HEIGHT;
  const ctx = canvas.getContext("2d");
  if (!ctx) return new Uint8ClampedArray(DISPLAY_FRAME_BYTES);

  ctx.fillStyle = COLORS.bg;
  ctx.fillRect(0, 0, DISPLAY_WIDTH, DISPLAY_HEIGHT);
  ctx.fillStyle = COLORS.panel;
  ctx.fillRect(0, 0, DISPLAY_WIDTH, 44);

  switch (view) {
    case "channel":
      drawChannel(ctx, side, state, live);
      break;
    case "device":
      drawDevice(ctx, side, state, live);
      break;
    case "mixer-tracks":
      drawMixerTracks(ctx, side, state, live);
      break;
    case "mixer-levels":
      drawMixerLevels(ctx, side, audio);
      break;
    case "mixer-spectrum":
      drawSpectrum(ctx, side, audio);
      break;
  }

  return ctx.getImageData(0, 0, DISPLAY_WIDTH, DISPLAY_HEIGHT).data;
}

function drawChannel(ctx: Ctx, side: Side, state: AbletonState, live: LiveConfig) {
  const track = selectedTrack(state);
  drawHeader(ctx, state, live, "channel", side, "Channel");
  if (side === "left") {
    text(ctx, "OPENMACHINA LIVE", 16, 10, 3, COLORS.text);
    text(ctx, track?.name ?? "No track", 16, 56, 2, COLORS.text);
    text(ctx, state.playing ? "PLAYING" : "STOP", 360, 56, 1, COLORS.dim);
    drawValueBar(ctx, "VOLUME", valueLabel(track?.volume, "dB"), track?.volume ?? 0, 16, 88, COLORS.good);
    drawValueBar(ctx, "PAN", panLabel(track?.pan), ((track?.pan ?? 0) + 1) / 2, 16, 116, COLORS.alt);
    text(ctx, `CLIPS 0/${track?.clips.length ?? 8}`, 16, 156, 2, COLORS.text);
    text(ctx, `DEVICE ${state.devices[0]?.name ?? "-"}`, 220, 156, 2, COLORS.dim);
    encoderStrip(ctx, channelCells(track, live, 0));
  } else {
    text(ctx, "TRACKS", 18, 54, 2, COLORS.muted);
    state.tracks.slice(0, 7).forEach((item, index) => {
      const y = 78 + index * 18;
      const active = index === state.selected_track;
      if (active) {
        ctx.fillStyle = COLORS.good;
        ctx.fillRect(12, y, 2, 9);
      }
      text(ctx, truncate(`${index + 1} ${item.name}`, 22), 16, y, 1, active ? COLORS.text : COLORS.muted);
    });
    encoderStrip(ctx, channelCells(track, live, 4));
  }
}

function drawDevice(ctx: Ctx, side: Side, state: AbletonState, live: LiveConfig) {
  const device = state.devices[0];
  const track = selectedTrack(state);
  drawHeader(ctx, state, live, "device", side, `Device 1/${Math.max(1, state.devices.length)}`);
  if (side === "left") {
    text(ctx, "OPENMACHINA LIVE", 16, 10, 3, COLORS.text);
    text(ctx, track?.name ?? "No track", 18, 54, 2, COLORS.text);
    if (device) {
      text(ctx, truncate(device.name, 30), 18, 84, 2, COLORS.alt);
      text(ctx, "DEVICE ON", 18, 114, 2, COLORS.good);
      text(ctx, "d1/d2 select device   d8 on/off", 18, 148, 1, COLORS.muted);
    } else {
      text(ctx, "NO DEVICE", 18, 84, 2, COLORS.muted);
    }
    encoderStrip(ctx, deviceCells(device, live).slice(0, 4));
  } else {
    text(ctx, "DEVICE CHAIN", 18, 54, 2, COLORS.muted);
    state.devices.slice(0, 6).forEach((item, index) => {
      const y = 78 + index * 18;
      const active = index === 0;
      if (active) {
        ctx.fillStyle = COLORS.alt;
        ctx.fillRect(12, y, 2, 9);
      }
      text(ctx, truncate(`${index + 1} ${item.name}`, 24), 16, y, 1, active ? COLORS.text : COLORS.muted);
    });
    encoderStrip(ctx, deviceCells(device, live).slice(4, 8));
  }
}

function drawMixerTracks(ctx: Ctx, side: Side, state: AbletonState, live: LiveConfig) {
  const start = side === "left" ? 0 : live.mixer_bank_size;
  const tracks = state.tracks.slice(start, start + 4);
  drawHeader(ctx, state, live, "mixer", side, `Mixer ${start + 1}-${start + 4}`);
  if (side === "left") {
    text(ctx, "OPENMACHINA LIVE", 16, 10, 3, COLORS.text);
  }
  tracks.forEach((track, index) => {
    const x = 8 + index * 118;
    text(ctx, truncate(track.name, 12), x, 58, 1, index === 0 ? COLORS.text : COLORS.muted);
    if (index === 0) {
      ctx.fillStyle = COLORS.warn;
      ctx.fillRect(x, 70, 104, 1);
    }
    meter(ctx, x + 10, 78, 36, 96, track.output_meter_left);
    meter(ctx, x + 58, 78, 36, 96, track.output_meter_right);
    text(ctx, "L", x + 10, 178, 1, COLORS.dim);
    text(ctx, "R", x + 58, 178, 1, COLORS.dim);
  });
}

function drawMixerLevels(ctx: Ctx, side: Side, audio: AudioState) {
  drawPageTitle(ctx, side, "LOUDNESS", "SPECTRUM");
  const tap = activeTap(audio);
  if (side === "left") {
    if (!tap) {
      text(ctx, "WAITING FOR MASTER TAP", 30, 120, 2, COLORS.warn);
      return;
    }
    const rows: Array<[string, string, string]> = [
      ["MOMENTARY", `${tap.momentary_lufs.toFixed(1)} LUFS`, COLORS.good],
      ["SHORT", `${tap.short_term_lufs.toFixed(1)} LUFS`, COLORS.good],
      ["INTEGRATED", `${tap.integrated_lufs.toFixed(1)} LUFS`, COLORS.text],
      ["RANGE", `${tap.range_lu.toFixed(1)} LU`, COLORS.muted],
      ["SAMPLE PEAK", `${tap.sample_peak_dbfs.toFixed(1)} dBFS`, COLORS.text],
      ["TRUE PEAK", `${tap.true_peak_dbtp.toFixed(1)} dBTP`, COLORS.text],
    ];
    rows.forEach(([label, value, color], index) => {
      const y = 62 + index * 23;
      text(ctx, label, 18, y, 1, COLORS.dim);
      text(ctx, value, 190, y - 3, 2, color);
    });
  } else {
    spectrum(ctx, tap?.spectrum_l ?? []);
  }
}

function drawSpectrum(ctx: Ctx, side: Side, audio: AudioState) {
  drawPageTitle(ctx, side, "SPECTRUM L", "SPECTRUM R");
  const tap = activeTap(audio);
  spectrum(ctx, (side === "left" ? tap?.spectrum_l : tap?.spectrum_r) ?? []);
}

function drawHeader(
  ctx: Ctx,
  state: AbletonState,
  live: LiveConfig,
  kind: "channel" | "device" | "mixer",
  side: Side,
  fallbackTitle: string,
) {
  if (side === "left") return;
  const page = live.pages.find((item) => item.enabled && item.kind === kind);
  text(ctx, truncate(page?.name ?? fallbackTitle, 22), 16, 12, 2, COLORS.text);
  const index = live.pages.filter((item) => item.enabled).findIndex((item) => item === page);
  const count = live.pages.filter((item) => item.enabled).length || 1;
  text(ctx, `${Math.max(1, index + 1)}/${count}`, 430, 14, 1, COLORS.dim);
  if (!state.playing) {
    text(ctx, "STOPPED", 398, 14, 1, COLORS.dim);
  }
}

function drawPageTitle(ctx: Ctx, side: Side, left: string, right: string) {
  text(ctx, side === "left" ? left : right, 16, 10, 3, COLORS.text);
}

function encoderStrip(ctx: Ctx, cells: EncoderCell[]) {
  cells.slice(0, 4).forEach((cell, index) => {
    const x = 16 + index * 114;
    ctx.fillStyle = COLORS.panel;
    ctx.fillRect(x, 198, 112, 68);
    ctx.fillStyle = COLORS.border;
    ctx.fillRect(x, 198, 112, 1);
    ctx.fillRect(x, 265, 112, 1);
    text(ctx, truncate(cell.label, 12), x + 6, 204, 1, COLORS.text);
    text(ctx, cell.value, x + 6, 224, 2, COLORS.text);
    ctx.fillStyle = COLORS.dim;
    ctx.fillRect(x + 4, 246, 104, 10);
    ctx.fillStyle = cell.color;
    ctx.fillRect(x + 4, 246, Math.round(104 * clamp01(cell.fraction)), 10);
  });
}

function drawValueBar(
  ctx: Ctx,
  labelText: string,
  valueText: string,
  fraction: number,
  x: number,
  y: number,
  color: string,
) {
  text(ctx, labelText, x, y, 2, COLORS.muted);
  text(ctx, valueText, x + 210, y, 2, COLORS.text);
  ctx.fillStyle = COLORS.panel;
  ctx.fillRect(x + 100, y + 2, 220, 20);
  ctx.fillStyle = color;
  ctx.fillRect(x + 100, y + 2, Math.round(220 * clamp01(fraction)), 20);
}

function meter(ctx: Ctx, x: number, y: number, width: number, height: number, level: number) {
  ctx.fillStyle = COLORS.panel;
  ctx.fillRect(x, y, width, height);
  const filled = Math.round(height * clamp01(level));
  if (filled > 0) {
    ctx.fillStyle = level > 0.9 ? COLORS.bad : level > 0.7 ? COLORS.warn : COLORS.good;
    ctx.fillRect(x, y + height - filled, width, filled);
  }
  ctx.fillStyle = COLORS.border;
  ctx.fillRect(x - 1, y - 1, width + 2, 1);
  ctx.fillRect(x - 1, y + height, width + 2, 1);
}

function spectrum(ctx: Ctx, bands: number[]) {
  ctx.fillStyle = COLORS.border;
  ctx.fillRect(24, 184, 432, 1);
  ctx.fillRect(24, 60, 1, 124);
  if (bands.length === 0) {
    text(ctx, "WAITING FOR MASTER TAP", 30, 132, 2, COLORS.warn);
    return;
  }
  const gap = bands.length > 64 ? 0 : 2;
  const width = Math.max(1, Math.floor((432 - gap * (bands.length - 1)) / bands.length));
  bands.forEach((value, index) => {
    const height = Math.round(124 * clamp01((20 * Math.log10(Math.max(value, 1e-6)) + 60) / 60));
    const x = 24 + index * (width + gap);
    ctx.fillStyle = COLORS.alt;
    ctx.fillRect(x, 184 - height, width, height);
    ctx.fillStyle = COLORS.text;
    ctx.fillRect(x, 184 - height, width, 1);
  });
}

function channelCells(track: TrackState | undefined, live: LiveConfig, offset: number): EncoderCell[] {
  const slots = live.channel_slots.slice(offset, offset + 4);
  return slots.map((slot) => {
    if (slot.action.type === "volume") {
      return { label: slot.label, value: valueLabel(track?.volume, "dB"), fraction: track?.volume ?? 0, color: COLORS.good };
    }
    if (slot.action.type === "pan") {
      return { label: slot.label, value: panLabel(track?.pan), fraction: ((track?.pan ?? 0) + 1) / 2, color: COLORS.alt };
    }
    if (slot.action.type === "send") {
      const value = track?.sends[slot.action.index] ?? 0;
      return { label: slot.label, value: value.toFixed(2), fraction: value, color: COLORS.alt };
    }
    return { label: slot.label, value: "--", fraction: 0, color: COLORS.dim };
  });
}

function deviceCells(device: DeviceState | undefined, live: LiveConfig): EncoderCell[] {
  return (device?.parameters ?? [])
    .filter((parameter) => !live.skip_device_parameters.includes(parameter.name))
    .slice(0, 8)
    .map((parameter) => {
      const span = parameter.max - parameter.min || 1;
      return {
        label: parameter.name,
        value: parameter.value.toFixed(2),
        fraction: (parameter.value - parameter.min) / span,
        color: COLORS.alt,
      };
    });
}

function selectedTrack(state: AbletonState): TrackState | undefined {
  return state.tracks[state.selected_track] ?? state.tracks[0];
}

function activeTap(audio: AudioState): AudioSnapshot | null {
  return audio.tap.listening && !audio.tap.stale ? audio.tap : null;
}

function valueLabel(value: number | undefined, unit: string) {
  if (value === undefined) return "-";
  const db = value <= 1e-6 ? -120 : 20 * Math.log10(value);
  return `${db.toFixed(1)} ${unit}`;
}

function panLabel(value: number | undefined) {
  if (value === undefined) return "-";
  return `${value >= 0 ? "+" : ""}${value.toFixed(2)}`;
}

function text(ctx: Ctx, value: string, x: number, y: number, scale: 1 | 2 | 3, color: string) {
  ctx.fillStyle = color;
  ctx.font = `${scale * 10}px "IBM Plex Mono", ui-monospace, monospace`;
  ctx.textBaseline = "top";
  ctx.fillText(value, x, y);
}

function truncate(value: string, max: number) {
  return value.length > max ? `${value.slice(0, max - 1)}…` : value;
}

function clamp01(value: number) {
  return Math.max(0, Math.min(1, value));
}
