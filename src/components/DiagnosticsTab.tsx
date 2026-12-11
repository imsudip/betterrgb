import React, { memo } from "react";
import { CheckCircle2, RefreshCw, Wrench, Zap } from "lucide-react";
import { SpotlightCard } from "./SpotlightCard";
import type { AppStatePayload } from "../types";

interface DiagnosticsTabProps {
  state: AppStatePayload;
  startingOpenRgb: boolean;
  onStartOpenRgb: (fullScan?: boolean) => void;
  onStopArmoury: () => void;
  onPingHardware: () => void;
}

export const DiagnosticsTab: React.FC<DiagnosticsTabProps> = memo(
  function DiagnosticsTab({
    state,
    startingOpenRgb,
    onStartOpenRgb,
    onStopArmoury,
    onPingHardware,
  }) {
    const totalLeds = state.devices.reduce((acc, d) => acc + d.led_count, 0);

    return (
      <div className="flex flex-col gap-5">
        <div>
          <h2 className="text-base font-bold text-white">
            Hardware Health & Diagnostics
          </h2>
          <p className="text-xs text-slate-400">
            Real-time status of lighting interfaces, OpenRGB background server,
            and conflict detection.
          </p>
        </div>

        {/* Status Grid */}
        <div className="grid grid-cols-2 gap-4">
          <SpotlightCard className="p-4 flex flex-col gap-3">
            <div className="flex items-center justify-between">
              <span className="font-bold text-sm text-white flex items-center gap-2">
                <Zap className="h-4 w-4 text-cyan-400" />
                OpenRGB Local Server
              </span>
              <span
                className={`text-xs px-2 py-0.5 rounded-full border font-semibold ${
                  state.connected
                    ? "border-emerald-500/30 bg-emerald-500/10 text-emerald-400"
                    : "border-amber-500/30 bg-amber-500/10 text-amber-300"
                }`}
              >
                {state.connected ? "Listening (Port 6742)" : "Disconnected"}
              </span>
            </div>
            <p className="text-xs text-slate-400 leading-relaxed">
              Coalesced TCP_NODELAY socket using zone-targeted updates (target:{" "}
              <span className="text-cyan-300 font-mono">
                {state.target_fps} FPS
              </span>
              , live:{" "}
              <span className="text-emerald-300 font-mono">
                {state.actual_fps.toFixed(1)} Hz
              </span>
              ).
            </p>
            <div className="flex gap-2 mt-1">
              <button
                onClick={() => onStartOpenRgb(false)}
                disabled={startingOpenRgb || state.connected}
                className="flex-1 py-1.5 rounded-lg border border-cyan-500/30 bg-cyan-500/15 text-cyan-300 text-xs font-semibold hover:bg-cyan-500/25 disabled:opacity-40 cursor-pointer"
              >
                {state.connected ? "Connected & Active" : "Fast Start OpenRGB"}
              </button>
              {!state.connected && (
                <button
                  onClick={() => onStartOpenRgb(true)}
                  disabled={startingOpenRgb}
                  title="Launch OpenRGB with all ~1,891 detectors enabled (slower startup)"
                  className="px-3 py-1.5 rounded-lg border border-white/[0.1] bg-white/[0.04] text-slate-300 text-xs font-semibold hover:bg-white/[0.08] disabled:opacity-40 cursor-pointer"
                >
                  Full Scan
                </button>
              )}
            </div>
          </SpotlightCard>

          <SpotlightCard className="p-4 flex flex-col gap-3">
            <div className="flex items-center justify-between">
              <span className="font-bold text-sm text-white flex items-center gap-2">
                <RefreshCw className="h-4 w-4 text-violet-400" />
                Asus Armoury Crate Shield
              </span>
              <span className="text-xs px-2 py-0.5 rounded-full border border-violet-500/30 bg-violet-500/10 text-violet-300 font-semibold">
                Shield Ready
              </span>
            </div>
            <p className="text-xs text-slate-400 leading-relaxed">
              If Asus LightingService locks the motherboard USB HID device, use
              this to pause background conflict services.
            </p>
            <button
              onClick={onStopArmoury}
              className="mt-1 py-1.5 rounded-lg border border-violet-500/30 bg-violet-500/15 text-violet-300 text-xs font-semibold hover:bg-violet-500/25 cursor-pointer"
            >
              Pause Asus LightingService
            </button>
          </SpotlightCard>
        </div>

        {/* Non-destructive Rust-side Hardware Ping Card */}
        <div className="glass-panel rounded-2xl p-5 flex items-center justify-between">
          <div>
            <h4 className="font-bold text-sm text-white flex items-center gap-2">
              <Wrench className="h-4 w-4 text-cyan-400" />
              Interactive Hardware Ping Pulse
            </h4>
            <p className="text-xs text-slate-400 mt-0.5">
              Flashes all {totalLeds || state.led_count} detected LEDs in white
              for 0.7s without altering your active mode or color.
            </p>
          </div>
          <button
            onClick={onPingHardware}
            className="px-4 py-2 rounded-xl bg-cyan-500/20 hover:bg-cyan-500/30 border border-cyan-400/40 text-cyan-300 text-xs font-bold transition-all cursor-pointer shrink-0"
          >
            Send Test Ping Pulse
          </button>
        </div>

        {/* Connected Hardware Device Info */}
        <div className="glass-panel rounded-2xl p-5 flex flex-col gap-3">
          <span className="text-xs font-bold uppercase tracking-wider text-slate-400 flex items-center gap-1.5">
            <CheckCircle2 className="h-4 w-4 text-emerald-400" />
            Detected RGB Controllers
          </span>
          {state.devices.length === 0 ? (
            <div className="text-xs text-slate-500">
              Scanning for controllers...
            </div>
          ) : (
            state.devices.map((dev) => (
              <div
                key={dev.id}
                className="rounded-xl bg-slate-950/60 p-3 border border-white/[0.06] flex flex-col gap-2"
              >
                <div className="flex items-center justify-between">
                  <div>
                    <div className="font-semibold text-xs text-white">
                      {dev.name}
                    </div>
                    <div className="text-[11px] text-slate-400">
                      ID #{dev.id} • {dev.vendor || "Unknown"} • {dev.led_count}{" "}
                      Total Addressable LEDs
                    </div>
                  </div>
                  <span className="text-[11px] px-2 py-0.5 rounded bg-emerald-500/10 border border-emerald-500/30 text-emerald-400 font-medium">
                    Device Synchronized
                  </span>
                </div>

                {dev.zones && dev.zones.length > 0 && (
                  <div className="flex flex-col gap-1 pt-1 border-t border-white/[0.06]">
                    {dev.zones.map((z) => {
                      const isTargeted =
                        state.target_zone === null ||
                        state.target_zone === z.id;
                      return (
                        <div
                          key={z.id}
                          className="flex items-center justify-between text-[11px]"
                        >
                          <span className="text-slate-400 truncate flex items-center gap-1.5">
                            Zone {z.id}: {z.name || "(unnamed)"}
                            {isTargeted && (
                              <span className="text-[9px] px-1.5 py-0.2 rounded bg-cyan-500/15 border border-cyan-500/30 text-cyan-300">
                                Active
                              </span>
                            )}
                          </span>
                          <span className="font-mono text-cyan-300 shrink-0 ml-2">
                            {z.leds_count} LEDs
                            <span className="text-slate-500">
                              {" "}
                              (min {z.leds_min} / max {z.leds_max})
                            </span>
                          </span>
                        </div>
                      );
                    })}
                  </div>
                )}
              </div>
            ))
          )}
        </div>
      </div>
    );
  },
);
