import React, { memo, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Volume2 } from "lucide-react";
import { RotaryKnob } from "./RotaryKnob";
import { NUM_BANDS } from "../types";

const BAND_HUES = Array.from({ length: NUM_BANDS }, (_, i) => {
  const t = i / (NUM_BANDS - 1);
  return `hsl(${(330 - t * 275 + 360) % 360}, 95%, 58%)`;
});

const AudioBars = memo(function AudioBars({ bands }: { bands: number[] }) {
  return (
    <div className="flex h-11 items-end gap-[2px] px-0.5">
      {bands.slice(0, NUM_BANDS).map((band, idx) => (
        <div
          key={idx}
          className="flex-1 rounded-[1px] bg-slate-800/60 relative overflow-hidden"
          style={{ height: "100%" }}
          title={`Band ${idx + 1}: ${Math.round(band * 100)}%`}
        >
          <div
            className="w-full absolute bottom-0 rounded-[1px] origin-bottom"
            style={{
              height: "100%",
              backgroundColor: BAND_HUES[idx],
              transform: `scaleY(${Math.min(1, Math.max(0.04, band))})`,
            }}
          />
        </div>
      ))}
    </div>
  );
});

interface AudioMeterCardProps {
  sensitivity: number;
  onSensitivityChange: (val: number) => void;
}

/**
 * Self-contained WASAPI equalizer card.
 * Owns the 60 Hz `audio-bands` event subscription so high-rate audio updates
 * only re-render this card instead of the entire application tree.
 */
export const AudioMeterCard: React.FC<AudioMeterCardProps> = memo(
  function AudioMeterCard({ sensitivity, onSensitivityChange }) {
    const [bands, setBands] = useState<number[]>(() =>
      new Array(NUM_BANDS).fill(0),
    );

    useEffect(() => {
      let unlisten: (() => void) | undefined;
      let disposed = false;

      listen<number[]>("audio-bands", (event) => {
        if (!disposed) {
          setBands(event.payload);
        }
      })
        .then((fn) => {
          if (disposed) fn();
          else unlisten = fn;
        })
        .catch(() => {
          // Non-Tauri browser dev fallback
        });

      return () => {
        disposed = true;
        unlisten?.();
      };
    }, []);

    return (
      <div className="rounded-xl border border-white/[0.06] bg-slate-950/70 p-3.5 flex flex-col gap-2.5">
        <div className="flex items-center justify-between text-[11px] font-medium text-slate-400">
          <span className="flex items-center gap-1.5">
            <Volume2 className="h-3.5 w-3.5 text-violet-400" />
            WASAPI Audio Equalizer
          </span>
          <span className="text-[10px] font-semibold text-violet-400/90 bg-violet-500/10 px-1.5 py-0.5 rounded border border-violet-500/20">
            {NUM_BANDS} Bands
          </span>
        </div>
        <AudioBars bands={bands} />

        <div className="pt-2 border-t border-white/[0.06] flex items-center justify-center">
          <RotaryKnob
            value={sensitivity}
            min={0.2}
            max={3.0}
            step={0.05}
            defaultValue={1.0}
            label="Sensitivity"
            unit="x"
            accentColor="#a855f7"
            onChange={onSensitivityChange}
          />
        </div>
      </div>
    );
  },
);
