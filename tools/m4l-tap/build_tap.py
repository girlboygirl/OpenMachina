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
    /mk3/audio/specL0..11 <float>  twelve log-spaced left RMS bands (60 Hz-10 kHz)
    /mk3/audio/specR0..11 <float>  twelve log-spaced right RMS bands (60 Hz-10 kHz)
"""

from __future__ import annotations

import argparse
from pathlib import Path

from py2max import Patcher


def build(output: Path) -> None:
    p = Patcher(str(output), device_type="audio_effect")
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

    spectrum_bands = [
        60.0,
        95.5,
        152.1,
        242.2,
        385.6,
        613.9,
        977.4,
        1556.2,
        2477.7,
        3944.8,
        6280.8,
        10000.0,
    ]
    spectrum_clock = p.add_textbox("metro 33")
    for channel, suffix in enumerate(("L", "R")):
        for band, frequency in enumerate(spectrum_bands):
            svf = p.add_textbox(f"svf~ {frequency:.1f} 0.5")
            p.add_line(plugin, svf, outlet=channel, inlet=0)
            average = p.add_textbox("average~ 1024 rms")
            p.add_line(svf, average, outlet=2, inlet=0)
            snapshot = p.add_textbox("snapshot~")
            p.add_line(average, snapshot, outlet=0, inlet=0)
            p.add_line(spectrum_clock, snapshot, outlet=0, inlet=0)
            prepend = p.add_textbox(f"prepend /mk3/audio/spec{suffix}{band}")
            p.add_line(snapshot, prepend, outlet=0, inlet=0)
            p.add_line(prepend, udpsend, outlet=0, inlet=0)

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
    print(f"wrote {output}")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "output",
        nargs="?",
        type=Path,
        default=Path(__file__).with_name("OpenMachina Tap.amxd"),
    )
    args = parser.parse_args()
    build(args.output)


if __name__ == "__main__":
    main()
