"""Build the OpenMachina Max for Live master tap.

The device receives Live's master audio through `plugin~`, passes it through
unchanged to `plugout~`, and sends peak/RMS values to the Rust application over
OSC/UDP.

Output messages (30 Hz):
    /mk3/audio/peakL <float>
    /mk3/audio/peakR <float>
    /mk3/audio/rmsL  <float>
    /mk3/audio/rmsR  <float>
    /mk3/audio/lufsM <float>     momentary LUFS (400 ms)
    /mk3/audio/lufsS <float>     short-term LUFS (3 s)
    /mk3/audio/lufsI <float>     integrated LUFS
    /mk3/audio/lra   <float>     loudness range in LU
    /mk3/audio/peakDb <float>    sample peak in dBFS
    /mk3/audio/truePeakDb <float> true peak in dBTP
    /mk3/audio/specL0..N-1 <float> log-spaced left RMS bands (60 Hz-10 kHz)
    /mk3/audio/specR0..N-1 <float> log-spaced right RMS bands (60 Hz-10 kHz)

Incoming control message on UDP 57133:
    /mk3/tap/bands <int>         even band count, 12..256

The spectrum analyser is a fixed `poly~` voice bank. Changing the band count
unmutes the first N voices and mutes the rest, so unused voices stop processing
and the tap's CPU cost follows the selected count. The voice patcher is written
next to the device as `OpenMachinaTapVoice.maxpat` and must be installed with
it.
"""

from __future__ import annotations

import argparse
import json
import os
from pathlib import Path

from py2max import Patcher

MIN_BANDS = 12
MAX_BANDS = 256
LOW_HZ = 60.0
HIGH_HZ = 10000.0
TAP_CONTROL_PORT = 57133
VOICE_NAME = "OpenMachinaTapVoice"


def normalize_bands(bands: int) -> int:
    bands = max(MIN_BANDS, min(MAX_BANDS, bands)) & ~1
    return max(MIN_BANDS, bands)


def app_settings_bands() -> int:
    """Default to the app setting so a rebuilt tap matches the listener."""
    appdata = os.environ.get("APPDATA")
    if not appdata:
        return MIN_BANDS
    try:
        text = (Path(appdata) / "OpenMachina" / "settings.json").read_text(
            encoding="utf-8"
        )
        return int(json.loads(text).get("spectrum_bands", MIN_BANDS))
    except (OSError, ValueError, TypeError, json.JSONDecodeError):
        return MIN_BANDS


