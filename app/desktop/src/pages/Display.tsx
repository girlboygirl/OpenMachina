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
