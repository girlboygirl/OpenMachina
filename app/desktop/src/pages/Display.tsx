import { useEffect, useState } from "react";
import type { AppSettings } from "../types";
import { Button, Card, Field, StateText } from "../components";
import { LED_PALETTE } from "../ledPalette";

type LedTarget =
  | "group_active_color"
  | "group_inactive_color"
  | "pad_playing_color"
  | "pad_recording_color"
  | "pad_loaded_color";

const LED_TARGETS: Array<{ key: LedTarget; label: string }> = [
  { key: "group_active_color", label: "Active group" },
  { key: "group_inactive_color", label: "Available group" },
  { key: "pad_playing_color", label: "Pad playing" },
  { key: "pad_recording_color", label: "Pad recording" },
  { key: "pad_loaded_color", label: "Pad loaded" },
];

const LED_LEVELS = ["Bright", "Medium", "Low", "Dim"] as const;

const LED_COLUMNS = Array.from({ length: 18 }, (_, index) => ({
  name: LED_PALETTE[index * 4].name,
  entries: LED_PALETTE.slice(index * 4, index * 4 + 4).reverse(),
}));

export function Display({
  settings,
  onSave,
  onDisplayTest,
}: {
  settings: AppSettings;
  onSave: (settings: AppSettings, options?: { silent?: boolean }) => void;
  onDisplayTest: (pattern: "amber" | "white" | "off") => void;
}) {
  const [draft, setDraft] = useState(settings);
  const [dirty, setDirty] = useState(false);
  const [ledTarget, setLedTarget] = useState<LedTarget>("group_active_color");

  useEffect(() => {
    setDraft(settings);
    setDirty(false);
  }, [settings]);

  const selectedLedIndex = LED_PALETTE.findIndex(
    (entry) => entry.hex === draft[ledTarget].trim().toLowerCase(),
  );
  const selectedLedEntry = selectedLedIndex >= 0 ? LED_PALETTE[selectedLedIndex] : null;
  const selectedLedLabel =
    LED_TARGETS.find((target) => target.key === ledTarget)?.label ?? "LED";

  function chooseLedColor(hex: string) {
    const next = { ...draft, [ledTarget]: hex };
    setDraft(next);
    setDirty(false);
    onSave(next, { silent: true });
  }

  return (
    <div className="page-grid">
      <Card
        title="Display"
        subtitle="Screens, refresh and test patterns"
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
              hint="Embedded IBM Plex Mono by default, or an absolute path to a .ttf/.otf file. Changes apply without restarting the surface."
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

      <Card title="LED palette" subtitle="18 MK3 hues x four brightness levels">
        <div className="led-targets" aria-label="LED colour target">
          {LED_TARGETS.map((target) => (
            <button
              type="button"
              key={target.key}
              className={`led-target ${ledTarget === target.key ? "active" : ""}`}
              onClick={() => setLedTarget(target.key)}
            >
              <span
                className="led-target-swatch"
                style={{ background: draft[target.key] }}
              />
              <span>{target.label}</span>
            </button>
          ))}
        </div>
        <div className="led-selection">
          <span
            className="led-target-swatch"
            style={{ background: draft[ledTarget] }}
          />
          <span>
            {selectedLedEntry
              ? `${selectedLedLabel}: ${selectedLedEntry.name} / ${selectedLedEntry.intensity}`
              : `${selectedLedLabel}: custom colour outside the palette`}
          </span>
        </div>
        <div className="led-palette-grid">
          <div className="led-levels" aria-hidden="true">
            {LED_LEVELS.map((level) => (
              <span key={level}>{level}</span>
            ))}
          </div>
          <div className="led-palette" role="grid" aria-label="MK3 LED palette">
            {LED_LEVELS.map((level, levelIndex) => (
              <div
                className="led-palette-row"
                role="row"
                aria-label={level}
                key={level}
              >
                {LED_COLUMNS.map((column) => {
                  const entry = column.entries[levelIndex];
                  const selected = entry.index === selectedLedIndex;
                  return (
                    <button
                      type="button"
                      role="gridcell"
                      key={entry.index}
                      className={`led-swatch ${selected ? "selected" : ""}`}
                      style={{ background: entry.hex }}
                      title={`${entry.name} / ${entry.intensity}`}
                      aria-label={`${entry.name} ${entry.intensity}`}
                      aria-selected={selected}
                      onClick={() => chooseLedColor(entry.hex)}
                    />
                  );
                })}
              </div>
            ))}
          </div>
        </div>
        <p className="field-hint">
          Select a target above, then click a square. These are the exact 18
          hues and four brightness levels available on the MK3. Selections save
          immediately.
        </p>
        {selectedLedIndex < 0 && (
          <p className="field-hint">
            The current colour is outside the palette; choose a swatch to
            replace it.
          </p>
        )}
      </Card>

    </div>
  );
}