def build_voice(output: Path, bands: int) -> None:
    """One poly~ voice: a band-pass filter at the frequency for its voice index.

    The bank always has the maximum number of voices. A voice past the selected
    count mutes itself, which stops its DSP without reallocating the bank.
    """
    p = Patcher(str(output), validate_connections=False)

    audio_in = p.add_textbox("in~ 1")
    bands_in = p.add_textbox("in 2")

    # On a band-count change, store N first, then bang the stored voice index
    # and compute the log-spaced frequency. The index is stored once from
    # thispoly~ so muting the voice cannot feed back into the mute logic.
    bands_trigger = p.add_textbox("t b f")
    p.add_line(bands_in, bands_trigger, outlet=0, inlet=0)
    thispoly = p.add_textbox("thispoly~")
    frequency = p.add_textbox(
        f"expr {LOW_HZ} * pow({HIGH_HZ / LOW_HZ}, $f1 / max(1.0, $f2 - 1.0))"
    )
    p.add_line(bands_trigger, frequency, outlet=1, inlet=1)

    svf = p.add_textbox(f"svf~ {LOW_HZ} 0.5")
    p.add_line(audio_in, svf, outlet=0, inlet=0)
    p.add_line(frequency, svf, outlet=0, inlet=1)
    # Keep the voice in the DSP graph so Max does not optimize it away. The
    # parent multiplies this signal by 0 before summing into plugout~.
    band_out = p.add_textbox("out~ 1")
    p.add_line(svf, band_out, outlet=2, inlet=0)

    average = p.add_textbox("average~ 1024 rms")
    p.add_line(svf, average, outlet=2, inlet=0)
    snapshot = p.add_textbox("snapshot~ 33")
    p.add_line(average, snapshot, outlet=0, inlet=0)

    # Active when voice index < band count. Mute the voice's DSP and close the
    # output gate for unused voices.
    active = p.add_textbox("<")
    p.add_line(bands_trigger, active, outlet=1, inlet=1)
    inverted = p.add_textbox("!- 1")
    mute = p.add_textbox("prepend mute")
    p.add_line(active, inverted, outlet=0, inlet=0)
    p.add_line(inverted, mute, outlet=0, inlet=0)
    p.add_line(mute, thispoly, outlet=0, inlet=0)

    gate = p.add_textbox("gate")
    p.add_line(snapshot, gate, outlet=0, inlet=1)
    p.add_line(active, gate, outlet=0, inlet=0)

    # Send "index value" to the parent so it can build the OSC address.
    snapshot_trigger = p.add_textbox("t b f")
    index_out = p.add_textbox("i")
    index_active = p.add_textbox("i")
    set_index = p.add_textbox("prepend set")
    pack = p.add_textbox("pack i f")
    p.add_line(gate, snapshot_trigger, outlet=0, inlet=0)
    p.add_line(snapshot_trigger, pack, outlet=1, inlet=1)
    p.add_line(snapshot_trigger, index_out, outlet=0, inlet=0)
    p.add_line(index_out, pack, outlet=0, inlet=0)
    p.add_line(bands_trigger, index_active, outlet=0, inlet=0)
    p.add_line(index_active, frequency, outlet=0, inlet=0)
    p.add_line(index_active, active, outlet=0, inlet=0)
    band_event = p.add_textbox("out 1")
    p.add_line(pack, band_event, outlet=0, inlet=0)

    # Set the stored indices before sending the build-time band count.
    loadbang = p.add_textbox("loadbang")
    load_trigger = p.add_textbox("t b b")
    default_bands = p.add_message(str(bands))
    p.add_line(loadbang, load_trigger, outlet=0, inlet=0)
    p.add_line(load_trigger, thispoly, outlet=1, inlet=0)
    zero_based = p.add_textbox("- 1")
    p.add_line(thispoly, zero_based, outlet=0, inlet=0)
    p.add_line(zero_based, set_index, outlet=0, inlet=0)
    p.add_line(set_index, index_out, outlet=0, inlet=0)
    p.add_line(set_index, index_active, outlet=0, inlet=0)
    p.add_line(load_trigger, default_bands, outlet=0, inlet=0)
    p.add_line(default_bands, bands_trigger, outlet=0, inlet=0)

    p.save()


