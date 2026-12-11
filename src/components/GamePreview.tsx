import React, { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Blocks, Gamepad2 } from "lucide-react";
import type { GameSnapshot, PanelLayout, RgbColor } from "../types";

const PREVIEW_FONT: Record<string, { rows: number[]; h: number }> = {
  A: { rows: [0b010, 0b101, 0b111, 0b101, 0b101], h: 5 },
  B: { rows: [0b110, 0b101, 0b110, 0b101, 0b110], h: 5 },
  C: { rows: [0b011, 0b100, 0b100, 0b100, 0b011], h: 5 },
  D: { rows: [0b110, 0b101, 0b101, 0b101, 0b110], h: 5 },
  E: { rows: [0b111, 0b100, 0b110, 0b100, 0b111], h: 5 },
  F: { rows: [0b111, 0b100, 0b110, 0b100, 0b100], h: 5 },
  G: { rows: [0b011, 0b100, 0b101, 0b101, 0b011], h: 5 },
  H: { rows: [0b101, 0b101, 0b111, 0b101, 0b101], h: 5 },
  I: { rows: [0b111, 0b010, 0b010, 0b010, 0b111], h: 5 },
  J: { rows: [0b001, 0b001, 0b001, 0b101, 0b111], h: 5 },
  K: { rows: [0b101, 0b101, 0b110, 0b101, 0b101], h: 5 },
  L: { rows: [0b100, 0b100, 0b100, 0b100, 0b111], h: 5 },
  M: { rows: [0b101, 0b111, 0b101, 0b101, 0b101], h: 5 },
  N: { rows: [0b101, 0b111, 0b111, 0b101, 0b101], h: 5 },
  O: { rows: [0b111, 0b101, 0b101, 0b101, 0b111], h: 5 },
  P: { rows: [0b110, 0b101, 0b110, 0b100, 0b100], h: 5 },
  Q: { rows: [0b111, 0b101, 0b101, 0b111, 0b001], h: 5 },
  R: { rows: [0b110, 0b101, 0b110, 0b101, 0b101], h: 5 },
  S: { rows: [0b011, 0b100, 0b010, 0b001, 0b110], h: 5 },
  T: { rows: [0b111, 0b010, 0b010, 0b010, 0b010], h: 5 },
  U: { rows: [0b101, 0b101, 0b101, 0b101, 0b111], h: 5 },
  V: { rows: [0b101, 0b101, 0b101, 0b101, 0b010], h: 5 },
  W: { rows: [0b101, 0b101, 0b111, 0b111, 0b101], h: 5 },
  X: { rows: [0b101, 0b101, 0b010, 0b101, 0b101], h: 5 },
  Y: { rows: [0b101, 0b101, 0b010, 0b010, 0b010], h: 5 },
  Z: { rows: [0b111, 0b001, 0b010, 0b100, 0b111], h: 5 },
  "0": { rows: [0b111, 0b101, 0b101, 0b101, 0b101, 0b101, 0b111], h: 7 },
  "1": { rows: [0b010, 0b110, 0b010, 0b010, 0b010, 0b010, 0b111], h: 7 },
  "2": { rows: [0b111, 0b001, 0b001, 0b111, 0b100, 0b100, 0b111], h: 7 },
  "3": { rows: [0b111, 0b001, 0b001, 0b111, 0b001, 0b001, 0b111], h: 7 },
  "4": { rows: [0b101, 0b101, 0b101, 0b111, 0b001, 0b001, 0b001], h: 7 },
  "5": { rows: [0b111, 0b100, 0b100, 0b111, 0b001, 0b001, 0b111], h: 7 },
  "6": { rows: [0b111, 0b100, 0b100, 0b111, 0b101, 0b101, 0b111], h: 7 },
  "7": { rows: [0b111, 0b001, 0b001, 0b010, 0b010, 0b010, 0b010], h: 7 },
  "8": { rows: [0b111, 0b101, 0b101, 0b111, 0b101, 0b101, 0b111], h: 7 },
  "9": { rows: [0b111, 0b101, 0b101, 0b111, 0b001, 0b001, 0b111], h: 7 },
  " ": { rows: [0, 0, 0], h: 3 },
  "-": { rows: [0b000, 0b111, 0b000], h: 3 },
  _: { rows: [0b000, 0b000, 0b111], h: 3 },
  ".": { rows: [0b000, 0b000, 0b010], h: 3 },
  ",": { rows: [0b000, 0b010, 0b100], h: 3 },
  "!": { rows: [0b010, 0b010, 0b010, 0b000, 0b010], h: 5 },
  "?": { rows: [0b111, 0b001, 0b011, 0b000, 0b010], h: 5 },
  ":": { rows: [0b000, 0b010, 0b000], h: 3 },
  "+": { rows: [0b000, 0b010, 0b111, 0b010, 0b000], h: 5 },
  "=": { rows: [0b000, 0b111, 0b000, 0b111, 0b000], h: 5 },
  "/": { rows: [0b001, 0b001, 0b010, 0b100, 0b100], h: 5 },
  "(": { rows: [0b001, 0b010, 0b100, 0b010, 0b001], h: 5 },
  ")": { rows: [0b100, 0b010, 0b001, 0b010, 0b100], h: 5 },
  "'": { rows: [0b010, 0b010, 0b000], h: 3 },
};

