import React, { useState, memo } from "react";
import { Bookmark, Plus, Sparkles, Trash2 } from "lucide-react";
import { SpotlightCard } from "./SpotlightCard";
import { BUILT_IN_PROFILES, rgbToHex, type Profile } from "../types";

interface ProfilesTabProps {
  customProfiles: Profile[];
  onApplyProfile: (profile: Profile) => void;
  onSaveProfile: (name: string) => void;
  onDeleteProfile: (id: string) => void;
}

export const ProfilesTab: React.FC<ProfilesTabProps> = memo(
  function ProfilesTab({
    customProfiles,
    onApplyProfile,
    onSaveProfile,
    onDeleteProfile,
  }) {
    const [saving, setSaving] = useState(false);
    const [draftName, setDraftName] = useState("");

    const submitProfile = (e: React.FormEvent) => {
      e.preventDefault();
      const trimmed = draftName.trim();
      if (!trimmed) return;
      onSaveProfile(trimmed);
      setDraftName("");
      setSaving(false);
    };

    return (
      <div className="flex flex-col gap-6">
        <div className="flex items-center justify-between gap-4">
          <div>
            <h2 className="text-base font-bold text-white">
              Lighting Profile Manager
            </h2>
            <p className="text-xs text-slate-400">
              Switch between tuned lighting setups or save your current
              configuration (presets preserve your wired LED count).
            </p>
          </div>
          {!saving ? (
            <button
              onClick={() => setSaving(true)}
              className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl bg-cyan-500/20 hover:bg-cyan-500/30 border border-cyan-400/40 text-cyan-300 text-xs font-semibold shadow-lg transition-all cursor-pointer shrink-0"
            >
              <Plus className="h-4 w-4" />
              Save Current As Profile
            </button>
          ) : (
            <form onSubmit={submitProfile} className="flex items-center gap-2">
              <input
                type="text"
                autoFocus
                value={draftName}
                maxLength={40}
                onChange={(e) => setDraftName(e.target.value)}
                placeholder="Profile name..."
                className="w-44 px-3 py-1.5 rounded-lg bg-slate-950 border border-cyan-400/40 text-xs text-white placeholder:text-slate-500 focus:outline-none"
              />
              <button
                type="submit"
                className="px-3 py-1.5 rounded-lg bg-cyan-500/20 hover:bg-cyan-500/30 border border-cyan-400/40 text-cyan-300 text-xs font-semibold cursor-pointer"
              >
                Save
              </button>
              <button
                type="button"
                onClick={() => {
                  setSaving(false);
                  setDraftName("");
                }}
                className="px-2.5 py-1.5 rounded-lg bg-white/[0.04] hover:bg-white/[0.08] border border-white/[0.08] text-slate-400 text-xs cursor-pointer"
              >
                Cancel
              </button>
            </form>
          )}
        </div>

        {/* Built-in Profiles */}
        <div>
          <h3 className="text-xs font-bold uppercase tracking-wider text-slate-400 mb-3 flex items-center gap-1.5">
            <Bookmark className="h-3.5 w-3.5 text-cyan-400" />
            Curated System Presets
          </h3>
          <div className="grid grid-cols-2 gap-3.5">
            {BUILT_IN_PROFILES.map((p) => (
              <SpotlightCard
                key={p.id}
                onClick={() => onApplyProfile(p)}
                className="p-4 cursor-pointer flex items-center justify-between"
              >
                <div className="flex items-center gap-3">
                  <div
                    className="h-10 w-10 rounded-xl flex items-center justify-center text-slate-950 font-bold"
                    style={{
                      backgroundColor: rgbToHex(p.color.r, p.color.g, p.color.b),
                      boxShadow: `0 0 12px ${rgbToHex(p.color.r, p.color.g, p.color.b)}66`,
                    }}
                  >
                    <Sparkles className="h-5 w-5 text-slate-950" />
                  </div>
                  <div>
                    <h4 className="font-bold text-sm text-white">{p.name}</h4>
                    <p className="text-xs text-slate-400 capitalize">
                      Mode: {p.mode} • {Math.round(p.brightness * 100)}%
                      Brightness
                    </p>
                  </div>
                </div>
                <span className="text-xs text-cyan-400 font-semibold">
                  Apply
                </span>
              </SpotlightCard>
            ))}
          </div>
        </div>

        {/* Custom Saved Profiles */}
        <div>
          <h3 className="text-xs font-bold uppercase tracking-wider text-slate-400 mb-3 flex items-center gap-1.5">
            <Bookmark className="h-3.5 w-3.5 text-emerald-400" />
            Your Custom Saved Profiles ({customProfiles.length})
          </h3>
          {customProfiles.length === 0 ? (
            <div className="rounded-2xl border border-white/[0.06] bg-slate-950/40 p-8 text-center text-xs text-slate-500">
              No custom profiles saved yet. Fine-tune your lighting in the
              Lighting tab and click &quot;Save Current As Profile&quot;!
            </div>
          ) : (
            <div className="grid grid-cols-2 gap-3.5">
              {customProfiles.map((p) => (
                <SpotlightCard
                  key={p.id}
                  className="p-4 flex items-center justify-between"
                >
                  <div
                    onClick={() => onApplyProfile(p)}
                    className="flex items-center gap-3 flex-1 cursor-pointer min-w-0"
                  >
                    <div
                      className="h-10 w-10 rounded-xl flex items-center justify-center text-slate-950 font-bold shrink-0"
                      style={{
                        backgroundColor: rgbToHex(
                          p.color.r,
                          p.color.g,
                          p.color.b,
                        ),
                        boxShadow: `0 0 12px ${rgbToHex(p.color.r, p.color.g, p.color.b)}66`,
                      }}
                    >
                      <Sparkles className="h-5 w-5 text-slate-950" />
                    </div>
                    <div className="truncate">
                      <h4 className="font-bold text-sm text-white truncate">
                        {p.name}
                      </h4>
                      <p className="text-xs text-slate-400 capitalize">
                        Mode: {p.mode}
                        {p.ledCount ? ` • ${p.ledCount} LEDs` : ""}
                      </p>
                    </div>
                  </div>

                  <div className="flex items-center gap-2 shrink-0">
                    <button
                      onClick={() => onApplyProfile(p)}
                      className="text-xs text-cyan-400 hover:text-cyan-300 font-semibold px-2 py-1 rounded bg-cyan-500/10 cursor-pointer"
                    >
                      Apply
                    </button>
                    <button
                      onClick={() => onDeleteProfile(p.id)}
                      className="text-slate-500 hover:text-red-400 p-1 cursor-pointer"
                      title="Delete profile"
                    >
                      <Trash2 className="h-4 w-4" />
                    </button>
                  </div>
                </SpotlightCard>
              ))}
            </div>
          )}
        </div>
      </div>
    );
  },
);
