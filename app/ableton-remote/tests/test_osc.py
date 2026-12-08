"""Dependency-free checks for the Remote Script's OSC helpers.

Ableton's embedded Python does not ship with pytest, so this uses unittest.
"""

import math
import sys
import types
import unittest
from pathlib import Path

# Stand in for Live's framework so the module can be imported outside Ableton.
framework = types.ModuleType("_Framework")
control_surface = types.ModuleType("_Framework.ControlSurface")


class ControlSurface:
    def __init__(self, *args, **kwargs):
        pass


control_surface.ControlSurface = ControlSurface
framework.ControlSurface = control_surface
sys.modules.setdefault("_Framework", framework)
sys.modules.setdefault("_Framework.ControlSurface", control_surface)

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from OpenMachina.OpenMachina import (  # noqa: E402
    _clamp_meter,
    _osc_message,
    _parse_osc,
)


class OscTests(unittest.TestCase):
    def test_round_trip_mixed_values(self):
        packet = _osc_message("/live/test", [7, 0.25, "hello"])
        address, values = _parse_osc(packet)
        self.assertEqual(address, "/live/test")
        self.assertEqual(values, [7, 0.25, "hello"])

    def test_rejects_non_osc(self):
        self.assertIsNone(_parse_osc(b"hello"))
        self.assertIsNone(_parse_osc(b"list\0\0\0\0,f\0\0"))

    def test_truncated_float_stops_cleanly(self):
        packet = _osc_message("/live/test", [0.5])[:-2]
        address, values = _parse_osc(packet)
        self.assertEqual(address, "/live/test")
        self.assertEqual(values, [])

    def test_meter_clamp(self):
        self.assertEqual(_clamp_meter(float("nan")), 0.0)
        self.assertEqual(_clamp_meter(-1.0), 0.0)
        self.assertEqual(_clamp_meter(1.5), 1.0)
        self.assertTrue(math.isclose(_clamp_meter(0.25), 0.25))


if __name__ == "__main__":
    unittest.main()
