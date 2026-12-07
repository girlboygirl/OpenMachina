import { useEffect, useState } from "react";
import type { ChannelAction, ChannelSlot, LiveConfig, LivePageKind } from "../types";
import { Badge, Button, Card, Empty, Field, Toggle } from "../components";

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
  onSave,
}: {
  live: LiveConfig;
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
            {dirty && <Badge tone="warn">unsaved</Badge>}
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
                  <button className="icon-button" onClick={() => movePage(index, -1)} title="Move left">
                    ↑
                  </button>
                  <button className="icon-button" onClick={() => movePage(index, 1)} title="Move right">
                    ↓
                  </button>
                </div>
                <Badge tone={page.default ? "accent" : "neutral"}>
                  {index + 1}
                </Badge>
              </div>
              <div className="hstack">
                <Button
                  size="sm"
                  variant={page.default ? "primary" : "ghost"}
                  onClick={() => setDefault(index)}
                >
                  default
                </Button>
                <Button size="sm" variant="danger" onClick={() => deletePage(index)}>
                  remove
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

      <div className="grid-2">
        <Card title="Device page" subtitle="Parameter handling">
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
        </Card>

        <Card title="Mixer page" subtitle="Track bank navigation">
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
        </Card>
      </div>

      <Card title="Live engine note" subtitle="Current implementation status">
        <div className="notice">
          This layout is saved and persisted. The CLI live engine still has its page mapping
          compiled in; the Tauri host will consume this configuration in the next integration
          step. The editor is ready so page labels, ordering, channel slots and navigation can be
          prepared ahead of that change.
        </div>
      </Card>
    </div>
  );
}
