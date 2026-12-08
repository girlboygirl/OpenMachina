import type {
  AbletonCommand,
  AbletonSnapshot,
  Bootstrap,
  LiveSnapshot,
  MidiStatus,
  PageId,
  SurfaceMode,
} from "../types";
import { BipolarMeter, Button, Meter, PressureDiagram } from "../components";
import { volumeLabel } from "../volume";

const WORKSPACE_LINKS: Array<{
  page: PageId;
  label: string;
  detail: string;
}> = [
  { page: "ableton", label: "Ableton", detail: "Tracks, transport and devices" },
  { page: "live", label: "Live Pages", detail: "Page order and encoders" },
  { page: "midi", label: "MIDI Profiles", detail: "Standalone mapping" },
  { page: "display", label: "Display", detail: "Screens, refresh and LEDs" },
  { page: "audio", label: "Audio", detail: "Tap, loudness and spectrum" },
  { page: "status", label: "Status", detail: "Connections and tests" },
];

export function Dashboard({
  bootstrap,
  ableton,
  liveStatus,
  midiStatus,
  surfaceMode,
  onNavigate,
  onCommand,
  onSetSurfaceMode,
  onStartLive,
  onStartMidi,
  onStopLive,
  onStopMidi,
}: {
  bootstrap: Bootstrap;
  ableton: AbletonSnapshot | null;
  liveStatus: LiveSnapshot;
  midiStatus: MidiStatus;
  surfaceMode: SurfaceMode;
  onNavigate: (page: PageId) => void;
  onCommand: (command: AbletonCommand) => void;
  onSetSurfaceMode: (mode: SurfaceMode) => void;
  onStartLive: () => void;
  onStartMidi: () => void;
  onStopLive: () => void;
  onStopMidi: () => void;
}) {
  const state = ableton?.state ?? null;
  const selected = state?.tracks[state.selected_track] ?? null;
  const live = surfaceMode === "live";
  const surfaceRunning = live ? liveStatus.running : midiStatus.running;
  const surfaceError = live ? liveStatus.error : midiStatus.error;
  const enabledPages = bootstrap.live.pages.filter((page) => page.enabled).length;

  return (
    <div className="page-grid dashboard">
      <div className="dashboard-grid">
        <section className="panel-block session-panel">
          <div className="block-head">
            <div>
              <span className="eyebrow">Session</span>
              <h2 className="session-title">
                {selected?.name ?? (state ? "No track selected" : "Ableton offline")}
              </h2>
            </div>
            {state && (
              <div className="session-meta">
                <span className={state.playing ? "state-good" : "state-muted"}>
                  {state.playing ? "Playing" : "Stopped"}
                </span>
                {state.recording && <span className="state-bad">Recording</span>}
                <span className="mono">{state.tempo.toFixed(1)} BPM</span>
              </div>
            )}
          </div>

          {state ? (
            <>
              <div className="session-meters">
                <Meter
                  label="Volume"
                  value={selected?.volume ?? 0}
                  valueLabel={volumeLabel(selected?.volume ?? 0)}
                  tone="good"
                />
                <BipolarMeter label="Pan" value={selected?.pan ?? 0} />
              </div>
              <div className="clip-grid" aria-label="Selected track clip slots">
                {(selected?.clips ?? []).slice(0, 16).map((clip, index) => (
                  <div
                    key={index}
                    className={`clip ${clip.has_clip ? "has" : ""} ${
                      clip.is_playing ? "playing" : ""
                    } ${clip.is_recording ? "recording" : ""}`}
                    title={`Slot ${index + 1}`}
                  />
                ))}
              </div>
              <div className="transport-row">
                <Button
                  variant="primary"
                  size="sm"
                  onClick={() => onCommand({ type: "play" })}
                  disabled={state.playing}
                >
                  Play
                </Button>
                <Button
                  size="sm"
                  onClick={() => onCommand({ type: "stop" })}
                  disabled={!state.playing}
                >
                  Stop
                </Button>
                <Button
                  size="sm"
                  variant={state.recording ? "danger" : "secondary"}
                  onClick={() =>
                    onCommand({ type: "record", enabled: !state.recording })
                  }
                >
                  {state.recording ? "Stop recording" : "Record"}
                </Button>
              </div>
            </>
          ) : (
            <div className="inline-alert">
              <span>The Ableton bridge is not connected.</span>
              <button type="button" onClick={() => onNavigate("status")}>
                Open Status
              </button>
            </div>
          )}
        </section>

        <section className="panel-block surface-panel">
          <div className="block-head">
            <div>
              <span className="eyebrow">Surface</span>
              <h2>{live ? "Live surface" : "MIDI bridge"}</h2>
            </div>
          </div>

          <div className="segmented" aria-label="Surface mode">
            <button
              type="button"
              className={live ? "active" : ""}
              onClick={() => onSetSurfaceMode("live")}
            >
              Live
            </button>
            <button
              type="button"
              className={!live ? "active" : ""}
              onClick={() => onSetSurfaceMode("midi")}
            >
              MIDI
            </button>
          </div>

          <div className="surface-line">
            <span
              className={`status-dot ${surfaceRunning ? "status-good" : surfaceError ? "status-bad" : "status-warn"}`}
              aria-hidden="true"
            />
            <span>{surfaceRunning ? "Running" : "Stopped"}</span>
            {!surfaceRunning && surfaceError && (
              <span className="surface-error">{surfaceError}</span>
            )}
          </div>

          <p className="surface-detail">
            {live
              ? liveStatus.running
                ? `${liveStatus.page_name} ${liveStatus.page_position}/${liveStatus.page_count} · ${
                    liveStatus.track_name ?? "no track"
                  } · bank ${liveStatus.bank_start + 1}${
                    liveStatus.keyboard?.active
                      ? ` · ${liveStatus.keyboard.root} ${liveStatus.keyboard.layout}${
                          liveStatus.keyboard.mpe ? " MPE" : ""
                        }`
                      : ""
                  }`
                : `${enabledPages} live pages configured`
              : midiStatus.running
                ? `${midiStatus.profile || "MIDI profile"} · ${
                    midiStatus.output_port ?? "no output"
                  } · ${midiStatus.messages} messages`
                : "Standalone control mappings for the MK3"}
          </p>

          <PressureDiagram
            compact
            pressure={liveStatus.keyboard?.pressure_settings ?? bootstrap.live.keyboard.pressure}
            probe={liveStatus.keyboard?.pressure ?? null}
          />

          <div className="hstack">
            <Button
              size="sm"
              variant={surfaceRunning ? "danger" : "primary"}
              onClick={
                live
                  ? surfaceRunning
                    ? onStopLive
                    : onStartLive
                  : surfaceRunning
                    ? onStopMidi
                    : onStartMidi
              }
            >
              {surfaceRunning ? "Stop surface" : "Start surface"}
            </Button>
            <Button
              size="sm"
              variant="ghost"
              onClick={() => onNavigate(live ? "live" : "midi")}
            >
              Configure
            </Button>
            <Button size="sm" variant="ghost" onClick={() => onNavigate("display")}>
              Display
            </Button>
          </div>
        </section>
      </div>

      <section className="panel-block workspace-panel">
        <div className="block-head">
          <div>
            <span className="eyebrow">Workspace</span>
            <h2>Jump to</h2>
          </div>
        </div>
        <div className="workspace-grid">
          {WORKSPACE_LINKS.map((link) => (
            <button
              type="button"
              className="workspace-link"
              key={link.page}
              onClick={() => onNavigate(link.page)}
            >
              <span>{link.label}</span>
              <small>{link.detail}</small>
            </button>
          ))}
        </div>
      </section>

      <p className="page-note">
        Connection details, USB interfaces and hardware tests are on{" "}
        <button type="button" onClick={() => onNavigate("status")}>
          Status
        </button>
        .
      </p>
    </div>
  );
}
