import { useState } from "react";
import { api } from "../api";
import type { Instance, SleepSettings } from "../types";

interface Props {
  instance: Instance;
  onClose: () => void;
  onSaved: () => void;
}

const DEFAULTS: SleepSettings = {
  enabled: false,
  sleepAfterSecs: 300,
  minimumOnlineSecs: 120,
  publicPort: 0,
  backendPort: 0,
  motdSleeping: "§7☾ Asleep - §ajoin to wake it up",
  holdSecs: 25,
  wakeWhitelist: true,
  realIps: false,
};

/** "Sleep when empty" (see sleep.rs): a bundled lazymc holds the server's
 * port, shuts the server down when nobody is on and starts it again on the
 * first join. */
export function ServerSleepDialog({ instance, onClose, onSaved }: Props) {
  const [s, setS] = useState<SleepSettings>({ ...DEFAULTS, ...(instance.sleep ?? {}) });
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const set = <K extends keyof SleepSettings>(k: K, v: SleepSettings[K]) => setS((p) => ({ ...p, [k]: v }));
  const num = (v: string, min: number, max: number) => Math.max(min, Math.min(max, Math.round(Number(v) || 0)));

  async function save() {
    setSaving(true);
    setError(null);
    try {
      await api.setServerSleep(instance.id, s);
      onSaved();
      onClose();
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  }

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal" onClick={(e) => e.stopPropagation()}>
        <h3>Sleep when empty</h3>
        <div className="subtitle">{instance.name}</div>

        <div className="form-field">
          <label className="schedule-check">
            <input type="checkbox" checked={s.enabled} onChange={(e) => set("enabled", e.target.checked)} />
            Sleep when nobody is on
          </label>
          <div className="hint">
            The server shuts down to free its memory and starts again when someone joins, which takes 15-30 seconds
            while they wait. Start, Stop and Restart keep working: Stop puts it to sleep. Turn this on or off while the
            server is stopped.
          </div>
        </div>

        {s.enabled && (
          <>
            <div className="form-field">
              <label className="schedule-check">
                Sleep after
                <input
                  type="number"
                  className="schedule-hours"
                  min={1}
                  max={1440}
                  value={Math.round(s.sleepAfterSecs / 60)}
                  onChange={(e) => set("sleepAfterSecs", num(e.target.value, 1, 1440) * 60)}
                />
                minutes empty
              </label>
              <label className="schedule-check" style={{ marginTop: 6 }}>
                Stay awake at least
                <input
                  type="number"
                  className="schedule-hours"
                  min={0}
                  max={1440}
                  value={Math.round(s.minimumOnlineSecs / 60)}
                  onChange={(e) => set("minimumOnlineSecs", num(e.target.value, 0, 1440) * 60)}
                />
                minutes after waking
              </label>
              <label className="schedule-check" style={{ marginTop: 6 }}>
                Hold joining players up to
                <input
                  type="number"
                  className="schedule-hours"
                  min={5}
                  max={60}
                  value={s.holdSecs}
                  onChange={(e) => set("holdSecs", num(e.target.value, 5, 60))}
                />
                seconds while it wakes
              </label>
            </div>

            <div className="form-field">
              <label>Server list message while asleep</label>
              <input type="text" value={s.motdSleeping} onChange={(e) => set("motdSleeping", e.target.value)} />
              <div className="hint">§ colour codes work. Use \n for a second line.</div>
            </div>

            <div className="form-field">
              <label className="schedule-check">
                Players connect on port
                <input
                  type="number"
                  className="schedule-hours"
                  style={{ width: 80 }}
                  min={0}
                  max={65535}
                  value={s.publicPort || ""}
                  placeholder="auto"
                  onChange={(e) => set("publicPort", num(e.target.value, 0, 65535))}
                />
                , server runs on
                <input
                  type="number"
                  className="schedule-hours"
                  style={{ width: 80 }}
                  min={0}
                  max={65535}
                  value={s.backendPort || ""}
                  placeholder="auto"
                  onChange={(e) => set("backendPort", num(e.target.value, 0, 65535))}
                />
              </label>
              <div className="hint">Blank uses the server's current port, and that port + 10000 for the server itself.</div>
            </div>

            <div className="form-field">
              <label className="schedule-check">
                <input type="checkbox" checked={s.wakeWhitelist} onChange={(e) => set("wakeWhitelist", e.target.checked)} />
                Only whitelisted players can wake it (when the whitelist is on)
              </label>
              <label className="schedule-check" style={{ marginTop: 6 }}>
                <input type="checkbox" checked={s.realIps} onChange={(e) => set("realIps", e.target.checked)} />
                Pass players' real IPs to the server
              </label>
              <div className="hint">
                Needs the proxy-protocol-support mod set to trust 127.0.0.1. Without it every player shows as 127.0.0.1.
              </div>
            </div>
          </>
        )}

        {error && <div className="error-text">{error}</div>}

        <div className="modal-actions">
          <button className="ghost-btn" onClick={onClose}>
            Cancel
          </button>
          <button className="primary-btn" onClick={save} disabled={saving}>
            {saving ? "Saving…" : "Save"}
          </button>
        </div>
      </div>
    </div>
  );
}
