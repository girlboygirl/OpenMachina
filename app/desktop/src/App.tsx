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
  listMidiPorts,
  loadBootstrap,
  refreshAbleton,
  refreshHardware,
  reconnectHardware,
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
import { Button, StatusMark } from "./components";
import { Dashboard } from "./pages/Dashboard";
import { Status } from "./pages/Status";
import { Ableton } from "./pages/Ableton";
import { MidiProfiles } from "./pages/MidiProfiles";
import { LivePages } from "./pages/LivePages";
import { Display } from "./pages/Display";
import { Audio } from "./pages/Audio";
import { Settings } from "./pages/Settings";

const navItems: Array<{ id: PageId; label: string }> = [
  { id: "dashboard", label: "Dashboard" },
  { id: "ableton", label: "Ableton" },
  { id: "live", label: "Live Pages" },
  { id: "midi", label: "MIDI Profiles" },
  { id: "display", label: "Display" },
  { id: "audio", label: "Audio" },
  { id: "status", label: "Status" },
  { id: "settings", label: "Settings" },
];

function NavIcon({ page }: { page: PageId }) {
  return (
    <span className="nav-icon" aria-hidden="true">
      <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5">
        {page === "dashboard" && (
          <>
            <rect x="2.2" y="2.2" width="4.4" height="4.4" rx="1" />
            <rect x="9.4" y="2.2" width="4.4" height="4.4" rx="1" />
            <rect x="2.2" y="9.4" width="4.4" height="4.4" rx="1" />
            <rect x="9.4" y="9.4" width="4.4" height="4.4" rx="1" />
          </>
        )}
        {page === "ableton" && (
          <>
            <circle cx="8" cy="8" r="5.6" />
            <path d="M6.7 5.5 10.5 8l-3.8 2.5z" fill="currentColor" stroke="none" />
          </>
        )}
        {page === "live" && (
          <>
            <rect x="2.2" y="3.2" width="11.6" height="3" rx="0.8" />
            <rect x="2.2" y="9.8" width="11.6" height="3" rx="0.8" />
            <path d="M4.5 4.7h.1M4.5 11.3h.1" strokeWidth="2.2" strokeLinecap="round" />
          </>
        )}
        {page === "midi" && (
          <>
            <path d="M6.2 11.5V4.1l5.6-1.2v7.4" />
            <ellipse cx="4.6" cy="11.8" rx="1.7" ry="1.3" />
            <ellipse cx="10.2" cy="10.5" rx="1.7" ry="1.3" />
          </>
        )}
        {page === "display" && (
          <>
            <rect x="1.8" y="2.8" width="12.4" height="8.2" rx="1" />
            <path d="M6 13.4h4M8 11v2.4" strokeLinecap="round" />
          </>
        )}
        {page === "audio" && (
          <>
            <path d="M2.5 7.5v1M5 4.8v6.4M7.5 2.8v10.4M10 5.6v4.8M12.5 6.8v2.4M15 7.4v1.2" strokeLinecap="round" />
          </>
        )}
        {page === "status" && (
          <>
            <circle cx="8" cy="8" r="5.7" />
            <path d="M5 8.2h1.7l1-2.2 1.5 4.2 1-2h1.8" strokeLinecap="round" strokeLinejoin="round" />
          </>
        )}
        {page === "settings" && (
          <>
            <path d="M2.2 4.2h11.6M2.2 8h11.6M2.2 11.8h11.6" strokeLinecap="round" />
            <circle cx="5.2" cy="4.2" r="1.3" fill="var(--bg-deep)" />
            <circle cx="10.4" cy="8" r="1.3" fill="var(--bg-deep)" />
            <circle cx="6.8" cy="11.8" r="1.3" fill="var(--bg-deep)" />
          </>
        )}
      </svg>
    </span>
  );
}

