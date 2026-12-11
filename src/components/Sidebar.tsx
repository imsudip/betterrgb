import React, { memo } from "react";
import {
  Activity,
  Clock,
  Code,
  Cpu,
  Gamepad2,
  Thermometer,
} from "lucide-react";
import { AudioMeterCard } from "./AudioMeterCard";
import { formatSleepTimer, rgbToHex, type AppStatePayload, type TabId } from "../types";

interface SidebarProps {
  activeTab: TabId;
  onTabChange: (tab: TabId) => void;
  state: AppStatePayload;
  onSensitivityChange: (val: number) => void;
  onStartSleepTimer: (minutes: number) => void;
}

const TABS: { id: TabId; label: string; amber?: boolean }[] = [
  { id: "lighting", label: "Lighting" },
  { id: "profiles", label: "Profiles" },
  { id: "diagnostics", label: "Health" },
  { id: "debug", label: "Debug", amber: true },
  { id: "settings", label: "Settings" },
];

export const Sidebar: React.FC<SidebarProps> = memo(function Sidebar({
  activeTab,
  onTabChange,
  state,
  onSensitivityChange,
  onStartSleepTimer,
}) {
  const audioActive = state.active_mode === "visualizer";
  const telemetryActive =
    state.active_mode === "thermal" || state.active_mode === "gaming";
  const sleepLabel = formatSleepTimer(state.sleep_timer_remaining_secs);
  const sleepMinsApprox =
    state.sleep_timer_remaining_secs !== null
      ? Math.ceil(state.sleep_timer_remaining_secs / 60)
      : null;

  return (
    <aside className="w-80 border-r border-white/[0.08] bg-[#090d16] flex flex-col justify-between p-4 shrink-0 overflow-y-auto">
      <div className="flex flex-col gap-4">
        {/* Nav Switcher */}
        <div className="flex rounded-xl bg-slate-950/70 p-1 border border-white/[0.06]">
          {TABS.map((t) => {
            const active = activeTab === t.id;
            return (
              <button
                key={t.id}
                onClick={() => onTabChange(t.id)}
                className={`flex-1 py-1.5 rounded-lg text-xs font-semibold transition-all cursor-pointer ${
                  active
                    ? t.amber
                      ? "bg-amber-500/20 text-amber-300 shadow-[0_0_12px_rgba(245,158,11,0.2)] border border-amber-500/30"
                      : "bg-cyan-500/20 text-cyan-300 shadow-[0_0_12px_rgba(0,210,255,0.2)] border border-cyan-500/30"
                    : "text-slate-400 hover:text-white"
                }`}
              >
                {t.label}
              </button>
            );
          })}
        </div>

        {/* Context & Focused App Card */}
        <div className="rounded-xl border border-white/[0.06] bg-slate-950/70 p-3.5">
          <div className="flex items-center justify-between text-[11px] font-medium text-slate-400 mb-1.5">
            <span className="flex items-center gap-1.5">
              <Activity className="h-3.5 w-3.5 text-cyan-400" />
              Active Window Sensing
            </span>
            <span
              className={`px-1.5 py-0.5 rounded text-[10px] font-semibold border ${
                state.is_coding_detected
                  ? "bg-sky-500/10 border-sky-500/30 text-sky-300"
                  : state.is_gaming_detected
                    ? "bg-red-500/10 border-red-500/30 text-red-300"
                    : "bg-white/[0.04] border-white/[0.08] text-slate-400"
              }`}
            >
              {state.is_coding_detected
                ? "Code"
                : state.is_gaming_detected
                  ? "Game"
                  : "Desktop"}
            </span>
          </div>
          <div className="text-xs font-semibold text-white truncate flex items-center justify-between gap-2">
            <div className="flex items-center gap-2 truncate flex-1">
              {state.is_coding_detected ? (
                <Code className="h-4 w-4 text-sky-400 shrink-0" />
              ) : state.is_gaming_detected ? (
                <Gamepad2 className="h-4 w-4 text-red-400 shrink-0" />
              ) : (
                <Activity className="h-4 w-4 text-slate-400 shrink-0" />
              )}
              <span className="truncate">
                {state.active_app || "Explorer / Desktop"}
              </span>
            </div>
            {state.app_color && (
              <div
                className="h-2.5 w-2.5 rounded-full shrink-0 border border-white/20 transition-all duration-500"
                title={`Extracted App Logo Color: ${rgbToHex(state.app_color.r, state.app_color.g, state.app_color.b)}`}
                style={{
                  backgroundColor: rgbToHex(
                    state.app_color.r,
                    state.app_color.g,
                    state.app_color.b,
                  ),
                  boxShadow: `0 0 8px ${rgbToHex(state.app_color.r, state.app_color.g, state.app_color.b)}`,
                }}
              />
            )}
          </div>
        </div>

        {/* CPU Temperature */}
        <div className="rounded-xl border border-white/[0.06] bg-slate-950/70 p-3.5">
          <div className="flex items-center justify-between">
            <span className="text-[11px] font-medium text-slate-400 flex items-center gap-1.5">
              <Thermometer className="h-3.5 w-3.5 text-amber-400" />
              CPU Temperature
            </span>
            <span
              className={`text-lg font-bold tabular-nums ${
                state.cpu_temp === null
                  ? "text-slate-500"
                  : state.cpu_temp > 75
                    ? "text-red-400"
                    : state.cpu_temp > 60
                      ? "text-amber-400"
                      : "text-emerald-400"
              }`}
              title={
                state.cpu_temp === null
                  ? "No CPU temperature sensor is available on this system"
                  : undefined
              }
            >
              {state.cpu_temp === null
                ? "N/A"
                : `${Math.round(state.cpu_temp)}°C`}
            </span>
          </div>
        </div>

        {telemetryActive && (
          <div className="rounded-xl border border-white/[0.06] bg-slate-950/70 p-3.5">
            <div className="flex items-center justify-between">
              <span className="text-[11px] font-medium text-slate-400 flex items-center gap-1.5">
                <Cpu className="h-3.5 w-3.5 text-cyan-400" />
                CPU Utilization
              </span>
              <span className="text-lg font-bold tabular-nums text-cyan-300">
                {Math.round(state.cpu_usage)}%
              </span>
            </div>
          </div>
        )}

        {/* Isolated 60 Hz audio meter — never causes App re-renders */}
        {audioActive && (
          <AudioMeterCard
            sensitivity={state.audio_sensitivity}
            onSensitivityChange={onSensitivityChange}
          />
        )}
      </div>

      {/* Rust-managed Auto-Off Sleep Timer */}
      <div className="pt-3 border-t border-white/[0.06] flex flex-col gap-1.5">
        <div className="flex items-center justify-between text-[11px] text-slate-400 font-medium">
          <span className="flex items-center gap-1">
            <Clock className="h-3 w-3 text-cyan-400" />
            Auto-Off Sleep Timer
          </span>
          {sleepLabel !== null && (
            <span className="text-[10px] font-semibold text-cyan-300">
              {sleepLabel} left
            </span>
          )}
        </div>
        <div className="grid grid-cols-4 gap-1">
          {[15, 30, 60, 120].map((mins) => (
            <button
              key={mins}
              onClick={() => onStartSleepTimer(mins)}
              className={`py-1 text-[10px] font-medium rounded border transition-all cursor-pointer ${
                sleepMinsApprox === mins
                  ? "border-cyan-400 bg-cyan-500/20 text-cyan-300"
                  : "border-white/[0.06] bg-white/[0.02] text-slate-400 hover:text-white hover:bg-white/[0.06]"
              }`}
            >
              {mins >= 60 ? `${mins / 60}h` : `${mins}m`}
            </button>
          ))}
        </div>
      </div>
    </aside>
  );
});
