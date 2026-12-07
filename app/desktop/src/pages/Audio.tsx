import { useEffect, useState } from "react";
import type { AppSettings, AudioSnapshot } from "../types";
import { Badge, Button, Card, Field, Meter, SectionTitle, Stat } from "../components";

const db = (value: number) => (value <= 1.0e-6 ? -120 : 20 * Math.log10(value));
const dbLabel = (value: number) => `${db(value).toFixed(1)} dBFS`;

export function Audio({
  settings,
  status,
  onSave,
}: {
  settings: AppSettings;
  status: AudioSnapshot;
  onSave: (settings: AppSettings) => void;
}) {
  const [draft, setDraft] = useState(settings);
  const [dirty, setDirty] = useState(false);

  useEffect(() => {
    setDraft(settings);
    setDirty(false);
  }, [settings]);

  const signalLabel = !status.listening ? "Offline" : status.stale ? "Waiting" : "Live";
  const signalTone = !status.listening ? "bad" : status.stale ? "warn" : "good";
  const levels = status.stale
    ? { peak_l: 0, peak_r: 0, rms_l: 0, rms_r: 0 }
    : status;

  return (
    <div className="page-grid">
      <div className="grid-3">
        <Stat
          label="Capture strategy"
          value="Master tap"
          tone="accent"
          detail="Max for Live on Ableton master"
        />
        <Stat
          label="Tap signal"
          value={signalLabel}
          tone={signalTone}
          detail={status.error ?? `UDP ${status.port} / ${status.packets} packets`}
        />
        <Stat
          label="Ableton driver"
          value="MK3 ASIO"
          tone="good"
          detail="Live keeps 96 kHz / 384 samples"
        />
      </div>

      <Card
        title="Audio monitoring"
        subtitle="Live peak and RMS levels from the master tap"
        actions={
          <>
            <Badge tone={signalTone}>{signalLabel}</Badge>
            {dirty && <Badge tone="warn">unsaved</Badge>}
            <Button
              variant="primary"
              disabled={!dirty}
              onClick={() => {
                onSave(draft);
                setDirty(false);
              }}
            >
              Save audio settings
            </Button>
          </>
        }
      >
        <div className="grid-2">
          <div className="vstack">
            <Field
              label="Tap listen port"
              hint="The OpenMachina Tap Max for Live device sends peak/RMS messages here."
            >
              <input
                type="number"
                min={1024}
                max={65535}
                value={draft.audio_tap_port}
                onChange={(event) => {
                  setDraft({ ...draft, audio_tap_port: Number(event.target.value) });
                  setDirty(true);
                }}
              />
            </Field>

            {status.error ? (
              <div className="error-box">{status.error}</div>
            ) : status.stale ? (
              <div className="notice">
                Listener ready on UDP {status.port}. Start audio in Live with the OpenMachina Tap
                on the Master track.
              </div>
            ) : null}

            <SectionTitle title="Peak" detail="dBFS" />
            <div className="grid-2">
              <Meter
                label="L"
                value={levels.peak_l}
                valueLabel={dbLabel(levels.peak_l)}
                tone="accent"
              />
              <Meter
                label="R"
                value={levels.peak_r}
                valueLabel={dbLabel(levels.peak_r)}
                tone="accent"
              />
            </div>

            <SectionTitle title="RMS" detail="dBFS" />
            <div className="grid-2">
              <Meter
                label="L"
                value={levels.rms_l}
                valueLabel={dbLabel(levels.rms_l)}
                tone="good"
              />
              <Meter
                label="R"
                value={levels.rms_r}
                valueLabel={dbLabel(levels.rms_r)}
                tone="good"
              />
            </div>
          </div>

          <div className="vstack">
            <SectionTitle title="Expected OSC messages" detail="29 Hz" />
            <pre className="font-sample" style={{ margin: 0, fontSize: 11, lineHeight: 1.7 }}>
              /mk3/audio/peakL{"\n"}/mk3/audio/peakR{"\n"}/mk3/audio/rmsL{"\n"}/mk3/audio/rmsR
            </pre>
            <div className="notice">
              The listener is owned by the Tauri process and restarts when the tap port changes.
              Use `mk3-lab monitor` when you need the hardware display dashboard instead.
            </div>
          </div>
        </div>
      </Card>

      <Card title="Capture paths" subtitle="Why the tap is required">
        <dl className="kv">
          <dt>Direct WASAPI loopback</dt>
          <dd>Unavailable while Live holds the MK3 ASIO driver exclusively.</dd>
          <dt>Master insert tap</dt>
          <dd>
            Chosen primary path. `tools/m4l-tap/OpenMachina Tap.amxd` passes stereo audio and sends
            peak/RMS over OSC while Live keeps MK3 ASIO.
          </dd>
          <dt>FlexASIO fallback</dt>
          <dd>
            Validated but changes Live's audio driver, removes MK3 inputs and adds roughly 50 ms
            latency. Not the default.
          </dd>
          <dt>Spectrum/LUFS</dt>
          <dd>Next DSP phase; the current tap exposes peak and RMS level values.</dd>
        </dl>
      </Card>
    </div>
  );
}
