import type { HardwareInfo } from "../types";
import { Badge, Button, Card, Empty, SectionTitle } from "../components";

export function Hardware({
  hardware,
  midiPorts,
  onRefresh,
  onLedTest,
  onDisplayTest,
}: {
  hardware: HardwareInfo;
  midiPorts: string[];
  onRefresh: () => void;
  onLedTest: (mode: "all" | "off") => void;
  onDisplayTest: (pattern: "amber" | "white" | "off") => void;
}) {
  return (
    <div className="page-grid">
      <div className="grid-2">
        <Card
          title="Maschine MK3 interfaces"
          subtitle="Direct USB inventory and driver state"
          actions={
            <Button size="sm" onClick={onRefresh}>
              Refresh
            </Button>
          }
        >
          {hardware.error && <div className="error-box">{hardware.error}</div>}
          {hardware.hid.length === 0 ? (
            <Empty>No MK3 vendor HID collection found.</Empty>
          ) : (
            <div className="vstack">
              {hardware.hid.map((device) => (
                <div className="list-row" key={device.path}>
                  <div className="list-main">
                    <span className="list-title">{device.product ?? "Maschine MK3"}</span>
                    <span className="list-sub">
                      {device.manufacturer ?? "Native Instruments"} · interface {device.interface}
                    </span>
                    <span className="list-sub">
                      usage page 0x{device.usage_page.toString(16)} / usage 0x
                      {device.usage.toString(16)}
                      {device.serial ? ` · serial ${device.serial}` : ""}
                    </span>
                    <span className="path">{device.path}</span>
                  </div>
                  <Badge tone="good">HID ready</Badge>
                </div>
              ))}
            </div>
          )}

          <div style={{ marginTop: 18 }}>
            <SectionTitle title="Display interface" detail="MI_05 / bulk OUT 0x04" />
            <div className="list-row">
              <div className="list-main">
                <span className="list-title">WinUSB display transport</span>
                <span className="list-sub">
                  {hardware.display_present
                    ? "MK3 found on the USB tree"
                    : "MK3 not found on the USB tree"}
                </span>
              </div>
              <Badge tone={hardware.display_present ? "good" : "warn"}>
                {hardware.display_present ? "present" : "unavailable"}
              </Badge>
            </div>
          </div>
        </Card>

        <Card title="Hardware tests" subtitle="Exercise the control surface safely">
          <div className="vstack">
            <SectionTitle title="LED and pad test" detail="report 0x80 / 0x81" />
            <div className="hstack">
              <Button variant="primary" onClick={() => onLedTest("all")}>
                Light all LEDs
              </Button>
              <Button onClick={() => onLedTest("off")}>Turn all off</Button>
            </div>
            <p className="field-hint">
              The test writes all button and pad slots. The live surface will restore its own LED
              state when it runs again.
            </p>
            <SectionTitle title="Display test" detail="Legacy16 frames" />
            <div className="hstack">
              <Button variant="primary" onClick={() => onDisplayTest("amber")}>
                Amber
              </Button>
              <Button onClick={() => onDisplayTest("white")}>White</Button>
              <Button onClick={() => onDisplayTest("off")}>Clear</Button>
            </div>
            <p className="field-hint">
              If the display command fails, verify that MI_05 is bound to WinUSB and MI_04 remains
              on the Microsoft HID driver.
            </p>
          </div>
        </Card>
      </div>

      <Card title="MIDI outputs" subtitle="Used by the standalone MIDI mapping bridge">
        {midiPorts.length === 0 ? (
          <Empty>No MIDI output ports found.</Empty>
        ) : (
          <div className="vstack">
            {midiPorts.map((port) => (
              <div className="list-row" key={port}>
                <span className="list-title">{port}</span>
                <span className="list-sub">output</span>
              </div>
            ))}
          </div>
        )}
      </Card>

      <Card title="Driver notes" subtitle="Windows-specific constraints">
        <dl className="kv">
          <dt>Interface 4</dt>
          <dd>HID controls and LEDs. Keep on the Microsoft HID driver.</dd>
          <dt>Interface 5</dt>
          <dd>Displays. Requires WinUSB (MI_05 only).</dd>
          <dt>Interface 0 / 6</dt>
          <dd>Audio/control and DFU. Leave on the Native Instruments driver.</dd>
          <dt>Rollback</dt>
          <dd>
            The original driver package export and Device Manager steps are documented in
            `docs/windows-baseline.md`.
          </dd>
        </dl>
      </Card>
    </div>
  );
}
