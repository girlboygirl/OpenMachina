# Windows baseline — Maschine MK3

Historical baseline captured before the MI_05 WinUSB change.

## Machine

- Windows 11 Home, build 26200
- Administrator session
- Maschine MK3 serial `BEB34699`

## USB device

`USB\VID_17CC&PID_1600` — USB composite device (`usbccgp`).

| Interface | Windows name | Driver service | Notes |
|---|---|---|---|
| MI_00 | Maschine MK3 | `nimc3usb` | NI audio/control function |
| MI_04 | HID-compliant vendor-defined device | `HidUsb` | Vendor collection `UP:FF01_U:0000` |
| MI_05 | Maschine MK3 BD | `nimc3usb` → `WINUSB` | Vendor bulk interface, display endpoint `0x04`. Changed during the lab; see `docs/decisions/0001-winusb-mi05.md`. |
| MI_06 | Maschine MK3 DFU | `nimc3usb` | Firmware update, leave untouched |

The HID collection path is:

```text
\\?\HID#VID_17CC&PID_1600&MI_04#8&71dc523&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}
```

HID report descriptor: 704 bytes. Key report lengths:

- Input `0x01`: 41-byte payload, 42 bytes including report id.
- Input `0x02`: 63-byte payload, 64 bytes including report id.
- Output `0x80`: 62-byte payload, 63 bytes including report id.
- Output `0x81`: 41-byte payload, 42 bytes including report id.

The descriptor confirms ten button bytes (80 bits), eight 16-bit macro encoder values,
three 16-bit values used for touch-strip data, one 16-bit value, and three 16-bit
analog knob values.

## ASIO

- Registry name: `Maschine MK3`
- CLSID: `{52E99221-537C-44CE-BC97-788CFFCA566E}`
- 64-bit DLL: `c:\program files\native instruments\maschine mk3 driver\asio\nimc3asio64.dll`
- 32-bit DLL: `c:\program files\native instruments\maschine mk3 driver\asio\nimc3asio32.dll`
- File version: `5.0.1 (R61)`

## Audio endpoints

- Output: `Main (Maschine MK3 WDM Audio)`
- Output: `Headphone (Maschine MK3 WDM Audio)`
- Input: `Input (Maschine MK3 WDM Audio)`

## Driver package

- Published INF: `oem38.inf`
- Original INF: `nimc3usb.inf`
- Driver version: `08/08/2017 5.0.1.61`
- Driver store: `C:\Windows\System32\DriverStore\FileRepository\nimc3usb.inf_amd64_fb3c4d145a2a17bd`
- Exported backup: `C:\Users\Administrator\AppData\Local\Temp\opencode\mk3-driver-backup`

The export contains `nimc3usb.inf`, `nimc3usb.sys`, `nimc3usb.cat` and
`WdfCoInstaller01011.dll`.

## Restore point

`Checkpoint-Computer` reported that a restore point already exists from the last
24 hours, so no new point was created. Do not clear that existing point before the
MI_05 experiment.

## Rollback procedure

If MI_05 is moved to WinUSB and the device or audio stops working:

1. Open Device Manager, find **Maschine MK3 BD** (or the WinUSB device on MI_05).
2. Choose **Update driver → Browse my computer → Let me pick from a list**.
3. Select the Native Instruments `Maschine MK3` driver, or use **Roll Back Driver**
   if available.
4. If the node is missing, run `pnputil /add-driver <backup>\nimc3usb.inf /install`
   from an elevated prompt and rescan devices.
5. Recheck that MI_00, MI_05 and MI_06 are bound to `nimc3usb` and MI_04 to `HidUsb`.

Do not replace the driver on MI_04; it must remain on the Microsoft HID driver.