function mirror3(row: number): number {
  return ((row & 0b001) << 2) | (row & 0b010) | ((row & 0b100) >> 2);
}

function buildMarqueePreview(
  text: string,
  lanes: number,
  rows: number,
  scroll: number,
): boolean[][] {
  const grid: boolean[][] = Array.from({ length: lanes }, () =>
    new Array(rows).fill(false),
  );
  const template: number[] = [];
  for (const ch of text.toUpperCase()) {
    const g = PREVIEW_FONT[ch] ?? { rows: [0, 0, 0], h: 3 };
    template.push(...g.rows.slice(0, g.h).reverse().map(mirror3), 0);
  }
  for (let i = 0; i < rows; i++) template.push(0);
  if (template.length === 0) return grid;

  const period = template.length;
  const offset = ((Math.floor(scroll) % period) + period) % period;
  for (let row = 0; row < rows; row++) {
    const glyphRow = template[(row + offset) % period];
    for (let lane = 0; lane < lanes && lane < 3; lane++) {
      if ((glyphRow >> lane) & 1) grid[lane][row] = true;
    }
  }
  return grid;
}

export const MarqueePreview: React.FC<{
  text: string;
  speed: number;
  lanes: number;
  rows: number;
}> = ({ text, speed, lanes, rows }) => {
  const [scroll, setScroll] = useState(0);

  useEffect(() => {
    let raf = 0;
    const start = performance.now();

    const tick = (now: number) => {
      const rowsScrolled = Math.floor(((now - start) / 1000) * speed);
      setScroll((prev) => (prev === rowsScrolled ? prev : rowsScrolled));
      raf = requestAnimationFrame(tick);
    };

    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [speed, text]);

  const grid = buildMarqueePreview(text, lanes, rows, scroll);

  return (
    <div className="flex items-end gap-3">
      <div className="flex gap-1.5 p-2 rounded-lg bg-slate-950/80 border border-white/[0.06] w-fit">
        {grid.map((lane, laneIdx) => (
          <div key={laneIdx} className="flex flex-col-reverse gap-[2px]">
            {lane.map((isLit, rowIdx) => (
              <span
                key={rowIdx}
                className="h-1.5 w-1.5 rounded-full"
                style={{ backgroundColor: isLit ? "#f472b6" : "#1e293b" }}
              />
            ))}
          </div>
        ))}
      </div>
      <div className="flex flex-col gap-0.5 text-[10px] font-mono text-slate-500">
        <span>{speed} px/s</span>
        <span>row {scroll}</span>
      </div>
    </div>
  );
};

function gameColor(idx: number, accent: RgbColor): string {
  const mixWhite = (c: RgbColor, amount: number): RgbColor => {
    const f = (v: number) => Math.round(v + (255 - v) * amount);
    return { r: f(c.r), g: f(c.g), b: f(c.b) };
  };
  const rgb = (c: RgbColor) => `rgb(${c.r},${c.g},${c.b})`;

  switch (idx) {
    case 1:
      return rgb(mixWhite(accent, 0.75));
    case 2:
      return "rgb(255,60,60)";
    case 3:
      return "rgb(0,220,255)";
    case 4:
      return "rgb(255,220,0)";
    case 5:
      return "rgb(170,0,255)";
    case 6:
      return "rgb(0,220,80)";
    case 7:
      return "rgb(255,40,60)";
    case 8:
      return "rgb(60,90,255)";
    case 9:
      return "rgb(255,140,0)";
    case 10:
      return "rgb(255,255,255)";
    case 11:
      return "rgb(255,60,60)";
    default:
      return rgb(accent);
  }
}

export const GamePreview: React.FC<{
  lanes: number;
  rows: number;
  accent: RgbColor;
  title: string;
  game: "snake" | "tetris";
}> = ({ lanes, rows, accent, title, game }) => {
  const [snapshot, setSnapshot] = useState<GameSnapshot | null>(null);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let disposed = false;

    listen<GameSnapshot>("game-frame", (event) => {
      if (disposed || event.payload.game !== game) return;
      setSnapshot(event.payload);
    })
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch(() => {});

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [game]);

  const current = snapshot && snapshot.game === game ? snapshot : null;
  const grid: (number | null)[][] =
    current?.lanes ??
    Array.from({ length: lanes }, () => new Array(rows).fill(null));

  return (
    <div className="flex items-start gap-3">
      <div className="flex gap-1.5 p-2 rounded-lg bg-slate-950/80 border border-white/[0.06] w-fit">
        {grid.map((lane, laneIdx) => (
          <div key={laneIdx} className="flex flex-col-reverse gap-[2px]">
            {lane.map((idx, rowIdx) => (
              <span
                key={rowIdx}
                className="h-1.5 w-1.5 rounded-full"
                style={{
                  backgroundColor:
                    idx === null ? "#1e293b" : gameColor(idx, accent),
                }}
              />
            ))}
          </div>
        ))}
      </div>
      <div className="flex flex-col gap-0.5 text-[10px] font-mono text-slate-500">
        <span className="text-slate-400">{title}</span>
        <span>
          {lanes} × {rows}
        </span>
        {!current && <span className="text-amber-400">waiting…</span>}
        {current?.flashing && (
          <span className="text-emerald-400 font-semibold">
            CLEAR {(current.clearing_rows ?? []).join(", ")}
          </span>
        )}
        {current !== null && current.cleared > 0 && (
          <span>lines {current.cleared}</span>
        )}
      </div>
    </div>
  );
};

