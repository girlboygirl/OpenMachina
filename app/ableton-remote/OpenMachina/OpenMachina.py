"""OpenMachina Ableton Remote Script.

Receives OSC/UDP commands on 127.0.0.1:57131 and sends JSON state back to
127.0.0.1:57132. The script is deliberately dependency-free; Ableton's embedded
Python only needs the standard library.

Control messages:
    /live/transport/play
    /live/transport/stop
    /live/transport/record [0|1]
    /live/tempo <bpm>
    /live/track/select <index>
    /live/track/volume <0..1>
    /live/track/volume/relative <delta>
    /live/track/volume/relative_at <track_index> <delta>
    /live/track/pan <-1..1>
    /live/track/pan/relative <delta>
    /live/track/mute <0|1>
    /live/track/solo <0|1>
    /live/track/send <index> <0..1>
    /live/track/send/relative <index> <delta>
    /live/device/param <device_index> <param_index> <0..1>
    /live/device/param/relative <device_index> <param_index> <delta>
    /live/device/on <device_index> <0|1>
    /live/clip/launch <track_index> <slot_index>
    /live/scene/launch <scene_index>
    /live/refresh
"""

from __future__ import annotations

import json
import queue
import socket
import struct
import threading
import time

from _Framework.ControlSurface import ControlSurface

CONTROL_PORT = 57131
FEEDBACK_PORT = 57132
STATE_INTERVAL = 0.1
METER_INTERVAL = 1.0 / 60.0
MAX_METER_TRACKS = 32


def _meter_value(track, name):
    """Return a track meter when the track type exposes one."""
    try:
        return float(getattr(track, name))
    except Exception:
        return 0.0


def _clamp_meter(value):
    if value != value:
        return 0.0
    return max(0.0, min(1.0, value))


def _has_meter(track, name):
    try:
        getattr(track, name)
        return True
    except Exception:
        return False


def _osc_string(value):
    data = value.encode("utf-8") + b"\0"
    return data + b"\0" * ((4 - len(data) % 4) % 4)


def _osc_message(address, values):
    tags = ","
    payload = bytearray()
    for value in values:
        if isinstance(value, bool):
            value = int(value)
        if isinstance(value, float):
            tags += "f"
            payload.extend(struct_pack_float(value))
        elif isinstance(value, int):
            tags += "i"
            payload.extend(int(value).to_bytes(4, "big", signed=True))
        else:
            tags += "s"
            payload.extend(_osc_string(str(value)))
    return _osc_string(address) + _osc_string(tags) + bytes(payload)


def struct_pack_float(value):
    return struct.pack(">f", float(value))


def _read_string(data, offset):
    end = data.find(b"\0", offset)
    if end < 0:
        return None, offset
    value = data[offset:end].decode("utf-8", "replace")
    end += 1
    end += (4 - end % 4) % 4
    return value, end


def _parse_osc(data):
    address, offset = _read_string(data, 0)
    if not address or not address.startswith("/"):
        return None
    tags, offset = _read_string(data, offset)
    if not tags or not tags.startswith(","):
        return address, []
    values = []
    for tag in tags[1:]:
        if tag == "f":
            if offset + 4 > len(data):
                break
            values.append(struct.unpack(">f", data[offset : offset + 4])[0])
            offset += 4
        elif tag == "i":
            if offset + 4 > len(data):
                break
            values.append(int.from_bytes(data[offset : offset + 4], "big", signed=True))
            offset += 4
        elif tag == "s":
            value, offset = _read_string(data, offset)
            values.append(value or "")
        else:
            break
    return address, values