def build(output: Path, bands: int) -> None:
    bands = normalize_bands(bands)
    voice = output.with_name(f"{VOICE_NAME}.maxpat")
    build_voice(voice, bands)

    # poly~ ports are not in py2max's static metadata.
    p = Patcher(str(output), device_type="audio_effect", validate_connections=False)
    p.enable_presentation(devicewidth=140)

    # M4L audio infrastructure.
    plugin = p.add_textbox("plugin~")
    plugout = p.add_textbox("plugout~")
    p.add_line(plugin, plugout, outlet=0, inlet=0)
    p.add_line(plugin, plugout, outlet=1, inlet=1)

    udpsend = p.add_textbox("udpsend 127.0.0.1 57130")

    # EBU R128 loudness and true-peak analysis. `loudness~ 2` measures the
    # stereo master pair and reports at roughly 30 Hz.
    loudness = p.add_textbox("loudness~ 2 @interval 33")
    p.add_line(plugin, loudness, outlet=0, inlet=0)
    p.add_line(plugin, loudness, outlet=1, inlet=1)
    for index, address in enumerate((
        "/mk3/audio/lufsM",
        "/mk3/audio/lufsS",
        "/mk3/audio/lufsI",
        "/mk3/audio/lra",
        "/mk3/audio/peakDb",
        "/mk3/audio/truePeakDb",
    )):
        prepend = p.add_textbox(f"prepend {address}")
        p.add_line(loudness, prepend, outlet=index, inlet=0)
        p.add_line(prepend, udpsend, outlet=0, inlet=0)

    # One voice bank per channel. The bank always has the maximum number of
    # voices; each voice mutes itself beyond the selected band count. The
    # bank's signal outlet is only there to keep the voices in the DSP graph.
    banks = []
    for channel, suffix in enumerate(("L", "R")):
        bank = p.add_textbox(
            f"poly~ {VOICE_NAME} {MAX_BANDS}",
            numinlets=2,
            numoutlets=3,
            outlettype=["signal", "", ""],
        )
        p.add_line(plugin, bank, outlet=channel, inlet=0)
        banks.append(bank)

        silence = p.add_textbox("*~ 0")
        p.add_line(bank, silence, outlet=0, inlet=0)
        p.add_line(silence, plugout, outlet=0, inlet=channel)

        unpack = p.add_textbox("unpack i f")
        p.add_line(bank, unpack, outlet=1, inlet=0)
        address = p.add_textbox(f"sprintf /mk3/audio/spec{suffix}%d")
        p.add_line(unpack, address, outlet=0, inlet=0)
        pack = p.add_textbox("pack s f")
        p.add_line(unpack, pack, outlet=1, inlet=1)
        p.add_line(address, pack, outlet=0, inlet=0)
        p.add_line(pack, udpsend, outlet=0, inlet=0)

    # Band count control. `target 0` broadcasts N, then N reaches `in 2`.
    # Sending N repeatedly is harmless and lets a voice that initialized late
    # pick up the current count.
    control = p.add_textbox(f"udpreceive {TAP_CONTROL_PORT} @defer 1")
    route = p.add_textbox("route /mk3/tap/bands")
    p.add_line(control, route, outlet=0, inlet=0)
    normalized = p.add_textbox(
        f"expr max({MIN_BANDS}, min({MAX_BANDS}, int($f1 / 2.0) * 2))"
    )
    p.add_line(route, normalized, outlet=0, inlet=0)

    split = p.add_textbox("t i i")
    p.add_line(normalized, split, outlet=0, inlet=0)
    for channel, bank in enumerate(banks):
        sequence = p.add_textbox("t i i")
        p.add_line(split, sequence, outlet=channel, inlet=0)

        target = p.add_message("target 0")
        p.add_line(sequence, target, outlet=1, inlet=0)
        p.add_line(target, bank, outlet=0, inlet=1)

        p.add_line(sequence, bank, outlet=0, inlet=1)

    for channel, suffix in enumerate(("L", "R")):
        peak = p.add_textbox("peakamp~ 33")
        p.add_line(plugin, peak, outlet=channel, inlet=0)
        peak_prepend = p.add_textbox(f"prepend /mk3/audio/peak{suffix}")
        p.add_line(peak, peak_prepend, outlet=0, inlet=0)
        p.add_line(peak_prepend, udpsend, outlet=0, inlet=0)

        average = p.add_textbox("average~ 480 rms")
        p.add_line(plugin, average, outlet=channel, inlet=0)
        snapshot = p.add_textbox("snapshot~ 33")
        p.add_line(average, snapshot, outlet=0, inlet=0)
        rms_prepend = p.add_textbox(f"prepend /mk3/audio/rms{suffix}")
        p.add_line(snapshot, rms_prepend, outlet=0, inlet=0)
        p.add_line(rms_prepend, udpsend, outlet=0, inlet=0)

    label = p.add_textbox("comment OpenMachina audio tap", maxclass="comment")
    if hasattr(label, "add_to_presentation"):
        label.add_to_presentation([10, 10, 120, 20])

    p.save()
    print(f"wrote {output} ({bands} bands) and {voice}")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "output",
        nargs="?",
        type=Path,
        default=Path(__file__).with_name("OpenMachina Tap.amxd"),
    )
    parser.add_argument(
        "--bands",
        type=int,
        default=None,
        help=f"even band count {MIN_BANDS}..{MAX_BANDS} (default: app setting, else {MIN_BANDS})",
    )
    args = parser.parse_args()
    bands = args.bands if args.bands is not None else app_settings_bands()
    build(args.output, bands)


if __name__ == "__main__":
    main()
