import React, { memo } from "react";
import { Layers, Type, Volume2, Wrench } from "lucide-react";
import { SpotlightCard } from "./SpotlightCard";
import { GameConsolePanel, MarqueePreview } from "./GamePreview";
import {
  DEBUG_PATTERNS,
  type AppStatePayload,
  type PanelLayout,
} from "../types";

interface DebugTabProps {
  state: AppStatePayload;
  debugIndex: number;
  debugPaused: boolean;
  onIndexFocusChange: (focused: boolean) => void;
  marqueeText: string;
  marqueeSpeed: number;
  onMarqueeFocusChange: (focused: boolean) => void;
  onSetMode: (mode: string) => void;
  onLedCountChange: (count: number) => void;
  onLaneChange: (patch: Partial<PanelLayout>) => void;
  onVizStyleChange: (style: string) => void;
  onMarqueeTextChange: (text: string) => void;
  onMarqueeSpeedChange: (speed: number) => void;
  onGameSpeedChange: (speed: number) => void;
  onSetDebugPattern: (pattern: string) => void;
  onSetDebugIndex: (index: number) => void;
  onToggleDebugPause: () => void;
  onShowToast: (msg: string) => void;
}

export const DebugTab: React.FC<DebugTabProps> = memo(function DebugTab({
  state,
  debugIndex,
  debugPaused,
  onIndexFocusChange,
  marqueeText,
  marqueeSpeed,
  onMarqueeFocusChange,
  onSetMode,
  onLedCountChange,
  onLaneChange,
  onVizStyleChange,
  onMarqueeTextChange,
  onMarqueeSpeedChange,
  onGameSpeedChange,
  onSetDebugPattern,
  onSetDebugIndex,
  onToggleDebugPause,
  onShowToast,
}) {
  const laneConfig = state.layout;
  const isGameMode =
    state.active_mode === "snake" || state.active_mode === "tetris";

  return (
    <div className="flex flex-col gap-5">
      <div className="flex items-start justify-between gap-4">
        <div>
          <h2 className="text-base font-bold text-white flex items-center gap-2">
            <Wrench className="h-4 w-4 text-amber-400" />
            LED Debug & Wiring Test
          </h2>
          <p className="text-xs text-slate-400 mt-1">
            Drive the hardware directly to measure the real LED count and work
            out how the channels are wired.
          </p>
        </div>
        <button
          onClick={() => onSetDebugPattern("off")}
          className={`px-4 py-2 rounded-xl border text-xs font-bold transition-all cursor-pointer shrink-0 ${
            state.debug !== "off"
              ? "border-red-500/50 bg-red-500/20 text-red-300 hover:bg-red-500/30"
              : "border-white/[0.08] bg-white/[0.04] text-slate-400"
          }`}
        >
          {state.debug !== "off" ? "Stop Test" : "Test Inactive"}
        </button>
      </div>

      {/* Live test status */}
      {state.debug !== "off" && (
        <div className="rounded-xl border border-amber-500/30 bg-amber-500/10 px-4 py-3 flex items-center gap-3">
          <span className="h-2 w-2 rounded-full bg-amber-400 shrink-0" />
          <span className="text-xs text-amber-200">
            Test pattern active:{" "}
            <span className="font-bold">
              {DEBUG_PATTERNS.find((p) => p.id === state.debug)?.name ??
                state.debug}
            </span>
            {(state.debug === "single" || state.debug === "snake") && (
              <>
                {" "}
                — LED index{" "}
                <span className="font-mono font-bold">{debugIndex}</span>
                {state.debug === "snake" && (
                  <span className="text-amber-300/80">
                    {debugPaused ? " (paused)" : " (travelling)"}
                  </span>
                )}
              </>
            )}
            . Normal lighting is suspended.
          </span>
        </div>
      )}

      {/* LED count control */}
      <div className="glass-panel rounded-2xl p-5 flex flex-col gap-4">
        <div className="flex items-center justify-between">
          <span className="text-xs font-bold uppercase tracking-wider text-slate-300 flex items-center gap-1.5">
            <Layers className="h-3.5 w-3.5 text-cyan-400" />
            Total LED Count
          </span>
          <span className="text-sm font-bold font-mono text-cyan-300">
            {state.led_count}
          </span>
        </div>

        <input
          type="range"
          min={1}
          max={480}
          step={1}
          value={state.led_count}
          onChange={(e) => onLedCountChange(parseInt(e.target.value, 10) || 1)}
          className="w-full cursor-pointer"
        />

        <div className="flex items-center gap-2">
          <input
            type="number"
            min={1}
            max={480}
            value={state.led_count}
            onChange={(e) =>
              onLedCountChange(parseInt(e.target.value, 10) || 1)
            }
            className="w-20 px-2 py-1 rounded-lg bg-slate-950 border border-white/[0.1] text-xs font-mono text-cyan-300 text-center"
          />
          <button
            onClick={() => onLedCountChange(Math.max(1, state.led_count - 1))}
            className="h-8 w-8 rounded-lg border border-white/[0.1] bg-white/[0.04] text-slate-300 hover:bg-white/[0.08] font-bold cursor-pointer"
          >
            −
          </button>
          <button
            onClick={() => onLedCountChange(Math.min(480, state.led_count + 1))}
            className="h-8 w-8 rounded-lg border border-white/[0.1] bg-white/[0.04] text-slate-300 hover:bg-white/[0.08] font-bold cursor-pointer"
          >
            +
          </button>
          <div className="flex items-center gap-1.5 flex-1 justify-end">
            {[13, 39, 40, 78, 120].map((count) => (
              <button
                key={count}
                onClick={() => onLedCountChange(count)}
                className={`px-2 py-1 text-[10px] rounded border font-medium transition-all cursor-pointer ${
                  state.led_count === count
                    ? "border-cyan-400 bg-cyan-500/20 text-cyan-300"
                    : "border-white/[0.06] bg-white/[0.02] text-slate-400 hover:text-white hover:bg-white/[0.06]"
                }`}
              >
                {count}
              </button>
            ))}
          </div>
        </div>
      </div>

      {/* LED Grid */}
      <div className="glass-panel rounded-2xl p-5 flex flex-col gap-4">
        <div className="flex items-center justify-between">
          <span className="text-xs font-bold uppercase tracking-wider text-slate-300 flex items-center gap-1.5">
            <Layers className="h-3.5 w-3.5 text-emerald-400" />
            LED Grid
          </span>
          <span className="text-[11px] text-slate-500">
            {laneConfig.lanes} lanes × {laneConfig.leds_per_lane} rows (first
            index {laneConfig.first_index})
          </span>
        </div>

        <div className="grid grid-cols-3 gap-3">
          <div className="flex flex-col gap-1">
            <label className="text-[10px] text-slate-400">Lanes</label>
            <input
              type="number"
              min={1}
              max={16}
              value={laneConfig.lanes}
              onChange={(e) =>
                onLaneChange({
                  lanes: Math.max(1, parseInt(e.target.value, 10) || 1),
                })
              }
              className="px-2 py-1 rounded-lg bg-slate-950 border border-white/[0.1] text-xs font-mono text-emerald-300 text-center"
            />
          </div>
          <div className="flex flex-col gap-1">
            <label className="text-[10px] text-slate-400">LEDs / lane</label>
            <input
              type="number"
              min={1}
              max={120}
              value={laneConfig.leds_per_lane}
              onChange={(e) =>
                onLaneChange({
                  leds_per_lane: Math.max(1, parseInt(e.target.value, 10) || 1),
                })
              }
              className="px-2 py-1 rounded-lg bg-slate-950 border border-white/[0.1] text-xs font-mono text-emerald-300 text-center"
            />
          </div>
          <div className="flex flex-col gap-1">
            <label className="text-[10px] text-slate-400">First index</label>
            <input
              type="number"
              min={0}
              max={63}
              value={laneConfig.first_index}
              onChange={(e) =>
                onLaneChange({
                  first_index: Math.max(0, parseInt(e.target.value, 10) || 0),
                })
              }
              className="px-2 py-1 rounded-lg bg-slate-950 border border-white/[0.1] text-xs font-mono text-emerald-300 text-center"
            />
          </div>
        </div>

        <div className="grid grid-cols-2 gap-3">
          <div className="flex flex-col gap-1.5">
            <label className="text-[10px] text-slate-400">Lane direction</label>
            <div className="grid grid-cols-2 gap-1.5">
              <button
                onClick={() => onLaneChange({ serpentine: false })}
                className={`py-1.5 rounded-lg border text-[11px] font-semibold transition-all cursor-pointer ${
                  !laneConfig.serpentine
                    ? "border-emerald-400 bg-emerald-500/20 text-emerald-300"
                    : "border-white/[0.06] bg-white/[0.02] text-slate-400 hover:text-white hover:bg-white/[0.06]"
                }`}
              >
                All bottom → top
              </button>
              <button
                onClick={() => onLaneChange({ serpentine: true })}
                className={`py-1.5 rounded-lg border text-[11px] font-semibold transition-all cursor-pointer ${
                  laneConfig.serpentine
                    ? "border-emerald-400 bg-emerald-500/20 text-emerald-300"
                    : "border-white/[0.06] bg-white/[0.02] text-slate-400 hover:text-white hover:bg-white/[0.06]"
                }`}
              >
                Serpentine
              </button>
            </div>
          </div>

          <div className="flex flex-col gap-1.5">
            <label className="text-[10px] text-slate-400">
              Spectrum orientation
            </label>
            <div className="grid grid-cols-2 gap-1.5">
              <button
                onClick={() => onLaneChange({ bass_at_top: false })}
                className={`py-1.5 rounded-lg border text-[11px] font-semibold transition-all cursor-pointer ${
                  !laneConfig.bass_at_top
                    ? "border-violet-400 bg-violet-500/20 text-violet-300"
                    : "border-white/[0.06] bg-white/[0.02] text-slate-400 hover:text-white hover:bg-white/[0.06]"
                }`}
              >
                Bass at bottom
              </button>
              <button
                onClick={() => onLaneChange({ bass_at_top: true })}
                className={`py-1.5 rounded-lg border text-[11px] font-semibold transition-all cursor-pointer ${
                  laneConfig.bass_at_top
                    ? "border-violet-400 bg-violet-500/20 text-violet-300"
                    : "border-white/[0.06] bg-white/[0.02] text-slate-400 hover:text-white hover:bg-white/[0.06]"
                }`}
              >
                Bass at top
              </button>
            </div>
          </div>
        </div>
      </div>

      {/* Visualizer style picker */}
      <div className="glass-panel rounded-2xl p-5 flex flex-col gap-3">
        <span className="text-xs font-bold uppercase tracking-wider text-slate-300 flex items-center gap-1.5">
          <Volume2 className="h-3.5 w-3.5 text-violet-400" />
          Visualizer Style
        </span>
        <div className="grid grid-cols-3 gap-2">
          {[
            { id: "columns", label: "Bars" },
            { id: "rows", label: "Rows" },
            { id: "bloom", label: "Bloom" },
          ].map((s) => (
            <button
              key={s.id}
              onClick={() => onVizStyleChange(s.id)}
              className={`py-2 rounded-lg border text-xs font-semibold transition-all cursor-pointer ${
                state.viz_style === s.id
                  ? "border-violet-400 bg-violet-500/20 text-violet-300"
                  : "border-white/[0.06] bg-white/[0.02] text-slate-400 hover:text-white hover:bg-white/[0.06]"
              }`}
            >
              {s.label}
            </button>
          ))}
        </div>
      </div>

      {/* Marquee message */}
      <div className="glass-panel rounded-2xl p-5 flex flex-col gap-4">
        <div className="flex items-center justify-between">
          <span className="text-xs font-bold uppercase tracking-wider text-slate-300 flex items-center gap-1.5">
            <Type className="h-3.5 w-3.5 text-pink-400" />
            Scrolling Message
          </span>
          <button
            onClick={() => {
              onSetMode("text");
              onShowToast("Scrolling message mode active");
            }}
            className={`px-3 py-1 rounded-lg border text-[11px] font-semibold transition-all cursor-pointer ${
              state.active_mode === "text"
                ? "border-pink-400 bg-pink-500/20 text-pink-300"
                : "border-white/[0.1] bg-white/[0.04] text-slate-300 hover:bg-white/[0.08]"
            }`}
          >
            {state.active_mode === "text" ? "Running" : "Run"}
          </button>
        </div>

        <input
          type="text"
          value={marqueeText}
          maxLength={120}
          placeholder="BETTERRGB"
          onFocus={() => onMarqueeFocusChange(true)}
          onBlur={() => onMarqueeFocusChange(false)}
          onChange={(e) => onMarqueeTextChange(e.target.value)}
          className="w-full px-3 py-2 rounded-lg bg-slate-950 border border-white/[0.1] text-sm text-pink-200 placeholder:text-slate-600 focus:border-pink-500/50 focus:outline-none"
        />

        <div className="flex items-center gap-3">
          <span className="text-[10px] text-slate-400 shrink-0">Speed</span>
          <input
            type="range"
            min={1}
            max={60}
            step={1}
            value={marqueeSpeed}
            onChange={(e) =>
              onMarqueeSpeedChange(parseInt(e.target.value, 10) || 14)
            }
            className="flex-1 cursor-pointer"
          />
          <span className="text-[11px] font-mono text-slate-300 w-14 text-right">
            {marqueeSpeed} px/s
          </span>
        </div>

        <MarqueePreview
          text={marqueeText}
          speed={marqueeSpeed}
          lanes={laneConfig.lanes}
          rows={laneConfig.leds_per_lane}
        />
      </div>

      {/* Game console */}
      {isGameMode && (
        <GameConsolePanel
          mode={state.active_mode === "tetris" ? "tetris" : "snake"}
          gameSpeed={state.game_speed}
          laneConfig={laneConfig}
          accent={state.static_color}
          onGameSpeedChange={onGameSpeedChange}
        />
      )}

      {/* Index control for Single / Snake */}
      {(state.debug === "single" || state.debug === "snake") && (
        <div className="glass-panel rounded-2xl p-5 flex flex-col gap-4">
          <div className="flex items-center justify-between">
            <span className="text-xs font-bold uppercase tracking-wider text-slate-300">
              {state.debug === "snake" ? "Snake Position" : "Target LED Index"}
            </span>
            {state.debug === "snake" && (
              <button
                onClick={onToggleDebugPause}
                className={`px-3 py-1 rounded-lg border text-[11px] font-semibold transition-all cursor-pointer ${
                  debugPaused
                    ? "border-emerald-400/50 bg-emerald-500/20 text-emerald-300 hover:bg-emerald-500/30"
                    : "border-amber-400/50 bg-amber-500/20 text-amber-300 hover:bg-amber-500/30"
                }`}
              >
                {debugPaused ? "Resume" : "Pause"}
              </button>
            )}
          </div>

          <div className="flex items-center gap-3">
            <button
              onClick={() => onSetDebugIndex(Math.max(0, debugIndex - 1))}
              className="h-9 w-9 rounded-lg border border-white/[0.1] bg-white/[0.04] text-slate-300 hover:bg-white/[0.08] font-bold cursor-pointer"
            >
              −
            </button>
            <input
              type="number"
              min={0}
              max={999}
              value={debugIndex}
              onFocus={() => onIndexFocusChange(true)}
              onBlur={() => onIndexFocusChange(false)}
              onChange={(e) =>
                onSetDebugIndex(Math.max(0, parseInt(e.target.value, 10) || 0))
              }
              className="w-24 px-3 py-1.5 rounded-lg bg-slate-950 border border-amber-500/40 text-sm font-mono text-amber-300 text-center"
            />
            <button
              onClick={() => onSetDebugIndex(debugIndex + 1)}
              className="h-9 w-9 rounded-lg border border-white/[0.1] bg-white/[0.04] text-slate-300 hover:bg-white/[0.08] font-bold cursor-pointer"
            >
              +
            </button>
            <input
              type="range"
              min={0}
              max={Math.max(1, state.led_count - 1)}
              step={1}
              value={debugIndex}
              onChange={(e) =>
                onSetDebugIndex(parseInt(e.target.value, 10) || 0)
              }
              className="flex-1 cursor-pointer"
            />
          </div>
        </div>
      )}

      {/* Pattern picker */}
      <div className="grid grid-cols-2 gap-3">
        {DEBUG_PATTERNS.filter((p) => p.id !== "off").map((p) => {
          const active = state.debug === p.id;
          return (
            <SpotlightCard
              key={p.id}
              active={active}
              spotlightColor="rgba(245, 158, 11, 0.14)"
              className="p-4 flex flex-col gap-2 h-full"
            >
              <div className="flex items-center justify-between gap-2">
                <h3 className="font-bold text-sm text-white">{p.name}</h3>
                <button
                  onClick={() => onSetDebugPattern(p.id)}
                  className={`px-2.5 py-1 rounded-lg border text-[11px] font-semibold transition-all cursor-pointer shrink-0 ${
                    active
                      ? "border-amber-400 bg-amber-500/20 text-amber-300"
                      : "border-white/[0.1] bg-white/[0.04] text-slate-300 hover:bg-white/[0.08]"
                  }`}
                >
                  {active ? "Running" : "Run"}
                </button>
              </div>
              <p className="text-[11px] font-medium text-slate-300">{p.what}</p>
              <p className="text-[11px] text-slate-500 leading-relaxed">
                {p.how}
              </p>
            </SpotlightCard>
          );
        })}
      </div>
    </div>
  );
});
