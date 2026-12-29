import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Zap } from "lucide-react";
import { TitleBar } from "./components/TitleBar";
import { Sidebar } from "./components/Sidebar";
import { LightingTab } from "./components/LightingTab";
import { ProfilesTab } from "./components/ProfilesTab";
import { DiagnosticsTab } from "./components/DiagnosticsTab";
import { DebugTab } from "./components/DebugTab";
import { SettingsTab } from "./components/SettingsTab";
import {
  INITIAL_STATE,
  hexToRgb,
  rgbToHex,
  type AppStatePayload,
  type PanelLayout,
  type Profile,
  type RgbColor,
  type TabId,
} from "./types";

export default function App() {
  const [activeTab, setActiveTab] = useState<TabId>(() => {
    try {
      const saved = localStorage.getItem("betterrgb_active_tab");
      if (
        saved === "lighting" ||
        saved === "profiles" ||
        saved === "diagnostics" ||
        saved === "debug" ||
        saved === "settings"
      ) {
        return saved;
      }
    } catch {
      // Ignore
    }
    return "lighting";
  });

  const [state, setState] = useState<AppStatePayload>(INITIAL_STATE);
  const [notification, setNotification] = useState<string | null>(null);
  const toastTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const [startingOpenRgb, setStartingOpenRgb] = useState(false);

  const [debugIndex, setDebugIndex] = useState(0);
  const [debugPaused, setDebugPaused] = useState(false);
  const indexInputFocused = useRef(false);

  const [marqueeText, setMarqueeText] = useState("BETTERRGB");
  const [marqueeSpeed, setMarqueeSpeed] = useState(14);
  const marqueeInputFocused = useRef(false);

  const lastVersionRef = useRef<number>(-1);

  const [autostartEnabled, setAutostartEnabled] = useState(false);
  const [loadingAutostart, setLoadingAutostart] = useState(false);
  const [scanningBle, setScanningBle] = useState(false);

  const [customProfiles, setCustomProfiles] = useState<Profile[]>(() => {
    try {
      const saved =
        localStorage.getItem("betterrgb_custom_profiles") ||
        localStorage.getItem("aurasync_custom_profiles");
      return saved ? JSON.parse(saved) : [];
    } catch {
      return [];
    }
  });

  const showToast = useCallback((msg: string) => {
    if (toastTimerRef.current !== null) {
      clearTimeout(toastTimerRef.current);
    }
    setNotification(msg);
    toastTimerRef.current = setTimeout(() => {
      setNotification(null);
      toastTimerRef.current = null;
    }, 3800);
  }, []);

  useEffect(() => {
    return () => {
      if (toastTimerRef.current !== null) {
        clearTimeout(toastTimerRef.current);
      }
    };
  }, []);

  useEffect(() => {
    try {
      localStorage.setItem("betterrgb_active_tab", activeTab);
    } catch {
      // Ignore
    }
  }, [activeTab]);

  // Check initial Windows startup status (native Win32 registry — < 5 us).
  useEffect(() => {
    invoke<boolean>("get_autostart_status")
      .then((status) => setAutostartEnabled(status))
      .catch(() => {});
  }, []);

  // Adaptive Rust state polling using O(1) monotonic `state_version` diffing.
  // Rust `settings.json` is the single source of truth; no startup IPC overwrite storm.
  useEffect(() => {
    let isMounted = true;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const POLL_ACTIVE_MS = 200;
    const POLL_IDLE_MS = 500;

    const fetchState = async () => {
      try {
        const res = await invoke<AppStatePayload>("get_state");
        if (!isMounted) return;
        if (res.state_version === lastVersionRef.current) return;

        lastVersionRef.current = res.state_version;
        setState(res);

        if (res.debug === "snake" && !res.debug_paused) {
          if (!indexInputFocused.current) {
            setDebugIndex(res.debug_index);
          }
        }
        setDebugPaused(res.debug_paused);
        if (!marqueeInputFocused.current) {
          setMarqueeText(res.marquee_text);
        }
        setMarqueeSpeed(Math.round(res.marquee_speed));
      } catch {
        // Non-Tauri browser dev fallback
      }
    };

    const loop = async () => {
      if (!isMounted) return;
      let focused = true;
      try {
        focused = await getCurrentWindow().isFocused();
      } catch {
        // Browser fallback
      }
      await fetchState();
      if (isMounted) {
        timer = setTimeout(loop, focused ? POLL_ACTIVE_MS : POLL_IDLE_MS);
      }
    };

    loop();

    const wake = () => {
      if (!isMounted) return;
      clearTimeout(timer);
      loop();
    };
    document.addEventListener("visibilitychange", wake);

    return () => {
      isMounted = false;
      clearTimeout(timer);
      document.removeEventListener("visibilitychange", wake);
    };
  }, []);

  const handleSetMode = useCallback(
    async (mode: string) => {
      setState((prev) => ({ ...prev, active_mode: mode }));
      try {
        await invoke("set_mode", { mode });
      } catch (e: unknown) {
        showToast(`Error: ${String(e)}`);
      }
    },
    [showToast],
  );

  const handleBrightnessChange = useCallback(
    async (val: number) => {
      setState((prev) => ({ ...prev, brightness: val }));
      try {
        await invoke("set_brightness", { brightness: val });
      } catch (e: unknown) {
        showToast(`Error: ${String(e)}`);
      }
    },
    [showToast],
  );

  const handleColorSelect = useCallback(
    async (c: RgbColor) => {
      setState((prev) => ({ ...prev, static_color: c }));
      try {
        await invoke("set_static_color", { r: c.r, g: c.g, b: c.b });
      } catch (e: unknown) {
        showToast(`Error: ${String(e)}`);
      }
    },
    [showToast],
  );

  const handleHexColorInput = useCallback(
    (hex: string) => {
      const rgb = hexToRgb(hex);
      if (rgb) handleColorSelect(rgb);
    },
    [handleColorSelect],
  );

  const handleLedCountChange = useCallback(
    async (count: number) => {
      const clamped = Math.max(1, Math.min(480, count));
      setState((prev) => ({ ...prev, led_count: clamped }));
      try {
        await invoke("set_led_count", { count: clamped });
      } catch (e: unknown) {
        showToast(`Error: ${String(e)}`);
      }
    },
    [showToast],
  );

  const handleSensitivityChange = useCallback((newSens: number) => {
    setState((prev) => ({ ...prev, audio_sensitivity: newSens }));
    invoke("set_audio_sensitivity", { sensitivity: newSens }).catch(() => {});
  }, []);

  const handleStartSleepTimer = useCallback(
    async (minutes: number) => {
      try {
        await invoke("set_sleep_timer", { minutes });
        setState((prev) => ({
          ...prev,
          sleep_timer_remaining_secs: minutes * 60,
        }));
        showToast(`Sleep timer set: LEDs will turn off in ${minutes} minutes`);
      } catch (e: unknown) {
        showToast(`Sleep timer error: ${String(e)}`);
      }
    },
    [showToast],
  );

  const handleCancelSleepTimer = useCallback(async () => {
    try {
      await invoke("set_sleep_timer", { minutes: null });
      setState((prev) => ({ ...prev, sleep_timer_remaining_secs: null }));
      showToast("Sleep timer cancelled");
    } catch (e: unknown) {
      showToast(`Sleep timer error: ${String(e)}`);
    }
  }, [showToast]);

  const handleStartOpenRgb = useCallback(
    async (fullScan = false) => {
      try {
        setStartingOpenRgb(true);
        showToast(
          fullScan
            ? "Launching OpenRGB (full device scan)..."
            : "Launching OpenRGB background server...",
        );
        const res = await invoke<string>("launch_openrgb_server", {
          fullScan,
        });
        showToast(res);
      } catch (e: unknown) {
        showToast(`OpenRGB server: ${String(e)}`);
      } finally {
        setStartingOpenRgb(false);
      }
    },
    [showToast],
  );

  const handleStopArmouryCrate = useCallback(async () => {
    try {
      const res = await invoke<string>("stop_armoury_crate_lighting");
      showToast(res);
    } catch (e: unknown) {
      showToast(`Armoury Crate service: ${String(e)}`);
    }
  }, [showToast]);

  const handlePingHardware = useCallback(async () => {
    showToast("Pinging ARGB headers with 0.7s white pulse...");
    try {
      await invoke("ping_hardware");
    } catch (e: unknown) {
      showToast(`Ping failed: ${String(e)}`);
    }
  }, [showToast]);

  const handleTargetFpsChange = useCallback(
    async (fps: number) => {
      setState((prev) => ({ ...prev, target_fps: fps }));
      try {
        const applied = await invoke<number>("set_target_fps", { fps });
        showToast(`Refresh rate set to ${applied} FPS`);
      } catch (e: unknown) {
        showToast(`FPS error: ${String(e)}`);
      }
    },
    [showToast],
  );

  const handleTargetZoneChange = useCallback(
    async (zone: number | null) => {
      setState((prev) => ({ ...prev, target_zone: zone }));
      try {
        await invoke("set_target_zone", { zone });
        showToast(
          zone === null
            ? "Driving all addressable zones"
            : `Targeting Zone ${zone} exclusively`,
        );
      } catch (e: unknown) {
        showToast(`Zone error: ${String(e)}`);
      }
    },
    [showToast],
  );

  const handleSetDebugPattern = useCallback(
    async (pattern: string) => {
      setState((prev) => ({ ...prev, debug: pattern }));
      try {
        await invoke("set_debug_pattern", { pattern });
        if (pattern === "snake") {
          await invoke("set_debug_paused", { paused: false });
          setDebugPaused(false);
        }
      } catch (e: unknown) {
        showToast(`Debug error: ${String(e)}`);
      }
    },
    [showToast],
  );

  const handleSetDebugIndex = useCallback(
    async (index: number) => {
      setDebugIndex(index);
      try {
        await invoke("set_debug_index", { index, pause: true });
      } catch (e: unknown) {
        showToast(`Debug error: ${String(e)}`);
      }
    },
    [showToast],
  );

  const handleToggleDebugPause = useCallback(async () => {
    const next = !debugPaused;
    setDebugPaused(next);
    try {
      await invoke("set_debug_paused", { paused: next });
    } catch (e: unknown) {
      showToast(`Debug error: ${String(e)}`);
    }
  }, [debugPaused, showToast]);

  const handleLaneChange = useCallback(
    async (patch: Partial<PanelLayout>) => {
      const merged = { ...state.layout, ...patch };
      const total = merged.first_index + merged.lanes * merged.leds_per_lane;
      setState((prev) => ({ ...prev, layout: merged, led_count: total }));
      try {
        await invoke("set_lane_layout", {
          lanes: merged.lanes,
          ledsPerLane: merged.leds_per_lane,
          firstIndex: merged.first_index,
          serpentine: merged.serpentine,
          bassAtTop: merged.bass_at_top,
        });
        if (total !== state.led_count) {
          await invoke("set_led_count", { count: total });
        }
      } catch (e: unknown) {
        showToast(`Layout error: ${String(e)}`);
      }
    },
    [state.layout, state.led_count, showToast],
  );

  const handleVizStyle = useCallback(
    async (style: string) => {
      setState((prev) => ({ ...prev, viz_style: style }));
      try {
        await invoke("set_viz_style", { style });
      } catch (e: unknown) {
        showToast(`Visualizer error: ${String(e)}`);
      }
    },
    [showToast],
  );

  const handleMarqueeText = useCallback((text: string) => {
    setMarqueeText(text);
    invoke("set_marquee_text", { text }).catch(() => {});
  }, []);

  const handleMarqueeSpeed = useCallback((speed: number) => {
    setMarqueeSpeed(speed);
    invoke("set_marquee_speed", { speed }).catch(() => {});
  }, []);

  const handleGameSpeed = useCallback((speed: number) => {
    setState((prev) => ({ ...prev, game_speed: speed }));
    invoke("set_game_speed", { speed }).catch(() => {});
  }, []);

  const handleApplyProfile = useCallback(
    (profile: Profile) => {
      handleSetMode(profile.mode);
      handleBrightnessChange(profile.brightness);
      handleColorSelect(profile.color);
      if (profile.ledCount !== undefined) {
        handleLedCountChange(profile.ledCount);
      }
      if (profile.audioSensitivity !== undefined) {
        handleSensitivityChange(profile.audioSensitivity);
      }
      showToast(`Profile applied: ${profile.name}`);
    },
    [
      handleSetMode,
      handleBrightnessChange,
      handleColorSelect,
      handleLedCountChange,
      handleSensitivityChange,
      showToast,
    ],
  );

  const handleSaveProfile = useCallback(
    (name: string) => {
      const newProfile: Profile = {
        id: `custom-${Date.now()}`,
        name,
        mode: state.active_mode,
        brightness: state.brightness,
        color: state.static_color,
        ledCount: state.led_count,
        audioSensitivity: state.audio_sensitivity,
      };
      const updated = [...customProfiles, newProfile];
      setCustomProfiles(updated);
      localStorage.setItem(
        "betterrgb_custom_profiles",
        JSON.stringify(updated),
      );
      showToast(`Custom profile saved: ${newProfile.name}`);
    },
    [customProfiles, state, showToast],
  );

  const handleDeleteProfile = useCallback(
    (id: string) => {
      const updated = customProfiles.filter((p) => p.id !== id);
      setCustomProfiles(updated);
      localStorage.setItem(
        "betterrgb_custom_profiles",
        JSON.stringify(updated),
      );
      showToast("Profile removed");
    },
    [customProfiles, showToast],
  );

  const handleToggleAutostart = useCallback(async () => {
    setLoadingAutostart(true);
    const nextState = !autostartEnabled;
    try {
      await invoke("set_autostart", { enable: nextState });
      setAutostartEnabled(nextState);
      showToast(
        nextState
          ? "betterRGB will launch silently in tray at Windows startup"
          : "betterRGB removed from Windows startup",
      );
    } catch (e: unknown) {
      showToast(`Startup setting failed: ${String(e)}`);
    } finally {
      setLoadingAutostart(false);
    }
  }, [autostartEnabled, showToast]);

  const handleScanBle = useCallback(async () => {
    try {
      setScanningBle(true);
      showToast("Scanning for Govee BLE devices...");
      const devs = await invoke<{ address: string; name: string; rssi: number }[]>(
        "scan_govee_ble",
      );
      setState((prev) => ({
        ...prev,
        ble_discovered: devs,
        ble_scanning: false,
        ble_status:
          devs.length === 0
            ? "No Govee BLE devices found"
            : `Found ${devs.length} Govee BLE device(s)`,
      }));
      showToast(
        devs.length === 0
          ? "No Govee BLE devices found nearby"
          : `Found ${devs.length} Govee BLE device(s)`,
      );
    } catch (e: unknown) {
      showToast(`BLE scan error: ${String(e)}`);
    } finally {
      setScanningBle(false);
    }
  }, [showToast]);

  const handleConnectBle = useCallback(
    async (address: string, name?: string) => {
      try {
        await invoke("connect_govee_ble", { address, name: name ?? null });
        showToast(`Connecting to ${name || address}...`);
      } catch (e: unknown) {
        showToast(`BLE connect error: ${String(e)}`);
      }
    },
    [showToast],
  );

  const handleDisconnectBle = useCallback(async () => {
    try {
      await invoke("disconnect_govee_ble");
      showToast("Govee BLE disconnected");
    } catch (e: unknown) {
      showToast(`BLE disconnect error: ${String(e)}`);
    }
  }, [showToast]);

  const handleQuitApp = useCallback(async () => {
    try {
      await invoke("quit_app");
    } catch (e: unknown) {
      showToast(`Quit error: ${String(e)}`);
    }
  }, [showToast]);

  const currentColorHex = rgbToHex(
    state.current_color.r,
    state.current_color.g,
    state.current_color.b,
  );
  const isOff = state.active_mode === "off";
  const deviceLabel = state.devices[0]?.name || "ARGB Controller";

  return (
    <div className="relative flex h-screen w-screen flex-col bg-[#07090e] text-slate-100 overflow-hidden font-sans">
      {/* Aurora ambient glow */}
      <div
        className="pointer-events-none fixed inset-0 z-0"
        style={{
          opacity: 0.25,
          background: isOff
            ? "none"
            : `radial-gradient(600px circle at 25% 12%, ${currentColorHex}59, transparent 70%), radial-gradient(600px circle at 75% 88%, ${currentColorHex}38, transparent 70%)`,
        }}
      />

      <TitleBar
        connected={state.connected}
        deviceLabel={deviceLabel}
        currentColorHex={currentColorHex}
        isOff={isOff}
        onTogglePower={() => handleSetMode(isOff ? "smart" : "off")}
        onStartOpenRgb={() => handleStartOpenRgb(false)}
        onStopArmoury={handleStopArmouryCrate}
        startingOpenRgb={startingOpenRgb}
        sleepTimerSeconds={state.sleep_timer_remaining_secs}
        onCancelSleepTimer={handleCancelSleepTimer}
      />

      {notification && (
        <div className="toast-anim absolute top-14 right-6 z-50 flex items-center gap-2.5 rounded-xl border border-cyan-400/30 bg-slate-900 px-4 py-2.5 text-xs font-medium shadow-2xl">
          <Zap className="h-4 w-4 text-cyan-400" />
          <span className="text-slate-200">{notification}</span>
        </div>
      )}

      <div className="flex-1 flex overflow-hidden relative z-10">
        <Sidebar
          activeTab={activeTab}
          onTabChange={setActiveTab}
          state={state}
          onSensitivityChange={handleSensitivityChange}
          onStartSleepTimer={handleStartSleepTimer}
        />

        <main className="flex-1 p-6 overflow-y-auto flex flex-col gap-6">
          {activeTab === "lighting" && (
            <LightingTab
              state={state}
              onSetMode={handleSetMode}
              onBrightnessChange={handleBrightnessChange}
              onLedCountChange={handleLedCountChange}
              onColorSelect={handleColorSelect}
              onHexColorInput={handleHexColorInput}
              onSensitivityChange={handleSensitivityChange}
              onGameSpeedChange={handleGameSpeed}
            />
          )}

          {activeTab === "profiles" && (
            <ProfilesTab
              customProfiles={customProfiles}
              onApplyProfile={handleApplyProfile}
              onSaveProfile={handleSaveProfile}
              onDeleteProfile={handleDeleteProfile}
            />
          )}

          {activeTab === "diagnostics" && (
            <DiagnosticsTab
              state={state}
              startingOpenRgb={startingOpenRgb}
              onStartOpenRgb={handleStartOpenRgb}
              onStopArmoury={handleStopArmouryCrate}
              onPingHardware={handlePingHardware}
            />
          )}

          {activeTab === "debug" && (
            <DebugTab
              state={state}
              debugIndex={debugIndex}
              debugPaused={debugPaused}
              onIndexFocusChange={(focused) => {
                indexInputFocused.current = focused;
              }}
              marqueeText={marqueeText}
              marqueeSpeed={marqueeSpeed}
              onMarqueeFocusChange={(focused) => {
                marqueeInputFocused.current = focused;
              }}
              onSetMode={handleSetMode}
              onLedCountChange={handleLedCountChange}
              onLaneChange={handleLaneChange}
              onVizStyleChange={handleVizStyle}
              onMarqueeTextChange={handleMarqueeText}
              onMarqueeSpeedChange={handleMarqueeSpeed}
              onGameSpeedChange={handleGameSpeed}
              onSetDebugPattern={handleSetDebugPattern}
              onSetDebugIndex={handleSetDebugIndex}
              onToggleDebugPause={handleToggleDebugPause}
              onShowToast={showToast}
            />
          )}

          {activeTab === "settings" && (
            <SettingsTab
              state={state}
              deviceLabel={deviceLabel}
              autostartEnabled={autostartEnabled}
              loadingAutostart={loadingAutostart}
              scanningBle={scanningBle || state.ble_scanning}
              onToggleAutostart={handleToggleAutostart}
              onTargetFpsChange={handleTargetFpsChange}
              onTargetZoneChange={handleTargetZoneChange}
              onScanBle={handleScanBle}
              onConnectBle={handleConnectBle}
              onDisconnectBle={handleDisconnectBle}
              onQuitApp={handleQuitApp}
            />
          )}
        </main>
      </div>
    </div>
  );
}
