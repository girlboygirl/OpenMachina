import type { AbletonSnapshot, AudioState, Bootstrap, LiveSnapshot } from "../types";
import { Button, Empty } from "../components";

type Tone = "good" | "warn" | "bad";

function StatusItem({
  label,
  value,
  detail,
  tone,
}: {
  label: string;
  value: string;
  detail: string;
  tone: Tone;
}) {
  return (
    <div className="status-item">
      <span className={`status-dot status-${tone}`} aria-hidden="true" />
      <div className="status-copy">
        <span className="status-label">{label}</span>
        <span className={`status-value status-${tone}`}>{value}</span>
        <span className="status-detail">{detail}</span>
      </div>
    </div>
  );
}

export function Status({
  bootstrap,
  ableton,
  audioStatus,
  liveStatus,
  onRefresh,
  onLedTest,
  onDisplayTest,
}: {
  bootstrap: Bootstrap;
  ableton: AbletonSnapshot | null;
  audioStatus: AudioState;
  liveStatus: LiveSnapshot;
  onRefresh: () => void;
  onLedTest: (mode: "all" | "off") => void;
  onDisplayTest: (pattern: "amber" | "white" | "off") => void;
}) {
  const hardware = bootstrap.hardware;
  const mk3Connected = hardware.hid.length > 0;
  const tap = audioStatus.tap;

  return (
    <div className="page-grid status-page">
      <section className="panel-block">
        <div className="block-head">
          <div>
            <span className="eyebrow">Runtime</span>
            <h2>Connection status</h2>
          </div>
          <Button size="sm" variant="ghost" onClick={onRefresh}>
            Refresh
          </Button>
        </div>
        <div className="status-grid">
          <StatusItem
            label="Maschine MK3"
            value={mk3Connected ? "Connected" : "Not found"}
            tone={mk3Connected ? "good" : "bad"}
            detail={
              mk3Connected
                ? `${hardware.hid.length} HID collection${hardware.hid.length === 1 ? "" : "s"}`
                : (hardware.error ?? "Check USB and the HID driver")
            }
          />
          <StatusItem
            label="Displays"
            value={hardware.display_present ? "Ready" : "Unavailable"}
            tone={hardware.display_present ? "good" : "warn"}
            detail="MK3 display transport on USB interface 5"
          />
          <StatusItem
            label="Ableton"
            value={ableton?.connected ? "Linked" : "Offline"}
            tone={ableton?.connected ? "good" : "warn"}
            detail={
              ableton?.error ??
              `OSC control ${ableton?.control_port ?? bootstrap.settings.ableton_control_port}`
            }
          />
          <StatusItem
            label="Audio tap"
            value={
              !tap.listening ? "Offline" : tap.stale ? "Waiting" : "Receiving"
            }
            tone={!tap.listening ? "bad" : tap.stale ? "warn" : "good"}
            detail={
              tap.error ??
              `UDP ${tap.port} / ${
                audioStatus.system.listening ? "system reference active" : "system reference idle"
              }`
            }
          />
        </div>
      </section>

      <section className="panel-block">
        <div className="block-head">
          <div>
            <span className="eyebrow">Controller</span>
            <h2>Hardware tests</h2>
          </div>
        </div>
        <div className="test-row">
          <div className="test-group">
            <span className="test-label">LEDs</span>
            <Button size="sm" variant="primary" onClick={() => onLedTest("all")}>
              Light all
            </Button>
            <Button size="sm" onClick={() => onLedTest("off")}>
              All off
            </Button>
          </div>
          <div className="test-group">
            <span className="test-label">Displays</span>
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
        <p className="field-hint">
          The live surface restores its own LED state on the next update.
        </p>
      </section>

      <div className="grid-2">
        <section className="panel-block">
          <div className="block-head">
            <div>
              <span className="eyebrow">Hardware</span>
              <h2>USB interfaces</h2>
            </div>
          </div>
          {hardware.hid.length === 0 ? (
            <Empty>No MK3 vendor HID collection found.</Empty>
          ) : (
            <div className="detail-list">
              {hardware.hid.map((device) => (
                <div className="detail-row" key={device.path}>
                  <div className="detail-main">
                    <span className="detail-title">
                      {device.product ?? "Maschine MK3"}
                    </span>
                    <span className="detail-meta">
                      interface {device.interface} / usage 0x
                      {device.usage_page.toString(16)}:0x{device.usage.toString(16)}
                    </span>
                    <span className="path">{device.path}</span>
                  </div>
                </div>
              ))}
            </div>
          )}
          <dl className="kv compact">
            <dt>Display transport</dt>
            <dd>
              {hardware.display_present
                ? "Interface 5 available on WinUSB"
                : "Interface 5 unavailable; verify WinUSB binding"}
            </dd>
            <dt>MIDI outputs</dt>
            <dd>
              {bootstrap.midi_ports.length > 0
                ? bootstrap.midi_ports.join(", ")
                : "No MIDI outputs found"}
            </dd>
          </dl>
        </section>

        <section className="panel-block">
          <div className="block-head">
            <div>
              <span className="eyebrow">Runtime</span>
              <h2>Application</h2>
            </div>
          </div>
          <dl className="kv compact">
            <dt>Version</dt>
            <dd className="mono">{bootstrap.version}</dd>
            <dt>Config</dt>
            <dd className="path">{bootstrap.config_root}</dd>
            <dt>Control</dt>
            <dd className="mono">{bootstrap.settings.ableton_control_port}</dd>
            <dt>Feedback</dt>
            <dd className="mono">{bootstrap.settings.ableton_feedback_port}</dd>
            <dt>Audio tap</dt>
            <dd className="mono">{bootstrap.settings.audio_tap_port}</dd>
            <dt>Display</dt>
            <dd>
              {bootstrap.settings.display_fps} fps /{" "}
              {bootstrap.settings.display_font}
            </dd>
            <dt>Keyboard</dt>
            <dd>
              {liveStatus.keyboard?.error ??
                (liveStatus.keyboard?.active
                  ? `${liveStatus.keyboard.root} · ${liveStatus.keyboard.layout}${
                      liveStatus.keyboard.mpe ? " · MPE" : ""
                    }`
                  : "Clip mode")}
            </dd>
            <dt>Keyboard out</dt>
            <dd>
              {liveStatus.keyboard?.output_port ??
                bootstrap.settings.keyboard_output_port}
            </dd>
          </dl>
        </section>
      </div>

      <section className="panel-block">
        <div className="block-head">
          <div>
            <span className="eyebrow">Notes</span>
            <h2>Driver layout</h2>
          </div>
        </div>
        <dl className="kv compact">
          <dt>Interface 4</dt>
          <dd>HID controls and LEDs; keep on the Microsoft HID driver.</dd>
          <dt>Interface 5</dt>
          <dd>Displays; requires WinUSB on MI_05 only.</dd>
          <dt>Interface 0 / 6</dt>
          <dd>Audio/control and DFU; leave on the Native Instruments driver.</dd>
          <dt>Rollback</dt>
          <dd>See `docs/windows-baseline.md` for the driver export and Device Manager steps.</dd>
        </dl>
      </section>
    </div>
  );
}
