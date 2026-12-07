import type {
  AbletonSnapshot,
  AudioState,
  Bootstrap,
  LiveSnapshot,
  MidiStatus,
  PageId,
  SurfaceMode,
} from "../types";
import {
  Badge,
  BipolarMeter,
  Button,
  Card,
  Meter,
  SectionTitle,
  Stat,
} from "../components";
import { volumeLabel } from "../volume";

export function Dashboard({
  bootstrap,
  ableton,
  liveStatus,
  midiStatus,
  surfaceMode,
  audioStatus,
  onNavigate,
  onRefresh,
  onSetSurfaceMode,
  onStartLive,
  onStartMidi,
  onStopLive,
  onStopMidi,
  onLedTest,
  onDisplayTest,
}: {
  bootstrap: Bootstrap;
  ableton: AbletonSnapshot | null;
  liveStatus: LiveSnapshot;
  midiStatus: MidiStatus;
  surfaceMode: SurfaceMode;
  audioStatus: AudioState;
  onNavigate: (page: PageId) => void;
  onRefresh: () => void;
  onSetSurfaceMode: (mode: SurfaceMode) => void;
  onStartLive: () => void;
  onStartMidi: () => void;
  onStopLive: () => void;
  onStopMidi: () => void;
  onLedTest: (mode: "all" | "off") => void;
  onDisplayTest: (pattern: "amber" | "white" | "off") => void;
}) {
  const hardware = bootstrap.hardware;
  const state = ableton?.state ?? null;
  const selected = state?.tracks[state.selected_track] ?? null;
  const displayOk = hardware.display_present;
  const hidOk = hardware.hid.length > 0;

  return (
    <div className="page-grid">
      <div className="grid-4">
        <Stat
          label="Maschine MK3"
          value={hidOk ? "Connected" : "Not found"}
          tone={hidOk ? "good" : "bad"}
          detail={hidOk ? `${hardware.hid.length} HID collection(s)` : "Check USB and HID driver"}
        />
        <Stat
          label="Displays"
          value={displayOk ? "Available" : "Unavailable"}
          tone={displayOk ? "good" : "warn"}
          detail={displayOk ? "MI_05 on WinUSB" : "MI_05 needs WinUSB"}
        />
        <Stat
          label="Ableton bridge"
          value={ableton?.connected ? "Connected" : "Offline"}
          tone={ableton?.connected ? "good" : "warn"}
          detail={ableton?.error ?? `OSC ${ableton?.control_port ?? bootstrap.settings.ableton_control_port}`}
        />
        <Stat
          label="Audio"
          value={
            !audioStatus.tap.listening
              ? "Offline"
              : audioStatus.tap.stale
                ? "Waiting"
                : "Live"
          }
          tone={
            !audioStatus.tap.listening ? "bad" : audioStatus.tap.stale ? "warn" : "good"
          }
          detail={
            audioStatus.tap.error ??
            `Tap ${audioStatus.tap.port} / system ${audioStatus.system.listening ? "WDM" : "offline"}`
          }
        />
      </div>

      <div className="grid-2">
        <Card
          title="Session"
          subtitle="Ableton transport and selected track"
          actions={
            <Button size="sm" variant="ghost" onClick={() => onNavigate("ableton")}>
              Open controls
            </Button>
          }
        >
          {state ? (
            <div className="vstack">
              <div className="split">
                <div>
                  <div className="mono" style={{ color: "var(--muted)", fontSize: 12 }}>
                    SELECTED TRACK
                  </div>
                  <div style={{ fontSize: 18, fontWeight: 600, marginTop: 3 }}>
                    {selected?.name ?? "<none>"}
                  </div>
                </div>
                <div className="pill-row">
                  <Badge tone={state.playing ? "good" : "neutral"}>
                    {state.playing ? "Playing" : "Stopped"}
                  </Badge>
                  {state.recording && <Badge tone="bad">Recording</Badge>}
                  <Badge tone="accent">{state.tempo.toFixed(1)} BPM</Badge>
                </div>
              </div>
              <Meter
                label="Volume"
                value={selected?.volume ?? 0}
                valueLabel={volumeLabel(selected?.volume ?? 0)}
                tone="good"
              />
              <BipolarMeter label="Pan" value={selected?.pan ?? 0} />
              <div className="clip-grid" aria-label="Selected track clip slots">
                {(selected?.clips ?? []).slice(0, 8).map((clip, index) => (
                  <div
                    key={index}
                    className={`clip ${clip.has_clip ? "has" : ""} ${
                      clip.is_playing ? "playing" : ""
                    } ${clip.is_recording ? "recording" : ""}`}
                    title={`Slot ${index + 1}`}
                  />
                ))}
              </div>
            </div>
          ) : (
            <div className="empty">Waiting for Ableton state from the Remote Script.</div>
          )}
        </Card>

        <Card title="Surface" subtitle="Live surface or standalone MIDI bridge">
          <div className="vstack">
            <div className="list-row">
              <div className="list-main">
                <span className="list-title">
                  {surfaceMode === "live" ? "Live surface" : "MIDI bridge"}
                </span>
                <span className="list-sub">
                  {surfaceMode === "live"
                    ? liveStatus.running
                      ? `${liveStatus.page_name} ${liveStatus.page_position}/${liveStatus.page_count} / ${
                          liveStatus.track_name ?? "no track"
                        } / bank ${liveStatus.bank_start + 1}`
                      : (liveStatus.error ?? "Stopped")
                    : midiStatus.running
                      ? `${midiStatus.profile || "MIDI profile"} / ${
                          midiStatus.output_port ?? "no output"
                        } / ${midiStatus.messages} messages`
                      : (midiStatus.error ?? "Stopped")}
                </span>
              </div>
              <Badge
                tone={
                  surfaceMode === "live"
                    ? liveStatus.running
                      ? "good"
                      : liveStatus.error
                        ? "bad"
                        : "warn"
                    : midiStatus.running
                      ? "good"
                      : midiStatus.error
                        ? "bad"
                        : "warn"
                }
              >
                {surfaceMode === "live"
                  ? liveStatus.running
                    ? "running"
                    : "stopped"
                  : midiStatus.running
                    ? "running"
                    : "stopped"}
              </Badge>
            </div>
            <div className="hstack">
              {surfaceMode === "live" ? (
                <>
                  <Button
                    size="sm"
                    variant={liveStatus.running ? "danger" : "primary"}
                    onClick={liveStatus.running ? onStopLive : onStartLive}
                  >
                    {liveStatus.running ? "Stop surface" : "Start surface"}
                  </Button>
                  <Button size="sm" variant="ghost" onClick={() => onSetSurfaceMode("midi")}>
                    MIDI bridge
                  </Button>
                </>
              ) : (
                <>
                  <Button
                    size="sm"
                    variant={midiStatus.running ? "danger" : "primary"}
                    onClick={midiStatus.running ? onStopMidi : onStartMidi}
                  >
                    {midiStatus.running ? "Stop MIDI" : "Start MIDI"}
                  </Button>
                  <Button size="sm" variant="ghost" onClick={() => onSetSurfaceMode("live")}>
                    Live surface
                  </Button>
                </>
              )}
            </div>
            {surfaceMode === "live" ? (
              <>
                <SectionTitle
                  title="Pages"
                  detail={`${bootstrap.live.pages.filter((page) => page.enabled).length} enabled`}
                />
                {bootstrap.live.pages.map((page) => (
                  <div className="list-row" key={page.id}>
                    <div className="list-main">
                      <span className="list-title">
                        {page.name}{" "}
                        {page.default && <span className="badge badge-accent">default</span>}
                      </span>
                      <span className="list-sub">
                        {page.kind} / {page.enabled ? "enabled" : "disabled"}
                      </span>
                    </div>
                  </div>
                ))}
                <div className="hstack">
                  <Button size="sm" variant="ghost" onClick={() => onNavigate("live")}>
                    Edit pages
                  </Button>
                  <Button size="sm" variant="ghost" onClick={() => onNavigate("display")}>
                    Display settings
                  </Button>
                </div>
              </>
            ) : (
              <>
                <div className="notice">
                  MIDI mode maps MK3 controls using the saved profile. Live pages and Ableton
                  control are inactive while this mode is running.
                </div>
                <div className="hstack">
                  <Button size="sm" variant="ghost" onClick={() => onNavigate("midi")}>
                    Edit MIDI profile
                  </Button>
                  <Button size="sm" variant="ghost" onClick={() => onNavigate("display")}>
                    Display settings
                  </Button>
                </div>
              </>
            )}
          </div>
        </Card>
      </div>

      <div className="grid-2">
        <Card
          title="Quick diagnostics"
          subtitle="Hardware actions run against the connected MK3"
          actions={
            <Button size="sm" variant="ghost" onClick={onRefresh}>
              Refresh
            </Button>
          }
        >
          <div className="vstack">
            <SectionTitle title="LEDs" detail="HID report 0x80 / 0x81" />
            <div className="hstack">
              <Button size="sm" variant="primary" onClick={() => onLedTest("all")}>
                Light all
              </Button>
              <Button size="sm" onClick={() => onLedTest("off")}>
                All off
              </Button>
            </div>
            <SectionTitle title="Displays" detail="bulk interface 5" />
            <div className="hstack">
              <Button size="sm" variant="primary" onClick={() => onDisplayTest("amber")}>
                Amber
              </Button>
              <Button size="sm" onClick={() => onDisplayTest("white")}>
                White
              </Button>
              <Button size="sm" onClick={() => onDisplayTest("off")}>
                Clear
              </Button>
            </div>
          </div>
        </Card>

        <Card title="System" subtitle="Runtime and configuration">
          <dl className="kv">
            <dt>Version</dt>
            <dd className="mono">{bootstrap.version}</dd>
            <dt>Configuration</dt>
            <dd className="path">{bootstrap.config_root}</dd>
            <dt>MIDI ports</dt>
            <dd>
              {bootstrap.midi_ports.length > 0
                ? bootstrap.midi_ports.join(", ")
                : "No MIDI outputs found"}
            </dd>
            <dt>Display font</dt>
            <dd>{bootstrap.settings.display_font}</dd>
            <dt>Refresh</dt>
            <dd>{bootstrap.settings.display_fps} fps</dd>
          </dl>
        </Card>
      </div>

      {hardware.hid.length > 0 && (
        <Card title="HID collection" subtitle="The control surface uses the vendor collection">
          <div className="vstack">
            {hardware.hid.map((device) => (
              <div key={device.path} className="list-row">
                <div className="list-main">
                  <span className="list-title">{device.product ?? "MK3 HID"}</span>
                  <span className="path">{device.path}</span>
                  <span className="list-sub">
                    interface {device.interface} · usage {device.usage_page.toString(16)}:
                    {device.usage.toString(16)}
                  </span>
                </div>
                <Badge tone="good">ready</Badge>
              </div>
            ))}
          </div>
        </Card>
      )}
    </div>
  );
}
