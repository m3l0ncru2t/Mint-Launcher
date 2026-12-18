import { useEffect, useRef, useState } from "react";
import { api } from "../api";
import { AdminLogDialog } from "./AdminLogDialog";
import { SkinCapeDialog } from "./SkinCapeDialog";
import { BACKGROUND_THEMES } from "../themes";
import type { CustomBackgroundInfo, GameProfile, Instance, OpEntry, Settings } from "../types";

interface Props {
  profile: GameProfile | null;
  settings: Settings;
  onSettingsChange: (settings: Settings) => void;
  onClose: () => void;
  instances: Instance[];
}

// Defaults match --text-0/1/2 in App.css.
const TEXT_COLOR_OPTIONS = [
  { key: "primary", label: "Main text", desc: "names, headings, values", fallback: "#f1f5f4" },
  { key: "secondary", label: "Secondary text", desc: "labels, buttons, lists", fallback: "#b7c2c0" },
  { key: "muted", label: "Muted text", desc: "hints, details, dates", fallback: "#7c8a88" },
];

export function SettingsDialog({ profile, settings, onSettingsChange, onClose, instances }: Props) {
  const [showSkinCape, setShowSkinCape] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [customBackgrounds, setCustomBackgrounds] = useState<CustomBackgroundInfo[]>([]);
  const [customThumbs, setCustomThumbs] = useState<Record<string, string>>({});
  const [renamingId, setRenamingId] = useState<string | null>(null);
  const [renameDraft, setRenameDraft] = useState("");
  const [sharedOps, setSharedOps] = useState<OpEntry[] | null>(null);
  const [tunnelCode, setTunnelCode] = useState<string | null>(null);
  const [codeCopied, setCodeCopied] = useState(false);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const opacitySaveTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const [showAdminLog, setShowAdminLog] = useState(false);
  const textColorSaveTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  const activeThemeKey = settings.backgroundTheme ?? "default";
  const activePreset = BACKGROUND_THEMES.find((t) => t.id === activeThemeKey);
  const activeOpacity =
    settings.themeOpacity[activeThemeKey] ?? activePreset?.defaultOpacity ?? { sidebar: 0.82, modsPanel: 0.82 };

  useEffect(() => {
    const instanceId = settings.remoteAdminInstanceId;
    if (!instanceId) {
      setTunnelCode(null);
      return;
    }
    let cancelled = false;
    api.getTunnelCode(instanceId).then((code) => !cancelled && setTunnelCode(code)).catch(() => {
      if (!cancelled) setTunnelCode(null);
    });
    return () => {
      cancelled = true;
    };
  }, [settings.remoteAdminInstanceId]);

  // The shared server's operators - the only people who can connect as
  // remote admins at all (see remote_api's login), so they're who "full
  // access" is chosen from.
  useEffect(() => {
    const id = settings.remoteAdminInstanceId;
    if (!id) {
      setSharedOps(null);
      return;
    }
    let cancelled = false;
    setSharedOps(null);
    api
      .getOps(id)
      .then((ops) => !cancelled && setSharedOps(ops))
      .catch(() => !cancelled && setSharedOps([]));
    return () => {
      cancelled = true;
    };
  }, [settings.remoteAdminInstanceId]);

  useEffect(() => {
    api
      .listCustomBackgrounds()
      .then(async (backgrounds) => {
        setCustomBackgrounds(backgrounds);
        const entries = await Promise.all(
          backgrounds.map(async (b) => [b.id, await api.getCustomBackground(b.id).catch(() => null)] as const),
        );
        setCustomThumbs(Object.fromEntries(entries.filter(([, url]) => url) as [string, string][]));
      })
      .catch(() => {});
  }, []);

  async function selectPreset(id: string) {
    setBusy(true);
    setError(null);
    try {
      await api.setBackgroundTheme(id === "default" ? null : id);
      onSettingsChange({ ...settings, backgroundTheme: id === "default" ? null : id });
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function selectCustom(id: string) {
    setBusy(true);
    setError(null);
    try {
      await api.setBackgroundTheme(id);
      onSettingsChange({ ...settings, backgroundTheme: id });
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function handleAddCustomFile(file: File) {
    setBusy(true);
    setError(null);
    try {
      const dataUrl = await new Promise<string>((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => resolve(reader.result as string);
        reader.onerror = () => reject(reader.error);
        reader.readAsDataURL(file);
      });
      const base64 = dataUrl.slice(dataUrl.indexOf(",") + 1);
      const id = await api.addCustomBackground(base64, "Custom");
      setCustomBackgrounds((prev) => [...prev, { id, name: "Custom" }]);
      setCustomThumbs((prev) => ({ ...prev, [id]: dataUrl }));
      onSettingsChange({ ...settings, backgroundTheme: id });
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function handleRemoveCustom(id: string, e: React.MouseEvent) {
    e.stopPropagation();
    setBusy(true);
    setError(null);
    try {
      await api.removeCustomBackground(id);
      setCustomBackgrounds((prev) => prev.filter((b) => b.id !== id));
      setCustomThumbs((prev) => {
        const next = { ...prev };
        delete next[id];
        return next;
      });
      if (settings.backgroundTheme === id) {
        onSettingsChange({ ...settings, backgroundTheme: null });
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  function startRename(bg: CustomBackgroundInfo, e: React.MouseEvent) {
    e.stopPropagation();
    setRenamingId(bg.id);
    setRenameDraft(bg.name);
  }

  async function commitRename(id: string) {
    const name = renameDraft.trim();
    setRenamingId(null);
    if (!name) return;
    try {
      await api.renameCustomBackground(id, name);
      setCustomBackgrounds((prev) => prev.map((b) => (b.id === id ? { ...b, name } : b)));
    } catch (e) {
      setError(String(e));
    }
  }

  const textBackdropSaveTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  function handleTextBackdropChange(opacity: number) {
    onSettingsChange({ ...settings, textBackdropOpacity: opacity });
    if (textBackdropSaveTimer.current) clearTimeout(textBackdropSaveTimer.current);
    textBackdropSaveTimer.current = setTimeout(() => {
      api.setTextBackdropOpacity(opacity).catch((e) => setError(String(e)));
    }, 250);
  }

  function handleTextColorChange(key: string, color: string | null) {
    const next = { ...(settings.textColors ?? {}) };
    if (color) next[key] = color;
    else delete next[key];
    onSettingsChange({ ...settings, textColors: next });
    // Dragging the picker fires continuously - save once it settles.
    if (textColorSaveTimer.current) clearTimeout(textColorSaveTimer.current);
    textColorSaveTimer.current = setTimeout(() => {
      api.setTextColor(key, color).catch((e) => setError(String(e)));
    }, 250);
  }

  function handleOpacityChange(kind: "sidebar" | "modsPanel", sliderValue: number) {
    const opacity = 1 - sliderValue / 100;
    const nextEntry = { ...activeOpacity, [kind]: opacity };
    onSettingsChange({
      ...settings,
      themeOpacity: { ...settings.themeOpacity, [activeThemeKey]: nextEntry },
    });
    if (opacitySaveTimer.current) clearTimeout(opacitySaveTimer.current);
    opacitySaveTimer.current = setTimeout(() => {
      api.setThemeOpacity(activeThemeKey, nextEntry.sidebar, nextEntry.modsPanel).catch((e) => setError(String(e)));
    }, 250);
  }

  const sidebarTransparency = Math.round((1 - activeOpacity.sidebar) * 100);
  const modsPanelTransparency = Math.round((1 - activeOpacity.modsPanel) * 100);

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal" onClick={(e) => e.stopPropagation()}>
        <h3>Settings</h3>
        <div className="subtitle">Configure Mint Launcher</div>

        {error && <div className="error-text">{error}</div>}

        <div className="form-field">
          <label>Background</label>
          <div className="theme-swatch-grid">
            {BACKGROUND_THEMES.map((theme) => (
              <div className="theme-swatch-item" key={theme.id}>
                <button
                  type="button"
                  className={`theme-swatch${activeThemeKey === theme.id || (theme.id === "default" && !settings.backgroundTheme) ? " selected" : ""}`}
                  style={{ backgroundImage: theme.css }}
                  disabled={busy}
                  title={theme.label}
                  onClick={() => selectPreset(theme.id)}
                />
                <span className="theme-swatch-label">{theme.label}</span>
              </div>
            ))}
            {customBackgrounds.map((bg) => (
              <div className="theme-swatch-item" key={bg.id}>
                <div className="theme-swatch-wrapper">
                  <button
                    type="button"
                    className={`theme-swatch${activeThemeKey === bg.id ? " selected" : ""}`}
                    style={customThumbs[bg.id] ? { backgroundImage: `url("${customThumbs[bg.id]}")` } : undefined}
                    disabled={busy}
                    title={bg.name}
                    onClick={() => selectCustom(bg.id)}
                  />
                  <button
                    type="button"
                    className="theme-swatch-remove"
                    title="Remove this image"
                    disabled={busy}
                    onClick={(e) => handleRemoveCustom(bg.id, e)}
                  >
                    ✕
                  </button>
                </div>
                {renamingId === bg.id ? (
                  <input
                    type="text"
                    className="theme-swatch-rename-input"
                    autoFocus
                    maxLength={24}
                    value={renameDraft}
                    onChange={(e) => setRenameDraft(e.target.value)}
                    onBlur={() => commitRename(bg.id)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") commitRename(bg.id);
                      if (e.key === "Escape") setRenamingId(null);
                    }}
                  />
                ) : (
                  <span
                    className="theme-swatch-label theme-swatch-label-editable"
                    title="Click to rename"
                    onClick={(e) => startRename(bg, e)}
                  >
                    {bg.name}
                  </span>
                )}
              </div>
            ))}
            <div className="theme-swatch-item">
              <button
                type="button"
                className="theme-swatch theme-swatch-custom"
                disabled={busy}
                title="Add a custom image"
                onClick={() => fileInputRef.current?.click()}
              >
                +
              </button>
              <span className="theme-swatch-label">Add image</span>
            </div>
          </div>
          <input
            ref={fileInputRef}
            type="file"
            accept="image/png,image/jpeg,image/gif,image/webp"
            style={{ display: "none" }}
            onChange={(e) => {
              const file = e.target.files?.[0];
              e.target.value = "";
              if (file) handleAddCustomFile(file);
            }}
          />
        </div>

        <div className="form-field">
          <label>Sidebar transparency</label>
          <input
            type="range"
            min={0}
            max={100}
            step={1}
            value={sidebarTransparency}
            onChange={(e) => handleOpacityChange("sidebar", Number(e.target.value))}
          />
          <div className="hint">Saved per theme - higher lets it show through the sidebar more.</div>
        </div>

        <div className="form-field">
          <label>Addon list transparency</label>
          <input
            type="range"
            min={0}
            max={100}
            step={1}
            value={modsPanelTransparency}
            onChange={(e) => handleOpacityChange("modsPanel", Number(e.target.value))}
          />

          <div className="hint">Saved per theme - higher lets it show through the mods/resource pack list more.</div>
        </div>

        <div className="form-field">
          <label>Text backgrounds</label>
          <input
            type="range"
            min={0}
            max={100}
            step={1}
            value={Math.round((settings.textBackdropOpacity ?? 0.45) * 100)}
            onChange={(e) => handleTextBackdropChange(Number(e.target.value) / 100)}
          />
          <div className="hint">
            Small dark boxes behind text that sits on the background (instance name, tabs, list titles) - higher is
            easier to read, 0 turns them off.
          </div>
        </div>

        <div className="form-field">
          <label>Text colors</label>
          <div className="text-color-grid">
            {TEXT_COLOR_OPTIONS.map((opt) => {
              const custom = settings.textColors?.[opt.key];
              return (
                <div className="text-color-row" key={opt.key}>
                  <input
                    type="color"
                    value={custom ?? opt.fallback}
                    onChange={(e) => handleTextColorChange(opt.key, e.target.value)}
                    title={`Pick the ${opt.label.toLowerCase()} color`}
                  />
                  <span className="text-color-label">
                    {opt.label}
                    <span className="text-color-desc"> - {opt.desc}</span>
                  </span>
                  {custom && (
                    <button className="ghost-btn small" onClick={() => handleTextColorChange(opt.key, null)}>
                      Reset
                    </button>
                  )}
                </div>
              );
            })}
          </div>
          <div className="hint">Used across the whole launcher, whatever background is picked.</div>
        </div>

        <div className="form-field">
          <label>Instance view</label>
          <label style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
            <input
              type="checkbox"
              checked={settings.spaciousInstanceView}
              disabled={busy}
              onChange={async (e) => {
                const enabled = e.target.checked;
                setBusy(true);
                setError(null);
                try {
                  await api.setSpaciousInstanceView(enabled);
                  onSettingsChange({ ...settings, spaciousInstanceView: enabled });
                } catch (err) {
                  setError(String(err));
                } finally {
                  setBusy(false);
                }
              }}
            />
            Spacious layout
          </label>
          <div className="hint">
            Removes the padding around an instance's console/mods area for more room, instead of the framed/boxed
            look. Applies to every instance, local and remote alike.
          </div>
        </div>

        {profile?.userType === "msa" && (
          <div className="form-field">
            <label>Account</label>
            <button type="button" className="ghost-btn" onClick={() => setShowSkinCape(true)}>
              Skin & Cape
            </button>
          </div>
        )}

        <div className="form-field">
          <label>Experimental</label>
          <label style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
            <input
              type="checkbox"
              checked={settings.experimentalServerInstances}
              disabled={busy}
              onChange={async (e) => {
                const enabled = e.target.checked;
                setBusy(true);
                setError(null);
                try {
                  await api.setExperimentalServerInstances(enabled);
                  onSettingsChange({ ...settings, experimentalServerInstances: enabled });
                } catch (err) {
                  setError(String(err));
                } finally {
                  setBusy(false);
                }
              }}
            />
            Server instances
          </label>
          <div className="hint">
            Adds "+ New Server" and "Import Server" to the sidebar, for hosting a dedicated server from this
            machine alongside your regular instances.
          </div>

          <label style={{ display: "inline-flex", alignItems: "center", gap: 6, marginTop: 10 }}>
            <input
              type="checkbox"
              checked={settings.experimentalConfigsLogsTabs}
              disabled={busy}
              onChange={async (e) => {
                const enabled = e.target.checked;
                setBusy(true);
                setError(null);
                try {
                  await api.setExperimentalConfigsLogsTabs(enabled);
                  onSettingsChange({ ...settings, experimentalConfigsLogsTabs: enabled });
                } catch (err) {
                  setError(String(err));
                } finally {
                  setBusy(false);
                }
              }}
            />
            Configs and Logs tabs
          </label>
          <div className="hint">
            Adds "Configs" and "Logs" tabs to each instance, for browsing/editing mod config files and past game
            logs directly.
          </div>
        </div>

        {settings.experimentalServerInstances && (
          <div className="form-field">
            <label>Remote Admin</label>
            <label style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
              <input
                type="checkbox"
                checked={settings.remoteAdminEnabled}
                disabled={busy || !settings.remoteAdminInstanceId}
                onChange={async (e) => {
                  const enabled = e.target.checked;
                  setBusy(true);
                  setError(null);
                  try {
                    await api.setRemoteAdminEnabled(enabled);
                    onSettingsChange({ ...settings, remoteAdminEnabled: enabled });
                  } catch (err) {
                    setError(String(err));
                  } finally {
                    setBusy(false);
                  }
                }}
              />
              Enable remote admin connections
            </label>
            <button className="ghost-btn small" style={{ marginLeft: 8 }} onClick={() => setShowAdminLog(true)}>
              View admin log
            </button>
            <div className="hint">
              Enables trusted admins to manage shared servers. Direct VPN/LAN connections use the selected server
              below; Mint Connect shares are enabled separately for each server.
            </div>

            <div style={{ marginTop: 10 }}>
              <label htmlFor="remote-admin-instance">Server for direct VPN/LAN connections</label>
              <select
                id="remote-admin-instance"
                value={settings.remoteAdminInstanceId ?? ""}
                disabled={busy}
                onChange={async (e) => {
                  const instanceId = e.target.value || null;
                  setBusy(true);
                  setError(null);
                  try {
                    await api.setRemoteAdminInstance(instanceId);
                    onSettingsChange({ ...settings, remoteAdminInstanceId: instanceId });
                  } catch (err) {
                    setError(String(err));
                  } finally {
                    setBusy(false);
                  }
                }}
              >
                <option value="">Select a server…</option>
                {instances
                  .filter((i) => i.kind === "server")
                  .map((i) => (
                    <option key={i.id} value={i.id}>
                      {i.name}
                    </option>
                  ))}
              </select>
            </div>

            {settings.remoteAdminInstanceId && (
              <div style={{ marginTop: 10 }}>
                <label>Full access</label>
                <div className="hint">
                  Ops you tick here can type any console command (everyone else only gets the kick/ban/op/whitelist
                  actions in the Players and Chat tabs) and get a Files tab to browse and edit anything in the
                  server's folder - configs, logs, world data - including <b>server.properties</b> (RCON password
                  included). Only tick ops you'd trust with the whole server.
                </div>
                {sharedOps === null ? (
                  <div className="hint">Loading operators…</div>
                ) : sharedOps.length === 0 ? (
                  <div className="hint">This server has no operators yet - add one from its Players tab.</div>
                ) : (
                  sharedOps.map((op) => {
                    const normalize = (u: string) => u.replace(/-/g, "").toLowerCase();
                    const instanceAccess =
                      settings.remoteAdminFullAccessByInstance[settings.remoteAdminInstanceId!] ??
                      settings.remoteAdminFullAccessUuids;
                    const granted = instanceAccess.some((u) => normalize(u) === normalize(op.uuid));
                    return (
                      <label key={op.uuid} style={{ display: "flex", alignItems: "center", gap: 6, marginTop: 4 }}>
                        <input
                          type="checkbox"
                          checked={granted}
                          disabled={busy}
                          onChange={async (e) => {
                            const enabled = e.target.checked;
                            setBusy(true);
                            setError(null);
                            try {
                              const uuids = await api.setRemoteAdminFullAccess(settings.remoteAdminInstanceId!, op.uuid, enabled);
                              onSettingsChange({
                                ...settings,
                                remoteAdminFullAccessByInstance: {
                                  ...settings.remoteAdminFullAccessByInstance,
                                  [settings.remoteAdminInstanceId!]: uuids,
                                },
                              });
                            } catch (err) {
                              setError(String(err));
                            } finally {
                              setBusy(false);
                            }
                          }}
                        />
                        {op.name}
                      </label>
                    );
                  })
                )}
              </div>
            )}

            <div style={{ marginTop: 10 }}>
              <label htmlFor="remote-admin-port">Port</label>
              <input
                id="remote-admin-port"
                type="number"
                value={settings.remoteAdminPort}
                disabled={busy}
                onChange={async (e) => {
                  const port = Number(e.target.value);
                  if (!Number.isInteger(port) || port <= 0 || port > 65535) return;
                  setBusy(true);
                  setError(null);
                  try {
                    await api.setRemoteAdminPort(port);
                    onSettingsChange({ ...settings, remoteAdminPort: port });
                  } catch (err) {
                    setError(String(err));
                  } finally {
                    setBusy(false);
                  }
                }}
              />
              <div className="hint">
                Give admins this machine's Tailscale/VPN address and this port to connect with - never forward this
                port on your router.
              </div>
            </div>

            <div style={{ marginTop: 10 }}>
              <label style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
                <input
                  type="checkbox"
                  checked={!!settings.remoteAdminInstanceId &&
                    settings.remoteAdminTunnelInstanceIds.includes(settings.remoteAdminInstanceId)}
                  disabled={busy || !settings.remoteAdminEnabled}
                  onChange={async (e) => {
                    const enabled = e.target.checked;
                    const instanceId = settings.remoteAdminInstanceId;
                    if (!instanceId) return;
                    setBusy(true);
                    setError(null);
                    try {
                      const instanceIds = await api.setRemoteAdminTunnelEnabled(instanceId, enabled);
                      onSettingsChange({
                        ...settings,
                        remoteAdminTunnelEnabled: false,
                        remoteAdminTunnelInstanceIds: instanceIds,
                      });
                    } catch (err) {
                      setError(String(err));
                    } finally {
                      setBusy(false);
                    }
                  }}
                />
                Mint Connect - share this server from anywhere
              </label>
              <div className="hint">
                Select a server above and enable Mint Connect to share it. Each server has its own code, so you can
                share multiple servers at once. Admins paste this server's code into Mint (Import Remote Server).
                Traffic is end-to-end encrypted, and anyone connecting still needs a Microsoft Minecraft account
                that's an operator on that server. Only share its code with trusted admins.
              </div>
              {settings.remoteAdminInstanceId &&
                settings.remoteAdminTunnelInstanceIds.includes(settings.remoteAdminInstanceId) &&
                tunnelCode && (
                <div style={{ display: "flex", gap: 6, marginTop: 6, alignItems: "center" }}>
                  <input type="text" readOnly value={tunnelCode} style={{ flex: 1, fontFamily: "monospace" }} />
                  <button
                    className="ghost-btn small"
                    onClick={async () => {
                      await navigator.clipboard.writeText(tunnelCode);
                      setCodeCopied(true);
                      setTimeout(() => setCodeCopied(false), 1500);
                    }}
                  >
                    {codeCopied ? "Copied!" : "Copy"}
                  </button>
                </div>
              )}
            </div>
          </div>
        )}

        <div className="modal-actions">
          <button className="primary-btn" onClick={onClose}>
            Close
          </button>
        </div>
      </div>

      {showAdminLog && <AdminLogDialog onClose={() => setShowAdminLog(false)} />}

      {showSkinCape && profile && (
        <SkinCapeDialog uuid={profile.uuid} onClose={() => setShowSkinCape(false)} />
      )}
    </div>
  );
}
