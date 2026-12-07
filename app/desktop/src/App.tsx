import { useEffect, useState } from "react";
import type {
  AbletonCommand,
  AbletonSnapshot,
  AppSettings,
  AudioState,
  Bootstrap,
  LiveConfig,
  LiveSnapshot,
  MidiStatus,
  PageId,
  Profile,
  SurfaceMode,
} from "./types";
import {
  getAudioStatus,
  getSurfaceStatus,
  isTauri,
  listMidiPorts,
  loadBootstrap,
  refreshAbleton,
  refreshHardware,
  runDisplayTest,
  runLedTest,
  saveLiveConfig,
  saveProfile,
  saveSettings,
  sendAbleton,
  setSurfaceMode,
  stopLive,
  stopMidi,
  subscribeAbleton,
  subscribeAudio,
  subscribeLive,
  subscribeMidi,
} from "./api";
import { Badge, Button } from "./components";
import { Dashboard } from "./pages/Dashboard";
import { Hardware } from "./pages/Hardware";
import { Ableton } from "./pages/Ableton";
import { MidiProfiles } from "./pages/MidiProfiles";
import { LivePages } from "./pages/LivePages";
import { Display } from "./pages/Display";
import { Audio } from "./pages/Audio";
import { Settings } from "./pages/Settings";

const navItems: Array<{ id: PageId; label: string; icon: string }> = [
  { id: "dashboard", label: "Dashboard", icon: "◈" },
  { id: "hardware", label: "Hardware", icon: "▤" },
  { id: "ableton", label: "Ableton", icon: "♬" },
  { id: "live", label: "Live Pages", icon: "▦" },
  { id: "midi", label: "MIDI Profiles", icon: "⌘" },
  { id: "display", label: "Display", icon: "◫" },
  { id: "audio", label: "Audio", icon: "◉" },
  { id: "settings", label: "Settings", icon: "⚙" },
];

const pageMeta: Record<PageId, { title: string; subtitle: string }> = {
  dashboard: { title: "Dashboard", subtitle: "Hardware, session and configuration overview" },
  hardware: { title: "Hardware", subtitle: "MK3 interfaces, LEDs and display diagnostics" },
  ableton: { title: "Ableton", subtitle: "Remote Script control and live state feedback" },
  live: { title: "Live Pages", subtitle: "Editable page order and encoder assignments" },
  midi: { title: "MIDI Profiles", subtitle: "Standalone MIDI mapping for MK3 controls" },
  display: { title: "Display", subtitle: "Typeface, refresh and screen tests" },
  audio: { title: "Audio", subtitle: "Master tap, system reference and DSP direction" },
  settings: { title: "Settings", subtitle: "Ports, startup and configuration storage" },
};

type Toast = { kind: "success" | "error"; message: string } | null;

const pageIds = new Set<PageId>(navItems.map((item) => item.id));

