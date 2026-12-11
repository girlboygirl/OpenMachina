import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AbletonCommand,
  AbletonSnapshot,
  AbletonState,
  AppSettings,
  AudioSnapshot,
  AudioState,
  Bootstrap,
  HardwareInfo,
  LiveConfig,
  LiveSnapshot,
  MidiStatus,
  Profile,
  SurfaceMode,
  SurfaceStatus,
  SystemSnapshot,
} from "./types";
import { demoPreviewFrame, type DisplayPreviewView } from "./demoDisplay";

export const isTauri =
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

const mockSettings: AppSettings = {
  audio_tap_port: 57130,
  spectrum_bands: 12,
  ableton_control_port: 57131,
  ableton_feedback_port: 57132,
  display_fps: 30,
  display_font: "IBM Plex Mono (embedded)",
  group_active_color: "#00ff00",
  group_inactive_color: "#002800",
  pad_playing_color: "#00ff30",
  pad_recording_color: "#ff3038",
  pad_loaded_color: "#ff8030",
  midi_output_port: "Maschine MK3 Ctrl MIDI",
  keyboard_output_port: "OpenMachina Keyboard (A)",
  scale_pads: true,
  surface_mode: "live",
  start_minimized: false,
  demo_mode: true,
  ableton_auto_connect: true,
};

const mockLive: LiveConfig = {
  version: 1,
  pages: [
    { id: "channel", name: "Channel", kind: "channel", enabled: true, default: true },
    { id: "device", name: "Device", kind: "device", enabled: true, default: false },
    { id: "mixer", name: "Mixer", kind: "mixer", enabled: true, default: false },
  ],
  channel_slots: [
    { label: "Volume", action: { type: "volume" } },
    { label: "Pan", action: { type: "pan" } },
    { label: "Send A", action: { type: "send", index: 0 } },
    { label: "Send B", action: { type: "send", index: 1 } },
    { label: "Send C", action: { type: "send", index: 2 } },
    { label: "Send D", action: { type: "send", index: 3 } },
    { label: "Send E", action: { type: "send", index: 4 } },
    { label: "Send F", action: { type: "send", index: 5 } },
  ],
  skip_device_parameters: ["Device On"],
  mixer_bank_size: 8,
  wheel_step: 1,
  arrow_step: 8,
  keyboard: {
    layout: "chromatic",
    mpe: false,
    touch_cc: 74,
    pressure: {
      curve: 34,
      s_curve: -100,
      onset_fade_ms: 10,
      velocity_window_ms: 5,
      hysteresis: 80,
      smoothing: 150,
      baseline_rate: 20,
      dead_zone: 15,
      release_tune: 100,
      slew_amount: 60,
      adaptation_time_ms: 250,
      pressure_sensitivity: 60,
      analysis_window_ms: 80,
    },
  },
};

const mockProfile: Profile = {
  name: "Default (demo)",
  controls: {
    play: { type: "note", channel: 1, note: 36, mode: "momentary" },
    stop: { type: "note", channel: 1, note: 37, mode: "momentary" },
    shift: { type: "cc", channel: 1, cc: 27, mode: "momentary" },
    k1: {
      type: "encoder",
      channel: 1,
      cc: 100,
      mode: "relative_offset",
      max: 999,
      sensitivity: 8,
    },
    k2: {
      type: "encoder",
      channel: 1,
      cc: 101,
      mode: "relative_offset",
      max: 999,
      sensitivity: 8,
    },
    pad1: { type: "note", channel: 1, note: 40, mode: "momentary" },
    pad2: { type: "note", channel: 1, note: 41, mode: "momentary" },
    masterVolume: { type: "cc", channel: 1, cc: 7, mode: "momentary" },
  },
};

const mockHardware: HardwareInfo = {
  hid: [
    {
      path: "\\\\?\\HID#VID_17CC&PID_1600&MI_04#demo",
      product: "Maschine MK3 HID",
      manufacturer: "Native Instruments",
      serial: "DEMO0001",
      interface: 4,
      usage_page: 0xff01,
      usage: 0,
    },
  ],
  display_present: true,
  error: null,
};