const pageMeta: Record<PageId, { title: string; subtitle: string }> = {
  dashboard: { title: "Dashboard", subtitle: "Rig readiness, surface mode and live feedback" },
  status: { title: "Status", subtitle: "Connections, diagnostics and controller tests" },
  ableton: { title: "Ableton", subtitle: "Transport, tracks and devices" },
  live: { title: "Live Pages", subtitle: "Page order and encoder assignments" },
  midi: { title: "MIDI Profiles", subtitle: "Standalone MIDI mapping" },
  display: { title: "Display", subtitle: "Screens, refresh and LED palette" },
  audio: { title: "Audio", subtitle: "Master metering and analysis" },
  settings: { title: "Settings", subtitle: "Application behavior and storage" },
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
  const [commandBusy, setCommandBusy] = useState(false);
  const [surfaceBusy, setSurfaceBusy] = useState(false);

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
      if (data.startup_warnings.length > 0) {
        notify("error", data.startup_warnings.join(" "));
      }
    } catch (cause) {
      setError(String(cause));
    }
  }

  useEffect(() => {
    void load();
  }, []);

  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    void subscribeAbleton((snapshot) => {
      if (!cancelled) setAbleton(snapshot);
    }).then((stop) => {
      if (cancelled) stop();
      else unlisten = stop;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    void subscribeLive((snapshot) => {
      if (!cancelled) setLiveStatus(snapshot);
    }).then((stop) => {
      if (cancelled) stop();
      else unlisten = stop;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    void subscribeAudio((snapshot) => {
      if (!cancelled) setAudioStatus(snapshot);
    }).then((stop) => {
      if (cancelled) stop();
      else unlisten = stop;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    void subscribeMidi((snapshot) => {
      if (!cancelled) setMidiStatus(snapshot);
    }).then((stop) => {
      if (cancelled) stop();
      else unlisten = stop;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    if (!toast) return;
    const timer = window.setTimeout(() => setToast(null), 4500);
    return () => window.clearTimeout(timer);
  }, [toast]);

  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      if (event.defaultPrevented || event.repeat) return;
      if (event.ctrlKey || event.metaKey || event.altKey) return;
      const target = event.target instanceof HTMLElement ? event.target : null;
      if (target?.closest("input, textarea, select, [contenteditable='true']")) return;
      if (event.key === "Escape") {
        setToast(null);
        return;
      }
      if (event.key === " ") {
        if (target?.closest("button, a")) return;
        event.preventDefault();
        void handleCommand({ type: ableton?.state?.playing ? "stop" : "play" });
        return;
      }
      const index = Number(event.key);
      if (Number.isInteger(index) && index >= 1 && index <= navItems.length) {
        setPage(navItems[index - 1].id);
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [ableton?.state?.playing]);

  async function handleCommand(command: AbletonCommand) {
    const transport =
      command.type === "play" || command.type === "stop" || command.type === "record";
    if (transport) setCommandBusy(true);
    try {
      await sendAbleton(command);
    } catch (cause) {
      notify("error", String(cause));
    } finally {
      if (transport) setCommandBusy(false);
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
    setSurfaceBusy(true);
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
    } finally {
      setSurfaceBusy(false);
    }
  }

  async function handleStopLive() {
    setSurfaceBusy(true);
    try {
      setLiveStatus(await stopLive());
      notify("success", "Live surface stopped");
    } catch (cause) {
      notify("error", String(cause));
    } finally {
      setSurfaceBusy(false);
    }
  }

  async function handleStopMidi() {
    setSurfaceBusy(true);
    try {
      setMidiStatus(await stopMidi());
      notify("success", "MIDI bridge stopped");
    } catch (cause) {
      notify("error", String(cause));
    } finally {
      setSurfaceBusy(false);
    }
  }

  async function handleRefresh() {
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
      notify("success", "Status refreshed");
    } catch (cause) {
      notify("error", String(cause));
    }
  }

  async function handleReconnectHardware() {
    setSurfaceBusy(true);
    try {
      await reconnectHardware();
      await handleRefresh();
      notify("success", "MK3 reconnected");
    } catch (cause) {
      notify("error", String(cause));
    } finally {
      setSurfaceBusy(false);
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
          {navItems.map((item, index) => (
            <button
              key={item.id}
              className={page === item.id ? "active" : ""}
              aria-current={page === item.id ? "page" : undefined}
              title={`${item.label} (${index + 1})`}
              onClick={() => setPage(item.id)}
            >
              <NavIcon page={item.id} />
              <span>{item.label}</span>
            </button>
          ))}
        </nav>
      </aside>

      <main className="main">
        <header className="topbar">
          <div className="page-heading">
            <h1>{meta.title}</h1>
            <p>{meta.subtitle}</p>
          </div>
        </header>

        <div className="content">
          {page === "dashboard" && (
            <Dashboard
              bootstrap={bootstrap}
              ableton={ableton}
              liveStatus={liveStatus ?? bootstrap.live_status}
              midiStatus={midiStatus ?? bootstrap.midi_status}
              audioStatus={audioStatus ?? bootstrap.audio_status}
              surfaceMode={surfaceMode}
              surfaceBusy={surfaceBusy}
              onNavigate={setPage}
              onSelectSurfaceMode={(mode) => void handleSetSurfaceMode(mode)}
              onStartSurface={() => void handleSetSurfaceMode(surfaceMode)}
              onStopSurface={() =>
                void (surfaceMode === "live" ? handleStopLive() : handleStopMidi())
              }
              onRefresh={() => void handleRefresh()}
              onReconnectHardware={() => void handleReconnectHardware()}
            />
          )}
          {page === "status" && (
            <Status
              bootstrap={bootstrap}
              ableton={ableton}
              audioStatus={audioStatus ?? bootstrap.audio_status}
              liveStatus={liveStatus ?? bootstrap.live_status}
              onRefresh={() => void handleRefresh()}
              onLedTest={(mode) => void handleLedTest(mode)}
              onDisplayTest={(pattern) => void handleDisplayTest(pattern)}
            />
          )}
          {page === "ableton" && (
            <Ableton
              ableton={ableton}
              busy={commandBusy}
              onCommand={(command) => void handleCommand(command)}
              onRefresh={() => void refreshAbleton().catch((cause) => notify("error", String(cause)))}
            />
          )}
          {page === "live" && (
            <LivePages
              live={bootstrap.live}
              keyboard={(liveStatus ?? bootstrap.live_status).keyboard}
              defaultPressure={bootstrap.default_pressure}
              onSave={(live) => void handleSaveLive(live)}
            />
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
        <div
          className={`toast ${toast.kind}`}
          role={toast.kind === "error" ? "alert" : "status"}
        >
          <StatusMark
            tone={toast.kind === "success" ? "good" : "bad"}
            icon={toast.kind === "success" ? "link" : "alert"}
          />
          <span style={{ flex: 1 }}>{toast.message}</span>
          <button
            className="toast-close"
            onClick={() => setToast(null)}
            aria-label="Dismiss"
          >
            <svg
              viewBox="0 0 16 16"
              width="14"
              height="14"
              fill="none"
              stroke="currentColor"
              strokeWidth="1.5"
              strokeLinecap="round"
              aria-hidden="true"
            >
              <path d="m4 4 8 8M12 4l-8 8" />
            </svg>
          </button>
        </div>
      )}
    </div>
  );
}