class OpenMachina(ControlSurface):
    def __init__(self, c_instance):
        super().__init__(c_instance)
        self._song = self.song()
        self._running = True
        self._commands = queue.Queue()

        self._control_socket = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        self._control_socket.bind(("127.0.0.1", CONTROL_PORT))
        self._control_socket.settimeout(0.5)

        self._feedback_socket = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        self._meter_socket = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        self._meter_lock = threading.Lock()
        self._meter_tracks = []
        self._meter_names = []
        self._meter_listeners = []
        self._meter_values = []
        self._meter_dirty = False
        self._last_meter_error = 0.0

        self._listener = threading.Thread(
            target=self._listen, name="OpenMachinaRemote", daemon=True
        )
        try:
            self._listener.start()
            try:
                self._sync_meter_listeners()
            except Exception as error:
                self.log_message("OpenMachina meter setup error: %s" % error)
            self._meter_thread = threading.Thread(
                target=self._send_meters, name="OpenMachinaMeters", daemon=True
            )
            self._meter_thread.start()

            self._last_state = 0.0
            self.schedule_message(10, self._poll)
        except Exception:
            self._running = False
            try:
                self._stop_meter_listeners()
            except Exception:
                pass
            for socket_name in ("_control_socket", "_feedback_socket", "_meter_socket"):
                meter_socket = getattr(self, socket_name, None)
                if meter_socket is not None:
                    try:
                        meter_socket.close()
                    except OSError:
                        pass
            raise
        self.log_message(
            "OpenMachina remote script started (60 Hz meters, single control socket)"
        )

    def disconnect(self):
        self._running = False
        self._stop_meter_listeners()
        meter_thread = getattr(self, "_meter_thread", None)
        if meter_thread is not None and meter_thread.is_alive():
            meter_thread.join(timeout=1.0)
        try:
            self._control_socket.close()
        except OSError:
            pass
        try:
            self._feedback_socket.close()
        except OSError:
            pass
        try:
            self._meter_socket.close()
        except OSError:
            pass
        if self._listener.is_alive():
            self._listener.join(timeout=1.0)
        super().disconnect()

    def _listen(self):
        while self._running:
            try:
                data, _ = self._control_socket.recvfrom(65535)
            except socket.timeout:
                continue
            except OSError as error:
                if not self._running:
                    break
                self.log_message("OpenMachina control socket error: %s" % error)
                time.sleep(0.1)
                continue
            try:
                parsed = _parse_osc(data)
                if parsed is not None:
                    self._commands.put(parsed)
            except Exception as error:
                self.log_message("OpenMachina command parse error: %s" % error)

    def _sync_meter_listeners(self):
        tracks = list(self._song.tracks)[:MAX_METER_TRACKS]
        names = [str(track.name) for track in tracks]
        if len(tracks) == len(self._meter_tracks) and names == self._meter_names:
            return
        self._stop_meter_listeners()
        self._meter_tracks = tracks
        self._meter_names = names
        with self._meter_lock:
            self._meter_values = [(0.0, 0.0) for _ in tracks]
            self._meter_dirty = True
        listeners = []
        for index, track in enumerate(tracks):
            if not (
                _has_meter(track, "output_meter_left")
                and _has_meter(track, "output_meter_right")
            ):
                continue
            left_callback = self._meter_callback(index, "left")
            right_callback = self._meter_callback(index, "right")
            try:
                track.add_output_meter_left_listener(left_callback)
                track.add_output_meter_right_listener(right_callback)
            except Exception:
                try:
                    track.remove_output_meter_left_listener(left_callback)
                except Exception:
                    pass
                try:
                    track.remove_output_meter_right_listener(right_callback)
                except Exception:
                    pass
                continue
            listeners.append((track, left_callback, right_callback))
        self._meter_listeners = listeners
        self._refresh_meter_values()

    def _stop_meter_listeners(self):
        listeners = self._meter_listeners
        self._meter_listeners = []
        for track, left_callback, right_callback in listeners:
            try:
                track.remove_output_meter_left_listener(left_callback)
            except Exception:
                pass
            try:
                track.remove_output_meter_right_listener(right_callback)
            except Exception:
                pass
        self._meter_tracks = []
        self._meter_names = []
        with self._meter_lock:
            self._meter_values = []
            self._meter_dirty = False

    def _refresh_meter_values(self):
        for index, track in enumerate(self._meter_tracks):
            try:
                left = _clamp_meter(float(track.output_meter_left))
                right = _clamp_meter(float(track.output_meter_right))
            except Exception:
                continue
            with self._meter_lock:
                if index < len(self._meter_values):
                    self._meter_values[index] = (left, right)
                    self._meter_dirty = True

    def _meter_callback(self, index, side):
        property_name = "output_meter_%s" % side

        def callback():
            try:
                value = _clamp_meter(float(getattr(self._meter_tracks[index], property_name)))
            except Exception:
                return
            with self._meter_lock:
                if index >= len(self._meter_values):
                    return
                left, right = self._meter_values[index]
                if side == "left":
                    left = value
                else:
                    right = value
                self._meter_values[index] = (left, right)
                self._meter_dirty = True

        return callback

    def _send_meters(self):
        while self._running:
            time.sleep(METER_INTERVAL)
            with self._meter_lock:
                if not self._meter_dirty:
                    continue
                self._meter_dirty = False
                values = [value for pair in self._meter_values for value in pair]
            if not values:
                continue
            try:
                self._meter_socket.sendto(
                    _osc_message("/live/meters", values),
                    ("127.0.0.1", FEEDBACK_PORT),
                )
            except OSError as error:
                now = time.monotonic()
                if now - self._last_meter_error >= 5.0:
                    self._last_meter_error = now
                    self.log_message("OpenMachina meter send error: %s" % error)
                continue

    def _poll(self):
        if not self._running:
            return
        for _ in range(100):
            try:
                address, values = self._commands.get_nowait()
            except queue.Empty:
                break
            try:
                self._handle(address, values)
            except Exception as error:
                self.log_message("OpenMachina command error: %s" % error)

        now = time.monotonic()
        try:
            self._sync_meter_listeners()
        except Exception as error:
            self.log_message("OpenMachina meter sync error: %s" % error)
        if now - self._last_state >= STATE_INTERVAL:
            self._last_state = now
            try:
                self._send_state()
            except Exception as error:
                self.log_message("OpenMachina state error: %s" % error)

        if self._running:
            self.schedule_message(10, self._poll)

    def _tracks(self):
        return list(self._song.tracks)

    def _selected_track_index(self):
        selected = self._song.view.selected_track
        for index, track in enumerate(self._tracks()):
            if track == selected:
                return index
        return -1

    def _handle(self, address, values):
        tracks = self._tracks()
        selected_index = self._selected_track_index()
        selected = tracks[selected_index] if selected_index >= 0 else None

        if address == "/live/transport/play":
            self._song.start_playing()
        elif address == "/live/transport/stop":
            self._song.stop_playing()
        elif address == "/live/transport/record":
            if values:
                self._song.record_mode = bool(int(values[0]))
            else:
                self._song.record_mode = not bool(self._song.record_mode)
        elif address == "/live/tempo":
            if values:
                self._song.tempo = max(20.0, min(999.0, float(values[0])))
        elif address == "/live/track/select":
            if values:
                index = max(0, min(len(tracks) - 1, int(values[0])))
                if tracks:
                    self._song.view.selected_track = tracks[index]
        elif address == "/live/track/volume" and selected is not None and values:
            selected.mixer_device.volume.value = max(0.0, min(1.0, float(values[0])))
        elif address == "/live/track/volume/relative" and selected is not None and values:
            parameter = selected.mixer_device.volume
            parameter.value = max(0.0, min(1.0, float(parameter.value) + float(values[0])))
        elif address == "/live/track/volume/relative_at" and len(values) >= 2:
            track_index = int(values[0])
            if 0 <= track_index < len(tracks):
                parameter = tracks[track_index].mixer_device.volume
                parameter.value = max(
                    0.0, min(1.0, float(parameter.value) + float(values[1]))
                )
        elif address == "/live/track/pan" and selected is not None and values:
            selected.mixer_device.panning.value = max(-1.0, min(1.0, float(values[0])))
        elif address == "/live/track/pan/relative" and selected is not None and values:
            parameter = selected.mixer_device.panning
            parameter.value = max(-1.0, min(1.0, float(parameter.value) + float(values[0])))
        elif address == "/live/track/mute" and selected is not None and values:
            selected.mute = bool(int(values[0]))
        elif address == "/live/track/solo" and selected is not None and values:
            selected.solo = bool(int(values[0]))
        elif address == "/live/track/send" and selected is not None and len(values) >= 2:
            sends = list(selected.mixer_device.sends)
            index = int(values[0])
            if 0 <= index < len(sends):
                sends[index].value = max(0.0, min(1.0, float(values[1])))
        elif address == "/live/track/send/relative" and selected is not None and len(values) >= 2:
            sends = list(selected.mixer_device.sends)
            index = int(values[0])
            if 0 <= index < len(sends):
                parameter = sends[index]
                parameter.value = max(0.0, min(1.0, float(parameter.value) + float(values[1])))
        elif address == "/live/device/param" and selected is not None:
            if len(values) >= 3:
                self._set_device_parameter(selected, int(values[0]), int(values[1]), float(values[2]))
        elif address == "/live/device/param/relative" and selected is not None:
            if len(values) >= 3:
                self._adjust_device_parameter(
                    selected, int(values[0]), int(values[1]), float(values[2])
                )
        elif address == "/live/device/on" and selected is not None and len(values) >= 2:
            devices = list(selected.devices)
            device_index = int(values[0])
            if 0 <= device_index < len(devices):
                enabled = bool(int(values[1]))
                for parameter in devices[device_index].parameters:
                    if parameter.name == "Device On":
                        parameter.value = 1.0 if enabled else 0.0
                        break
        elif address == "/live/clip/launch" and len(values) >= 2:
            track_index = int(values[0])
            slot_index = int(values[1])
            if 0 <= track_index < len(tracks):
                slots = list(tracks[track_index].clip_slots)
                if 0 <= slot_index < len(slots) and slots[slot_index].has_clip:
                    slots[slot_index].fire()
        elif address == "/live/scene/launch" and values:
            scenes = list(self._song.scenes)
            index = int(values[0])
            if 0 <= index < len(scenes):
                scenes[index].fire()
        elif address == "/live/refresh":
            self._send_state()

    def _set_device_parameter(self, track, device_index, parameter_index, normalized):
        devices = list(track.devices)
        if not (0 <= device_index < len(devices)):
            return
        parameters = list(devices[device_index].parameters)
        if not (0 <= parameter_index < len(parameters)):
            return
        parameter = parameters[parameter_index]
        low = float(parameter.min)
        high = float(parameter.max)
        value = low + max(0.0, min(1.0, normalized)) * (high - low)
        parameter.value = value

    def _adjust_device_parameter(self, track, device_index, parameter_index, delta):
        devices = list(track.devices)
        if not (0 <= device_index < len(devices)):
            return
        parameters = list(devices[device_index].parameters)
        if not (0 <= parameter_index < len(parameters)):
            return
        parameter = parameters[parameter_index]
        low = float(parameter.min)
        high = float(parameter.max)
        value = float(parameter.value) + float(delta) * (high - low)
        parameter.value = max(low, min(high, value))

    def _send_state(self):
        tracks = self._tracks()
        selected_index = self._selected_track_index()
        selected_scene = -1
        try:
            selected = self._song.view.selected_scene
            for index, scene in enumerate(self._song.scenes):
                if scene == selected:
                    selected_scene = index
                    break
        except Exception:
            pass
        state = {
            "tempo": float(self._song.tempo),
            "playing": bool(self._song.is_playing),
            "recording": bool(self._song.record_mode),
            "metronome": bool(self._song.metronome),
            "current_time": float(self._song.current_song_time),
            "selected_track": selected_index,
            "selected_scene": selected_scene,
            "scale_mode": bool(getattr(self._song, "scale_mode", False)),
            "scale_name": str(getattr(self._song, "scale_name", "")),
            "root_note": int(getattr(self._song, "root_note", 0)),
            "scale_intervals": [
                int(interval)
                for interval in list(getattr(self._song, "scale_intervals", []))
            ],
            "tracks": [self._track_state(track) for track in tracks[:32]],
            "devices": [],
        }
        if 0 <= selected_index < len(tracks):
            state["devices"] = [
                self._device_state(device)
                for device in list(tracks[selected_index].devices)[:16]
            ]
        data = _osc_message("/live/state", [json.dumps(state, ensure_ascii=False)])
        self._feedback_socket.sendto(data, ("127.0.0.1", FEEDBACK_PORT))

    def _track_state(self, track):
        mixer = track.mixer_device
        sends = []
        for send in list(mixer.sends)[:8]:
            sends.append(float(send.value))
        clips = []
        for slot in list(track.clip_slots)[:16]:
            clip = slot.clip
            clips.append(
                {
                    "has_clip": bool(slot.has_clip),
                    "is_playing": bool(clip is not None and clip.is_playing),
                    "is_recording": bool(clip is not None and clip.is_recording),
                    "is_triggered": bool(clip is not None and clip.is_triggered),
                }
            )
        return {
            "name": str(track.name),
            "volume": float(mixer.volume.value),
            "pan": float(mixer.panning.value),
            "mute": bool(track.mute),
            "solo": bool(track.solo),
            "sends": sends,
            "clips": clips,
            "output_meter_level": _meter_value(track, "output_meter_level"),
            "output_meter_left": _meter_value(track, "output_meter_left"),
            "output_meter_right": _meter_value(track, "output_meter_right"),
        }

    def _device_state(self, device):
        parameters = []
        for parameter in list(device.parameters)[:16]:
            parameters.append(
                {
                    "name": str(parameter.name),
                    "value": float(parameter.value),
                    "min": float(parameter.min),
                    "max": float(parameter.max),
                }
            )
        return {
            "name": str(device.name),
            "class_name": str(getattr(device, "class_name", "")),
            "device_type": int(getattr(device, "type", 0)),
            "can_have_drum_pads": bool(getattr(device, "can_have_drum_pads", False)),
            "parameters": parameters,
        }
