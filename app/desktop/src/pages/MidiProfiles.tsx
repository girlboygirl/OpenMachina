import { useEffect, useMemo, useState } from "react";
import type { AppSettings, Mapping, MidiStatus, Profile, SurfaceMode } from "../types";
import { Button, Card, Empty, Field, Toggle } from "../components";

function mappingForType(type: string): Mapping {
  switch (type) {
    case "note":
      return { type: "note", channel: 1, note: 36, mode: "momentary" };
    case "cc":
      return { type: "cc", channel: 1, cc: 20, mode: "momentary" };
    case "encoder":
      return {
        type: "encoder",
        channel: 1,
        cc: 100,
        mode: "relative_offset",
        max: 999,
        sensitivity: 8,
      };
    default:
      return { type: "disabled" };
  }
}

export function MidiProfiles({
  profile,
  settings,
  midiPorts,
  status,
  mode,
  onSave,
  onSaveSettings,
  onStart,
  onStop,
  onUseLive,
}: {
  profile: Profile;
  settings: AppSettings;
  midiPorts: string[];
  status: MidiStatus;
  mode: SurfaceMode;
  onSave: (profile: Profile) => void;
  onSaveSettings: (settings: AppSettings) => void;
  onStart: () => void;
  onStop: () => void;
  onUseLive: () => void;
}) {
  const [draft, setDraft] = useState<Profile>(profile);
  const [filter, setFilter] = useState("");
  const [dirty, setDirty] = useState(false);

  useEffect(() => {
    setDraft(profile);
    setDirty(false);
  }, [profile]);

  const controls = useMemo(() => {
    const search = filter.trim().toLowerCase();
    return Object.entries(draft.controls)
      .filter(([name]) => !search || name.toLowerCase().includes(search))
      .sort(([a], [b]) => a.localeCompare(b));
  }, [draft.controls, filter]);

  function updateMapping(control: string, mapping: Mapping) {
    setDraft((current) => ({
      ...current,
      controls: { ...current.controls, [control]: mapping },
    }));
    setDirty(true);
  }

  return (
    <div className="page-grid">
      <Card
        title="MIDI bridge"
        subtitle="Standalone MK3 control-to-MIDI service"
        actions={
          <span className={mode === "midi" ? "state-accent" : "state-muted"}>
            {mode === "midi" ? "MIDI mode" : "Inactive"}
          </span>
        }
      >
        <div className="vstack">
          <div className="list-row">
            <div className="list-main">
              <span className="list-title">{status.running ? "Bridge running" : "Bridge stopped"}</span>
              <span className="list-sub">
                {status.running
                  ? `${status.profile || "MIDI profile"} / ${
                      status.output_port ?? "no output"
                    } / ${status.messages} messages`
                  : (status.error ?? "MIDI bridge is stopped")}
              </span>
            </div>
            <span
              className={
                status.running
                  ? "state-good"
                  : status.error
                    ? "state-bad"
                    : "state-muted"
              }
            >
              {status.running ? "Running" : "Stopped"}
            </span>
          </div>

          <div className="list-row">
            <div className="list-main">
              <span className="list-title">Keyboard scale pads</span>
              <span className="list-sub">
                {!settings.scale_pads
                  ? "Disabled in settings"
                  : status.keyboard_mode && status.scale_active
                    ? `${status.scale_label ?? "Scale"} active`
                    : status.scale_active
                      ? `${status.scale_label ?? "Scale"} available - press Keyboard on the MK3`
                      : (status.scale_reason ?? "Scale unavailable")}
              </span>
            </div>
            <span
              className={
                status.keyboard_mode && status.scale_active
                  ? "state-good"
                  : status.keyboard_mode
                    ? "state-warn"
                    : "state-muted"
              }
            >
              {status.keyboard_mode ? "On" : "Off"}
            </span>
          </div>

          <div className="grid-2">
            <Field
              label="MIDI output"
              hint="The standalone bridge sends mapped controls to this port."
            >
              <select
                value={settings.midi_output_port}
                onChange={(event) =>
                  onSaveSettings({ ...settings, midi_output_port: event.target.value })
                }
              >
                {!midiPorts.includes(settings.midi_output_port) && (
                  <option value={settings.midi_output_port}>{settings.midi_output_port}</option>
                )}
                {midiPorts.map((port) => (
                  <option key={port} value={port}>
                    {port}
                  </option>
                ))}
              </select>
            </Field>

            <div className="vstack">
              <div className="hstack">
                {mode === "live" ? (
                  <Button size="sm" variant="primary" onClick={onStart}>
                    Use MIDI bridge
                  </Button>
                ) : (
                  <>
                    <Button
                      size="sm"
                      variant={status.running ? "danger" : "primary"}
                      onClick={status.running ? onStop : onStart}
                    >
                      {status.running ? "Stop MIDI" : "Start MIDI"}
                    </Button>
                    <Button size="sm" variant="ghost" onClick={onUseLive}>
                      Use live surface
                    </Button>
                  </>
                )}
              </div>
              <span className="field-hint">
                The live surface and MIDI bridge cannot run at the same time.
              </span>
            </div>
          </div>

          <Toggle
            checked={settings.scale_pads}
            onChange={(value) => onSaveSettings({ ...settings, scale_pads: value })}
            label="Apply Live scale to keyboard pads"
            hint="Press Keyboard on the MK3 to toggle scale pad mode. Drum Racks are excluded."
          />

          <div className="notice">
            Scale notes use the selected MIDI output. Create the OpenMachina loopback in Windows
            MIDI Services and enable its B side as a track input in Live; the live surface uses the
            same pair for keyboard and MPE notes.
          </div>
        </div>
      </Card>

      <Card
        title="MIDI profile"
        subtitle="Maps MK3 controls to a standalone MIDI output"
        actions={
          <>
            {dirty && <span className="unsaved">Unsaved changes</span>}
            <Button
              variant="primary"
              disabled={!dirty}
              onClick={() => {
                onSave(draft);
                setDirty(false);
              }}
            >
              Save profile
            </Button>
          </>
        }
      >
        <div className="grid-2">
          <Field label="Profile name">
            <input
              type="text"
              value={draft.name}
              onChange={(event) => {
                setDraft({ ...draft, name: event.target.value });
                setDirty(true);
              }}
            />
          </Field>
          <Field label="Filter controls" hint={`${controls.length} of ${Object.keys(draft.controls).length} controls`}>
            <input
              type="text"
              placeholder="Search play, k1, pad1…"
              value={filter}
              onChange={(event) => setFilter(event.target.value)}
            />
          </Field>
        </div>
      </Card>

      <Card
        title="Control mappings"
        subtitle="Note, CC, relative encoder, absolute encoder or disabled"
      >
        {controls.length === 0 ? (
          <Empty>No controls match the filter.</Empty>
        ) : (
          <div className="profile-scroll">
            <div className="mapping-grid mapping-head">
              <span>Control</span>
              <span>Type</span>
              <span>Channel</span>
              <span>Note / CC</span>
              <span>Mode</span>
              <span>Max / sensitivity</span>
            </div>
            {controls.map(([control, mapping]) => (
              <div className="profile-row" key={control}>
                <div className="mapping-grid">
                  <span className="profile-control">{control}</span>
                  <select
                    value={mapping.type}
                    onChange={(event) =>
                      updateMapping(control, mappingForType(event.target.value))
                    }
                  >
                    <option value="note">Note</option>
                    <option value="cc">CC</option>
                    <option value="encoder">Encoder</option>
                    <option value="disabled">Disabled</option>
                  </select>

                  {"channel" in mapping ? (
                    <input
                      className="inline-number"
                      type="number"
                      min={1}
                      max={16}
                      value={mapping.channel}
                      onChange={(event) =>
                        updateMapping(control, {
                          ...mapping,
                          channel: Number(event.target.value),
                        })
                      }
                    />
                  ) : (
                    <span className="field-hint">—</span>
                  )}

                  {mapping.type === "note" ? (
                    <input
                      type="number"
                      min={0}
                      max={127}
                      value={mapping.note}
                      onChange={(event) =>
                        updateMapping(control, {
                          ...mapping,
                          note: Number(event.target.value),
                        })
                      }
                    />
                  ) : mapping.type === "cc" || mapping.type === "encoder" ? (
                    <input
                      type="number"
                      min={0}
                      max={127}
                      value={mapping.cc}
                      onChange={(event) =>
                        updateMapping(control, {
                          ...mapping,
                          cc: Number(event.target.value),
                        })
                      }
                    />
                  ) : (
                    <span className="field-hint">—</span>
                  )}

                  {mapping.type === "note" || mapping.type === "cc" ? (
                    <select
                      value={mapping.mode}
                      onChange={(event) =>
                        updateMapping(control, {
                          ...mapping,
                          mode: event.target.value as "momentary" | "toggle",
                        })
                      }
                    >
                      <option value="momentary">Momentary</option>
                      <option value="toggle">Toggle</option>
                    </select>
                  ) : mapping.type === "encoder" ? (
                    <select
                      value={mapping.mode}
                      onChange={(event) =>
                        updateMapping(control, {
                          ...mapping,
                          mode: event.target.value as
                            | "relative_offset"
                            | "relative_signed"
                            | "absolute",
                        })
                      }
                    >
                      <option value="relative_offset">Relative offset</option>
                      <option value="relative_signed">Relative signed</option>
                      <option value="absolute">Absolute</option>
                    </select>
                  ) : (
                    <span className="field-hint">—</span>
                  )}

                  {mapping.type === "encoder" ? (
                    <div className="mapping-detail">
                      <input
                        className="inline-number"
                        type="number"
                        min={1}
                        max={65535}
                        title="Absolute maximum"
                        value={mapping.max}
                        onChange={(event) =>
                          updateMapping(control, {
                            ...mapping,
                            max: Number(event.target.value),
                          })
                        }
                      />
                      <input
                        className="inline-number"
                        type="number"
                        min={1}
                        max={1024}
                        title="Raw counts per MIDI step"
                        value={mapping.sensitivity}
                        onChange={(event) =>
                          updateMapping(control, {
                            ...mapping,
                            sensitivity: Number(event.target.value),
                          })
                        }
                      />
                    </div>
                  ) : (
                    <span className="field-hint">—</span>
                  )}
                </div>
              </div>
            ))}
          </div>
        )}
      </Card>
    </div>
  );
}