function pageFromHash(): PageId {
  const hash = window.location.hash.replace(/^#/, "") as PageId;
  return pageIds.has(hash) ? hash : "dashboard";
}

export default function App() {
  const [bootstrap, setBootstrap] = useState<Bootstrap | null>(null);
  const [ableton, setAbleton] = useState<AbletonSnapshot | null>(null);
  const [liveStatus, setLiveStatus] = useState<LiveSnapshot | null>(null);
  const [midiStatus, setMidiStatus] = useState<MidiStatus | null>(null);
  const [surfaceMode, setSurfaceModeState] = useState<SurfaceMode>("live");
  const [audioStatus, setAudioStatus] = useState<AudioState | null>(null);
  const [page, setPageState] = useState<PageId>(() => pageFromHash());
  const [error, setError] = useState<string | null>(null);
  const [toast, setToast] = useState<Toast>(null);
  const [refreshing, setRefreshing] = useState(false);

  function notify(kind: "success" | "error", message: string) {
    setToast({ kind, message });
  }

  function setPage(next: PageId) {
    setPageState(next);
    window.location.hash = next;
  }

  useEffect(() => {
    const onHashChange = () => setPageState(pageFromHash());
    window.addEventListener("hashchange", onHashChange);
    return () => window.removeEventListener("hashchange", onHashChange);
  }, []);

  async function load() {
    setError(null);
    try {
      const data = await loadBootstrap();
      setBootstrap(data);
      setAbleton(data.ableton);
      setLiveStatus(data.live_status);
      setMidiStatus(data.midi_status);
      setSurfaceModeState(data.settings.surface_mode);
      setAudioStatus(data.audio_status);
    } catch (cause) {
      setError(String(cause));
    }
  }

  useEffect(() => {
    void load();
  }, []);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void subscribeAbleton((snapshot) => setAbleton(snapshot)).then((stop) => {
      unlisten = stop;
    });
    return () => unlisten?.();
  }, []);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void subscribeLive((snapshot) => setLiveStatus(snapshot)).then((stop) => {
      unlisten = stop;
    });
    return () => unlisten?.();
  }, []);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void subscribeAudio((snapshot) => setAudioStatus(snapshot)).then((stop) => {
      unlisten = stop;
    });
    return () => unlisten?.();
  }, []);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void subscribeMidi((snapshot) => setMidiStatus(snapshot)).then((stop) => {
      unlisten = stop;
    });
    return () => unlisten?.();
  }, []);

  useEffect(() => {
    if (!toast) return;
    const timer = window.setTimeout(() => setToast(null), 4500);
    return () => window.clearTimeout(timer);
  }, [toast]);

  async function handleCommand(command: AbletonCommand) {
    try {
      await sendAbleton(command);
    } catch (cause) {
      notify("error", String(cause));
    }
  }

  async function handleSaveSettings(
    settings: AppSettings,
    options?: { silent?: boolean },
  ) {
    try {
      await saveSettings(settings);
      setSurfaceModeState(settings.surface_mode);
      setBootstrap((current) => (current ? { ...current, settings } : current));
      if (!options?.silent) {
        notify("success", "Settings saved");
      }
    } catch (cause) {
      notify("error", String(cause));
    }
  }

  async function handleSaveLive(live: LiveConfig) {
    try {
      await saveLiveConfig(live);
      setBootstrap((current) => (current ? { ...current, live } : current));
      notify("success", "Live layout saved");
    } catch (cause) {
      notify("error", String(cause));
    }
  }

  async function handleSaveProfile(profile: Profile) {
    try {
      await saveProfile(profile);
      setBootstrap((current) => (current ? { ...current, profile } : current));
      notify("success", "MIDI profile saved");
    } catch (cause) {
      notify("error", String(cause));
    }
  }

  async function handleSetSurfaceMode(mode: SurfaceMode) {
    try {
      const status = await setSurfaceMode(mode);
      setSurfaceModeState(status.mode);
      setLiveStatus(status.live);
      setMidiStatus(status.midi);
      setBootstrap((current) =>
        current
          ? {
              ...current,
              settings: { ...current.settings, surface_mode: status.mode },
            }
          : current,
      );
      notify("success", mode === "live" ? "Live surface active" : "MIDI bridge active");
    } catch (cause) {
      notify("error", String(cause));
    }
  }

  async function handleStopLive() {
    try {
      setLiveStatus(await stopLive());
      notify("success", "Live surface stopped");
    } catch (cause) {
      notify("error", String(cause));
    }
  }

  async function handleStopMidi() {
    try {
      setMidiStatus(await stopMidi());
      notify("success", "MIDI bridge stopped");
    } catch (cause) {
      notify("error", String(cause));
    }
  }

  async function handleRefresh() {
    setRefreshing(true);
    try {
      const [hardware, midi_ports, surface, audio] = await Promise.all([
        refreshHardware(),
        listMidiPorts(),
        getSurfaceStatus(),
        getAudioStatus(),
      ]);
      setBootstrap((current) =>
        current
          ? {
              ...current,
              hardware,
              midi_ports,
              settings: { ...current.settings, surface_mode: surface.mode },
            }
          : current,
      );
      setSurfaceModeState(surface.mode);
      setLiveStatus(surface.live);
      setMidiStatus(surface.midi);
      setAudioStatus(audio);
      await refreshAbleton();
      notify("success", "Hardware, surface and audio status refreshed");
    } catch (cause) {
      notify("error", String(cause));
    } finally {
      setRefreshing(false);
    }
  }

  async function handleLedTest(mode: "all" | "off") {
    try {
      const message = await runLedTest(mode);
      notify("success", message);
    } catch (cause) {
      notify("error", String(cause));
    }
  }

  async function handleDisplayTest(pattern: "amber" | "white" | "off") {
    try {
      const message = await runDisplayTest(pattern);
      notify("success", message);
    } catch (cause) {
      notify("error", String(cause));
    }
  }

  if (error) {
    return (
      <div className="app-shell">
        <main className="main">
          <div className="content">
            <div className="page-grid">
              <div className="card">
                <h2>Could not start OpenMachina</h2>
                <div className="error-box" style={{ marginTop: 12 }}>
                  {error}
                </div>
                <Button style={{ marginTop: 16 }} onClick={() => void load()}>
                  Retry
                </Button>
              </div>
            </div>
          </div>
        </main>
      </div>
    );
  }

  if (!bootstrap) {
    return (
      <div className="app-shell">
        <main className="main">
          <div className="content">
            <div className="empty">Starting OpenMachina…</div>
          </div>
        </main>
      </div>
    );
  }

  const meta = pageMeta[page];
  const deviceOnline = bootstrap.hardware.hid.length > 0;
  const displayOnline = bootstrap.hardware.display_present;
  const abletonOnline = ableton?.connected ?? false;

  return (
    <div className="app-shell">
      <aside className="sidebar">
        <div className="brand">
          <div className="brand-mark">OM</div>
          <div className="brand-copy">
            <strong>OPENMACHINA</strong>
            <span>MK3 control surface</span>
          </div>
        </div>
        <nav className="nav">
          {navItems.map((item) => (
            <button
              key={item.id}
              className={page === item.id ? "active" : ""}
              onClick={() => setPage(item.id)}
            >
              <span className="nav-icon">{item.icon}</span>
              <span>{item.label}</span>
            </button>
          ))}
        </nav>
        <div className="sidebar-footer">
          <span>Configuration</span>
          <code>{bootstrap.config_root}</code>
          <span>v{bootstrap.version}</span>
        </div>
      </aside>

      <main className="main">
        <header className="topbar">
          <div className="page-heading">
            <h1>{meta.title}</h1>
            <p>{meta.subtitle}</p>
          </div>
          <div className="status-row">
            {!isTauri && <Badge tone="warn">browser demo</Badge>}
            <Badge tone={surfaceMode === "live" ? "good" : "accent"}>
              {surfaceMode === "live" ? "live" : "MIDI"}
            </Badge>
            <Badge tone={deviceOnline ? "good" : "bad"}>
              {deviceOnline ? "MK3 connected" : "MK3 offline"}
            </Badge>
            <Badge tone={displayOnline ? "good" : "warn"}>
              {displayOnline ? "displays ready" : "display unavailable"}
            </Badge>
            <Badge tone={abletonOnline ? "good" : "warn"}>
              {abletonOnline ? "Ableton linked" : "Ableton offline"}
            </Badge>
            <Button size="sm" onClick={() => void handleRefresh()} disabled={refreshing}>
              {refreshing ? "Refreshing…" : "Refresh"}
            </Button>
          </div>
        </header>

        <div className="content">
          {page === "dashboard" && (
            <Dashboard
              bootstrap={bootstrap}
              ableton={ableton}
              liveStatus={liveStatus ?? bootstrap.live_status}
              midiStatus={midiStatus ?? bootstrap.midi_status}
              surfaceMode={surfaceMode}
              audioStatus={audioStatus ?? bootstrap.audio_status}
              onNavigate={setPage}
              onRefresh={() => void handleRefresh()}
              onSetSurfaceMode={(mode) => void handleSetSurfaceMode(mode)}
              onStartLive={() => void handleSetSurfaceMode("live")}
              onStartMidi={() => void handleSetSurfaceMode("midi")}
              onStopLive={() => void handleStopLive()}
              onStopMidi={() => void handleStopMidi()}
              onLedTest={(mode) => void handleLedTest(mode)}
              onDisplayTest={(pattern) => void handleDisplayTest(pattern)}
            />
          )}
          {page === "hardware" && (
            <Hardware
              hardware={bootstrap.hardware}
              midiPorts={bootstrap.midi_ports}
              onRefresh={() => void handleRefresh()}
              onLedTest={(mode) => void handleLedTest(mode)}
              onDisplayTest={(pattern) => void handleDisplayTest(pattern)}
            />
          )}
          {page === "ableton" && (
            <Ableton
              ableton={ableton}
              onCommand={(command) => void handleCommand(command)}
              onRefresh={() => void refreshAbleton().catch((cause) => notify("error", String(cause)))}
            />
          )}
          {page === "live" && (
            <LivePages live={bootstrap.live} onSave={(live) => void handleSaveLive(live)} />
          )}
          {page === "midi" && (
            <MidiProfiles
              profile={bootstrap.profile}
              settings={bootstrap.settings}
              midiPorts={bootstrap.midi_ports}
              status={midiStatus ?? bootstrap.midi_status}
              mode={surfaceMode}
              onSave={(profile) => void handleSaveProfile(profile)}
              onSaveSettings={(settings) => void handleSaveSettings(settings)}
              onStart={() => void handleSetSurfaceMode("midi")}
              onStop={() => void handleStopMidi()}
              onUseLive={() => void handleSetSurfaceMode("live")}
            />
          )}
          {page === "display" && (
            <Display
              settings={bootstrap.settings}
              onSave={(settings, options) => void handleSaveSettings(settings, options)}
              onDisplayTest={(pattern) => void handleDisplayTest(pattern)}
            />
          )}
          {page === "audio" && (
            <Audio
              settings={bootstrap.settings}
              status={audioStatus ?? bootstrap.audio_status}
              onSave={(settings) => void handleSaveSettings(settings)}
            />
          )}
          {page === "settings" && (
            <Settings
              bootstrap={bootstrap}
              onSave={(settings) => void handleSaveSettings(settings)}
            />
          )}
        </div>
      </main>

      {toast && (
        <div className={`toast ${toast.kind}`}>
          <span style={{ flex: 1 }}>{toast.message}</span>
          <button onClick={() => setToast(null)} aria-label="Dismiss">
            ✕
          </button>
        </div>
      )}
    </div>
  );
}
