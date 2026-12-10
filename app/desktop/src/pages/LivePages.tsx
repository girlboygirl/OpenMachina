import { useEffect, useState } from "react";
import type {
  ChannelAction,
  ChannelSlot,
  KeyboardLayout,
  KeyboardSnapshot,
  LiveConfig,
  LivePageKind,
} from "../types";
import { Button, Card, Empty, Field, PressureDiagram, SectionTitle, StateText, Toggle } from "../components";

const actionLabel = (action: ChannelAction) => {
  switch (action.type) {
    case "volume":
      return "Volume";
    case "pan":
      return "Pan";
    case "send":
      return `Send ${String.fromCharCode(65 + action.index)}`;
    default:
      return "Disabled";
  }
};

export function LivePages({
  live,
  keyboard,
  defaultPressure,
  onSave,
}: {
  live: LiveConfig;
  keyboard?: KeyboardSnapshot | null;
  defaultPressure: LiveConfig["keyboard"]["pressure"];
  onSave: (live: LiveConfig) => void;
}) {
  const [draft, setDraft] = useState<LiveConfig>(live);
  const [dirty, setDirty] = useState(false);

  useEffect(() => {
    setDraft(live);
    setDirty(false);
  }, [live]);

  const update = (next: LiveConfig) => {
    setDraft(next);
    setDirty(true);
  };

  const updatePressure = (patch: Partial<LiveConfig["keyboard"]["pressure"]>) => {
    update({
      ...draft,
      keyboard: {
        ...draft.keyboard,
        pressure: { ...draft.keyboard.pressure, ...patch },
      },
    });
  };

  const updatePage = (index: number, patch: Partial<LiveConfig["pages"][number]>) => {
    const pages = draft.pages.map((page, pageIndex) =>
      pageIndex === index ? { ...page, ...patch } : page,
    );
    update({ ...draft, pages });
  };

  const movePage = (index: number, direction: number) => {
    const target = index + direction;
    if (target < 0 || target >= draft.pages.length) return;
    const pages = [...draft.pages];
    [pages[index], pages[target]] = [pages[target], pages[index]];
    update({ ...draft, pages });
  };

  const deletePage = (index: number) => {
    const pages = draft.pages.filter((_, pageIndex) => pageIndex !== index);
    if (pages.length > 0 && !pages.some((page) => page.default)) {
      pages[0] = { ...pages[0], default: true };
    }
    update({ ...draft, pages });
  };

  const addPage = (kind: LivePageKind) => {
    const id = `page-${Date.now()}`;
    const page = {
      id,
      name: kind === "channel" ? "Channel" : kind === "device" ? "Device" : "Mixer",
      kind,
      enabled: true,
      default: draft.pages.length === 0,
    };
    update({ ...draft, pages: [...draft.pages, page] });
  };

  const setDefault = (index: number) => {
    const pages = draft.pages.map((page, pageIndex) => ({
      ...page,
      default: pageIndex === index,
    }));
    update({ ...draft, pages });
  };

  const updateSlot = (index: number, slot: ChannelSlot) => {
    const channelSlots = draft.channel_slots.map((current, slotIndex) =>
      slotIndex === index ? slot : current,
    );
    update({ ...draft, channel_slots: channelSlots });
  };

  const addSlot = () => {
    if (draft.channel_slots.length >= 8) return;
    update({
      ...draft,
      channel_slots: [
        ...draft.channel_slots,
        { label: `Slot ${draft.channel_slots.length + 1}`, action: { type: "disabled" } },
      ],
    });
  };

  return (
    <div className="page-grid">
      <Card
        title="Ableton live pages"
        subtitle="Page order and encoder assignments stored in AppData"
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
              Save layout
            </Button>
          </>
        }
      >
        <div className="hstack">
          <Button size="sm" onClick={() => addPage("channel")}>
            + Channel page
          </Button>
          <Button size="sm" onClick={() => addPage("device")}>
            + Device page
          </Button>
          <Button size="sm" onClick={() => addPage("mixer")}>
            + Mixer page
          </Button>
          <span className="field-hint">
            The default page is selected when the live surface starts.
          </span>
        </div>
      </Card>

      <div className="grid-3">
        {draft.pages.map((page, index) => (
          <div className={`page-card ${page.default ? "default" : ""}`} key={page.id}>
            <div className="split">
              <div className="hstack">
                <div className="page-order">
                  <button
                    className="icon-button"
                    onClick={() => movePage(index, -1)}
                    title="Move left"
                    aria-label="Move page left"
                  >
                    <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                      <path d="M13 8H3M7 4 3 8l4 4" />
                    </svg>
                  </button>
                  <button
                    className="icon-button"
                    onClick={() => movePage(index, 1)}
                    title="Move right"
                    aria-label="Move page right"
                  >
                    <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                      <path d="M3 8h10M9 4l4 4-4 4" />
                    </svg>
                  </button>
                </div>
                <span className={`page-index ${page.default ? "default" : ""}`}>
                  {index + 1}
                </span>
              </div>
              <div className="hstack">
                <Button
                  size="sm"
                  variant={page.default ? "secondary" : "ghost"}
                  onClick={() => setDefault(index)}
                >
                  Default
                </Button>
                <Button size="sm" variant="danger" onClick={() => deletePage(index)}>
                  Remove
                </Button>
              </div>
            </div>
            <Field label="Name">
              <input
                value={page.name}
                onChange={(event) => updatePage(index, { name: event.target.value })}
              />
            </Field>
            <Field label="Page type">
              <select
                value={page.kind}
                onChange={(event) =>
                  updatePage(index, { kind: event.target.value as LivePageKind })
                }
              >
                <option value="channel">Channel</option>
                <option value="device">Device</option>
                <option value="mixer">Mixer</option>
              </select>
            </Field>
            <Toggle
              checked={page.enabled}
              onChange={(enabled) => updatePage(index, { enabled })}
              label="Visible on the MK3"
            />
          </div>
        ))}
      </div>

      <Card title="Channel page encoders" subtitle="Eight slots for the selected channel strip">
        {draft.channel_slots.length === 0 ? (
          <Empty>No channel slots configured.</Empty>
        ) : (
          <div className="vstack">
            {draft.channel_slots.map((slot, index) => (
              <div className="slot-grid" key={index}>
                <input
                  value={slot.label}
                  onChange={(event) =>
                    updateSlot(index, { ...slot, label: event.target.value })
                  }
                  placeholder={`Slot ${index + 1}`}
                />
                <select
                  value={slot.action.type}
                  onChange={(event) => {
                    const type = event.target.value;
                    updateSlot(index, {
                      ...slot,
                      action:
                        type === "send"
                          ? { type: "send", index: 0 }
                          : ({ type } as ChannelAction),
                    });
                  }}
                >
                  <option value="volume">Volume</option>
                  <option value="pan">Pan</option>
                  <option value="send">Send</option>
                  <option value="disabled">Disabled</option>
                </select>
                {slot.action.type === "send" ? (
                  <input
                    className="inline-number"
                    type="number"
                    min={0}
                    max={15}
                    value={slot.action.index}
                    onChange={(event) =>
                      updateSlot(index, {
                        ...slot,
                        action: { type: "send", index: Number(event.target.value) },
                      })
                    }
                  />
                ) : (
                  <span className="field-hint">{actionLabel(slot.action)}</span>
                )}
                <span className="field-hint">k{index + 1}</span>
              </div>
            ))}
            <div className="hstack">
              <Button size="sm" onClick={addSlot} disabled={draft.channel_slots.length >= 8}>
                + Add slot
              </Button>
              <Button
                size="sm"
                variant="ghost"
                disabled={draft.channel_slots.length === 0}
                onClick={() =>
                  update({ ...draft, channel_slots: draft.channel_slots.slice(0, -1) })
                }
              >
                Remove last
              </Button>
            </div>
          </div>
        )}
      </Card>

      <Card title="Page behavior" subtitle="Device parameters and mixer navigation">
        <div className="grid-2">
          <div className="vstack">
            <SectionTitle title="Device page" />
            <Field
              label="Skip parameters"
              hint="Comma-separated parameter names hidden from the eight device encoders."
            >
              <textarea
                rows={3}
                value={draft.skip_device_parameters.join(", ")}
                onChange={(event) =>
                  update({
                    ...draft,
                    skip_device_parameters: event.target.value
                      .split(",")
                      .map((item) => item.trim())
                      .filter(Boolean),
                  })
                }
              />
            </Field>
          </div>
          <div className="vstack">
            <SectionTitle title="Mixer page" />
            <div className="form-grid">
              <Field label="Bank size">
                <input
                  type="number"
                  min={1}
                  max={8}
                  value={draft.mixer_bank_size}
                  onChange={(event) =>
                    update({ ...draft, mixer_bank_size: Number(event.target.value) })
                  }
                />
              </Field>
              <Field label="Wheel step">
                <input
                  type="number"
                  min={-8}
                  max={8}
                  value={draft.wheel_step}
                  onChange={(event) =>
                    update({ ...draft, wheel_step: Number(event.target.value) })
                  }
                />
              </Field>
              <Field label="Arrow step">
                <input
                  type="number"
                  min={1}
                  max={32}
                  value={draft.arrow_step}
                  onChange={(event) =>
                    update({ ...draft, arrow_step: Number(event.target.value) })
                  }
                />
              </Field>
            </div>
          </div>
        </div>
      </Card>

      <Card title="Keyboard" subtitle="Pad keyboard and MPE defaults">
        <div className="grid-2">
          <div className="vstack">
            <Field
              label="Layout"
              hint="The Keyboard button toggles chromatic and scale-fit on the MK3."
            >
              <select
                value={draft.keyboard.layout}
                onChange={(event) =>
                  update({
                    ...draft,
                    keyboard: {
                      ...draft.keyboard,
                      layout: event.target.value as KeyboardLayout,
                    },
                  })
                }
              >
                <option value="chromatic">Chromatic</option>
                <option value="scale">Scale-fit</option>
              </select>
            </Field>
            <Toggle
              checked={draft.keyboard.mpe}
              onChange={(mpe) =>
                update({ ...draft, keyboard: { ...draft.keyboard, mpe } })
              }
              label="Start with MPE"
              hint="Shift + Keyboard toggles MPE on the hardware. 15 voices, channel pressure."
            />
          </div>
          <div className="vstack">
            <Field
              label="Touch strip CC"
              hint="Global CC on the MPE master channel while keyboard mode is active."
            >
              <input
                type="number"
                min={0}
                max={127}
                value={draft.keyboard.touch_cc}
                onChange={(event) =>
                  update({
                    ...draft,
                    keyboard: {
                      ...draft.keyboard,
                      touch_cc: Number(event.target.value),
                    },
                  })
                }
              />
            </Field>
          </div>
        </div>

        <PressureDiagram
          pressure={draft.keyboard.pressure}
          probe={keyboard?.pressure ?? null}
        />

        <details className="advanced">
          <summary>Pressure response</summary>
          <div className="form-grid">
            <Field
              label="Slew amount"
              hint="Maximum extra smoothing during the adaptive attack period."
            >
              <input
                type="number"
                min={0}
                max={100}
                value={draft.keyboard.pressure.slew_amount}
                onChange={(event) =>
                  updatePressure({ slew_amount: Number(event.target.value) })
                }
              />
            </Field>
            <Field
              label="Adaptation time (ms)"
              hint="How long the adaptive attack smoothing fades from full to off."
            >
              <input
                type="number"
                min={0}
                max={1000}
                value={draft.keyboard.pressure.adaptation_time_ms}
                onChange={(event) =>
                  updatePressure({
                    adaptation_time_ms: Number(event.target.value),
                  })
                }
              />
            </Field>
            <Field
              label="Pressure sensitivity"
              hint="How strongly pressure magnitude and deltas drive the attack slew."
            >
              <input
                type="number"
                min={0}
                max={100}
                value={draft.keyboard.pressure.pressure_sensitivity}
                onChange={(event) =>
                  updatePressure({
                    pressure_sensitivity: Number(event.target.value),
                  })
                }
              />
            </Field>
            <Field
              label="Analysis window (ms)"
              hint="Sliding window used to measure recent pressure deltas."
            >
              <input
                type="number"
                min={10}
                max={500}
                value={draft.keyboard.pressure.analysis_window_ms}
                onChange={(event) =>
                  updatePressure({
                    analysis_window_ms: Number(event.target.value),
                  })
                }
              />
            </Field>
            <Field
              label="Curve"
              hint="Base gamma. +34 was the musical default; -100 favours dynamics."
            >
              <input
                type="number"
                min={-100}
                max={100}
                value={draft.keyboard.pressure.curve}
                onChange={(event) =>
                  updatePressure({ curve: Number(event.target.value) })
                }
              />
            </Field>
            <Field
              label="S-curve"
              hint="-100 lifts the middle, +100 adds contrast around the middle."
            >
              <input
                type="number"
                min={-100}
                max={100}
                value={draft.keyboard.pressure.s_curve}
                onChange={(event) =>
                  updatePressure({ s_curve: Number(event.target.value) })
                }
              />
            </Field>
            <Field
              label="Onset fade (ms)"
              hint="Eases expression in after note-on instead of holding it at zero."
            >
              <input
                type="number"
                min={0}
                max={120}
                value={draft.keyboard.pressure.onset_fade_ms}
                onChange={(event) =>
                  updatePressure({ onset_fade_ms: Number(event.target.value) })
                }
              />
            </Field>
            <Field
              label="Velocity window (ms)"
              hint="Samples captured before note-on is sent. Shorter is snappier."
            >
              <input
                type="number"
                min={5}
                max={40}
                value={draft.keyboard.pressure.velocity_window_ms}
                onChange={(event) =>
                  updatePressure({
                    velocity_window_ms: Number(event.target.value),
                  })
                }
              />
            </Field>
            <Field
              label="Hysteresis (%)"
              hint="Release threshold below onset. Stops notes chattering."
            >
              <input
                type="number"
                min={0}
                max={80}
                value={draft.keyboard.pressure.hysteresis}
                onChange={(event) =>
                  updatePressure({ hysteresis: Number(event.target.value) })
                }
              />
            </Field>
            <Field
              label="Smoothing (%)"
              hint="50 is the lightest useful setting; higher values slew more."
            >
              <input
                type="number"
                min={50}
                max={200}
                value={draft.keyboard.pressure.smoothing}
                onChange={(event) =>
                  updatePressure({ smoothing: Number(event.target.value) })
                }
              />
            </Field>
            <Field
              label="Baseline (%)"
              hint="Tracks sensor resting force. 0 disables drift removal."
            >
              <input
                type="number"
                min={0}
                max={100}
                value={draft.keyboard.pressure.baseline_rate}
                onChange={(event) =>
                  updatePressure({ baseline_rate: Number(event.target.value) })
                }
              />
            </Field>
            <Field label="Dead zone" hint="Raw pressure change ignored while held.">
              <input
                type="number"
                min={0}
                max={200}
                value={draft.keyboard.pressure.dead_zone}
                onChange={(event) =>
                  updatePressure({ dead_zone: Number(event.target.value) })
                }
              />
            </Field>
            <Field
              label="Release tune"
              hint="Scales the measured lift. -100 is softer, +100 is faster."
            >
              <input
                type="number"
                min={-100}
                max={100}
                value={draft.keyboard.pressure.release_tune}
                onChange={(event) =>
                  updatePressure({ release_tune: Number(event.target.value) })
                }
              />
            </Field>
          </div>
          <span className="field-hint">
            Press <strong>Settings</strong> on the MK3 in keyboard mode to open
            this menu: k8 slew, k7 adaptation time, k6 sensitivity, k5 analysis
            window, k4 S-curve, k3 hysteresis, k2 smoothing, k1 release tune.
            Onset fade, curve, baseline and dead zone are shell-only.
          </span>
          <div className="hstack" style={{ marginTop: 8 }}>
            <Button
              size="sm"
              variant="ghost"
              onClick={() => updatePressure(defaultPressure)}
            >
              Reset to default
            </Button>
          </div>
        </details>
      </Card>

      <p className="page-note">
        Saving the layout restarts the live surface. Page buttons select the first enabled page
        of each type.
      </p>
    </div>
  );
}
