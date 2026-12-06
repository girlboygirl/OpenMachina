"""Scan Live tracks for devices and session clips via the Remote Script."""

from __future__ import annotations

import json
import queue
import threading
import time

from pythonosc.dispatcher import Dispatcher
from pythonosc.osc_server import BlockingOSCUDPServer
from pythonosc.udp_client import SimpleUDPClient


def main() -> int:
    states: queue.Queue = queue.Queue()

    def handler(address: str, *values: object) -> None:
        if address == "/live/state" and values:
            try:
                states.put(json.loads(values[0]))
            except (TypeError, json.JSONDecodeError):
                pass

    dispatcher = Dispatcher()
    dispatcher.set_default_handler(handler)
    server = BlockingOSCUDPServer(("127.0.0.1", 57132), dispatcher)
    server.timeout = 0.1
    threading.Thread(target=server.serve_forever, daemon=True).start()
    client = SimpleUDPClient("127.0.0.1", 57131)
    client.send_message("/live/refresh", [])
    state = states.get(timeout=3.0)
    count = len(state["tracks"])
    print(f"tracks={count}")

    for index in range(count):
        client.send_message("/live/track/select", [index])
        time.sleep(0.2)
        while True:
            try:
                state = states.get_nowait()
            except queue.Empty:
                break
        track = state["tracks"][index]
        clips = sum(1 for clip in track.get("clips", []) if clip.get("has_clip"))
        devices = state.get("devices", [])
        device_names = ", ".join(device["name"] for device in devices[:3])
        print(
            f"{index:>2} clips={clips:>2} devices={len(devices):>2} "
            f"names=[{device_names}] track={track['name']!r}"
        )
    server.shutdown()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
