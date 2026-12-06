"""Send a steady series of small absolute volume changes to Ableton and read
back the actual selected-track volume from the Remote Script state feed.

Usage:
    python volume_ramp.py --track 4 --step 0.007 --count 40 --delay-ms 50
"""

from __future__ import annotations

import argparse
import json
import queue
import threading
import time

from pythonosc.dispatcher import Dispatcher
from pythonosc.osc_server import BlockingOSCUDPServer
from pythonosc.udp_client import SimpleUDPClient

CONTROL_PORT = 57131
FEEDBACK_PORT = 57132


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--track", type=int, default=4)
    parser.add_argument("--step", type=float, default=0.007)
    parser.add_argument("--count", type=int, default=40)
    parser.add_argument("--delay-ms", type=float, default=50.0)
    parser.add_argument(
        "--relative",
        action="store_true",
        help="send /live/track/volume/relative instead of absolute targets",
    )
    args = parser.parse_args()

    states: queue.Queue = queue.Queue()

    def handler(address: str, *values: object) -> None:
        if address == "/live/state" and values:
            try:
                states.put(json.loads(values[0]))
            except (TypeError, json.JSONDecodeError):
                pass

    dispatcher = Dispatcher()
    dispatcher.set_default_handler(handler)
    server = BlockingOSCUDPServer(("127.0.0.1", FEEDBACK_PORT), dispatcher)
    server.timeout = 0.2
    threading.Thread(target=server.serve_forever, daemon=True).start()

    client = SimpleUDPClient("127.0.0.1", CONTROL_PORT)
    client.send_message("/live/track/select", [args.track])
    time.sleep(0.5)

    latest = None
    while True:
        try:
            latest = states.get_nowait()
        except queue.Empty:
            break
    if latest is None:
        latest = states.get(timeout=3.0)

    tracks = latest.get("tracks", [])
    if args.track >= len(tracks):
        print(f"Track {args.track} not found; only {len(tracks)} tracks")
        return 2

    initial = float(tracks[args.track]["volume"])
    target = initial
    print(f"track={args.track} name={tracks[args.track]['name']!r} initial={initial:.6f}")
    print("step target actual")
    for index in range(args.count):
        target = min(1.0, target + args.step)
        if args.relative:
            client.send_message("/live/track/volume/relative", [float(args.step)])
        else:
            client.send_message("/live/track/volume", [float(target)])
        time.sleep(args.delay_ms / 1000.0)
        if index % 5 == 4:
            while True:
                try:
                    latest = states.get_nowait()
                except queue.Empty:
                    break
            actual = float(latest["tracks"][args.track]["volume"])
            print(f"{index + 1:03d} {target:.6f} {actual:.6f}")

    time.sleep(0.8)
    while True:
        try:
            latest = states.get_nowait()
        except queue.Empty:
            break
    actual = float(latest["tracks"][args.track]["volume"])
    print(f"final target={target:.6f} actual={actual:.6f}")
    server.shutdown()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