const mockTracks = Array.from({ length: 12 }, (_, index) => ({
  name:
    index === 0
      ? "1-Operator"
      : index === 1
        ? "2-Wavetable"
        : index < 8
          ? `${index + 1}-Track ${index + 1}`
          : `${index + 1}-Audio`,
  volume: index === 0 ? 0.72 : 0.8,
  pan: index === 0 ? 0 : index === 1 ? -0.15 : 0,
  mute: false,
  solo: false,
  sends: [0.1, 0.25],
  clips:
    index === 0
      ? Array.from({ length: 8 }, (_, slot) => ({
          has_clip: slot < 4,
          is_playing: slot === 1,
          is_recording: false,
          is_triggered: false,
        }))
      : Array.from({ length: 8 }, () => ({
          has_clip: false,
          is_playing: false,
          is_recording: false,
          is_triggered: false,
        })),
  output_meter_level: index === 0 ? 0.64 : 0.38,
  output_meter_left: index === 0 ? 0.68 : 0.4,
  output_meter_right: index === 0 ? 0.6 : 0.36,
}));

const mockAbletonState: AbletonState = {
  tempo: 120,
  playing: true,
  recording: false,
  metronome: false,
  current_time: 32.5,
  selected_track: 0,
  selected_scene: 0,
  scale_mode: true,
  scale_name: "Major",
  root_note: 0,
  scale_intervals: [0, 2, 4, 5, 7, 9, 11],
  tracks: mockTracks,
  devices: [
    {
      name: "Operator",
      class_name: "Operator",
      device_type: 1,
      can_have_drum_pads: false,
      parameters: [
        { name: "Device On", value: 1, min: 0, max: 1 },
        { name: "Volume", value: 0.78, min: 0, max: 1 },
        { name: "Pan", value: 0.02, min: -1, max: 1 },
        { name: "Coarse", value: 0.5, min: 0, max: 1 },
        { name: "Fine", value: 0.5, min: 0, max: 1 },
        { name: "Filter Freq", value: 0.63, min: 0, max: 1 },
        { name: "Filter Res", value: 0.24, min: 0, max: 1 },
        { name: "Attack", value: 0.1, min: 0, max: 1 },
      ],
    },
    {
      name: "EQ Eight",
      class_name: "Eq8",
      device_type: 2,
      can_have_drum_pads: false,
      parameters: [
        { name: "Device On", value: 1, min: 0, max: 1 },
        { name: "Low Gain", value: 0.52, min: 0, max: 1 },
        { name: "Mid Gain", value: 0.48, min: 0, max: 1 },
        { name: "High Gain", value: 0.55, min: 0, max: 1 },
      ],
    },
  ],
};

const mockAbleton: AbletonSnapshot = {
  connected: true,
  control_port: 57131,
  feedback_port: 57132,
  error: null,
  state: mockAbletonState,
  state_seq: 1,
  last_state_ms: Date.now(),
};

const mockAudioStatus: AudioSnapshot = {
  listening: true,
  port: 57130,
  stale: false,
  packets: 4821,
  peak_l: 0.72,
  peak_r: 0.68,
  rms_l: 0.35,
  rms_r: 0.32,
  momentary_lufs: -14.2,
  short_term_lufs: -15.1,
  integrated_lufs: -16.0,
  range_lu: 6.2,
  sample_peak_dbfs: -1.4,
  true_peak_dbtp: -0.9,
  spectrum_l: [0.2, 0.35, 0.5, 0.42, 0.3, 0.26, 0.2, 0.16, 0.12, 0.09, 0.06, 0.03],
  spectrum_r: [0.18, 0.3, 0.45, 0.38, 0.28, 0.24, 0.18, 0.14, 0.1, 0.08, 0.05, 0.03],
  spectrum_bands: 12,
  messages_per_second: 1080,
  poll_micros: 34,
  error: null,
};

const mockSystemStatus: SystemSnapshot = {
  listening: true,
  endpoint: "Main (Maschine MK3 WDM Audio)",
  peak: 0.14,
  peak_l: 0.14,
  peak_r: 0.12,
  error: null,
};

const mockAudioState: AudioState = {
  tap: mockAudioStatus,
  system: mockSystemStatus,
};

const mockMidiStatus: MidiStatus = {
  running: false,
  hardware_connected: false,
  profile: "Default (demo)",
  output_port: null,
  messages: 0,
  error: null,
  keyboard_mode: false,
  scale_active: false,
  scale_label: null,
  scale_reason: "Live scale mode is off",
};

const mockLiveStatus: LiveSnapshot = {
  running: true,
  hardware_connected: true,
  ableton_connected: true,
  page: "channel",
  page_name: "Channel",
  page_position: 1,
  page_count: 3,
  track_index: 0,
  track_name: "1-Operator",
  bank_start: 0,
  focus: 0,
  device_index: 0,
  device_name: "Operator",
  keyboard: {
    active: false,
    settings_open: false,
    mpe: false,
    layout: "chromatic",
    root: "C4",
    scale: "C Major",
    octave: 0,
    output_port: "OpenMachina Keyboard (A)",
    voices: 0,
    scale_reason: null,
    pressure: null,
    pressure_settings: mockLive.keyboard.pressure,
    error: null,
  },
  error: null,
};

