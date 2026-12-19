import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import "./App.css";
import { api } from "./api";
import { Sidebar } from "./components/Sidebar";
import { ConfirmDialog } from "./components/ConfirmDialog";
import { CreateInstanceDialog } from "./components/CreateInstanceDialog";
import { CreateServerDialog } from "./components/CreateServerDialog";
import { ImportServerDialog } from "./components/ImportServerDialog";
import { ImportRemoteServerDialog } from "./components/ImportRemoteServerDialog";
import { InstanceDetail } from "./components/InstanceDetail";
import { RemoteInstanceDetail } from "./components/RemoteInstanceDetail";
import { ImportExternalDialog } from "./components/ImportExternalDialog";
import { InstanceSettingsDialog } from "./components/InstanceSettingsDialog";
import { ModCompatDialog } from "./components/ModCompatDialog";
import { LoginScreen } from "./components/LoginScreen";
import { SettingsDialog } from "./components/SettingsDialog";
import { UpdateBanner } from "./components/UpdateBanner";
import { AppStatusBar } from "./components/AppStatusBar";
import { BACKGROUND_THEMES } from "./themes";
import { setVisibleInterval } from "./lib/visibleInterval";
import { remoteApi } from "./remoteApi";
import type {
  GameProfile,
  Instance,
  InstanceLogEvent,
  InstanceRunningEvent,
  LaunchProgressEvent,
  ModUpdateInfo,
  RemoteServerLink,
  RestartCountdownEvent,
  RunningInstance,
  ServerInstanceStats,
  Settings,
} from "./types";