export const GameConsolePanel: React.FC<{
  mode: "snake" | "tetris";
  gameSpeed: number;
  laneConfig: PanelLayout;
  accent: RgbColor;
  onGameSpeedChange: (speed: number) => void;
}> = ({ mode, gameSpeed, laneConfig, accent, onGameSpeedChange }) => (
  <div className="glass-panel rounded-2xl p-5 flex flex-col gap-4">
    <div className="flex items-center justify-between">
      <span className="text-xs font-bold uppercase tracking-wider text-slate-300 flex items-center gap-1.5">
        {mode === "tetris" ? (
          <Blocks className="h-3.5 w-3.5 text-sky-400" />
        ) : (
          <Gamepad2 className="h-3.5 w-3.5 text-emerald-400" />
        )}
        {mode === "tetris" ? "Tetris Demo" : "Snake Demo"}
      </span>
      <span className="text-[10px] px-2 py-0.5 rounded-full bg-white/[0.06] border border-white/[0.1] text-slate-400 font-semibold">
        Auto-play
      </span>
    </div>

    <div className="flex items-center gap-3">
      <span className="text-[10px] text-slate-400 shrink-0">Speed</span>
      <input
        type="range"
        min={0.25}
        max={4}
        step={0.25}
        value={gameSpeed}
        onChange={(e) => onGameSpeedChange(parseFloat(e.target.value) || 1)}
        className="flex-1 cursor-pointer"
      />
      <span className="text-[11px] font-mono text-slate-300 w-14 text-right">
        {gameSpeed.toFixed(2)}×
      </span>
    </div>

    <div className="flex gap-1.5">
      {[0.5, 1, 2, 3].map((v) => (
        <button
          key={v}
          onClick={() => onGameSpeedChange(v)}
          className={`flex-1 px-2 py-1 rounded-lg border text-[10px] font-semibold transition-all cursor-pointer ${
            gameSpeed === v
              ? "border-cyan-400 bg-cyan-500/20 text-cyan-300"
              : "border-white/[0.1] bg-white/[0.04] text-slate-400 hover:bg-white/[0.08]"
          }`}
        >
          {v}×
        </button>
      ))}
    </div>

    <div className="flex flex-col gap-1.5">
      <span className="text-[10px] text-slate-400">
        Live preview ({laneConfig.lanes} lanes × {laneConfig.leds_per_lane}{" "}
        rows)
      </span>
      <GamePreview
        key={mode}
        game={mode}
        lanes={laneConfig.lanes}
        rows={laneConfig.leds_per_lane}
        accent={accent}
        title={mode === "tetris" ? "Stacking" : "Hunting food"}
      />
    </div>

    <p className="text-[11px] text-slate-500 leading-relaxed">
      {mode === "tetris"
        ? "Pieces spawn at the top, rotate to the chosen orientation, then fall one row at a time. A completed line flashes before it clears."
        : "The snake hunts for food and avoids itself, restarting automatically when it fills the panel. Its head is the bright tip."}
    </p>
  </div>
);
