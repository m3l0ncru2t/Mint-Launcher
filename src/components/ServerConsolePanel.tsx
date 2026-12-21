import { useEffect, useMemo, useState } from "react";

const MAX_SHOWN = 1500;
import { api } from "../api";
import { useAutoFollow } from "../hooks/useAutoFollow";
import { isMintPollLine } from "../lib/consoleFilter";
import { setVisibleInterval } from "../lib/visibleInterval";

interface Props {
  instanceId: string;
  logLines: string[];
  isRunning: boolean;
}

export function ServerConsolePanel({ instanceId, logLines, isRunning }: Props) {
  const [copied, setCopied] = useState(false);
  const [command, setCommand] = useState("");
  const [sendingCommand, setSendingCommand] = useState(false);
  const [error, setError] = useState<string | null>(null);

  // A "This instance isn't a running server" error from before a Stop/Start
  // cycle would otherwise stick around forever - nothing previously cleared
  // it except clicking Send again, even though the console is perfectly
  // usable again the moment the server comes back up.
  useEffect(() => {
    if (isRunning) setError(null);
  }, [isRunning]);

  // A server that was already running before Mint itself last restarted has
  // no live output stream - its stdout pipe belonged to the old process
  // instance, which is gone. `logLines` stays empty forever for it even
  // though the server is genuinely running (same underlying issue as the
  // pid-vs-progress desync fixed in InstanceDetail). Falling back to tailing
  // the same logs/latest.log the Logs tab reads gives it something real to
  // show instead of a permanently blank console.
  const hasLiveLines = logLines.length > 0;
  const [fallbackContent, setFallbackContent] = useState("");
  // Kept as a filtered *array*, not one big joined/rejoined string - a
  // single text blob has to be entirely rebuilt and repainted on every
  // incoming line (worse the more a busy server had logged, even capped at
  // 5000 lines), where one <div> per line below lets the DOM just append the
  // new ones. Still re-filters from scratch on every change rather than
  // incrementally (simpler, and cheap: a regex test per line, no string
  // copying), which is what the memo here guards against redoing on
  // unrelated re-renders (TPS/stats/player-count polling in InstanceDetail
  // fires every few seconds).
  const displayLines = useMemo(
    // (only the newest MAX_SHOWN: thousands of line <div>s made switching to this tab, and
    // every new line, slow - Copy still copies what's shown)
    () => (hasLiveLines ? logLines : fallbackContent.split("\n")).filter((line) => !isMintPollLine(line)).slice(-MAX_SHOWN),
    [hasLiveLines, logLines, fallbackContent],
  );

  useEffect(() => {
    if (hasLiveLines || !isRunning) {
      setFallbackContent("");
      return;
    }
    let cancelled = false;
    function poll() {
      api
        .readLogFile(instanceId, "latest.log", 256 * 1024)
        .then((text) => !cancelled && setFallbackContent(text))
        .catch(() => !cancelled && setFallbackContent(""));
    }
    poll();
    const stopInterval = setVisibleInterval(poll, 2000);
    return () => {
      cancelled = true;
      stopInterval();
    };
  }, [instanceId, isRunning, hasLiveLines]);

  // Only snaps to the bottom while auto-follow is on - otherwise scrolling
  // up to read past output would keep getting yanked back down by the next
  // line. Turns itself off/on as the user scrolls away from/back to the
  // bottom, same as a normal chat window - see useAutoFollow.
  const { ref: logRef, autoFollow, setAutoFollow, onScroll } = useAutoFollow<HTMLDivElement>(displayLines);

  async function handleCopy() {
    await navigator.clipboard.writeText(displayLines.join("\n"));
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  }

  async function handleSendCommand() {
    if (!command.trim()) return;
    setSendingCommand(true);
    setError(null);
    try {
      await api.sendInstanceCommand(instanceId, command.trim());
      setCommand("");
    } catch (e) {
      setError(String(e));
    } finally {
      setSendingCommand(false);
    }
  }

  return (
    <>
      <div className="panel-header">
        <h4>Console</h4>
        <div className="panel-actions">
          <button
            className={`ghost-btn small${autoFollow ? " selected" : ""}`}
            onClick={() => setAutoFollow((f) => !f)}
            title={autoFollow ? "New output keeps scrolling this into view" : "Scrolling stays put as new output arrives"}
          >
            Auto-follow
          </button>
          <button className="ghost-btn small" onClick={handleCopy} disabled={displayLines.length === 0}>
            {copied ? "Copied!" : "Copy"}
          </button>
        </div>
      </div>
      <div className="log-console" ref={logRef} onScroll={onScroll}>
        {displayLines.length === 0 ? (
          <span className="placeholder">Server output will appear here once you hit Start.</span>
        ) : (
          displayLines.map((line, i) => <div key={i}>{line}</div>)
        )}
      </div>
      {error && <div className="error-text">{error}</div>}
      {isRunning && (
        <div className="server-command-bar">
          <input
            type="text"
            placeholder="Type a server command…"
            value={command}
            onChange={(e) => setCommand(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") handleSendCommand();
            }}
            disabled={sendingCommand}
          />
          <button
            className="ghost-btn small"
            onClick={handleSendCommand}
            disabled={sendingCommand || !command.trim()}
          >
            Send
          </button>
        </div>
      )}
    </>
  );
}
