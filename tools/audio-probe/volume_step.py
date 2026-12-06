"""Measure the step response of a relative Ableton volume command."""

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
    parser.add_argument("--track", type=int, default=3)
    parser.add_argument("--step", type=float, default=0.05)
    parser.add_argument("--seconds", type=float, default=1.2)
    args = parser.parse_args()

    states: queue.Queue = queue.Queue()

    def handler(address: str, *values: object) -> None:
        if address == "/live/state" and values:
            try:
                states.put((time.monotonic(), json.loads(values[0])))
            except (TypeError, json.JSONDecodeError):
                pass

    dispatcher = Dispatcher()
    dispatcher.set_default_handler(handler)
    server = BlockingOSCUDPServer(("127.0.0.1", FEEDBACK_PORT), dispatcher)
    server.timeout = 0.1
    threading.Thread(target=server.serve_forever, daemon=True).start()

    client = SimpleUDPClient("127.0.0.1", CONTROL_PORT)
    client.send_message("/live/track/select", [args.track])
    time.sleep(0.4)
    while True:
        try:
            _, state = states.get_nowait()
        except queue.Empty:
            break

    initial = float(state["tracks"][args.track]["volume"])
    print(f"track={args.track} initial={initial:.6f}")
    sent_at = time.monotonic()
    client.send_message("/live/track/volume/relative", [float(args.step)])
    deadline = sent_at + args.seconds
    last = None
    while time.monotonic() < deadline:
        try:
            received_at, next_state = states.get(timeout=0.2)
        except queue.Empty:
            continue
        actual = float(next_state["tracks"][args.track]["volume"])
        if last is None or actual != last:
            print(f"t={received_at - sent_at:7.3f}s actual={actual:.6f}")
            last = actual
    print(f"final={last:.6f} target={min(1.0, initial + args.step):.6f}")
    server.shutdown()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
