"""Record a WASAPI loopback device and report signal levels.

This is a feasibility probe: it asks whether Windows can capture the Maschine
MK3 render endpoint while Ableton Live owns the MK3 ASIO driver.

Usage:
    python loopback_probe.py --seconds 5
    python loopback_probe.py --device-index 31 --seconds 10
    python loopback_probe.py --list
"""

from __future__ import annotations

import argparse
import array
import math
import sys
import time

import pyaudiowpatch as pyaudio


def find_mk3_loopback(pa: pyaudio.PyAudio, name_fragment: str) -> dict | None:
    candidates = []
    for info in pa.get_loopback_device_info_generator():
        name = str(info.get("name", ""))
        if name_fragment.lower() in name.lower():
            candidates.append(info)
    # Prefer the "Main" endpoint, then the highest sample-rate device.
    candidates.sort(
        key=lambda info: (
            "main" not in str(info.get("name", "")).lower(),
            -float(info.get("defaultSampleRate", 0)),
        )
    )
    return candidates[0] if candidates else None


def list_devices(pa: pyaudio.PyAudio) -> None:
    for index, info in enumerate(pa.get_device_info_generator()):
        print(
            f"{index:>3}  in={info.get('maxInputChannels')} "
            f"out={info.get('maxOutputChannels')} "
            f"rate={info.get('defaultSampleRate')} "
            f"loop={bool(info.get('isLoopbackDevice'))} "
            f"{info.get('name')}"
        )


def record(pa: pyaudio.PyAudio, device: dict, seconds: float) -> None:
    rate = int(device["defaultSampleRate"])
    channels = int(device["maxInputChannels"]) or 2
    chunk = 1024
    print(
        f"Recording '{device['name']}' index={device['index']} "
        f"rate={rate} channels={channels} for {seconds:.1f}s"
    )
    print("Play audio in Ableton now. Ctrl+C to stop early.")

    stream = pa.open(
        format=pyaudio.paInt16,
        channels=channels,
        rate=rate,
        input=True,
        input_device_index=int(device["index"]),
        frames_per_buffer=chunk,
    )

    peaks = [0] * channels
    sums = [0.0] * channels
    count = 0
    frames = 0
    started = time.time()
    try:
        while time.time() - started < seconds:
            data = stream.read(chunk, exception_on_overflow=False)
            samples = array.array("h")
            samples.frombytes(data)
            if sys.byteorder == "big":
                samples.byteswap()
            frames += len(samples) // channels
            count += 1
            for frame_index in range(0, len(samples), channels):
                for channel in range(channels):
                    value = samples[frame_index + channel]
                    magnitude = abs(value)
                    if magnitude > peaks[channel]:
                        peaks[channel] = magnitude
                    sums[channel] += value * value
    finally:
        stream.stop_stream()
        stream.close()

    elapsed = max(time.time() - started, 1e-9)
    rms = [math.sqrt(total / max(frames, 1)) for total in sums]
    dbfs = [
        20.0 * math.log10(value / 32768.0) if value > 0 else -math.inf
        for value in rms
    ]
    print(f"Read {frames} frames in {elapsed:.2f}s ({count} chunks)")
    for channel in range(channels):
        print(
            f"  ch{channel}: peak={peaks[channel]:5d} ({peaks[channel] / 32768.0:.4f} FS) "
            f"rms={rms[channel]:8.1f} ({dbfs[channel]:7.2f} dBFS)"
        )
    if all(peak < 32 for peak in peaks):
        print("RESULT: silence / no usable signal")
    else:
        print("RESULT: signal present")


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--seconds", type=float, default=5.0)
    parser.add_argument("--device-index", type=int)
    parser.add_argument("--match", default="Maschine MK3")
    parser.add_argument("--list", action="store_true")
    args = parser.parse_args()

    pa = pyaudio.PyAudio()
    try:
        if args.list:
            list_devices(pa)
            return 0

        if args.device_index is not None:
            device = pa.get_device_info_by_index(args.device_index)
        else:
            device = find_mk3_loopback(pa, args.match)
            if device is None:
                print(f"No loopback device matching {args.match!r}", file=sys.stderr)
                list_devices(pa)
                return 2

        record(pa, device, args.seconds)
        return 0
    except OSError as error:
        print(f"WASAPI open/read failed: {error}", file=sys.stderr)
        return 3
    finally:
        pa.terminate()


if __name__ == "__main__":
    raise SystemExit(main())
