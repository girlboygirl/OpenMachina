import { useEffect, useState } from "react";
import type { AppSettings, Bootstrap } from "../types";
import { Badge, Button, Card, Field, Toggle } from "../components";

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
    <div className="page-grid">
      <Card
        title="Application settings"
        subtitle="Stored in the OpenMachina AppData folder"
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
              Save settings
            </Button>
          </>
        }
      >
        <div className="form-grid">
          <Field
            label="Ableton control port"
            hint="OSC commands sent to the Remote Script. Changes require an app restart."
          >
            <input
              type="number"
              min={1024}
              max={65535}
              value={draft.ableton_control_port}
              onChange={(event) =>
                update({ ...draft, ableton_control_port: Number(event.target.value) })
              }
            />
          </Field>
          <Field
            label="Ableton feedback port"
            hint="The Remote Script sends JSON state here. Changes require an app restart."
          >
            <input
              type="number"
              min={1024}
              max={65535}
              value={draft.ableton_feedback_port}
              onChange={(event) =>
                update({ ...draft, ableton_feedback_port: Number(event.target.value) })
              }
            />
          </Field>
          <Field label="Audio tap port" hint="OSC port used by the Max for Live master tap.">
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
          <Field label="Display refresh rate" hint="1–120 fps.">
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
            label="MIDI output port"
            hint="Target port for the standalone MIDI bridge. Matched by name fragment."
          >
            <input
              value={draft.midi_output_port}
              onChange={(event) => update({ ...draft, midi_output_port: event.target.value })}
            />
          </Field>
        </div>

        <div className="vstack" style={{ marginTop: 18 }}>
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
            hint="Shows demo data when no hardware or Ableton session is available (UI preview only)."
          />
        </div>
      </Card>

      <Card title="Configuration" subtitle="Local files and runtime">
        <dl className="kv">
          <dt>Config root</dt>
          <dd className="path">{bootstrap.config_root}</dd>
          <dt>Settings</dt>
          <dd className="path">{bootstrap.config_root}\\settings.json</dd>
          <dt>Live layout</dt>
          <dd className="path">{bootstrap.config_root}\\live.json</dd>
          <dt>MIDI profile</dt>
          <dd className="path">{bootstrap.config_root}\\profiles\\default.json</dd>
          <dt>App version</dt>
          <dd className="mono">{bootstrap.version}</dd>
        </dl>
      </Card>

      <Card title="Port notes" subtitle="Why restart may be needed">
        <div className="notice">
          <p>
            Changing the Ableton or audio ports requires an app restart so the OSC service
            rebinds.
          </p>
          <p>
            Do not run <code>mk3-lab live</code> and this app together; both own the MK3
            interfaces and the feedback port.
          </p>
        </div>
      </Card>
    </div>
  );
}
