import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";
import { useEffect, useRef } from "react";

const THEME = { background: "#0d1117", foreground: "#e6edf3", cursor: "#e6edf3", selectionBackground: "#264f78" };
const encoder = new TextEncoder();

interface Props {
  sessionId: string;
  /** Focus the terminal when it first appears. */
  shouldFocus: boolean;
}

/**
 * One browser terminal attached to a daemon-owned session. Closing it never stops the session;
 * reconnecting replays recent output, so the screen is rebuilt from scratch on every connection.
 */
export function TerminalView({ sessionId, shouldFocus }: Props) {
  const hostRef = useRef<HTMLDivElement>(null);
  // Only the first render decides focus; later changes must not tear down a live connection.
  const shouldFocusRef = useRef(shouldFocus);

  useEffect(() => {
    const host = hostRef.current;
    if (!host) return;

    const terminal = new Terminal({ cursorBlink: true, fontSize: 13, fontFamily: "ui-monospace, 'JetBrains Mono', Menlo, Consolas, monospace", scrollback: 5000, theme: THEME });
    const fit = new FitAddon();
    terminal.loadAddon(fit);
    terminal.open(host);
    fit.fit();
    if (shouldFocusRef.current) terminal.focus();

    let socket: WebSocket | null = null;
    let retryTimer: number | undefined;
    let attempt = 0;
    let isDisposed = false;
    let hasExited = false;

    const sendSize = () => {
      if (socket?.readyState === WebSocket.OPEN) socket.send(JSON.stringify({ cols: terminal.cols, rows: terminal.rows }));
    };

    const connect = () => {
      const scheme = window.location.protocol === "https:" ? "wss" : "ws";
      const current = new WebSocket(`${scheme}://${window.location.host}/api/sessions/${sessionId}/ws`);
      socket = current;
      current.binaryType = "arraybuffer";
      current.onopen = () => {
        attempt = 0;
        terminal.reset();
        fit.fit();
        sendSize();
      };
      current.onmessage = (event: MessageEvent<string | ArrayBuffer>) => {
        if (typeof event.data === "string") {
          const message = JSON.parse(event.data) as { exit?: number };
          if (message.exit !== undefined) {
            hasExited = true;
            terminal.write(`\r\n\x1b[2m[process exited with code ${message.exit}]\x1b[0m\r\n`);
          }
        } else {
          terminal.write(new Uint8Array(event.data));
        }
      };
      current.onclose = () => {
        if (isDisposed || hasExited) return;
        retryTimer = window.setTimeout(connect, Math.min(500 * 2 ** attempt++, 5000));
      };
    };

    const input = terminal.onData((data) => {
      if (socket?.readyState === WebSocket.OPEN) socket.send(encoder.encode(data));
    });
    const resize = terminal.onResize(sendSize);
    const observer = new ResizeObserver(() => fit.fit());
    observer.observe(host);
    connect();

    return () => {
      isDisposed = true;
      window.clearTimeout(retryTimer);
      observer.disconnect();
      input.dispose();
      resize.dispose();
      socket?.close();
      terminal.dispose();
    };
  }, [sessionId]);

  return <div ref={hostRef} className="terminal" />;
}
