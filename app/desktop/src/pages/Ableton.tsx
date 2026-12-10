import { useEffect, useMemo, useState } from "react";
import type { AbletonCommand, AbletonSnapshot } from "../types";
import { Button, Card, Empty, Meter, SectionTitle, StateText } from "../components";
import { volumeLabel, volumeReadout } from "../volume";

export function Ableton({
  ableton,
  busy,
  onCommand,
  onRefresh,
}: {
  ableton: AbletonSnapshot | null;
  busy: boolean;
  onCommand: (command: AbletonCommand) => void;
  onRefresh: () => void;
}) {
  const state = ableton?.state ?? null;
  const [tempo, setTempo] = useState(state?.tempo ?? 120);
  const [selectedDevice, setSelectedDevice] = useState(0);

  useEffect(() => {
    if (state) setTempo(state.tempo);
  }, [state?.tempo]);

  useEffect(() => {
    if (!state || state.devices.length === 0) {
      setSelectedDevice(0);
    } else if (selectedDevice >= state.devices.length) {
      setSelectedDevice(state.devices.length - 1);
    }
  }, [state?.devices.length, selectedDevice]);

  const selected = state?.tracks[state.selected_track] ?? null;
  const device = state?.devices[selectedDevice] ?? null;
  const nonDeviceParameters = useMemo(
    () =>
      device?.parameters
        .map((parameter, index) => ({ parameter, index }))
        .filter(({ parameter }) => parameter.name !== "Device On") ?? [],
    [device],
  );
  const deviceOn = device?.parameters.find((parameter) => parameter.name === "Device On");

  if (!ableton) {
    return <Empty>Loading Ableton bridge…</Empty>;
  }

  return (
    <div className="page-grid">
      <Card
        title="Ableton Remote Script"
        subtitle="Live control and session state"
        actions={
          <>
            <StateText tone={ableton.connected ? "good" : "bad"}>
              {ableton.connected ? "Connected" : "Offline"}
            </StateText>
            <Button size="sm" onClick={onRefresh}>
              Refresh
            </Button>
          </>
        }
      >
        {ableton.error && <div className="error-box">{ableton.error}</div>}
        {!state ? (
          <Empty>
            Select OpenMachina as a Control Surface in Live's Link/Tempo/MIDI preferences.
          </Empty>
        ) : (
          <div className="vstack">
            <div className="hstack">
              <Button
                variant="primary"
                onClick={() => onCommand({ type: "play" })}
                disabled={busy || state.playing}
                title="Play (Space)"
              >
                Play
              </Button>
              <Button
                onClick={() => onCommand({ type: "stop" })}
                disabled={busy || !state.playing}
                title="Stop (Space)"
              >
                Stop
              </Button>
              <Button
                variant={state.recording ? "danger" : "secondary"}
                disabled={busy}
                onClick={() => onCommand({ type: "record", enabled: !state.recording })}
              >
                {state.recording ? "Stop recording" : "Record"}
              </Button>
              <div className="transport-readout">
                <StateText
                  tone={state.playing ? "good" : "neutral"}
                  icon={state.playing ? "play" : "minus"}
                >
                  {state.playing ? "Playing" : "Stopped"}
                </StateText>
                {state.recording && (
                  <StateText tone="bad" icon="record">
                    Recording
                  </StateText>
                )}
                <span>{state.tempo.toFixed(2)} BPM</span>
              </div>
              <Button
                size="sm"
                variant="ghost"
                onClick={() => onCommand({ type: "launch_scene", scene: 0 })}
              >
                Scene 1
              </Button>
            </div>
            <div className="hstack">
              <label className="field" style={{ maxWidth: 180 }}>
                <span className="field-label">Tempo</span>
                <input
                  type="number"
                  min={20}
                  max={999}
                  step={0.01}
                  value={tempo}
                  onChange={(event) => setTempo(Number(event.target.value))}
                  onBlur={() => onCommand({ type: "set_tempo", bpm: tempo })}
                />
              </label>
              <div className="field-hint">
                Changes are applied when the field loses focus.
              </div>
            </div>
          </div>
        )}
      </Card>

      {state && (
        <div className="grid-2">
          <Card title="Tracks" subtitle="Select a track, then adjust volume and pan">
            <div className="scroll-list">
              {state.tracks.map((track, index) => {
                const active = index === state.selected_track;
                return (
                  <div className={`list-row ${active ? "active" : ""}`} key={index}>
                    <button
                      className="list-main"
                      onClick={() => onCommand({ type: "select_track", index })}
                      aria-label={`Select ${track.name}`}
                    >
                      <span className="list-title">{track.name}</span>
                      <span className="list-sub">
                        vol{" "}
                        <span className="volume-readout">{volumeReadout(track.volume)}</span> · pan{" "}
                        {track.pan.toFixed(2)}
                        {track.mute ? " · muted" : ""}
                        {track.solo ? " · solo" : ""}
                      </span>
                    </button>
                    <div className="hstack">
                      <button
                        className={`icon-button ${track.mute ? "danger" : ""}`}
                        onClick={() =>
                          onCommand({ type: "set_mute", value: !track.mute })
                        }
                        title="Toggle mute"
                      >
                        M
                      </button>
                      <button
                        className={`icon-button ${track.solo ? "accent" : ""}`}
                        onClick={() =>
                          onCommand({ type: "set_solo", value: !track.solo })
                        }
                        title="Toggle solo"
                      >
                        S
                      </button>
                    </div>
                  </div>
                );
              })}
            </div>
          </Card>

          <div className="vstack">
            <Card title="Selected channel" subtitle={selected?.name ?? "No track selected"}>
              {selected ? (
                <div className="vstack">
                  <label className="field">
                    <span className="field-label">Volume</span>
                    <input
                      type="range"
                      min={0}
                      max={1}
                      step={0.001}
                      value={selected.volume}
                      onChange={(event) =>
                        onCommand({ type: "set_volume", value: Number(event.target.value) })
                      }
                    />
                    <span className="field-hint">
                      {Math.round(selected.volume * 100)}% · {volumeLabel(selected.volume)}
                    </span>
                  </label>
                  <label className="field">
                    <span className="field-label">Pan</span>
                    <input
                      type="range"
                      min={-1}
                      max={1}
                      step={0.002}
                      value={selected.pan}
                      onChange={(event) =>
                        onCommand({ type: "set_pan", value: Number(event.target.value) })
                      }
                    />
                    <span className="field-hint">{selected.pan.toFixed(3)}</span>
                  </label>
                  <div className="hstack">
                    {selected.sends.map((value, index) => (
                      <div key={index} style={{ minWidth: 90, flex: 1 }}>
                        <Meter
                          label={`Send ${String.fromCharCode(65 + index)}`}
                          value={value}
                          valueLabel={`${Math.round(value * 100)}%`}
                          tone="accent"
                        />
                      </div>
                    ))}
                  </div>
                  <SectionTitle title="Clips" detail="click to launch" />
                  <div className="clip-grid">
                    {selected.clips.map((clip, index) => (
                      <button
                        key={index}
                        className={`clip ${clip.has_clip ? "has" : ""} ${
                          clip.is_playing ? "playing" : ""
                        } ${clip.is_recording ? "recording" : ""}`}
                        onClick={() =>
                          onCommand({
                            type: "launch_clip",
                            track: state.selected_track,
                            slot: index,
                          })
                        }
                        title={`Launch slot ${index + 1}`}
                      />
                    ))}
                  </div>
                </div>
              ) : (
                <Empty>Select a track in Live.</Empty>
              )}
            </Card>

            <Card
              title="Device"
              subtitle={device?.name ?? "No device on the selected track"}
              actions={
                deviceOn && (
                  <Button
                    size="sm"
                    variant="secondary"
                    onClick={() =>
                      onCommand({
                        type: "set_device_on",
                        device: selectedDevice,
                        enabled: deviceOn.value < 0.5,
                      })
                    }
                  >
                    {deviceOn.value >= 0.5 ? "Device on" : "Device off"}
                  </Button>
                )
              }
            >
              {state.devices.length === 0 ? (
                <Empty>No devices.</Empty>
              ) : (
                <div className="vstack">
                  <div className="pill-row">
                    {state.devices.map((item, index) => (
                      <Button
                        key={`${item.name}-${index}`}
                        size="sm"
                        variant={index === selectedDevice ? "primary" : "ghost"}
                        onClick={() => setSelectedDevice(index)}
                      >
                        {index + 1}. {item.name}
                      </Button>
                    ))}
                  </div>
                  {nonDeviceParameters.length === 0 ? (
                    <Empty>No exposed parameters.</Empty>
                  ) : (
                    <div className="vstack">
                      {nonDeviceParameters.slice(0, 10).map(({ parameter, index }) => {
                        const normalized =
                          parameter.max > parameter.min
                            ? (parameter.value - parameter.min) /
                              (parameter.max - parameter.min)
                            : 0;
                        return (
                          <label className="field" key={`${parameter.name}-${index}`}>
                            <span className="field-label">{parameter.name}</span>
                            <input
                              type="range"
                              min={0}
                              max={1}
                              step={0.001}
                              value={Math.min(1, Math.max(0, normalized))}
                              onChange={(event) =>
                                onCommand({
                                  type: "set_device_parameter",
                                  device: selectedDevice,
                                  parameter: index,
                                  value: Number(event.target.value),
                                })
                              }
                            />
                          </label>
                        );
                      })}
                    </div>
                  )}
                </div>
              )}
            </Card>
          </div>
        </div>
      )}

    </div>
  );
}
