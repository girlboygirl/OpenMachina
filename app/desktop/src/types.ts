export type ButtonMode = "momentary" | "toggle";
export type EncoderMode = "relative_offset" | "relative_signed" | "absolute";

export type Mapping =
  | { type: "note"; channel: number; note: number; mode: ButtonMode }
  | { type: "cc"; channel: number; cc: number; mode: ButtonMode }
  | {
      type: "encoder";
      channel: number;
      cc: number;
      mode: EncoderMode;
      max: number;
      sensitivity: number;
    }
  | { type: "disabled" };

export interface Profile {
  name: string;
  controls: Record<string, Mapping>;
}

export interface AppSettings {
  audio_tap_port: number;
  spectrum_bands: number;
  ableton_control_port: number;
  ableton_feedback_port: number;
  display_fps: number;
  display_font: string;
  group_active_color: string;
  group_inactive_color: string;
  pad_playing_color: string;
  pad_recording_color: string;
  pad_loaded_color: string;
  midi_output_port: string;
  keyboard_output_port: string;
  scale_pads: boolean;
  surface_mode: SurfaceMode;
  start_minimized: boolean;
  demo_mode: boolean;
  ableton_auto_connect: boolean;
}

export type SurfaceMode = "live" | "midi";

export interface MidiStatus {
  running: boolean;
  hardware_connected: boolean;
  profile: string;
  output_port: string | null;
  messages: number;
  error: string | null;
  keyboard_mode: boolean;
  scale_active: boolean;
  scale_label: string | null;
  scale_reason: string | null;
}

export interface SurfaceStatus {
  mode: SurfaceMode;
  live: LiveSnapshot;
  midi: MidiStatus;
}

export type LivePageKind = "channel" | "device" | "mixer";

export interface LivePage {
  id: string;
  name: string;
  kind: LivePageKind;
  enabled: boolean;
  default: boolean;
}

export type ChannelAction =
  | { type: "volume" }
  | { type: "pan" }
  | { type: "send"; index: number }
  | { type: "disabled" };

export interface ChannelSlot {
  label: string;
  action: ChannelAction;
}

export type KeyboardLayout = "chromatic" | "scale";

export interface PressureSettings {
  curve: number;
  s_curve: number;
  onset_fade_ms: number;
  velocity_window_ms: number;
  hysteresis: number;
  smoothing: number;
  baseline_rate: number;
  dead_zone: number;
  release_tune: number;
  slew_amount: number;
  adaptation_time_ms: number;
  pressure_sensitivity: number;
  analysis_window_ms: number;
}

export interface KeyboardConfig {
  layout: KeyboardLayout;
  mpe: boolean;
  touch_cc: number;
  pressure: PressureSettings;
}

export interface LiveConfig {
  version: number;
  pages: LivePage[];
  channel_slots: ChannelSlot[];
  skip_device_parameters: string[];
  mixer_bank_size: number;
  wheel_step: number;
  arrow_step: number;
  keyboard: KeyboardConfig;
}

export interface HidInfo {
  path: string;
  product: string | null;
  manufacturer: string | null;
  serial: string | null;
  interface: number;
  usage_page: number;
  usage: number;
}

export interface HardwareInfo {
  hid: HidInfo[];
  display_present: boolean;
  error: string | null;
}

export interface ClipState {
  has_clip: boolean;
  is_playing: boolean;
  is_recording: boolean;
  is_triggered: boolean;
}

export interface TrackState {
  name: string;
  volume: number;
  pan: number;
  mute: boolean;
  solo: boolean;
  sends: number[];
  clips: ClipState[];
  output_meter_level: number;
  output_meter_left: number;
  output_meter_right: number;
}

export interface ParameterState {
  name: string;
  value: number;
  min: number;
  max: number;
}

export interface DeviceState {
  name: string;
  class_name: string;
  device_type: number;
  can_have_drum_pads: boolean;
  parameters: ParameterState[];
}

