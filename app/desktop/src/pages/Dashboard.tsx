import { useEffect, useState } from "react";
import type {
  AbletonSnapshot,
  AudioState,
  Bootstrap,
  LiveSnapshot,
  MidiStatus,
  PageId,
  SurfaceMode,
} from "../types";
import { Button, PressureDiagram, StatusItem, StatusMark } from "../components";

// shortcut: stop reasons are prose, not a flag; add a stopped_reason field if more appear.
const STOP_REASONS = new Set([
  "Live surface stopped",
  "Live surface inactive",
  "MIDI bridge stopped",
  "MIDI bridge inactive",
]);

function ageLabel(ms: number) {
  if (ms < 1000) return "just now";
  if (ms < 10_000) return `${(ms / 1000).toFixed(1)} s ago`;
  if (ms < 60_000) return `${Math.round(ms / 1000)} s ago`;
  return `${Math.round(ms / 60_000)} min ago`;
}

function plural(count: number, one: string, many = `${one}s`) {
  return `${count} ${count === 1 ? one : many}`;
}

export function Dashboard({
  bootstrap,
  ableton,
  liveStatus,
  midiStatus,
  audioStatus,
  surfaceMode,
  surfaceBusy,
  onNavigate,
  onSelectSurfaceMode,
  onStartSurface,
  onStopSurface,
  onRefresh,
  onReconnectHardware,
}: {
  bootstrap: Bootstrap;
  ableton: AbletonSnapshot | null;
  liveStatus: LiveSnapshot;
  midiStatus: MidiStatus;
  audioStatus: AudioState;
  surfaceMode: SurfaceMode;
  surfaceBusy: boolean;
  onNavigate: (page: PageId) => void;
  onSelectSurfaceMode: (mode: SurfaceMode) => void;
  onStartSurface: () => void;
  onStopSurface: () => void;
  onRefresh: () => void;
  onReconnectHardware: () => void;
}) {
  const [now, setNow] = useState(() => Date.now());

  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, []);

  const live = surfaceMode === "live";
  const hardware = bootstrap.hardware;
  const tap = audioStatus.tap;
  const keyboard = liveStatus.keyboard;
  const running = live ? liveStatus.running : midiStatus.running;
  const hardwareConnected = live
    ? liveStatus.hardware_connected
    : midiStatus.hardware_connected;
  const mk3 = hardware.hid.length > 0;
  const mk3Ready = running ? hardwareConnected : mk3;
  const enabledPages = bootstrap.live.pages.filter((page) => page.enabled).length;

  const surfaceError = (live ? liveStatus.error : midiStatus.error) ?? null;
  const shownError =
    surfaceError && !STOP_REASONS.has(surfaceError) ? surfaceError : null;

  const feedbackAge =
    ableton?.last_state_ms != null
      ? Math.max(0, now - ableton.last_state_ms)
      : null;
  const feedbackFresh =
    ableton?.state != null && feedbackAge != null && feedbackAge < 2000;

  const surfaceDetail = live
    ? running
      ? `${liveStatus.page_name} ${liveStatus.page_position}/${liveStatus.page_count} · ${
          liveStatus.track_name ?? "no track"
        } · bank ${liveStatus.bank_start + 1}`
      : `${enabledPages} live ${enabledPages === 1 ? "page" : "pages"} configured`
    : running
      ? `${midiStatus.profile || "MIDI profile"} · ${midiStatus.output_port ?? "no output"}`
      : "Standalone control mappings for the MK3";

  function switchMode(mode: SurfaceMode) {
    if (mode === surfaceMode) return;
    if (
      running &&
      !window.confirm(
        `Switch to ${mode === "live" ? "the Live surface" : "the MIDI bridge"} and stop the ${
          live ? "live surface" : "MIDI bridge"
        }?`,
      )
    ) {
      return;
    }
    onSelectSurfaceMode(mode);
  }

  return (
    <div className="page-grid dashboard">
      <section className="panel-block signal-chain">
        <div className="block-head">
          <div>
            <h2>Signal chain</h2>
          </div>
          <div className="hstack">
            <Button
              size="sm"
              variant="ghost"
              disabled={surfaceBusy}
              onClick={onReconnectHardware}
            >
              Reconnect hardware
            </Button>
            <Button size="sm" variant="ghost" onClick={onRefresh}>
              Refresh
            </Button>
          </div>
        </div>
        <div className="readiness-grid">
          <StatusItem
            label="Maschine MK3"
            value={mk3Ready ? "Connected" : running ? "Lost" : "Not found"}
            tone={mk3Ready ? "good" : "bad"}
            detail={
              mk3Ready
                ? plural(hardware.hid.length, "HID collection")
                : (hardware.error ??
                  (running
                    ? "Surface is running without the MK3"
                    : "Check USB and the HID driver"))
            }
          />
          <StatusItem
            label="Displays"
            value={hardware.display_present ? "Ready" : "Unavailable"}
            tone={hardware.display_present ? "good" : "warn"}
            detail={
              hardware.display_present
                ? "Interface 5 on WinUSB"
                : "Bind interface 5 to WinUSB"
            }
          />
          <StatusItem
            label="Ableton control"
            value={ableton?.connected ? "Ready" : "Offline"}
            tone={ableton?.connected ? "good" : "bad"}
            detail={
              ableton?.error ??
              `OSC out ${
                ableton?.control_port ?? bootstrap.settings.ableton_control_port
              }`
            }
          />
          <StatusItem
            label="Live feedback"
            value={
              feedbackFresh
                ? "Receiving"
                : ableton?.state
                  ? "Stale"
                  : ableton?.connected
                    ? "Waiting"
                    : "Offline"
            }
            tone={
              feedbackFresh
                ? "good"
                : ableton?.connected
                  ? "warn"
                  : "bad"
            }
            detail={
              feedbackFresh && feedbackAge != null
                ? `Updated ${ageLabel(feedbackAge)}`
                : ableton?.state && feedbackAge != null
                  ? `Last update ${ageLabel(feedbackAge)}`
                  : ableton?.connected
                    ? "Add OpenMachina as a Control Surface in Live"
                    : (ableton?.error ??
                      `OSC feedback ${
                        ableton?.feedback_port ??
                        bootstrap.settings.ableton_feedback_port
                      }`)
            }
          />
          <StatusItem
            label="Audio tap"
            value={
              !tap.listening ? "Offline" : tap.stale ? "Waiting" : "Receiving"
            }
            tone={!tap.listening ? "bad" : tap.stale ? "warn" : "good"}
            detail={tap.error ?? `UDP ${tap.port} · ${plural(tap.packets, "packet")}`}
          />
          <StatusItem
            label="Surface"
            value={running ? `${live ? "Live" : "MIDI"} running` : "Stopped"}
            tone={running ? (shownError ? "warn" : "good") : "neutral"}
            detail={
              live
                ? running
                  ? `${liveStatus.page_name} · ${liveStatus.track_name ?? "no track"}`
                  : `${plural(enabledPages, "live page")} configured`
                : running
                  ? `${midiStatus.profile || "MIDI profile"} · ${
                      midiStatus.output_port ?? "no output"
                    }`
                  : "Standalone mappings"
            }
          />
        </div>
      </section>

      <div className="dashboard-grid">
        <section className="panel-block surface-panel">
          <div className="block-head">
            <div>
              <h2>{live ? "Live surface" : "MIDI bridge"}</h2>
            </div>
          </div>

          <div className="segmented" role="group" aria-label="Surface mode">
            <button
              type="button"
              className={live ? "active" : ""}
              aria-pressed={live}
              disabled={surfaceBusy}
              onClick={() => switchMode("live")}
            >
              Live
            </button>
            <button
              type="button"
              className={!live ? "active" : ""}
              aria-pressed={!live}
              disabled={surfaceBusy}
              onClick={() => switchMode("midi")}
            >
              MIDI
            </button>
          </div>

          <div className="surface-line">
            <StatusMark
              tone={running ? (shownError ? "warn" : "good") : "neutral"}
            />
            <span>
              {running ? (shownError ? "Running with errors" : "Running") : "Stopped"}
            </span>
          </div>
          {shownError && (
            <p className={`surface-error ${running ? "state-warn" : ""}`}>
              {shownError}
            </p>
          )}

          <p className="surface-detail">{surfaceDetail}</p>

          <div className="hstack">
            <Button
              size="sm"
              variant={running ? "secondary" : "primary"}
              disabled={surfaceBusy}
              onClick={running ? onStopSurface : onStartSurface}
            >
              {surfaceBusy
                ? running
                  ? "Stopping…"
                  : "Starting…"
                : running
                  ? "Stop surface"
                  : "Start surface"}
            </Button>
            <Button
              size="sm"
              variant="ghost"
              onClick={() => onNavigate(live ? "live" : "midi")}
            >
              {live ? "Open Live Pages" : "Open MIDI Profiles"}
            </Button>
          </div>
        </section>

        <section className="panel-block input-panel">
          <div className="block-head">
            <div>
              <h2>{live ? "Pad keyboard" : "Pad mapping"}</h2>
            </div>
          </div>

          {live ? (
            <>
              <div className="surface-line">
                <StatusMark tone={keyboard?.active ? "good" : "neutral"} />
                <span>
                  {keyboard?.active
                    ? `${keyboard.root} · ${keyboard.layout}`
                    : "Clip mode"}
                </span>
                {keyboard?.active && (
                  <span className="mono">
                    {keyboard.mpe ? "MPE" : "Channel"} ·{" "}
                    {plural(keyboard.voices, "voice")}
                  </span>
                )}
              </div>
              {keyboard?.error && (
                <p className="surface-error state-warn">{keyboard.error}</p>
              )}
              <p className="surface-detail">
                {keyboard?.active
                  ? `${keyboard.scale ?? "Chromatic"} · octave ${keyboard.octave} · ${
                      keyboard.output_port ?? "no MIDI output"
                    }`
                  : "Pads launch clips and scenes. Press the keyboard button on the MK3 to play notes."}
              </p>
              <PressureDiagram
                compact
                pressure={keyboard?.pressure_settings ?? bootstrap.live.keyboard.pressure}
                probe={keyboard?.pressure ?? null}
              />
              <p className="field-hint">
                RAW is the pad sensor, OUT is the shaped value. Curve and smoothing
                live in{" "}
                <button
                  type="button"
                  className="link-inline"
                  onClick={() => onNavigate("live")}
                >
                  Live Pages
                </button>
                .
              </p>
            </>
          ) : (
            <>
              <div className="surface-line">
                <StatusMark
                  tone={
                    midiStatus.running && midiStatus.hardware_connected
                      ? "good"
                      : "neutral"
                  }
                />
                <span>
                  {!midiStatus.running
                    ? "Bridge stopped"
                    : midiStatus.scale_active
                      ? `${midiStatus.scale_label ?? "Scale"} pads`
                      : midiStatus.keyboard_mode
                        ? "Keyboard"
                        : "Pads follow profile"}
                </span>
              </div>
              <p className="surface-detail">
                {midiStatus.running
                  ? `${midiStatus.profile || "MIDI profile"} · ${
                      midiStatus.output_port ?? "no MIDI output"
                    } · ${
                      midiStatus.messages === 0
                        ? "no messages yet"
                        : `${midiStatus.messages} messages sent`
                    }`
                  : "Standalone control mappings for the MK3."}
              </p>
              {midiStatus.running && midiStatus.scale_reason && (
                <p className="field-hint">{midiStatus.scale_reason}</p>
              )}
            </>
          )}
        </section>
      </div>

      <p className="page-note">
        USB details, driver interfaces and hardware tests are on{" "}
        <button type="button" onClick={() => onNavigate("status")}>
          Status
        </button>
        .
      </p>
    </div>
  );
}
