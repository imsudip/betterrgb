import React, { memo } from "react";
import {
  Layers,
  Palette,
  Sliders,
  Sparkles,
  SunMedium,
  Volume2,
} from "lucide-react";
import { SpotlightCard } from "./SpotlightCard";
import { RotaryKnob } from "./RotaryKnob";
import { GameConsolePanel } from "./GamePreview";
import {
  MODES_LIST,
  PRESET_COLORS,
  rgbToHex,
  type AppStatePayload,
  type RgbColor,
} from "../types";

interface LightingTabProps {
  state: AppStatePayload;
  onSetMode: (mode: string) => void;
  onBrightnessChange: (val: number) => void;
  onLedCountChange: (count: number) => void;
  onColorSelect: (c: RgbColor) => void;
  onHexColorInput: (hex: string) => void;
  onSensitivityChange: (val: number) => void;
  onGameSpeedChange: (val: number) => void;
}

export const LightingTab: React.FC<LightingTabProps> = memo(
  function LightingTab({
    state,
    onSetMode,
    onBrightnessChange,
    onLedCountChange,
    onColorSelect,
    onHexColorInput,
    onSensitivityChange,
    onGameSpeedChange,
  }) {
    const staticColorHex = rgbToHex(
      state.static_color.r,
      state.static_color.g,
      state.static_color.b,
    );

    const totalDeviceLeds = state.devices.reduce(
      (sum, d) => sum + d.led_count,
      0,
    );

    const isGameMode =
      state.active_mode === "snake" || state.active_mode === "tetris";

    const fpsLabel =
      state.actual_fps > 0
        ? `${state.target_fps} FPS Target • ${Math.round(state.actual_fps)} Hz Live`
        : `${state.target_fps} FPS Native Tick`;

    return (
      <>
        {/* Lighting Profiles Grid */}
        <div>
          <div className="flex items-center justify-between mb-3">
            <div className="flex items-center gap-2">
              <span className="text-xs font-bold uppercase tracking-wider text-slate-400 flex items-center gap-1.5">
                <Sparkles className="h-4 w-4 text-cyan-400" />
                Dynamic Lighting Profiles
              </span>
              <span className="text-[10px] px-2 py-0.5 rounded-full bg-cyan-500/10 border border-cyan-500/20 text-cyan-400 font-semibold font-mono">
                {fpsLabel}
              </span>
            </div>
          </div>

          <div className="grid grid-cols-3 gap-3.5">
            {MODES_LIST.map((m) => {
              const isActive = state.active_mode === m.id;
              const IconComp = m.icon;
              return (
                <SpotlightCard
                  key={m.id}
                  active={isActive}
                  spotlightColor={m.color}
                  onClick={() => onSetMode(m.id)}
                  className="p-4 cursor-pointer flex flex-col justify-between h-36"
                >
                  <div>
                    <div className="flex items-center justify-between mb-2">
                      <div
                        className="p-2 rounded-xl transition-all"
                        style={{
                          backgroundColor: isActive
                            ? `${m.glow}25`
                            : "rgba(255,255,255,0.04)",
                          color: isActive ? m.glow : "#94a3b8",
                          boxShadow: isActive
                            ? `0 0 16px ${m.glow}55`
                            : "none",
                        }}
                      >
                        <IconComp className="h-5 w-5" />
                      </div>
                      {isActive && (
                        <div className="flex items-center gap-1 px-1.5 py-0.5 rounded-full bg-cyan-400/15 border border-cyan-400/30 text-cyan-300 text-[10px] font-semibold">
                          <span className="h-1.5 w-1.5 rounded-full bg-cyan-400" />
                          Active
                        </div>
                      )}
                    </div>
                    <h3 className="font-bold text-sm text-white">{m.name}</h3>
                  </div>
                  <p className="text-[11px] text-slate-400 leading-snug line-clamp-2">
                    {m.description}
                  </p>
                </SpotlightCard>
              );
            })}
          </div>
        </div>

        {/* Visualizer Dynamics Console Banner */}
        {state.active_mode === "visualizer" && (
          <div className="glass-panel rounded-2xl p-5 border border-violet-500/25 bg-gradient-to-r from-violet-950/40 via-slate-900/90 to-purple-950/30 flex items-center justify-between shadow-[0_0_30px_rgba(168,85,247,0.08)]">
            <div className="flex flex-col gap-1.5 max-w-lg">
              <div className="flex items-center gap-2">
                <div className="p-1.5 rounded-lg bg-violet-500/20 border border-violet-500/30 text-violet-400 shadow-[0_0_12px_rgba(168,85,247,0.3)]">
                  <Volume2 className="h-4 w-4" />
                </div>
                <span className="text-xs font-bold uppercase tracking-wider text-white">
                  Visualizer Dynamics & Audio Gain Boost
                </span>
              </div>
              <p className="text-xs text-slate-300 leading-relaxed">
                Fine-tune hardware audio sensitivity. Lower values preserve
                headroom during high volume; higher values boost responsiveness
                during quiet listening.
              </p>
            </div>
            <RotaryKnob
              value={state.audio_sensitivity}
              min={0.2}
              max={3.0}
              step={0.05}
              defaultValue={1.0}
              label="Sensitivity"
              unit="x"
              accentColor="#c084fc"
              onChange={onSensitivityChange}
            />
          </div>
        )}

        {/* Game demo console */}
        {isGameMode && (
          <GameConsolePanel
            mode={state.active_mode === "tetris" ? "tetris" : "snake"}
            gameSpeed={state.game_speed}
            laneConfig={state.layout}
            accent={state.static_color}
            onGameSpeedChange={onGameSpeedChange}
          />
        )}

        {/* Master Hardware Console */}
        <div className="glass-panel rounded-2xl p-5 flex flex-col gap-5">
          <div className="flex items-center justify-between border-b border-white/[0.06] pb-3">
            <span className="text-xs font-bold uppercase tracking-wider text-slate-300 flex items-center gap-2">
              <Sliders className="h-4 w-4 text-cyan-400" />
              Master Hardware Console
            </span>
            <div className="text-xs text-slate-400 font-medium">
              Hardware LEDs:{" "}
              <span className="text-cyan-300 font-bold">
                {state.led_count} Active / {totalDeviceLeds || state.led_count}{" "}
                Total
              </span>
            </div>
          </div>

          <div className="grid grid-cols-2 gap-6">
            {/* Master Global Brightness */}
            <div className="flex flex-col gap-2">
              <div className="flex justify-between text-xs text-slate-300 font-medium">
                <span className="flex items-center gap-1.5">
                  <SunMedium className="h-4 w-4 text-amber-400" />
                  Global Master Brightness
                </span>
                <span className="font-bold text-cyan-400">
                  {Math.round(state.brightness * 100)}%
                </span>
              </div>
              <input
                type="range"
                min="0"
                max="1"
                step="0.01"
                value={state.brightness}
                onChange={(e) => onBrightnessChange(parseFloat(e.target.value))}
                className="w-full cursor-pointer"
              />
              <div className="flex justify-between text-[10px] text-slate-500">
                <span>0% (Off)</span>
                <span>50%</span>
                <span>100% (Vibrant)</span>
              </div>
            </div>

            {/* ARGB Header Size */}
            <div className="flex flex-col gap-2">
              <div className="flex justify-between text-xs text-slate-300 font-medium">
                <span className="flex items-center gap-1.5">
                  <Layers className="h-4 w-4 text-cyan-400" />
                  Addressable Header Fill Length
                </span>
                <span className="font-bold text-cyan-400">
                  {state.led_count} LEDs per header
                </span>
              </div>
              <input
                type="range"
                min="1"
                max="480"
                step="1"
                value={state.led_count}
                onChange={(e) =>
                  onLedCountChange(parseInt(e.target.value, 10) || 1)
                }
                className="w-full cursor-pointer"
              />
              <div className="flex items-center gap-1.5">
                <input
                  type="number"
                  min={1}
                  max={480}
                  value={state.led_count}
                  onChange={(e) =>
                    onLedCountChange(parseInt(e.target.value, 10) || 1)
                  }
                  className="w-16 px-2 py-0.5 rounded bg-slate-950 border border-white/[0.1] text-[11px] font-mono text-cyan-300 text-center"
                />
                {[36, 39, 72, 120, 180].map((count) => (
                  <button
                    key={count}
                    onClick={() => onLedCountChange(count)}
                    className={`flex-1 py-0.5 text-[10px] rounded border font-medium transition-all cursor-pointer ${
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

          {/* Accent Color Palette & Custom Hex */}
          <div className="flex flex-col gap-3 pt-3 border-t border-white/[0.06]">
            <div className="flex items-center justify-between text-xs text-slate-300 font-medium">
              <span className="flex items-center gap-1.5">
                <Palette className="h-4 w-4 text-cyan-400" />
                Accent Color Palette & Custom Hex
              </span>

              <div className="flex items-center gap-2">
                <input
                  type="color"
                  value={staticColorHex}
                  onChange={(e) => onHexColorInput(e.target.value)}
                  className="h-6 w-6 rounded border border-white/20 bg-transparent cursor-pointer overflow-hidden p-0"
                />
                <input
                  type="text"
                  value={staticColorHex.toUpperCase()}
                  onChange={(e) => onHexColorInput(e.target.value)}
                  className="w-20 px-2 py-0.5 rounded bg-slate-950 border border-white/[0.1] text-xs font-mono text-cyan-300 text-center uppercase"
                  maxLength={7}
                />
              </div>
            </div>

            <div className="grid grid-cols-7 gap-2.5">
              {PRESET_COLORS.map((preset) => {
                const isSelected =
                  state.static_color.r === preset.rgb.r &&
                  state.static_color.g === preset.rgb.g &&
                  state.static_color.b === preset.rgb.b;
                return (
                  <button
                    key={preset.name}
                    onClick={() => onColorSelect(preset.rgb)}
                    className={`flex flex-col items-center gap-1.5 p-2 rounded-xl border transition-all cursor-pointer ${
                      isSelected
                        ? "border-white bg-slate-800 shadow-[0_0_16px_rgba(255,255,255,0.2)]"
                        : "border-white/[0.06] bg-slate-950/60 hover:border-white/[0.15]"
                    }`}
                  >
                    <div
                      className="h-7 w-7 rounded-full shadow-inner transition-transform hover:scale-110"
                      style={{
                        backgroundColor: preset.hex,
                        boxShadow: isSelected
                          ? `0 0 12px ${preset.hex}`
                          : "none",
                      }}
                    />
                    <span className="text-[10px] text-slate-400 truncate w-full text-center">
                      {preset.name}
                    </span>
                  </button>
                );
              })}
            </div>
          </div>
        </div>
      </>
    );
  },
);
