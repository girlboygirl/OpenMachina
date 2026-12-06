"""Print OSC messages received from the Max for Live tap."""

from __future__ import annotations

import argparse
import time

from pythonosc.dispatcher import Dispatcher
from pythonosc.osc_server import BlockingOSCUDPServer


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=57130)
    parser.add_argument("--seconds", type=float, default=15.0)
    args = parser.parse_args()

    dispatcher = Dispatcher()
    received = []

    def handle(address: str, *values: object) -> None:
        received.append((address, values))
        print(f"{address}: {values}")

    dispatcher.set_default_handler(handle)
    server = BlockingOSCUDPServer((args.host, args.port), dispatcher)
    server.timeout = 0.5
    print(f"Listening on {args.host}:{args.port} for {args.seconds}s")
    deadline = time.time() + args.seconds
    while time.time() < deadline:
        server.handle_request()
    server.server_close()
    print(f"Received {len(received)} messages")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