export interface AbletonState {
  tempo: number;
  playing: boolean;
  recording: boolean;
  metronome: boolean;
  current_time: number;
  selected_track: number;
  selected_scene: number;
  scale_mode: boolean;
  scale_name: string;
  root_note: number;
  scale_intervals: number[];
  tracks: TrackState[];
  devices: DeviceState[];
}

export interface AbletonSnapshot {
  connected: boolean;
  control_port: number;
  feedback_port: number;
  error: string | null;
  state: AbletonState | null;
  state_seq: number;
  last_state_ms: number | null;
}

export interface AudioSnapshot {
  listening: boolean;
  port: number;
  stale: boolean;
  packets: number;
  peak_l: number;
  peak_r: number;
  rms_l: number;
  rms_r: number;
  momentary_lufs: number;
  short_term_lufs: number;
  integrated_lufs: number;
  range_lu: number;
  sample_peak_dbfs: number;
  true_peak_dbtp: number;
  spectrum_l: number[];
  spectrum_r: number[];
  spectrum_bands: number;
  messages_per_second: number;
  poll_micros: number;
  error: string | null;
}

export interface SystemSnapshot {
  listening: boolean;
  endpoint: string | null;
  peak: number;
  peak_l: number;
  peak_r: number;
  error: string | null;
}

export interface AudioState {
  tap: AudioSnapshot;
  system: SystemSnapshot;
}

export interface PressureProbe {
  pad: number;
  raw: number;
  result: number;
}

export interface KeyboardSnapshot {
  active: boolean;
  settings_open: boolean;
  mpe: boolean;
  layout: KeyboardLayout;
  root: string;
  scale: string | null;
  octave: number;
  output_port: string | null;
  voices: number;
  scale_reason: string | null;
  pressure: PressureProbe | null;
  pressure_settings: PressureSettings;
  error: string | null;
}

export interface LiveSnapshot {
  running: boolean;
  hardware_connected: boolean;
  ableton_connected: boolean;
  page: LivePageKind;
  page_name: string;
  page_position: number;
  page_count: number;
  track_index: number | null;
  track_name: string | null;
  bank_start: number;
  focus: number;
  device_index: number;
  device_name: string | null;
  keyboard: KeyboardSnapshot | null;
  error: string | null;
}

export interface Bootstrap {
  version: string;
  config_root: string;
  settings: AppSettings;
  live: LiveConfig;
  profile: Profile;
  hardware: HardwareInfo;
  ableton: AbletonSnapshot;
  live_status: LiveSnapshot;
  midi_status: MidiStatus;
  audio_status: AudioState;
  midi_ports: string[];
  default_pressure: PressureSettings;
  startup_warnings: string[];
}

export type AbletonCommand =
  | { type: "play" }
  | { type: "stop" }
  | { type: "record"; enabled?: boolean }
  | { type: "select_track"; index: number }
  | { type: "set_volume"; value: number }
  | { type: "adjust_volume"; delta: number }
  | { type: "set_pan"; value: number }
  | { type: "adjust_pan"; delta: number }
  | { type: "set_mute"; value: boolean }
  | { type: "set_solo"; value: boolean }
  | { type: "set_send"; index: number; value: number }
  | { type: "adjust_send"; index: number; delta: number }
  | { type: "set_device_parameter"; device: number; parameter: number; value: number }
  | { type: "adjust_device_parameter"; device: number; parameter: number; delta: number }
  | { type: "set_device_on"; device: number; enabled: boolean }
  | { type: "launch_clip"; track: number; slot: number }
  | { type: "launch_scene"; scene: number }
  | { type: "set_tempo"; bpm: number }
  | { type: "refresh" };

export type PageId =
  | "dashboard"
  | "status"
  | "ableton"
  | "midi"
  | "live"
  | "display"
  | "audio"
  | "settings";
