"""Print a compact summary of the Live set from the Remote Script state feed."""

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
    server.timeout = 0.2
    threading.Thread(target=server.serve_forever, daemon=True).start()

    client = SimpleUDPClient("127.0.0.1", 57131)
    client.send_message("/live/refresh", [])
    state = states.get(timeout=3.0)
    print(f"tempo={state['tempo']} selected={state['selected_track']} tracks={len(state['tracks'])}")
    for index, track in enumerate(state["tracks"]):
        clips = track.get("clips", [])
        has = sum(1 for clip in clips if clip.get("has_clip"))
        playing = sum(1 for clip in clips if clip.get("is_playing"))
        slots = [slot for slot, clip in enumerate(clips) if clip.get("has_clip")]
        print(
            f"{index:>2} clips={has:>2} playing={playing:>2} slots={slots} "
            f"volume={track['volume']:.2f} name={track['name']!r}"
        )
    if state.get("devices"):
        print("selected-track devices:")
        for index, device in enumerate(state["devices"]):
            print(f"  {index}: {device['name']!r} params={len(device['parameters'])}")
            for param_index, parameter in enumerate(device["parameters"][:8]):
                print(
                    f"    {param_index}: {parameter['name']!r} "
                    f"value={parameter['value']:.4f} range=({parameter['min']:.2f},{parameter['max']:.2f})"
                )
    server.shutdown()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
