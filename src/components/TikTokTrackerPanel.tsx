import React, { useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  AlertTriangle,
  Edit3,
  ExternalLink,
  Heart,
  Plus,
  RefreshCw,
  Trash2,
  TrendingUp,
  Users,
  Video,
} from "lucide-react";
import { api } from "../api";
import { useI18n } from "../i18n";
import type { AppConfig, TikTokStatSnapshot, TrackedTikTokChannel } from "../types";

interface TikTokTrackerPanelProps {
  config: AppConfig;
  onNotify: (msg: string, isError?: boolean) => void;
}

function formatCompact(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(2)}M`;
  if (n >= 1_000) return `${(n / 1_000).toFixed(1)}K`;
  return String(n);
}

function getLatestAndDelta(history: TikTokStatSnapshot[]) {
  if (!history || history.length === 0) {
    return { latest: null, prev: null, deltaFollowers: null, deltaHearts: null };
  }
  const sorted = [...history].sort((a, b) => a.day.localeCompare(b.day));
  const latest = sorted[sorted.length - 1];
  const prev = sorted.length >= 2 ? sorted[sorted.length - 2] : null;
  return {
    latest,
    prev,
    deltaFollowers: prev ? latest.followers - prev.followers : null,
    deltaHearts: prev ? latest.hearts - prev.hearts : null,
  };
}

export const TikTokTrackerPanel: React.FC<TikTokTrackerPanelProps> = ({
  config,
  onNotify,
}) => {
  const { t } = useI18n();
  const [channels, setChannels] = useState<TrackedTikTokChannel[]>([]);
  const [handleInput, setHandleInput] = useState("");
  const [nicheInput, setNicheInput] = useState("");
  const [linkedCh, setLinkedCh] = useState("");
  const [winTpl, setWinTpl] = useState("");
  const [refreshingId, setRefreshingId] = useState<string | null>(null);
  const [refreshingAll, setRefreshingAll] = useState(false);

  // Manual stats modal state
  const [manualId, setManualId] = useState<string | null>(null);
  const [mFollowers, setMFollowers] = useState("0");
  const [mFollowing, setMFollowing] = useState("0");
  const [mHearts, setMHearts] = useState("0");
  const [mVideos, setMVideos] = useState("0");

  const reload = async () => {
    try {
      const list = await api.listTrackedTikTokChannels();
      setChannels(list);
    } catch (err) {
      onNotify(String(err), true);
    }
  };

  useEffect(() => {
    reload();
  }, []);

  const handleAdd = async () => {
    if (!handleInput.trim()) return;
    try {
      const next = await api.upsertTrackedTikTokChannel({
        id: "",
        handle: handleInput.trim(),
        url: handleInput.trim(),
        nickname: "",
        avatar: "",
        verified: false,
        linked_channel_id: linkedCh,
        niche: nicheInput.trim(),
        winning_template_id: winTpl,
        notes: "",
        added_at: new Date().toISOString(),
        last_checked_at: null,
        last_error: null,
        history: [],
      });
      setChannels(next);
      setHandleInput("");
      setNicheInput("");
      onNotify(t("tracker.addedMsg"));
    } catch (err) {
      onNotify(String(err), true);
    }
  };

  const handleRefreshOne = async (id: string) => {
    setRefreshingId(id);
    try {
      const updated = await api.refreshTrackedTikTokChannel(id);
      setChannels((prev) => prev.map((c) => (c.id === id ? updated : c)));
      onNotify(`${t("tracker.refreshed")}: @${updated.handle}`);
    } catch (err) {
      onNotify(String(err), true);
      await reload();
    } finally {
      setRefreshingId(null);
    }
  };

  const handleRefreshAll = async () => {
    if (channels.length === 0) return;
    setRefreshingAll(true);
    for (const ch of channels) {
      setRefreshingId(ch.id);
      try {
        const updated = await api.refreshTrackedTikTokChannel(ch.id);
        setChannels((prev) => prev.map((c) => (c.id === ch.id ? updated : c)));
      } catch {
        // Error already persisted on channel.last_error
      }
    }
    setRefreshingId(null);
    setRefreshingAll(false);
    await reload();
  };

  const handleDelete = async (id: string) => {
    try {
      const next = await api.removeTrackedTikTokChannel(id);
      setChannels(next);
    } catch (err) {
      onNotify(String(err), true);
    }
  };

  const handleUpdateMeta = async (ch: TrackedTikTokChannel) => {
    try {
      const next = await api.upsertTrackedTikTokChannel(ch);
      setChannels(next);
    } catch (err) {
      onNotify(String(err), true);
    }
  };

  const openManualEditor = (ch: TrackedTikTokChannel) => {
    const { latest } = getLatestAndDelta(ch.history);
    setManualId(ch.id);
    setMFollowers(String(latest?.followers ?? 0));
    setMFollowing(String(latest?.following ?? 0));
    setMHearts(String(latest?.hearts ?? 0));
    setMVideos(String(latest?.videos ?? 0));
  };

  const saveManualStats = async () => {
    if (!manualId) return;
    try {
      const updated = await api.recordManualTikTokStats(
        manualId,
        Math.max(0, parseInt(mFollowers, 10) || 0),
        Math.max(0, parseInt(mFollowing, 10) || 0),
        Math.max(0, parseInt(mHearts, 10) || 0),
        Math.max(0, parseInt(mVideos, 10) || 0)
      );
      setChannels((prev) => prev.map((c) => (c.id === manualId ? updated : c)));
      setManualId(null);
      onNotify(t("tracker.savedStats"));
    } catch (err) {
      onNotify(String(err), true);
    }
  };

  return (
    <div className="h-full flex flex-col gap-3 overflow-hidden">
      {/* Header & Add Form */}
      <div className="studio-card space-y-3 shrink-0">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <div className="flex items-center gap-2">
              <TrendingUp className="w-4 h-4 text-accent-cyan" />
              <h2 className="text-sm font-bold text-white">{t("tracker.title")}</h2>
              <span className="px-2 py-0.5 rounded-full text-[10px] font-mono bg-surface-900 border border-surface-700 text-slate-300">
                {channels.length}
              </span>
            </div>
            <p className="text-[11px] text-slate-400 mt-0.5">
              {t("tracker.subtitle")}
            </p>
          </div>
          {channels.length > 0 && (
            <button
              type="button"
              onClick={handleRefreshAll}
              disabled={refreshingAll}
              className="studio-btn-cyan"
            >
              <RefreshCw
                className={`w-3.5 h-3.5 ${refreshingAll ? "animate-spin" : ""}`}
              />
              {t("tracker.refreshAll")}
            </button>
          )}
        </div>

        <div className="grid grid-cols-1 md:grid-cols-[1.5fr_1fr_1fr_1fr_auto] gap-2">
          <input
            className="studio-input text-xs"
            value={handleInput}
            onChange={(e) => setHandleInput(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && handleAdd()}
            placeholder={t("tracker.addPlaceholder")}
          />
          <input
            className="studio-input text-xs"
            value={nicheInput}
            onChange={(e) => setNicheInput(e.target.value)}
            placeholder={t("tracker.nichePlaceholder")}
          />
          <select
            className="studio-select text-xs"
            value={linkedCh}
            onChange={(e) => setLinkedCh(e.target.value)}
          >
            <option value="">-- {t("tracker.linkedChannel")} --</option>
            {Object.keys(config.channels).map((cid) => (
              <option key={cid} value={cid}>
                {cid}
              </option>
            ))}
          </select>
          <select
            className="studio-select text-xs"
            value={winTpl}
            onChange={(e) => setWinTpl(e.target.value)}
          >
            <option value="">-- {t("tracker.winningTemplate")} --</option>
            {Object.values(config.templates).map((tpl) => (
              <option key={tpl.id} value={tpl.id}>
                {tpl.name}
              </option>
            ))}
          </select>
          <button
            type="button"
            onClick={handleAdd}
            className="studio-btn-primary shrink-0"
          >
            <Plus className="w-3.5 h-3.5" />
            {t("tracker.addBtn")}
          </button>
        </div>
      </div>

      {/* Tracked Channel Cards */}
      <div className="flex-1 overflow-y-auto pr-1 pb-6 space-y-3">
        {channels.length === 0 ? (
          <div className="studio-card h-64 flex flex-col items-center justify-center text-center text-slate-400">
            <TrendingUp className="w-10 h-10 text-surface-600 mb-2" />
            <div className="text-sm font-medium text-slate-300">
              {t("tracker.emptyTitle")}
            </div>
            <p className="text-xs mt-1 max-w-md">{t("tracker.emptyDesc")}</p>
          </div>
        ) : (
          <div className="grid grid-cols-1 lg:grid-cols-2 gap-3">
            {channels.map((ch) => {
              const { latest, deltaFollowers, deltaHearts } = getLatestAndDelta(
                ch.history
              );
              const isBusy = refreshingId === ch.id;
              return (
                <div
                  key={ch.id}
                  className="studio-card space-y-3 border border-surface-700/80"
                >
                  <div className="flex items-start justify-between gap-2">
                    <div className="min-w-0">
                      <div className="flex items-center gap-2">
                        <span className="text-sm font-bold text-white truncate">
                          {ch.nickname || `@${ch.handle}`}
                        </span>
                        <span className="text-xs font-mono text-accent-cyan">
                          @{ch.handle}
                        </span>
                        {ch.niche && (
                          <span className="px-1.5 py-0.5 rounded bg-accent/15 text-accent text-[10px]">
                            {ch.niche}
                          </span>
                        )}
                      </div>
                      <div className="text-[10px] text-slate-400 mt-0.5">
                        {ch.last_checked_at
                          ? `${t("tracker.lastChecked")}: ${ch.last_checked_at.slice(0, 16).replace("T", " ")}`
                          : t("tracker.neverChecked")}
                      </div>
                    </div>

                    <div className="flex items-center gap-1 shrink-0">
                      <button
                        type="button"
                        onClick={() => handleRefreshOne(ch.id)}
                        disabled={isBusy}
                        className="studio-btn-cyan px-2 py-1 text-[11px]"
                      >
                        <RefreshCw
                          className={`w-3 h-3 ${isBusy ? "animate-spin" : ""}`}
                        />
                        {t("tracker.refreshOne")}
                      </button>
                      <button
                        type="button"
                        onClick={() => openManualEditor(ch)}
                        className="studio-btn-ghost px-2 py-1 text-[11px]"
                        title={t("tracker.manualBtn")}
                      >
                        <Edit3 className="w-3 h-3" />
                      </button>
                      <button
                        type="button"
                        onClick={() => openUrl(ch.url).catch(() => {})}
                        className="studio-btn-ghost px-2 py-1 text-[11px]"
                        title={t("tracker.openTiktok")}
                      >
                        <ExternalLink className="w-3 h-3" />
                      </button>
                      <button
                        type="button"
                        onClick={() => handleDelete(ch.id)}
                        className="studio-btn-ghost px-2 py-1 text-rose-400"
                      >
                        <Trash2 className="w-3 h-3" />
                      </button>
                    </div>
                  </div>

                  {/* Stats KPI Row */}
                  <div className="grid grid-cols-3 gap-2">
                    <div className="p-2.5 rounded-lg bg-surface-900 border border-surface-700/70">
                      <div className="flex items-center gap-1 text-[10px] text-slate-400">
                        <Users className="w-3 h-3 text-accent-cyan" />
                        {t("tracker.followers")}
                      </div>
                      <div className="text-base font-bold font-mono text-white mt-0.5 flex items-baseline gap-1.5">
                        {latest ? formatCompact(latest.followers) : "--"}
                        {deltaFollowers !== null && deltaFollowers !== 0 && (
                          <span
                            className={`text-[10px] font-semibold ${
                              deltaFollowers > 0 ? "text-emerald-400" : "text-rose-400"
                            }`}
                          >
                            {deltaFollowers > 0 ? `+${deltaFollowers}` : deltaFollowers}
                          </span>
                        )}
                      </div>
                    </div>

                    <div className="p-2.5 rounded-lg bg-surface-900 border border-surface-700/70">
                      <div className="flex items-center gap-1 text-[10px] text-slate-400">
                        <Heart className="w-3 h-3 text-rose-400" />
                        {t("tracker.hearts")}
                      </div>
                      <div className="text-base font-bold font-mono text-white mt-0.5 flex items-baseline gap-1.5">
                        {latest ? formatCompact(latest.hearts) : "--"}
                        {deltaHearts !== null && deltaHearts !== 0 && (
                          <span
                            className={`text-[10px] font-semibold ${
                              deltaHearts > 0 ? "text-emerald-400" : "text-rose-400"
                            }`}
                          >
                            {deltaHearts > 0 ? `+${formatCompact(deltaHearts)}` : deltaHearts}
                          </span>
                        )}
                      </div>
                    </div>

                    <div className="p-2.5 rounded-lg bg-surface-900 border border-surface-700/70">
                      <div className="flex items-center gap-1 text-[10px] text-slate-400">
                        <Video className="w-3 h-3 text-amber-400" />
                        {t("tracker.videos")}
                      </div>
                      <div className="text-base font-bold font-mono text-white mt-0.5">
                        {latest ? latest.videos : "--"}
                      </div>
                    </div>
                  </div>

                  {ch.last_error && (
                    <div className="px-2.5 py-1.5 rounded-lg bg-amber-500/10 border border-amber-500/30 text-[11px] text-amber-200 flex items-start gap-1.5">
                      <AlertTriangle className="w-3.5 h-3.5 text-amber-400 shrink-0 mt-0.5" />
                      <span>{ch.last_error}</span>
                    </div>
                  )}

                  {/* Linked Preset, Winning Template, Strategy Notes */}
                  <div className="grid grid-cols-2 gap-2">
                    <select
                      className="studio-select text-xs py-1"
                      value={ch.linked_channel_id}
                      onChange={(e) =>
                        handleUpdateMeta({ ...ch, linked_channel_id: e.target.value })
                      }
                    >
                      <option value="">-- {t("tracker.linkedChannel")} --</option>
                      {Object.keys(config.channels).map((cid) => (
                        <option key={cid} value={cid}>
                          {cid}
                        </option>
                      ))}
                    </select>
                    <select
                      className="studio-select text-xs py-1"
                      value={ch.winning_template_id}
                      onChange={(e) =>
                        handleUpdateMeta({
                          ...ch,
                          winning_template_id: e.target.value,
                        })
                      }
                    >
                      <option value="">-- {t("tracker.winningTemplate")} --</option>
                      {Object.values(config.templates).map((tpl) => (
                        <option key={tpl.id} value={tpl.id}>
                          {tpl.name}
                        </option>
                      ))}
                    </select>
                  </div>

                  <input
                    className="studio-input text-xs py-1"
                    defaultValue={ch.notes}
                    onBlur={(e) => {
                      if (e.target.value !== ch.notes) {
                        handleUpdateMeta({ ...ch, notes: e.target.value });
                      }
                    }}
                    placeholder={t("tracker.notesPlaceholder")}
                  />

                  {/* Inline Manual Stats Editor */}
                  {manualId === ch.id && (
                    <div className="p-2.5 rounded-lg bg-surface-950 border border-accent-cyan/40 space-y-2">
                      <div className="grid grid-cols-4 gap-2">
                        <div>
                          <label className="text-[10px] text-slate-400 block mb-0.5">
                            {t("tracker.followers")}
                          </label>
                          <input
                            type="number"
                            className="studio-input text-xs py-1"
                            value={mFollowers}
                            onChange={(e) => setMFollowers(e.target.value)}
                          />
                        </div>
                        <div>
                          <label className="text-[10px] text-slate-400 block mb-0.5">
                            {t("tracker.hearts")}
                          </label>
                          <input
                            type="number"
                            className="studio-input text-xs py-1"
                            value={mHearts}
                            onChange={(e) => setMHearts(e.target.value)}
                          />
                        </div>
                        <div>
                          <label className="text-[10px] text-slate-400 block mb-0.5">
                            {t("tracker.videos")}
                          </label>
                          <input
                            type="number"
                            className="studio-input text-xs py-1"
                            value={mVideos}
                            onChange={(e) => setMVideos(e.target.value)}
                          />
                        </div>
                        <div>
                          <label className="text-[10px] text-slate-400 block mb-0.5">
                            {t("tracker.following")}
                          </label>
                          <input
                            type="number"
                            className="studio-input text-xs py-1"
                            value={mFollowing}
                            onChange={(e) => setMFollowing(e.target.value)}
                          />
                        </div>
                      </div>
                      <div className="flex justify-end gap-1.5">
                        <button
                          type="button"
                          onClick={() => setManualId(null)}
                          className="studio-btn-ghost py-1 px-2.5 text-xs"
                        >
                          {t("tracker.cancel")}
                        </button>
                        <button
                          type="button"
                          onClick={saveManualStats}
                          className="studio-btn-primary py-1 px-2.5 text-xs"
                        >
                          {t("tracker.saveManual")}
                        </button>
                      </div>
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
};
