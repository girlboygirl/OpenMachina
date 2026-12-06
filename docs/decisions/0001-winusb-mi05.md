# Decision 0001 — WinUSB on MI_05 only

Status: accepted for the hardware lab, 2026-12-06.

## Context

The display protocol runs over the vendor bulk interface 5 (MI_05, bulk OUT
endpoint `0x04`). On Windows, MI_05 was bound to Native Instruments' `nimc3usb`
driver. `libusb` could open the composite device but could not claim interface 5
(`Operation not supported or unimplemented on this platform`).

The MK3 has separate interfaces:

- MI_00 — audio/control, `nimc3usb`
- MI_04 — HID controls, `HidUsb`
- MI_05 — vendor bulk displays, previously `nimc3usb`
- MI_06 — DFU, `nimc3usb`

## Decision

Bind only MI_05 to WinUSB. Leave MI_00, MI_04 and MI_06 untouched.

The lab driver package is `drivers/mk3-winusb/mk3-winusb.inf`. It is intentionally
scoped to:

```text
USB\VID_17CC&PID_1600&MI_05
```

For the lab machine the package was signed with a generated self-signed code
signing certificate and installed with `pnputil /add-driver ... /install`.
The certificate was imported into the local machine's Trusted Publisher store.
The private key and PFX were deleted after installation; only the public
certificate remains trusted so the installed package can be verified again.
This certificate is a lab convenience, not a distribution mechanism. A shipping
installer must use a properly signed driver package or document an explicit
user-approved driver installation step.

## Result

- MI_05 now reports `Class=USBDevice`, `Service=WINUSB`.
- MI_00 remains on `nimc3usb`; the WDM audio device is still present.
- The MK3 ASIO driver is still registered.
- `mk3-lab display` can open the device, claim interface 5 and send a 261,148-byte
  Legacy16 frame in about 50 ms.
- HID input on MI_04 is unaffected.

## Rollback

The original `nimc3usb` package is exported at:

```text
C:\Users\Administrator\AppData\Local\Temp\opencode\mk3-driver-backup
```

Use Device Manager → Maschine MK3 BD → Update driver → native driver, or
`pnputil /add-driver <backup>\nimc3usb.inf /install` and rescan. See
`docs/windows-baseline.md`.

## Resolution

- The display renders correctly with the Legacy16 packet layout. Both screens
  were visually confirmed with test patterns and the live level dashboard.
- Ableton continued to play through the MK3 ASIO driver after the MI_05 change.
- HID disconnect/reconnect and pad recovery were verified across two unplug and
  replug cycles.
- Full display hotplug recovery and sleep/resume testing are still pending.
