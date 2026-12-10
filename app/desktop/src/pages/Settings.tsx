import { useEffect, useState } from "react";
import type { AppSettings, Bootstrap } from "../types";
import { Button, Card, Field, StateText, Toggle } from "../components";

export function Settings({
  bootstrap,
  onSave,
}: {
  bootstrap: Bootstrap;
  onSave: (settings: AppSettings) => void;
}) {
  const [draft, setDraft] = useState(bootstrap.settings);
  const [dirty, setDirty] = useState(false);

  useEffect(() => {
    setDraft(bootstrap.settings);
    setDirty(false);
  }, [bootstrap.settings]);

  const update = (next: AppSettings) => {
    setDraft(next);
    setDirty(true);
  };

  return (
    <div className="page-grid settings-page">
      <Card
        title="Application"
        subtitle="Startup, display and standalone MIDI"
        actions={
          <>
            {dirty && <StateText tone="warn">Unsaved changes</StateText>}
            <Button
              variant="primary"
              disabled={!dirty}
              onClick={() => {
                onSave(draft);
                setDirty(false);
              }}
            >
              Save settings
            </Button>
          </>
        }
      >
        <div className="form-grid">
          <Field
            label="Display refresh"
            hint="General pages default to 30 fps; metering screens run at 60 fps."
          >
            <input
              type="number"
              min={1}
              max={120}
              value={draft.display_fps}
              onChange={(event) =>
                update({ ...draft, display_fps: Number(event.target.value) })
              }
            />
          </Field>
          <Field
            label="Display typeface"
            hint="Embedded IBM Plex Mono by default, or an absolute .ttf/.otf path."
          >
            <input
              value={draft.display_font}
              onChange={(event) => update({ ...draft, display_font: event.target.value })}
            />
          </Field>
          <Field
            label="MIDI output"
            hint="Target port for the standalone MIDI bridge only."
          >
            <input
              value={draft.midi_output_port}
              onChange={(event) => update({ ...draft, midi_output_port: event.target.value })}
            />
          </Field>
          <Field
            label="Keyboard output"
            hint="Port for live keyboard and MPE notes. Point this at the loopback's A side."
          >
            <select
              value={draft.keyboard_output_port}
              onChange={(event) =>
                update({ ...draft, keyboard_output_port: event.target.value })
              }
            >
              {!bootstrap.midi_ports.includes(draft.keyboard_output_port) && (
                <option value={draft.keyboard_output_port}>
                  {draft.keyboard_output_port}
                </option>
              )}
              {bootstrap.midi_ports.map((port) => (
                <option key={port} value={port}>
                  {port}
                </option>
              ))}
            </select>
          </Field>
        </div>

        <div className="notice">
          Keyboard mode needs a loopback pair. Install Windows MIDI Services
          Tools, then run once as administrator:
          <code className="inline-command">
            midi loopback create --root-name "OpenMachina Keyboard"
            --unique-identifier OpenMachinaKeyboard --save-to-config
          </code>
          Enable <strong>Track</strong> and <strong>MPE</strong> on{" "}
          <code>OpenMachina Keyboard (B)</code> in Live's MIDI preferences.
          Restart the shell so the new port appears here.
        </div>

        <div className="vstack toggle-stack">
          <Toggle
            checked={draft.ableton_auto_connect}
            onChange={(value) => update({ ...draft, ableton_auto_connect: value })}
            label="Connect to Ableton on startup"
            hint="Starts the OSC client and state poller automatically."
          />
          <Toggle
            checked={draft.start_minimized}
            onChange={(value) => update({ ...draft, start_minimized: value })}
            label="Start minimized"
            hint="Minimizes the main window when the shell launches."
          />
          <Toggle
            checked={draft.demo_mode}
            onChange={(value) => update({ ...draft, demo_mode: value })}
            label="Demo mode"
            hint="Shows demo data when no hardware or Ableton session is available."
          />
        </div>

        <details className="advanced">
          <summary>Advanced networking</summary>
          <div className="form-grid">
            <Field
              label="Ableton control port"
              hint="OSC commands sent to the Remote Script. Requires an app restart."
            >
              <input
                type="number"
                min={1024}
                max={65535}
                value={draft.ableton_control_port}
                onChange={(event) =>
                  update({
                    ...draft,
                    ableton_control_port: Number(event.target.value),
                  })
                }
              />
            </Field>
            <Field
              label="Ableton feedback port"
              hint="Remote Script state feedback. Requires an app restart."
            >
              <input
                type="number"
                min={1024}
                max={65535}
                value={draft.ableton_feedback_port}
                onChange={(event) =>
                  update({
                    ...draft,
                    ableton_feedback_port: Number(event.target.value),
                  })
                }
              />
            </Field>
            <Field label="Audio tap port" hint="OSC port used by the master tap device.">
              <input
                type="number"
                min={1024}
                max={65535}
                value={draft.audio_tap_port}
                onChange={(event) =>
                  update({ ...draft, audio_tap_port: Number(event.target.value) })
                }
              />
            </Field>
          </div>
          <p className="field-hint">
            OSC port changes require an app restart. Do not run `mk3-lab live` and the shell at
            the same time; both own the MK3 interfaces.
          </p>
        </details>
      </Card>

      <p className="page-note">
        Configuration: <span className="mono">{bootstrap.config_root}</span> · v
        {bootstrap.version}
      </p>
    </div>
  );
}
