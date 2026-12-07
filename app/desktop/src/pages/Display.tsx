import { useEffect, useState } from "react";
import type { AppSettings } from "../types";
import { Badge, Button, Card, Field, SectionTitle } from "../components";

export function Display({
  settings,
  onSave,
  onDisplayTest,
}: {
  settings: AppSettings;
  onSave: (settings: AppSettings) => void;
  onDisplayTest: (pattern: "amber" | "white" | "off") => void;
}) {
  const [draft, setDraft] = useState(settings);
  const [dirty, setDirty] = useState(false);

  useEffect(() => {
    setDraft(settings);
    setDirty(false);
  }, [settings]);

  return (
    <div className="page-grid">
      <Card
        title="Display"
        subtitle="Two 480×272 RGB565 screens on interface 5"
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
              Save display settings
            </Button>
          </>
        }
      >
        <div className="grid-2">
          <div className="vstack">
            <Field
              label="Encoded refresh rate"
              hint="General pages default to 30 fps; metering screens run at 60 fps."
            >
              <input
                type="number"
                min={1}
                max={60}
                value={draft.display_fps}
                onChange={(event) => {
                  setDraft({ ...draft, display_fps: Number(event.target.value) });
                  setDirty(true);
                }}
              />
            </Field>
            <Field
              label="Typeface"
              hint="Embedded IBM Plex Mono by default, or an absolute path to a .ttf/.otf file. Changing it restarts the live surface."
            >
              <input
                type="text"
                value={draft.display_font}
                onChange={(event) => {
                  setDraft({ ...draft, display_font: event.target.value });
                  setDirty(true);
                }}
              />
            </Field>
            <div className="hstack">
              <Button size="sm" onClick={() => onDisplayTest("amber")}>
                Test amber
              </Button>
              <Button size="sm" onClick={() => onDisplayTest("white")}>
                Test white
              </Button>
              <Button size="sm" onClick={() => onDisplayTest("off")}>
                Clear screens
              </Button>
            </div>
          </div>

          <div className="font-sample">
            <div className="big">OPENMACHINA LIVE</div>
            <div className="small">
              Encoder strip preview · IBM Plex Mono
              <br />
              VOL 0.72 · PAN +0.02 · SEND A 0.10
            </div>
          </div>
        </div>
      </Card>

      <Card
        title="LED colours"
        subtitle="Group selection and clip pad feedback"
        actions={
          dirty ? (
            <Button
              variant="primary"
              onClick={() => {
                onSave(draft);
                setDirty(false);
              }}
            >
              Save LED colours
            </Button>
          ) : undefined
        }
      >
        <div className="grid-2">
          <Field
            label="Active group button"
            hint="Colour of the currently selected group/track button."
          >
            <input
              type="color"
              value={draft.group_active_color}
              onChange={(event) => {
                setDraft({ ...draft, group_active_color: event.target.value });
                setDirty(true);
              }}
            />
          </Field>
          <Field
            label="Available group button"
            hint="Dim colour for tracks that can be selected."
          >
            <input
              type="color"
              value={draft.group_inactive_color}
              onChange={(event) => {
                setDraft({ ...draft, group_inactive_color: event.target.value });
                setDirty(true);
              }}
            />
          </Field>
          <Field label="Pad playing" hint="Clip is playing.">
            <input
              type="color"
              value={draft.pad_playing_color}
              onChange={(event) => {
                setDraft({ ...draft, pad_playing_color: event.target.value });
                setDirty(true);
              }}
            />
          </Field>
          <Field label="Pad recording" hint="Clip is recording.">
            <input
              type="color"
              value={draft.pad_recording_color}
              onChange={(event) => {
                setDraft({ ...draft, pad_recording_color: event.target.value });
                setDirty(true);
              }}
            />
          </Field>
          <Field label="Pad loaded" hint="Clip exists but is not playing.">
            <input
              type="color"
              value={draft.pad_loaded_color}
              onChange={(event) => {
                setDraft({ ...draft, pad_loaded_color: event.target.value });
                setDirty(true);
              }}
            />
          </Field>
        </div>
        <p className="field-hint">
          The MK3 exposes 18 fixed hues at four brightness levels. Colours are
          matched by hue first so pale greens stay green rather than snapping
          to warm yellow. Saving restarts the live surface.
        </p>
        <div className="led-swatches" aria-label="LED colour preview">
          {[
            ["Group active", draft.group_active_color],
            ["Group available", draft.group_inactive_color],
            ["Pad playing", draft.pad_playing_color],
            ["Pad recording", draft.pad_recording_color],
            ["Pad loaded", draft.pad_loaded_color],
          ].map(([label, color]) => (
            <div className="led-swatch" key={label}>
              <span style={{ background: color }} />
              <small>{label}</small>
            </div>
          ))}
        </div>
      </Card>

      <Card title="Encoder strip preview" subtitle="Four labels per screen, as on the MK3">
        <div className="encoder-preview">
          {[
            ["VOLUME", "0.72", 72],
            ["PAN", "+0.02", 51],
            ["SEND A", "0.10", 10],
            ["SEND B", "0.25", 25],
            ["FILTER", "0.63", 63],
            ["RES", "0.24", 24],
            ["ATTACK", "0.10", 10],
            ["RELEASE", "0.34", 34],
          ].map(([label, value, percent]) => (
            <div className="encoder-cell" key={label}>
              <div className="label">{label}</div>
              <div className="value">{value}</div>
              <div className="bar">
                <span style={{ width: `${percent}%` }} />
              </div>
            </div>
          ))}
        </div>
      </Card>

      <Card title="Driver note" subtitle="Required Windows binding">
        <div className="notice">
          Displays require MI_05 on WinUSB. Keep MI_04 on the Microsoft HID driver and MI_00 audio
          on the Native Instruments driver. If test patterns fail, the interface is likely not
          bound to WinUSB.
        </div>
      </Card>
    </div>
  );
}