export const mockBootstrap: Bootstrap = {
  version: "0.1.0-demo",
  config_root: "C:\\Users\\You\\AppData\\Roaming\\OpenMachina",
  settings: mockSettings,
  live: mockLive,
  profile: mockProfile,
  hardware: mockHardware,
  ableton: mockAbleton,
  live_status: mockLiveStatus,
  midi_status: mockMidiStatus,
  audio_status: mockAudioState,
  midi_ports: [
    "OpenMachina Keyboard (A)",
    "Maschine MK3 Ctrl MIDI",
    "Microsoft GS Wavetable Synth",
  ],
  default_pressure: structuredClone(mockLive.keyboard.pressure),
  startup_warnings: [],
};

export async function loadBootstrap(): Promise<Bootstrap> {
  if (!isTauri) {
    return structuredClone(mockBootstrap);
  }
  return invoke<Bootstrap>("bootstrap");
}

export async function saveSettings(settings: AppSettings): Promise<void> {
  if (!isTauri) return;
  await invoke("save_settings", { settings });
}

export async function saveLiveConfig(live: LiveConfig): Promise<void> {
  if (!isTauri) return;
  await invoke("save_live_config", { live });
}

export async function saveProfile(profile: Profile): Promise<void> {
  if (!isTauri) return;
  await invoke("save_profile", { profile });
}

export async function sendAbleton(command: AbletonCommand): Promise<void> {
  if (!isTauri) return;
  await invoke("ableton_command", { command });
}

export async function refreshAbleton(): Promise<void> {
  if (!isTauri) return;
  await invoke("refresh_ableton");
}

export async function getAbletonStatus(): Promise<AbletonSnapshot> {
  if (!isTauri) return structuredClone(mockAbleton);
  return invoke<AbletonSnapshot>("get_ableton_status");
}

export async function getAudioStatus(): Promise<AudioState> {
  if (!isTauri) return structuredClone(mockAudioState);
  return invoke<AudioState>("get_audio_status");
}

export async function getLiveStatus(): Promise<LiveSnapshot> {
  if (!isTauri) return structuredClone(mockLiveStatus);
  return invoke<LiveSnapshot>("get_live_status");
}

export async function getMidiStatus(): Promise<MidiStatus> {
  if (!isTauri) return structuredClone(mockMidiStatus);
  return invoke<MidiStatus>("get_midi_status");
}

function mockSurfaceStatus(mode: SurfaceMode): SurfaceStatus {
  return {
    mode,
    live:
      mode === "live"
        ? structuredClone(mockLiveStatus)
        : {
            ...structuredClone(mockLiveStatus),
            running: false,
            hardware_connected: false,
            ableton_connected: false,
            track_index: null,
            track_name: null,
            keyboard: null,
            error: "Live surface inactive",
          },
    midi:
      mode === "midi"
        ? {
            ...structuredClone(mockMidiStatus),
            running: true,
            hardware_connected: true,
            output_port: mockSettings.midi_output_port,
            error: null,
            keyboard_mode: false,
            scale_active: true,
            scale_label: "C Major",
            scale_reason: null,
          }
        : structuredClone(mockMidiStatus),
  };
}

export async function getSurfaceStatus(): Promise<SurfaceStatus> {
  if (!isTauri) return mockSurfaceStatus(mockSettings.surface_mode);
  return invoke<SurfaceStatus>("get_surface_status");
}

export async function setSurfaceMode(mode: SurfaceMode): Promise<SurfaceStatus> {
  if (!isTauri) {
    mockSettings.surface_mode = mode;
    return mockSurfaceStatus(mode);
  }
  return invoke<SurfaceStatus>("set_surface_mode", { mode });
}

export async function startMidi(): Promise<MidiStatus> {
  if (!isTauri) {
    mockSettings.surface_mode = "midi";
    return mockSurfaceStatus("midi").midi;
  }
  return invoke<MidiStatus>("start_midi");
}

export async function stopMidi(): Promise<MidiStatus> {
  if (!isTauri) {
    return {
      ...structuredClone(mockMidiStatus),
      error: "MIDI bridge stopped",
    };
  }
  return invoke<MidiStatus>("stop_midi");
}

