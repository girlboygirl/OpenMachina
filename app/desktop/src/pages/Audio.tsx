import { useEffect, useState } from "react";
import type { AppSettings } from "../types";
import { Badge, Button, Card, Field, SectionTitle, Stat } from "../components";

export function Audio({
  settings,
  onSave,
}: {
  settings: AppSettings;
  onSave: (settings: AppSettings) => void;
}) {
  const [draft, setDraft] = useState(settings);
  const [dirty, setDirty] = useState(false);

  useEffect(() => {
    setDraft(settings);
    setDirty(false);
  }, [settings]);

  return (
    <div className="page-grid">
      <div className="grid-3">
        <Stat
          label="Capture strategy"
          value="Master tap"
          tone="accent"
          detail="Max for Live on Ableton master"
        />
        <Stat label="Tap UDP port" value={draft.audio_tap_port} tone="neutral" detail="OSC /mk3/audio/*" />
        <Stat
          label="Ableton driver"
          value="MK3 ASIO"
          tone="good"
          detail="Live keeps 96 kHz / 384 samples"
        />
      </div>

      <Card
        title="Audio monitoring"
        subtitle="Live audio levels and spectrum"
        actions={
          <>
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
            <div className="notice">
              The audio monitoring UI is present but the live capture service is not wired into
              the Tauri process yet. Use `mk3-lab monitor` for the current hardware-verified
              dashboard. The master tap remains the primary capture path.
            </div>
          </div>

          <div className="vstack">
            <SectionTitle title="Expected OSC messages" detail="29 Hz" />
            <pre className="font-sample" style={{ margin: 0, fontSize: 11, lineHeight: 1.7 }}>
              /mk3/audio/peakL{"\n"}/mk3/audio/peakR{"\n"}/mk3/audio/rmsL{"\n"}/mk3/audio/rmsR
            </pre>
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