export default function App() {
  const [loaded, setLoaded] = useState(false);
  const [instances, setInstances] = useState<Instance[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [profile, setProfile] = useState<GameProfile | null>(null);
  const [settings, setSettings] = useState<Settings>({
    offlineUsername: null,
    microsoftClientId: null,
    backgroundTheme: null,
    themeOpacity: {},
    textColors: {},
    textBackdropOpacity: 0.45,
    customBackgroundNames: {},
    experimentalServerInstances: false,
    experimentalConfigsLogsTabs: false,
    remoteAdminEnabled: false,
    remoteAdminPort: 25580,
    remoteAdminInstanceId: null,
    remoteAdminFullAccessUuids: [],
    remoteAdminFullAccessByInstance: {},
    remoteAdminTunnelInstanceIds: [],
    remoteAdminTunnelLegacyInstanceId: null,
    remoteAdminTunnelEnabled: false,
    spaciousInstanceView: false,
  });
  const [remoteServers, setRemoteServers] = useState<RemoteServerLink[]>([]);
  const [remoteServerStatsById, setRemoteServerStatsById] = useState<Record<string, ServerInstanceStats>>({});
  const [selectedRemoteId, setSelectedRemoteId] = useState<string | null>(null);
  const [showCreate, setShowCreate] = useState(false);
  const [showCreateServer, setShowCreateServer] = useState(false);
  const [showImportServer, setShowImportServer] = useState(false);
  const [showImportRemoteServer, setShowImportRemoteServer] = useState(false);
  const [showImportExternal, setShowImportExternal] = useState(false);
  const [showSettings, setShowSettings] = useState(false);
  const [instanceSettingsFor, setInstanceSettingsFor] = useState<Instance | null>(null);
  const [modCompatNotice, setModCompatNotice] = useState<{
    instanceName: string;
    versionId: string;
    results: ModUpdateInfo[];
  } | null>(null);
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const [progressByInstance, setProgressByInstance] = useState<Record<string, LaunchProgressEvent>>({});
  const [logsByInstance, setLogsByInstance] = useState<Record<string, string[]>>({});
  const [runningByInstance, setRunningByInstance] = useState<Record<string, RunningInstance>>({});
  const [serverStatsByInstance, setServerStatsByInstance] = useState<Record<string, ServerInstanceStats>>({});
  const [restartCountdownByInstance, setRestartCountdownByInstance] = useState<Record<string, number | null>>({});

  useEffect(() => {
    Promise.all([
      api.listInstances(),
      api.getActiveProfile(),
      api.getSettings(),
      api.listRunningInstances(),
      api.listRemoteServers(),
    ])
      .then(([inst, prof, settings, running, remote]) => {
        setInstances(inst);
        setProfile(prof);
        setSettings(settings);
        setRunningByInstance(running);
        setRemoteServers(remote);
        if (inst.length > 0) setSelectedId(inst[0].id);
      })
      .finally(() => setLoaded(true));
  }, []);

  useEffect(() => {
    const unlistenProgress = listen<LaunchProgressEvent>("launch-progress", (event) => {
      setProgressByInstance((prev) => ({ ...prev, [event.payload.instanceId]: event.payload }));
    });
    const unlistenLog = listen<InstanceLogEvent>("instance-log", (event) => {
      setLogsByInstance((prev) => {
        const existing = prev[event.payload.instanceId] ?? [];
        // Unbounded before this cap - a server left running for hours would
        // pile up tens of thousands of lines here, and every console/chat
        // re-render re-joins and re-parses the *entire* array (see
        // ServerConsolePanel/ChatPanel), so the GUI got measurably slower
        // the longer an instance stayed open. The full history is still on
        // disk and available via the Logs tab; this is just the live buffer.
        //
        // Trimmed in batches (only once 5500 lines have piled up, back down
        // to 5000) rather than by exactly one on every single push: Console/
        // Chat render one element per line keyed by array index for cheap
        // append-only updates, and trimming from the front on every push
        // would shift every one of those indices every single time,
        // defeating that - a batch trim still bounds memory the same way,
        // but only reshuffles once every 500 lines instead of on every one.
        const next = [...existing, event.payload.line];
        return { ...prev, [event.payload.instanceId]: next.length > 5500 ? next.slice(-5000) : next };
      });
    });
    const unlistenRestartCountdown = listen<RestartCountdownEvent>("restart-countdown", (event) => {
      setRestartCountdownByInstance((prev) => {
        const next = { ...prev };
        if (event.payload.secondsRemaining === null) {
          delete next[event.payload.instanceId];
        } else {
          next[event.payload.instanceId] = event.payload.secondsRemaining;
        }
        return next;
      });
    });
    // Fired whenever a launch actually starts/stops a game process - kept
    // separate from `progressByInstance` (which also covers the download
    // stages before the game process exists) so the sidebar can show a
    // running badge for every instance, not just the selected one.
    const unlistenRunning = listen<InstanceRunningEvent>("instance-running-changed", (event) => {
      setRunningByInstance((prev) => {
        const next = { ...prev };
        const { instanceId, running, pid, accountUuid, accountUsername } = event.payload;
        if (running && pid !== undefined) {
          next[instanceId] = { pid, accountUuid: accountUuid ?? null, accountUsername: accountUsername ?? null };
        } else {
          delete next[instanceId];
        }
        return next;
      });
    });
    return () => {
      unlistenProgress.then((f) => f());
      unlistenLog.then((f) => f());
      unlistenRestartCountdown.then((f) => f());
      unlistenRunning.then((f) => f());
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    let polling = false;
    const runningServers = instances.filter((instance) => instance.kind === "server" && runningByInstance[instance.id]);
    const runningIds = new Set(runningServers.map((instance) => instance.id));

    setServerStatsByInstance((previous) =>
      Object.fromEntries(Object.entries(previous).filter(([id]) => runningIds.has(id))),
    );

    async function poll() {
      if (cancelled || polling || document.hidden) return;
      polling = true;
      try {
        const stats = await Promise.all(
          runningServers.map(async (instance) => {
            const pid = runningByInstance[instance.id].pid;
            const [process, tps, players] = await Promise.all([
              api.getProcessStats(pid).catch(() => null),
              api.getServerTps(instance.id).catch(() => null),
              api.getServerPlayerCount(instance.id).catch(() => null),
            ]);
            return [
              instance.id,
              {
                online: players?.online ?? null,
                max: players?.max ?? null,
                tps: tps?.tps ?? null,
                memoryMb: process?.memoryMb ?? null,
                cpuPercent: process?.cpuPercent ?? null,
              },
            ] as const;
          }),
        );
        if (!cancelled) {
          setServerStatsByInstance((previous) => ({
            ...Object.fromEntries(Object.entries(previous).filter(([id]) => runningIds.has(id))),
            ...Object.fromEntries(stats),
          }));
        }
      } finally {
        polling = false;
      }
    }

    poll();
    const stopInterval = setVisibleInterval(poll, 15_000);
    return () => {
      cancelled = true;
      stopInterval();
    };
  }, [instances, runningByInstance]);

  useEffect(() => {
    let cancelled = false;
    let polling = false;
    const remoteIds = new Set(remoteServers.map((link) => link.id));

    setRemoteServerStatsById((previous) =>
      Object.fromEntries(Object.entries(previous).filter(([id]) => remoteIds.has(id))),
    );

    async function poll() {
      if (cancelled || polling || document.hidden) return;
      polling = true;
      try {
        const stats = await Promise.all(
          remoteServers.map(async (link) => {
            const api = remoteApi(link, (token) => updateRemoteServer({ ...link, token }));
            const status = await api.getStatus().catch(() => null);
            if (!status?.running) {
              return [link.id, { online: null, max: null, tps: null, memoryMb: null, cpuPercent: null }] as const;
            }
            const [process, players] = await Promise.all([
              api.getStats().catch(() => null),
              api.getPlayers().catch(() => null),
            ]);
            return [
              link.id,
              {
                online: players?.online ?? null,
                max: players?.max ?? null,
                tps: process?.tps ?? null,
                memoryMb: process?.memoryMb ?? null,
                cpuPercent: process?.cpuPercent ?? null,
              },
            ] as const;
          }),
        );
        if (!cancelled) {
          setRemoteServerStatsById((previous) => ({
            ...Object.fromEntries(Object.entries(previous).filter(([id]) => remoteIds.has(id))),
            ...Object.fromEntries(stats),
          }));
        }
      } finally {
        polling = false;
      }
    }

    poll();
    const stopInterval = setVisibleInterval(poll, 15_000);
    return () => {
      cancelled = true;
      stopInterval();
    };
  }, [remoteServers]);

  useEffect(() => {
    let cancelled = false;
    const theme = settings.backgroundTheme;

    async function apply() {
      const preset = BACKGROUND_THEMES.find((t) => t.id === theme);
      if (preset) {
        document.body.style.backgroundImage = preset.css;
        return;
      }
      if (theme) {
        // Not a known preset id - must be a previously-added custom
        // background, referenced by its own id.
        const url = await api.getCustomBackground(theme).catch(() => null);
        if (!cancelled) document.body.style.backgroundImage = url ? `url("${url}")` : "none";
        return;
      }
      document.body.style.backgroundImage = "none";
    }

    apply();
    return () => {
      cancelled = true;
    };
  }, [settings.backgroundTheme]);

  useEffect(() => {
    const key = settings.backgroundTheme ?? "default";
    const preset = BACKGROUND_THEMES.find((t) => t.id === key);
    const fallback = preset?.defaultOpacity ?? { sidebar: 0.82, modsPanel: 0.82 };
    const entry = settings.themeOpacity[key];
    document.documentElement.style.setProperty("--sidebar-alpha", String(entry?.sidebar ?? fallback.sidebar));
    document.documentElement.style.setProperty("--mods-panel-alpha", String(entry?.modsPanel ?? fallback.modsPanel));
  }, [settings.backgroundTheme, settings.themeOpacity]);

  useEffect(() => {
    document.documentElement.style.setProperty("--text-backdrop-alpha", String(settings.textBackdropOpacity ?? 0.45));
  }, [settings.textBackdropOpacity]);

  // Custom text colors override the stylesheet's --text-* defaults.
  useEffect(() => {
    const vars: Record<string, string> = { primary: "--text-0", secondary: "--text-1", muted: "--text-2" };
    const colors = settings.textColors ?? {};
    for (const [key, cssVar] of Object.entries(vars)) {
      if (colors[key]) document.documentElement.style.setProperty(cssVar, colors[key]);
      else document.documentElement.style.removeProperty(cssVar);
    }
  }, [settings.textColors]);

  function dismissProgress(instanceId: string) {
    setProgressByInstance((prev) => {
      const next = { ...prev };
      delete next[instanceId];
      return next;
    });
  }

  function refreshInstances(selectAfter?: string) {
    api.listInstances().then((inst) => {
      setInstances(inst);
      if (selectAfter) setSelectedId(selectAfter);
    });
  }

  // Local instances and remote-linked servers are two entirely separate
  // lists (see RemoteServerLink) - selecting one clears the other so only
  // one detail view ever shows at a time.
  function selectLocal(id: string) {
    setSelectedRemoteId(null);
    setSelectedId(id);
  }

  function selectRemote(id: string) {
    setSelectedId(null);
    setSelectedRemoteId(id);
  }

  // Throws on failure so the detail view can show why.
  async function removeRemoteServer(id: string) {
    await api.removeRemoteServer(id);
    setRemoteServers((prev) => prev.filter((l) => l.id !== id));
    if (selectedRemoteId === id) setSelectedRemoteId(null);
  }

  // remoteApi silently reruns the login handshake and gets a fresh token
  // whenever the host rejects the saved one (e.g. its own app restarted,
  // which invalidates every admin's session) - this just keeps that refresh
  // in local state so it doesn't have to happen again next launch.
  function updateRemoteServer(updated: RemoteServerLink) {
    setRemoteServers((prev) => prev.map((l) => (l.id === updated.id ? updated : l)));
  }

  function handleReorder(orderedIds: string[]) {
    setInstances((prev) => {
      const byId = new Map(prev.map((i) => [i.id, i]));
      return orderedIds.map((id) => byId.get(id)).filter((i): i is Instance => !!i);
    });
    api.reorderInstances(orderedIds).catch(() => refreshInstances());
  }

  async function performDelete(id: string) {
    await api.deleteInstance(id);
    const remaining = instances.filter((i) => i.id !== id);
    setInstances(remaining);
    if (selectedId === id) {
      setSelectedId(remaining[0]?.id ?? null);
    }
  }

  if (!loaded) {
    return (
      <div className="app-loading">
        <div className="spinner" />
        <div>Loading Mint Launcher…</div>
      </div>
    );
  }

  if (!profile) {
    return <LoginScreen settings={settings} onLoggedIn={setProfile} />;
  }

  const selectedInstance = instances.find((i) => i.id === selectedId) ?? null;
  const selectedRemote = remoteServers.find((l) => l.id === selectedRemoteId) ?? null;

  return (
    <div className="app-shell">
      <UpdateBanner />
      <Sidebar
        instances={instances}
        runningByInstance={runningByInstance}
        serverStatsByInstance={serverStatsByInstance}
        progressByInstance={progressByInstance}
        selectedId={selectedId}
        onSelect={selectLocal}
        onNewInstance={() => setShowCreate(true)}
        onImportInstance={() => setShowImportExternal(true)}
        showServerEntryPoints={settings.experimentalServerInstances}
        onNewServer={() => setShowCreateServer(true)}
        onImportServer={() => setShowImportServer(true)}
        onReorder={handleReorder}
        onOpenInstanceSettings={setInstanceSettingsFor}
        remoteServers={remoteServers}
        remoteServerStatsById={remoteServerStatsById}
        selectedRemoteId={selectedRemoteId}
        onSelectRemote={selectRemote}
        onImportRemoteServer={() => setShowImportRemoteServer(true)}
        profile={profile}
        onProfileChange={setProfile}
        onSignOut={() => api.signOut().then(() => setProfile(null))}
        onOpenSettings={() => setShowSettings(true)}
      />

      {selectedRemote ? (
        <RemoteInstanceDetail
          link={selectedRemote}
          onRemove={removeRemoteServer}
          onLinkUpdated={updateRemoteServer}
          spaciousView={settings.spaciousInstanceView}
        />
      ) : selectedInstance ? (
        <InstanceDetail
          key={selectedInstance.id}
          instance={selectedInstance}
          progress={progressByInstance[selectedInstance.id] ?? null}
          logLines={logsByInstance[selectedInstance.id] ?? []}
          pid={runningByInstance[selectedInstance.id]?.pid ?? null}
          running={runningByInstance[selectedInstance.id] ?? null}
          restartCountdown={restartCountdownByInstance[selectedInstance.id] ?? null}
          showConfigsLogsTabs={settings.experimentalConfigsLogsTabs}
          spaciousView={settings.spaciousInstanceView}
          onDelete={setConfirmDeleteId}
          onChanged={() => refreshInstances(selectedInstance.id)}
          onDismissProgress={() => dismissProgress(selectedInstance.id)}
          canPlay={!!profile}
        />
      ) : (
        <div className="main-panel">
          <div className="main-empty">Select or create an instance to get started.</div>
        </div>
      )}

      <AppStatusBar />

      {showCreate && (
        <CreateInstanceDialog
          onClose={() => setShowCreate(false)}
          onCreated={(id) => {
            setShowCreate(false);
            refreshInstances(id);
          }}
        />
      )}

      {showSettings && (
        <SettingsDialog
          profile={profile}
          settings={settings}
          onSettingsChange={setSettings}
          onClose={() => setShowSettings(false)}
          instances={instances}
        />
      )}

      {showImportExternal && (
        <ImportExternalDialog
          onClose={() => setShowImportExternal(false)}
          onImported={(id) => {
            setShowImportExternal(false);
            refreshInstances(id);
          }}
        />
      )}

      {showCreateServer && (
        <CreateServerDialog
          onClose={() => setShowCreateServer(false)}
          onCreated={(id) => {
            setShowCreateServer(false);
            refreshInstances(id);
          }}
        />
      )}

      {showImportServer && (
        <ImportServerDialog
          onClose={() => setShowImportServer(false)}
          onImported={(id) => {
            setShowImportServer(false);
            refreshInstances(id);
          }}
        />
      )}

      {showImportRemoteServer && (
        <ImportRemoteServerDialog
          onClose={() => setShowImportRemoteServer(false)}
          onImported={(id) => {
            setShowImportRemoteServer(false);
            api.listRemoteServers().then((list) => {
              setRemoteServers(list);
              selectRemote(id);
            });
          }}
        />
      )}

      {instanceSettingsFor && (
        <InstanceSettingsDialog
          instance={instanceSettingsFor}
          onClose={() => setInstanceSettingsFor(null)}
          onDelete={(id) => {
            setInstanceSettingsFor(null);
            setConfirmDeleteId(id);
          }}
          onSaved={(updated) => {
            const previous = instanceSettingsFor;
            setInstanceSettingsFor(null);
            refreshInstances(updated.id);
            // A Minecraft-version or Fabric-loader change is the one kind of
            // settings save where a mod that worked fine a moment ago can
            // silently stop working - scan for that right away instead of
            // leaving it to be noticed later via the Mods tab's own badges.
            if (previous.versionId !== updated.versionId || previous.loaderVersion !== updated.loaderVersion) {
              api
                .checkModUpdates(updated.id)
                .then((results) => setModCompatNotice({ instanceName: updated.name, versionId: updated.versionId, results }))
                .catch(() => {});
            }
          }}
          onIconChanged={(updated) => {
            setInstanceSettingsFor(updated);
            refreshInstances();
          }}
        />
      )}

      {modCompatNotice && (
        <ModCompatDialog
          instanceName={modCompatNotice.instanceName}
          versionId={modCompatNotice.versionId}
          results={modCompatNotice.results}
          onClose={() => setModCompatNotice(null)}
        />
      )}

      {confirmDeleteId && (
        <ConfirmDialog
          title="Delete instance?"
          message="This permanently deletes the instance, including all of its world saves, mods, and settings. There's no way to recover them afterward - back up any worlds you want to keep first."
          confirmLabel="Delete"
          danger
          onConfirm={() => {
            performDelete(confirmDeleteId);
            setConfirmDeleteId(null);
          }}
          onCancel={() => setConfirmDeleteId(null)}
        />
      )}
    </div>
  );
}
