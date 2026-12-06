# Audio probe

Feasibility tools for the MK3 audio path. These are not part of the final
application; they establish which capture route is viable on Windows.

## Setup

```powershell
uv venv tools\audio-probe\.venv --python 3.12
uv pip install --python tools\audio-probe\.venv\Scripts\python.exe pyaudiowpatch
```

## List WASAPI devices

```powershell
tools\audio-probe\.venv\Scripts\python.exe tools\audio-probe\loopback_probe.py --list
```

## Record the MK3 loopback

```powershell
tools\audio-probe\.venv\Scripts\python.exe tools\audio-probe\loopback_probe.py --seconds 10
```

The probe matches the MK3 "Main" loopback endpoint. While Ableton Live uses the
MK3 ASIO driver, this endpoint cannot be opened; `Pa_OpenStream` can block
indefinitely. Always run the probe with an external timeout when testing that
configuration.

## Results

See `docs/decisions/0002-audio-capture.md`.
