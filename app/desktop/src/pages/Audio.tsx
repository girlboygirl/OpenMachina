import { useEffect, useState } from "react";
import type { AppSettings, AudioState } from "../types";
import { Badge, Button, Card, Field, Meter, SectionTitle, Stat } from "../components";

const db = (value: number) => (value <= 1.0e-6 ? -120 : 20 * Math.log10(value));
const dbLabel = (value: number) => `${db(value).toFixed(1)} dBFS`;
const lufsLabel = (value: number, active: boolean) => (active ? `${value.toFixed(1)} LUFS` : "-");
const luLabel = (value: number, active: boolean) => (active ? `${value.toFixed(1)} LU` : "-");
const dbfsLabel = (value: number, active: boolean) => (active ? `${value.toFixed(1)} dBFS` : "-");
const dbtpLabel = (value: number, active: boolean) => (active ? `${value.toFixed(1)} dBTP` : "-");

export function Audio({
  settings,
  status,
  onSave,
}: {
  settings: AppSettings;
  status: AudioState;
  onSave: (settings: AppSettings) => void;
}) {
  const [draft, setDraft] = useState(settings);
  const [dirty, setDirty] = useState(false);

  useEffect(() => {
    setDraft(settings);
    setDirty(false);
  }, [settings]);

  const tap = status.tap;
  const system = status.system;
  const tapLabel = !tap.listening ? "Offline" : tap.stale ? "Waiting" : "Live";
  const tapTone = !tap.listening ? "bad" : tap.stale ? "warn" : "good";
  const systemLabel = !system.listening ? "Unavailable" : system.peak > 0.0001 ? "Live" : "Silent";
  const systemTone = !system.listening ? "bad" : system.peak > 0.0001 ? "good" : "neutral";
  const tapActive = !tap.stale;
  const tapLevels = tap.stale
    ? { peak_l: 0, peak_r: 0, rms_l: 0, rms_r: 0 }
    : tap;
  const systemLevels = system.listening
    ? { peak_l: system.peak_l, peak_r: system.peak_r }
    : { peak_l: 0, peak_r: 0 };
  const spectrumChannels: Array<[string, number[]]> = [
    ["L", tapActive ? tap.spectrum_l : []],
    ["R", tapActive ? tap.spectrum_r : []],
  ];

  return (
    <div className="page-grid">
      <div className="grid-4">
        <Stat
          label="Capture strategy"
          value="Master tap"
          tone="accent"
          detail="Max for Live on Ableton master"
        />
        <Stat
          label="Tap signal"
          value={tapLabel}
          tone={tapTone}
          detail={tap.error ?? `UDP ${tap.port} / ${tap.packets} packets`}
        />
        <Stat
          label="System signal"
          value={systemLabel}
          tone={systemTone}
          detail={system.error ?? system.endpoint ?? "Windows default output"}
        />
        <Stat
          label="Ableton driver"
          value="MK3 ASIO"
          tone="good"
          detail="Live keeps 96 kHz / 384 samples"
        />
      </div>

      <div className="grid-2">
        <Card
          title="Ableton master tap"
          subtitle="Peak and RMS from the Max for Live master device"
          actions={
            <>
              <Badge tone={tapTone}>{tapLabel}</Badge>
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

            {tap.error ? (
              <div className="error-box">{tap.error}</div>
            ) : tap.stale ? (
              <div className="notice">
                Listener ready on UDP {tap.port}. Start audio in Live with the OpenMachina Tap on
                the Master track.
              </div>
            ) : null}

            <SectionTitle title="Peak" detail="dBFS" />
            <div className="grid-2">
              <Meter
                label="L"
                value={tapLevels.peak_l}
                valueLabel={dbLabel(tapLevels.peak_l)}
                tone="accent"
              />
              <Meter
                label="R"
                value={tapLevels.peak_r}
                valueLabel={dbLabel(tapLevels.peak_r)}
                tone="accent"
              />
            </div>

            <SectionTitle title="RMS" detail="dBFS" />
            <div className="grid-2">
              <Meter
                label="L"
                value={tapLevels.rms_l}
                valueLabel={dbLabel(tapLevels.rms_l)}
                tone="good"
              />
              <Meter
                label="R"
                value={tapLevels.rms_r}
                valueLabel={dbLabel(tapLevels.rms_r)}
                tone="good"
              />
            </div>

            <SectionTitle title="Loudness" detail="EBU R128" />
            <dl className="kv">
              <dt>Momentary</dt>
              <dd className="mono">{lufsLabel(tap.momentary_lufs, tapActive)}</dd>
              <dt>Short-term</dt>
              <dd className="mono">{lufsLabel(tap.short_term_lufs, tapActive)}</dd>
              <dt>Integrated</dt>
              <dd className="mono">{lufsLabel(tap.integrated_lufs, tapActive)}</dd>
              <dt>Loudness range</dt>
              <dd className="mono">{luLabel(tap.range_lu, tapActive)}</dd>
              <dt>Sample peak</dt>
              <dd className="mono">{dbfsLabel(tap.sample_peak_dbfs, tapActive)}</dd>
              <dt>True peak</dt>
              <dd className="mono">{dbtpLabel(tap.true_peak_dbtp, tapActive)}</dd>
            </dl>

            <SectionTitle title="Expected OSC messages" detail="29 Hz" />
            <pre className="font-sample" style={{ margin: 0, fontSize: 11, lineHeight: 1.7 }}>
              /mk3/audio/peakL{"\n"}/mk3/audio/peakR{"\n"}/mk3/audio/rmsL{"\n"}/mk3/audio/rmsR
              {"\n"}/mk3/audio/lufsM{"\n"}/mk3/audio/lufsS{"\n"}/mk3/audio/lufsI
              {"\n"}/mk3/audio/lra{"\n"}/mk3/audio/peakDb{"\n"}/mk3/audio/truePeakDb
            </pre>
          </div>
        </Card>

        <Card
          title="System audio (WDM)"
          subtitle="Windows endpoint peak while Live owns native ASIO"
          actions={<Badge tone={systemTone}>{systemLabel}</Badge>}
        >
          <div className="vstack">
            <div className="list-row">
              <div className="list-main">
                <span className="list-title">Render endpoint</span>
                <span className="list-sub">{system.endpoint ?? "Windows default output"}</span>
              </div>
              <Badge tone={system.listening ? "good" : "bad"}>
                {system.listening ? "listening" : "offline"}
              </Badge>
            </div>

            {system.error ? (
              <div className="error-box">{system.error}</div>
            ) : (
              <div className="notice">
                This reads the Windows endpoint's peak meter. ASIO audio bypasses the Windows
                engine, so this is a system-only reference and can coexist with the master tap.
              </div>
            )}

            <SectionTitle title="Peak" detail="WDM endpoint" />
            <div className="grid-2">
              <Meter
                label="L"
                value={systemLevels.peak_l}
                valueLabel={dbLabel(systemLevels.peak_l)}
                tone="accent"
              />
              <Meter
                label="R"
                value={systemLevels.peak_r}
                valueLabel={dbLabel(systemLevels.peak_r)}
                tone="accent"
              />
            </div>

            <div className="notice">
              <strong>Stretch goal:</strong> deeper system-audio metering access for true RMS,
              LUFS, spectra and per-application levels. Windows endpoint metering exposes peak
              values only; a sample capture path is still required for those metrics.
            </div>
          </div>
        </Card>
      </div>

      <Card title="Master spectrum" subtitle="12 log-spaced bands per channel, 60 Hz-10 kHz">
        <div className="spectrum-preview">
          {spectrumChannels.map(([label, bands]) => (
            <div className="spectrum-row" key={label}>
              <span className="list-sub">{label}</span>
              <div className="spectrum-bars">
                {bands.map((value, index) => {
                  const level = Math.max(
                    2,
                    Math.min(100, ((20 * Math.log10(Math.max(value, 1.0e-6)) + 60) / 60) * 100),
                  );
                  return (
                    <span
                      key={index}
                      style={{ height: `${level}%` }}
                      title={`${label} band ${index + 1}: ${dbLabel(value)}`}
                    />
                  );
                })}
                {bands.length === 0 && (
                  <div className="field-hint">Waiting for the master tap.</div>
                )}
              </div>
            </div>
          ))}
        </div>
      </Card>

      <Card title="Capture paths" subtitle="Why the tap is required for Ableton">
        <dl className="kv">
          <dt>Direct WASAPI loopback</dt>
          <dd>Unavailable while Live holds the MK3 ASIO driver exclusively.</dd>
          <dt>Master insert tap</dt>
          <dd>
            Chosen primary Ableton path. `tools/m4l-tap/OpenMachina Tap.amxd` passes stereo audio
            and sends peak/RMS over OSC while Live keeps MK3 ASIO.
          </dd>
          <dt>Windows WDM meter</dt>
          <dd>
            Read-only endpoint peak metering. It works alongside native ASIO and is used for the
            system reference meters, not as an audio capture stream.
          </dd>
          <dt>FlexASIO fallback</dt>
          <dd>
            Changes Live's audio driver, removes MK3 inputs and adds roughly 50 ms latency. Not the
            default.
          </dd>
        </dl>
      </Card>
    </div>
  );
}
