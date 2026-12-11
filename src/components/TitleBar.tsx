import React, { useState, useEffect, memo } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  Minus,
  Square,
  X,
  Copy,
  Zap,
  Power,
  RefreshCw,
  Clock,
} from "lucide-react";
import { formatSleepTimer } from "../types";

interface TitleBarProps {
  connected: boolean;
  deviceLabel: string;
  currentColorHex: string;
  isOff: boolean;
  onTogglePower: () => void;
  onStartOpenRgb: () => void;
  onStopArmoury: () => void;
  startingOpenRgb: boolean;
  sleepTimerSeconds: number | null;
  onCancelSleepTimer: () => void;
}

export const TitleBar: React.FC<TitleBarProps> = memo(function TitleBar({
  connected,
  deviceLabel,
  currentColorHex,
  isOff,
  onTogglePower,
  onStartOpenRgb,
  onStopArmoury,
  startingOpenRgb,
  sleepTimerSeconds,
  onCancelSleepTimer,
}) {
  const [isMaximized, setIsMaximized] = useState(false);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let disposed = false;

    const syncMaximized = async () => {
      try {
        const win = getCurrentWindow();
        const max = await win.isMaximized();
        if (!disposed) setIsMaximized(max);
      } catch {
        // Non-tauri dev environment
      }
    };

    syncMaximized();

    try {
      const win = getCurrentWindow();
      win
        .onResized(() => {
          syncMaximized();
        })
        .then((fn) => {
          if (disposed) fn();
          else unlisten = fn;
        })
        .catch(() => {});
    } catch {
      // Ignore
    }

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  const handleMinimize = async () => {
    try {
      await getCurrentWindow().minimize();
    } catch (e) {
      console.warn(e);
    }
  };

  const handleMaximize = async () => {
    try {
      const win = getCurrentWindow();
      await win.toggleMaximize();
      setIsMaximized(await win.isMaximized());
    } catch (e) {
      console.warn(e);
    }
  };

  const handleClose = async () => {
    try {
      // Destroys WebView2 cleanly to reclaim ~430 MB RAM while keeping Rust engine alive in tray.
      await invoke("hide_to_tray");
    } catch {
      try {
        await getCurrentWindow().close();
      } catch (e) {
        console.warn(e);
      }
    }
  };

  const handleMouseDown = async (e: React.MouseEvent) => {
    if (e.button !== 0) return;
    const target = e.target as HTMLElement;
    if (
      target.closest("button") ||
      target.closest("input") ||
      target.closest("a") ||
      target.closest("[role='button']")
    ) {
      return;
    }
    try {
      await getCurrentWindow().startDragging();
    } catch (err) {
      console.warn("startDragging error:", err);
    }
  };

  const sleepLabel = formatSleepTimer(sleepTimerSeconds);

  return (
    <header
      data-tauri-drag-region
      onMouseDown={handleMouseDown}
      onDoubleClick={handleMaximize}
      className="h-12 w-full select-none flex items-center justify-between px-3 border-b border-white/[0.08] bg-[#07090e] z-50 shrink-0 cursor-default"
    >
      {/* Left: Branding & Status Badge */}
      <div className="flex items-center gap-2.5 pointer-events-none min-w-0">
        <div
          className="h-7 w-7 rounded-lg flex items-center justify-center transition-all duration-700 relative overflow-hidden p-0.5 shrink-0"
          style={{
            backgroundColor: isOff ? "#1e293b" : `${currentColorHex}22`,
            boxShadow: isOff ? "none" : `0 0 16px ${currentColorHex}88`,
            border: `1px solid ${isOff ? "#334155" : currentColorHex}`,
          }}
        >
          <img
            src="/app-icon.png"
            alt="betterRGB"
            className="h-full w-full object-contain rounded"
          />
        </div>

        <div className="flex items-center gap-2 min-w-0">
          <span className="font-semibold text-xs tracking-tight bg-gradient-to-r from-white via-slate-200 to-slate-400 bg-clip-text text-transparent shrink-0">
            betterRGB
          </span>
          <span className="text-[10px] font-medium tracking-wide uppercase px-1.5 py-0.5 rounded bg-white/[0.06] border border-white/[0.08] text-slate-400 truncate max-w-[200px]">
            {deviceLabel}
          </span>
        </div>

        <div
          className={`flex items-center gap-1.5 px-2 py-0.5 rounded-full text-[10px] font-medium border ml-1 shrink-0 ${
            connected
              ? "bg-emerald-500/10 border-emerald-500/30 text-emerald-400"
              : "bg-amber-500/10 border-amber-500/30 text-amber-300"
          }`}
        >
          <div
            className={`h-1.5 w-1.5 rounded-full ${
              connected
                ? "bg-emerald-400 shadow-[0_0_6px_#34d399]"
                : "bg-amber-400"
            }`}
          />
          <span>{connected ? "SDK Connected" : "Connecting..."}</span>
        </div>

        {sleepLabel !== null && (
          <button
            onClick={onCancelSleepTimer}
            title="Click to cancel sleep timer"
            className="pointer-events-auto flex items-center gap-1 px-2 py-0.5 rounded-full bg-cyan-500/15 border border-cyan-500/30 text-cyan-300 text-[10px] hover:bg-cyan-500/25 transition-all cursor-pointer shrink-0"
          >
            <Clock className="h-3 w-3" />
            <span>Auto-Off: {sleepLabel}</span>
          </button>
        )}
      </div>

      {/* Center: Draggable Spacer */}
      <div data-tauri-drag-region className="flex-1 h-full" />

      {/* Right: Quick Action Pills & Window Controls */}
      <div className="flex items-center gap-1 shrink-0">
        {!connected && (
          <button
            onClick={onStartOpenRgb}
            disabled={startingOpenRgb}
            className="flex items-center gap-1 px-2.5 py-1 rounded-md bg-cyan-500/15 hover:bg-cyan-500/25 border border-cyan-500/30 text-cyan-300 text-xs font-medium transition-all mr-1 cursor-pointer disabled:opacity-50"
          >
            <Zap className="h-3 w-3" />
            <span>{startingOpenRgb ? "Starting..." : "Start OpenRGB"}</span>
          </button>
        )}

        <button
          onClick={onStopArmoury}
          title="Pause Asus LightingService if it conflicts with motherboard headers"
          className="flex items-center gap-1 px-2 py-1 rounded-md bg-white/[0.04] hover:bg-white/[0.08] border border-white/[0.06] text-slate-400 hover:text-slate-200 text-xs transition-all cursor-pointer mr-1"
        >
          <RefreshCw className="h-3 w-3" />
          <span className="text-[11px]">Free Headers</span>
        </button>

        <button
          onClick={onTogglePower}
          title={isOff ? "Turn Lighting ON" : "Instant Blackout (Turn OFF)"}
          className={`flex items-center gap-1 px-2.5 py-1 rounded-md border text-xs font-semibold transition-all cursor-pointer mr-2 ${
            isOff
              ? "bg-red-500/15 border-red-500/30 text-red-400 hover:bg-red-500/25"
              : "bg-white/[0.06] border-white/[0.1] text-slate-300 hover:text-white hover:bg-white/[0.1]"
          }`}
        >
          <Power className="h-3 w-3" />
          <span className="text-[11px]">{isOff ? "LEDs OFF" : "Blackout"}</span>
        </button>

        <div className="flex items-center">
          <button
            onClick={handleMinimize}
            className="h-8 w-8 flex items-center justify-center rounded text-slate-400 hover:text-white hover:bg-white/[0.08] transition-colors cursor-pointer"
            title="Minimize"
          >
            <Minus className="h-3.5 w-3.5" />
          </button>

          <button
            onClick={handleMaximize}
            className="h-8 w-8 flex items-center justify-center rounded text-slate-400 hover:text-white hover:bg-white/[0.08] transition-colors cursor-pointer"
            title={isMaximized ? "Restore" : "Maximize"}
          >
            {isMaximized ? (
              <Copy className="h-3 w-3" />
            ) : (
              <Square className="h-3 w-3" />
            )}
          </button>

          <button
            onClick={handleClose}
            className="h-8 w-8 flex items-center justify-center rounded text-slate-400 hover:text-white hover:bg-red-600 transition-colors cursor-pointer"
            title="Close to Tray (Frees WebView RAM)"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>
    </header>
  );
});
