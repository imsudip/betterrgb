import React, { memo } from "react";
import {
  Bluetooth,
  Gauge,
  Layers,
  Monitor,
  PowerOff,
  Search,
  Settings,
  ShieldCheck,
  Unplug,
} from "lucide-react";
import { APP_VERSION, type AppStatePayload } from "../types";

interface SettingsTabProps {
  state: AppStatePayload;
  deviceLabel: string;
  autostartEnabled: boolean;
  loadingAutostart: boolean;
  scanningBle: boolean;
  onToggleAutostart: () => void;
  onTargetFpsChange: (fps: number) => void;
  onTargetZoneChange: (zone: number | null) => void;
  onScanBle: () => void;
  onConnectBle: (address: string, name?: string) => void;
  onDisconnectBle: () => void;
  onQuitApp: () => void;
}

const FPS_OPTIONS = [
  {
    fps: 30,
    label: "30 FPS",
    sub: "Low power / multi-header",
  },
  {
    fps: 60,
    label: "60 FPS",
    sub: "Balanced default (16.7 ms)",
  },
  {
    fps: 120,
    label: "120 FPS",
    sub: "Ultra-smooth (8.3 ms, single zone)",
  },
];

export const SettingsTab: React.FC<SettingsTabProps> = memo(
  function SettingsTab({
    state,
    deviceLabel,
    autostartEnabled,
    loadingAutostart,
    scanningBle,
    onToggleAutostart,
    onTargetFpsChange,
    onTargetZoneChange,
    onScanBle,
    onConnectBle,
    onDisconnectBle,
    onQuitApp,
  }) {
    const firstDeviceZones = state.devices[0]?.zones ?? [];

    return (
      <div className="flex flex-col gap-5">
        <div>
          <h2 className="text-base font-bold text-white flex items-center gap-2">
            <Settings className="h-4 w-4 text-cyan-400" />
            Application Settings & Performance
          </h2>
          <p className="text-xs text-slate-400">
            Configure animation refresh rate, USB zone targeting, Windows boot
            behavior, and background memory lifecycle.
          </p>
        </div>

        {/* Refresh Rate Selector (30 / 60 / 120 FPS) */}
        <div className="glass-panel rounded-2xl p-5 border border-white/[0.08] flex flex-col gap-3">
          <div className="flex items-center justify-between">
            <span className="text-sm font-bold text-white flex items-center gap-2">
              <Gauge className="h-4 w-4 text-cyan-400" />
              Engine Refresh Rate
            </span>
            <span className="text-[11px] font-mono px-2 py-0.5 rounded-full border border-cyan-500/30 bg-cyan-500/10 text-cyan-300 font-semibold">
              Live: {state.actual_fps.toFixed(1)} Hz
            </span>
          </div>
          <p className="text-xs text-slate-400 leading-relaxed">
            Uses Windows high-resolution waitable timers with deadline pacing.
            Static and Off modes automatically sleep at 0% CPU and wake
            instantly on edits.
          </p>
          <div className="grid grid-cols-3 gap-2.5 pt-1">
            {FPS_OPTIONS.map((opt) => {
              const active = state.target_fps === opt.fps;
              return (
                <button
                  key={opt.fps}
                  onClick={() => onTargetFpsChange(opt.fps)}
                  className={`p-3 rounded-xl border text-left transition-all cursor-pointer ${
                    active
                      ? "border-cyan-400 bg-cyan-500/15 text-white shadow-[0_0_16px_rgba(0,210,255,0.15)]"
                      : "border-white/[0.06] bg-slate-950/60 text-slate-300 hover:border-white/[0.15]"
                  }`}
                >
                  <div className="text-sm font-bold font-mono text-cyan-300">
                    {opt.label}
                  </div>
                  <div className="text-[10px] text-slate-400 mt-0.5">
                    {opt.sub}
                  </div>
                </button>
              );
            })}
          </div>
        </div>

        {/* Active Output Zone Selector (USB HID Throughput Optimization) */}
        <div className="glass-panel rounded-2xl p-5 border border-white/[0.08] flex flex-col gap-3">
          <div className="flex items-center justify-between">
            <span className="text-sm font-bold text-white flex items-center gap-2">
              <Layers className="h-4 w-4 text-emerald-400" />
              Active ARGB Zone Targeting
            </span>
            <span className="text-[10px] px-2 py-0.5 rounded-full border border-emerald-500/30 bg-emerald-500/10 text-emerald-300 font-semibold">
              {state.target_zone === null
                ? "All Zones"
                : `Zone ${state.target_zone} Only`}
            </span>
          </div>
          <p className="text-xs text-slate-400 leading-relaxed">
            Targeting only the populated ARGB header sends 2 USB HID packets per
            frame instead of 7–19, unlocking a 250–333 FPS USB ceiling on ASUS
            Aura controllers. Single-zone or non-matching OpenRGB devices
            automatically fall back to all available zones so they stay lit.
          </p>
          <div className="flex flex-wrap gap-2">
            <button
              onClick={() => onTargetZoneChange(null)}
              className={`px-3 py-1.5 rounded-lg border text-xs font-semibold transition-all cursor-pointer ${
                state.target_zone === null
                  ? "border-emerald-400 bg-emerald-500/20 text-emerald-300"
                  : "border-white/[0.08] bg-white/[0.03] text-slate-400 hover:text-white"
              }`}
            >
              All Zones (Mirror)
            </button>
            {firstDeviceZones.length > 0
              ? firstDeviceZones
                  .filter((z) => z.leds_count > 0)
                  .map((z) => (
                    <button
                      key={z.id}
                      onClick={() => onTargetZoneChange(z.id)}
                      className={`px-3 py-1.5 rounded-lg border text-xs font-semibold transition-all cursor-pointer ${
                        state.target_zone === z.id
                          ? "border-emerald-400 bg-emerald-500/20 text-emerald-300"
                          : "border-white/[0.08] bg-white/[0.03] text-slate-400 hover:text-white"
                      }`}
                    >
                      Zone {z.id}: {z.name} ({z.leds_count} LEDs)
                    </button>
                  ))
              : [1, 2, 3].map((zid) => (
                  <button
                    key={zid}
                    onClick={() => onTargetZoneChange(zid)}
                    className={`px-3 py-1.5 rounded-lg border text-xs font-semibold transition-all cursor-pointer ${
                      state.target_zone === zid
                        ? "border-emerald-400 bg-emerald-500/20 text-emerald-300"
                        : "border-white/[0.08] bg-white/[0.03] text-slate-400 hover:text-white"
                    }`}
                  >
                    Header {zid} (Zone {zid})
                  </button>
                ))}
          </div>
        </div>

        {/* Govee BLE Direct Output (e.g. H6178 TV Backlight) */}
        <div className="glass-panel rounded-2xl p-5 border border-white/[0.08] flex flex-col gap-3">
          <div className="flex items-center justify-between gap-3">
            <span className="text-sm font-bold text-white flex items-center gap-2">
              <Bluetooth className="h-4 w-4 text-sky-400" />
              Govee BLE Strip (Direct Bluetooth)
            </span>
            <span
              className={`text-[10px] px-2 py-0.5 rounded-full border font-semibold ${
                state.ble_connected
                  ? "border-emerald-500/30 bg-emerald-500/10 text-emerald-300"
                  : state.ble_device_address
                    ? "border-amber-500/30 bg-amber-500/10 text-amber-300"
                    : "border-slate-700 bg-slate-800/40 text-slate-400"
              }`}
            >
              {state.ble_connected
                ? `Connected${state.ble_device_name ? `: ${state.ble_device_name}` : ""}`
                : state.ble_device_address
                  ? "Reconnecting..."
                  : "Not Connected"}
            </span>
          </div>
          <p className="text-xs text-slate-400 leading-relaxed">
            Directly controls Bluetooth-only Govee strips such as the{" "}
            <strong className="text-slate-200">H6178</strong> over Windows BLE
            GATT (no OpenRGB driver required). Because these strips are
            single-zone RGB, they mirror the active effect&apos;s dominant color
            at ~13 Hz.
          </p>
          <div className="flex items-center justify-between gap-3 flex-wrap">
            <span className="text-[11px] font-mono text-slate-400">
              Status: {state.ble_status}
            </span>
            <div className="flex items-center gap-2">
              <button
                onClick={onScanBle}
                disabled={scanningBle}
                className="px-3 py-1.5 rounded-lg border border-sky-500/40 bg-sky-500/15 hover:bg-sky-500/25 disabled:opacity-50 text-sky-300 text-xs font-semibold transition-all cursor-pointer flex items-center gap-1.5"
              >
                <Search className="h-3.5 w-3.5" />
                {scanningBle ? "Scanning..." : "Scan Govee BLE"}
              </button>
              {state.ble_device_address && (
                <button
                  onClick={onDisconnectBle}
                  className="px-3 py-1.5 rounded-lg border border-red-500/30 bg-red-500/10 hover:bg-red-500/20 text-red-300 text-xs font-semibold transition-all cursor-pointer flex items-center gap-1.5"
                >
                  <Unplug className="h-3.5 w-3.5" />
                  Disconnect
                </button>
              )}
            </div>
          </div>
          {state.ble_discovered.length > 0 && (
            <div className="flex flex-col gap-1.5 pt-1">
              {state.ble_discovered.map((dev) => {
                const isSelected = state.ble_device_address === dev.address;
                return (
                  <div
                    key={dev.address}
                    className="flex items-center justify-between rounded-xl bg-slate-950/60 px-3 py-2 border border-white/[0.06]"
                  >
                    <div className="flex flex-col">
                      <span className="text-xs font-semibold text-white">
                        {dev.name}
                      </span>
                      <span className="text-[10px] font-mono text-slate-400">
                        {dev.address} • {dev.rssi} dBm
                      </span>
                    </div>
                    <button
                      onClick={() => onConnectBle(dev.address, dev.name)}
                      className={`px-2.5 py-1 rounded-lg border text-[11px] font-semibold transition-all cursor-pointer ${
                        isSelected
                          ? "border-emerald-400/50 bg-emerald-500/20 text-emerald-300"
                          : "border-white/[0.1] bg-white/[0.04] text-slate-200 hover:border-sky-400/50 hover:text-sky-300"
                      }`}
                    >
                      {isSelected && state.ble_connected
                        ? "Active"
                        : isSelected
                          ? "Reconnect"
                          : "Connect"}
                    </button>
                  </div>
                );
              })}
            </div>
          )}
        </div>

        {/* Startup Toggle Card */}
        <div className="glass-panel rounded-2xl p-5 border border-white/[0.08] flex items-center justify-between">
          <div className="flex flex-col gap-1 max-w-lg">
            <div className="flex items-center gap-2">
              <span className="text-sm font-bold text-white">
                Launch at Windows Startup
              </span>
              <span
                className={`text-[10px] px-2 py-0.5 rounded-full border font-semibold ${
                  autostartEnabled
                    ? "border-emerald-500/30 bg-emerald-500/10 text-emerald-400"
                    : "border-slate-700 bg-slate-800/40 text-slate-400"
                }`}
              >
                {autostartEnabled ? "Enabled" : "Disabled"}
              </span>
            </div>
            <p className="text-xs text-slate-400 leading-relaxed">
              Starts betterRGB silently in the system tray via{" "}
              <code className="text-cyan-300">--minimized</code> (zero WebView2
              RAM until opened) using native Win32 Registry APIs.
            </p>
          </div>

          <label className="relative inline-flex items-center cursor-pointer">
            <input
              type="checkbox"
              checked={autostartEnabled}
              disabled={loadingAutostart}
              onChange={onToggleAutostart}
              className="sr-only peer"
            />
            <div className="w-11 h-6 bg-slate-800 peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:border-gray-300 after:border after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-cyan-500 hover:opacity-90 transition-colors"></div>
          </label>
        </div>

        {/* System Tray & Memory Saver Info Card */}
        <div className="glass-panel rounded-2xl p-5 border border-white/[0.08] flex flex-col gap-3">
          <div className="flex items-center justify-between">
            <span className="text-sm font-bold text-white flex items-center gap-2">
              <Monitor className="h-4 w-4 text-cyan-400" />
              System Tray & WebView2 Memory Saver
            </span>
            <span className="text-[10px] px-2 py-0.5 rounded-full border border-cyan-500/30 bg-cyan-500/10 text-cyan-300 font-semibold">
              Active
            </span>
          </div>
          <div className="grid grid-cols-3 gap-3 pt-1">
            <div className="rounded-xl bg-slate-950/60 p-3.5 border border-white/[0.06]">
              <div className="text-xs font-semibold text-white mb-1">
                Click Close (X)
              </div>
              <div className="text-[11px] text-slate-400 leading-relaxed">
                Unloads the WebView2 UI (~430 MB RAM freed) while the native
                Rust engine keeps driving your LEDs in the tray.
              </div>
            </div>
            <div className="rounded-xl bg-slate-950/60 p-3.5 border border-white/[0.06]">
              <div className="text-xs font-semibold text-white mb-1">
                Left-Click Tray Icon
              </div>
              <div className="text-[11px] text-slate-400 leading-relaxed">
                Recreates or closes the betterRGB dashboard on demand without
                interrupting active lighting animations.
              </div>
            </div>
            <div className="rounded-xl bg-slate-950/60 p-3.5 border border-white/[0.06]">
              <div className="text-xs font-semibold text-white mb-1">
                Right-Click Tray Icon
              </div>
              <div className="text-[11px] text-slate-400 leading-relaxed">
                Quick actions: Open, Hide, Toggle LED Power, Restart, or clean
                Quit.
              </div>
            </div>
          </div>
        </div>

        {/* About & Quit */}
        <div className="grid grid-cols-2 gap-4">
          <div className="glass-panel rounded-2xl p-5 border border-white/[0.08] flex flex-col justify-between gap-3">
            <div>
              <span className="text-xs font-bold uppercase tracking-wider text-slate-400 flex items-center gap-1.5 mb-2">
                <ShieldCheck className="h-4 w-4 text-emerald-400" />
                About betterRGB
              </span>
              <div className="text-sm font-semibold text-white">
                betterRGB v{APP_VERSION}
              </div>
              <p className="text-xs text-slate-400 mt-1 leading-relaxed">
                Lightweight, high-refresh hardware ARGB controller built with
                Tauri v2, Rust native high-res tick engine, and React 19.
              </p>
            </div>
            <div className="text-[11px] text-slate-500 pt-2 border-t border-white/[0.06]">
              Detected Controller: {deviceLabel}
            </div>
          </div>

          <div className="glass-panel rounded-2xl p-5 border border-red-500/20 bg-red-950/10 flex flex-col justify-between gap-3">
            <div>
              <span className="text-xs font-bold uppercase tracking-wider text-red-400 flex items-center gap-1.5 mb-2">
                <PowerOff className="h-4 w-4" />
                Quit Application
              </span>
              <p className="text-xs text-slate-300 leading-relaxed">
                Cleanly flushes settings, stops audio &amp; sync threads, and
                removes the system tray icon.
              </p>
            </div>
            <button
              onClick={onQuitApp}
              className="py-2 px-4 rounded-xl border border-red-500/40 bg-red-500/20 hover:bg-red-500/30 text-red-300 text-xs font-bold transition-all cursor-pointer flex items-center justify-center gap-2"
            >
              <PowerOff className="h-3.5 w-3.5" />
              Terminate &amp; Exit betterRGB
            </button>
          </div>
        </div>
      </div>
    );
  },
);