export async function startLive(): Promise<LiveSnapshot> {
  if (!isTauri) return structuredClone(mockLiveStatus);
  return invoke<LiveSnapshot>("start_live");
}

export async function stopLive(): Promise<LiveSnapshot> {
  if (!isTauri) {
    return {
      ...structuredClone(mockLiveStatus),
      running: false,
      hardware_connected: false,
      ableton_connected: false,
      track_index: null,
      track_name: null,
      keyboard: null,
      error: null,
    };
  }
  return invoke<LiveSnapshot>("stop_live");
}

export async function refreshHardware(): Promise<HardwareInfo> {
  if (!isTauri) return structuredClone(mockHardware);
  return invoke<HardwareInfo>("refresh_hardware");
}

export async function reconnectHardware(): Promise<void> {
  if (!isTauri) return;
  await invoke("reconnect_hardware");
}

export async function listMidiPorts(): Promise<string[]> {
  if (!isTauri) return structuredClone(mockBootstrap.midi_ports);
  return invoke<string[]>("list_midi_ports");
}

export async function runLedTest(mode: "all" | "off"): Promise<string> {
  if (!isTauri) {
    return mode === "off"
      ? "Demo: all LEDs cleared"
      : "Demo: all LEDs and pads set";
  }
  return invoke<string>("run_led_test", { mode });
}

export async function runDisplayTest(pattern: "amber" | "white" | "off"): Promise<string> {
  if (!isTauri) return `Demo: display pattern '${pattern}' sent`;
  return invoke<string>("run_display_test", { pattern });
}

export type { DisplayPreviewView } from "./demoDisplay";

export async function getDisplayPreview(
  view: DisplayPreviewView,
): Promise<Uint8ClampedArray | null> {
  if (!isTauri) {
    return demoPreviewFrame(view, mockAbletonState, mockAudioState, mockLive);
  }
  const buffer = await invoke<ArrayBuffer>("display_preview", { view });
  return new Uint8ClampedArray(buffer);
}

export async function subscribeAbleton(
  callback: (snapshot: AbletonSnapshot) => void,
): Promise<UnlistenFn> {
  if (!isTauri) {
    // Demo mode: tick the feedback counter so liveness matches a live remote script.
    const timer = window.setInterval(() => {
      mockAbleton.last_state_ms = Date.now();
      mockAbleton.state_seq += 1;
      callback(structuredClone(mockAbleton));
    }, 1000);
    return () => window.clearInterval(timer);
  }
  return listen<AbletonSnapshot>("ableton-state", (event) => callback(event.payload));
}

export async function subscribeLive(
  callback: (snapshot: LiveSnapshot) => void,
): Promise<UnlistenFn> {
  if (!isTauri) return () => {};
  return listen<LiveSnapshot>("live-state", (event) => callback(event.payload));
}

export async function subscribeMidi(
  callback: (snapshot: MidiStatus) => void,
): Promise<UnlistenFn> {
  if (!isTauri) return () => {};
  return listen<MidiStatus>("midi-state", (event) => callback(event.payload));
}

export async function subscribeAudio(
  callback: (snapshot: AudioState) => void,
): Promise<UnlistenFn> {
  if (!isTauri) {
    // Demo mode: keep the tap reporting so the meters and spectrum stay live
    // without Ableton, the Max device or an MK3.
    let phase = 0;
    const timer = window.setInterval(() => {
      phase += 0.14;
      const tap = mockAudioState.tap;
      const sweep = 0.5 + 0.5 * Math.sin(phase);
      tap.peak_l = 0.42 + 0.34 * sweep;
      tap.peak_r = 0.36 + 0.3 * Math.cos(phase * 1.1);
      tap.rms_l = 0.18 + 0.16 * sweep;
      tap.rms_r = 0.16 + 0.14 * Math.cos(phase * 1.1);
      tap.momentary_lufs = -15.5 + 3 * sweep;
      tap.short_term_lufs = -16.1 + 2 * sweep;
      tap.spectrum_l = tap.spectrum_l.map((_, index) =>
        0.08 + 0.5 * Math.abs(Math.sin(phase + index * 0.7)),
      );
      tap.spectrum_r = tap.spectrum_r.map((_, index) =>
        0.07 + 0.45 * Math.abs(Math.cos(phase * 1.1 + index * 0.6)),
      );
      tap.packets += 29;
      tap.messages_per_second = 29 * tap.spectrum_bands;
      callback(structuredClone(mockAudioState));
    }, 100);
    return () => window.clearInterval(timer);
  }
  return listen<AudioState>("audio-levels", (event) => callback(event.payload));
}
