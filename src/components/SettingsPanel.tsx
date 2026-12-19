import React, { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import {
  Bell,
  CheckCircle2,
  Cpu,
  Download,
  FolderOpen,
  History,
  Plus,
  RefreshCw,
  Save,
  Send,
  ShieldCheck,
  Sparkles,
  Trash2,
  XCircle,
} from "lucide-react";
import { api } from "../api";
import { useI18n } from "../i18n";
import type {
  AppConfig,
  HistoryEntry,
  ProcessedSourceEntry,
  ToolStatus,
} from "../types";

interface SettingsPanelProps {
  config: AppConfig;
  toolStatus: ToolStatus | null;
  history: Record<string, HistoryEntry[]>;
  onHistoryChange: (next: Record<string, HistoryEntry[]>) => void;
  onSaveConfig: (next: AppConfig) => Promise<void>;
  onRefreshTools: () => Promise<void>;
  onNotify: (msg: string, isError?: boolean) => void;
}

type SettingsTab =
  | "hardware"
  | "channels"
  | "ai_sub"
  | "monetization"
  | "notifications"
  | "history";

export const SettingsPanel: React.FC<SettingsPanelProps> = ({
  config,
  toolStatus,
  history,
  onHistoryChange,
  onSaveConfig,
  onRefreshTools,
  onNotify,
}) => {
  const { t } = useI18n();
  const [tab, setTab] = useState<SettingsTab>("hardware");
  const [draft, setDraft] = useState<AppConfig>(config);
  const [saving, setSaving] = useState(false);
  const [testingAi, setTestingAi] = useState(false);
  const [newMapKey, setNewMapKey] = useState("");
  const [newMapDir, setNewMapDir] = useState("");
  const [newChannelId, setNewChannelId] = useState("");
  const [newV1PresetId, setNewV1PresetId] = useState("");
  const [availableModels, setAvailableModels] = useState<string[]>([
    "gemini-3.5-flash-lite",
    "gemini-3-flash-preview",
    "gemini-flash-lite-latest",
    "gemini-3.1-flash-lite-preview",
    "gemini-3.1-pro-preview",
    "gemini-flash-latest",
    "gemini-pro-latest",
    "gemini-3.8-flash",
  ]);
  const [loadingModels, setLoadingModels] = useState(false);
  const [ledger, setLedger] = useState<ProcessedSourceEntry[]>([]);
  const [testingZalo, setTestingZalo] = useState(false);
  const [testingTele, setTestingTele] = useState(false);
  const [importingAutopilot, setImportingAutopilot] = useState(false);
  const [discoveringZalo, setDiscoveringZalo] = useState(false);
  const [discoveringTele, setDiscoveringTele] = useState(false);
  const [zaloChatText, setZaloChatText] = useState(
    (config.notifications?.zalo_chat_ids || []).join("\n")
  );

  useEffect(() => {
    setDraft(config);
    setZaloChatText((config.notifications?.zalo_chat_ids || []).join("\n"));
  }, [config]);

  useEffect(() => {
    if (tab === "monetization") {
      api.listProcessedSources().then(setLedger).catch(() => {});
    }
  }, [tab]);

  const parseChatList = (raw: string): string[] =>
    Array.from(
      new Set(
        raw
          .replace(/[,;]/g, "\n")
          .split(/\r?\n/)
          .map((s) => s.trim())
          .filter(Boolean)
      )
    );

  const handleImportAutopilot = async () => {
    setImportingAutopilot(true);
    try {
      const [updated, report] = await api.importAutopilotNotifyConfig();
      setDraft(updated);
      setZaloChatText((updated.notifications.zalo_chat_ids || []).join("\n"));
      await onSaveConfig(updated);
      onNotify(report.message, !report.zalo_found && !report.telegram_found);
    } catch (err) {
      onNotify(String(err), true);
    } finally {
      setImportingAutopilot(false);
    }
  };

  const handleTestZalo = async () => {
    setTestingZalo(true);
    try {
      const chats = parseChatList(zaloChatText);
      const res = await api.testZaloNotify(
        draft.notifications.zalo_api_base,
        draft.notifications.zalo_bot_token,
        chats
      );
      onNotify(res);
    } catch (err) {
      onNotify(`Zalo: ${String(err)}`, true);
    } finally {
      setTestingZalo(false);
    }
  };

  const handleTestTelegram = async () => {
    setTestingTele(true);
    try {
      const res = await api.testTelegramNotify(
        draft.notifications.telegram_bot_token,
        draft.notifications.telegram_chat_id
      );
      onNotify(res);
    } catch (err) {
      onNotify(`Telegram: ${String(err)}`, true);
    } finally {
      setTestingTele(false);
    }
  };

  const handleDiscoverZalo = async () => {
    setDiscoveringZalo(true);
    try {
      const found = await api.discoverZaloChatIds(
        draft.notifications.zalo_api_base,
        draft.notifications.zalo_bot_token
      );
      if (found.length === 0) {
        onNotify("No recent Zalo chat_id updates found (send a message to your bot first)", true);
      } else {
        const merged = Array.from(new Set([...parseChatList(zaloChatText), ...found]));
        setZaloChatText(merged.join("\n"));
        setDraft((prev) => ({
          ...prev,
          notifications: { ...prev.notifications, zalo_chat_ids: merged },
        }));
        onNotify(`Discovered ${found.length} Zalo Chat ID(s)`);
      }
    } catch (err) {
      onNotify(String(err), true);
    } finally {
      setDiscoveringZalo(false);
    }
  };

  const handleDiscoverTelegram = async () => {
    setDiscoveringTele(true);
    try {
      const found = await api.discoverTelegramChatIds(
        draft.notifications.telegram_bot_token
      );
      if (found.length === 0) {
        onNotify("No Telegram updates found (send /start to your bot first)", true);
      } else {
        const ids = found.map(([cid]) => cid).join(", ");
        setDraft((prev) => ({
          ...prev,
          notifications: { ...prev.notifications, telegram_chat_id: ids },
        }));
        onNotify(
          `Found Telegram chat(s): ${found.map(([cid, name]) => `${name} (${cid})`).join(", ")}`
        );
      }
    } catch (err) {
      onNotify(String(err), true);
    } finally {
      setDiscoveringTele(false);
    }
  };

  const handleSave = async () => {
    setSaving(true);
    try {
      const toSave: AppConfig = {
        ...draft,
        notifications: {
          ...draft.notifications,
          zalo_chat_ids: parseChatList(zaloChatText),
        },
      };
      setDraft(toSave);
      await onSaveConfig(toSave);
      onNotify(t("settings.savedMsg"));
    } catch (err) {
      onNotify(`${t("settings.saveFailed")}: ${String(err)}`, true);
    } finally {
      setSaving(false);
    }
  };

  const handleImportLegacyConfig = async () => {
    const picked = await open({
      multiple: false,
      filters: [{ name: "TikTok_Tool_Pro config.json", extensions: ["json"] }],
    });
    if (typeof picked !== "string") return;
    try {
      const [updated, summary] = await api.importLegacyConfig(picked);
      setDraft(updated);
      await onSaveConfig(updated);
      onNotify(summary);
    } catch (err) {
      onNotify(`${t("settings.legacyFailed")}: ${String(err)}`, true);
    }
  };

  const pickPath = async (
    directory: boolean,
    onPicked: (path: string) => void
  ) => {
    const selected = await open({ directory, multiple: false });
    if (typeof selected === "string") onPicked(selected);
  };

  const handleTestGemini = async () => {
    setTestingAi(true);
    try {
      const res = await api.aiTestConnection(
        draft.ai.gemini_api_key,
        draft.ai.gemini_model
      );
      onNotify(res);
    } catch (err) {
      onNotify(`Gemini: ${String(err)}`, true);
    } finally {
      setTestingAi(false);
    }
  };

  const handleFetchModels = async () => {
    setLoadingModels(true);
    try {
      const list = await api.aiListModels(draft.ai.gemini_api_key);
      if (list.length > 0) {
        setAvailableModels(list);
        onNotify(`${t("settings.modelsFetchedMsg")}: ${list.length}`);
      }
    } catch (err) {
      onNotify(`Gemini models: ${String(err)}`, true);
    } finally {
      setLoadingModels(false);
    }
  };

  const addRootMap = () => {
    if (!newMapKey.trim() || !newMapDir.trim()) return;
    setDraft((prev) => ({
      ...prev,
      root_map: {
        ...prev.root_map,
        [newMapKey.trim()]: newMapDir.trim(),
      },
    }));
    setNewMapKey("");
    setNewMapDir("");
  };

  const addChannel = () => {
    const id = newChannelId.trim();
    if (!id) return;
    setDraft((prev) => ({
      ...prev,
      channels: {
        ...prev.channels,
        [id]: {
          channel_name: id,
          default_template: "tem2",
          default_crop: "4:3",
          default_bg_type: "v",
          default_bg_index: "1",
          default_bg_code: `${prev.employee_info.code || "N"}.v.1`,
          default_speed: 1.15,
          default_auto_sub: true,
          default_hook_video: "",
          default_outro_video: "",
          watermark_text: `@${id}`,
          default_style: { font: "1", color: "1", bg: "1" },
        },
      },
    }));
    setNewChannelId("");
  };

  const addV1Preset = () => {
    const id = newV1PresetId.trim();
    if (!id) return;
    setDraft((prev) => ({
      ...prev,
      v1_presets: {
        ...prev.v1_presets,
        [id]: {
          name: id,
          font: "1",
          color: "1",
          bg: "2",
          template: "v1_classic",
        },
      },
    }));
    setNewV1PresetId("");
  };

  const handleImportHistory = async () => {
    const picked = await open({
      multiple: false,
      filters: [{ name: "history_log.json", extensions: ["json"] }],
    });
    if (typeof picked !== "string") return;
    try {
      const [merged, count] = await api.importLegacyHistory(picked);
      onHistoryChange(merged);
      onNotify(`${t("settings.importedHistoryMsg")}: +${count}`);
    } catch (err) {
      onNotify(`${t("settings.legacyFailed")}: ${String(err)}`, true);
    }
  };

  return (
    <div className="h-full flex flex-col gap-4 overflow-hidden">
      {/* Header Bar */}
      <div className="studio-card flex flex-wrap items-center justify-between gap-2 shrink-0">
        <div className="flex flex-wrap gap-1.5">
          {(
            [
              ["hardware", t("settings.tabHardware")],
              ["channels", t("settings.tabChannels")],
              ["ai_sub", t("settings.tabAiSub")],
              ["monetization", t("settings.tabMonetize")],
              ["notifications", t("settings.tabNotify")],
              ["history", t("settings.tabHistory")],
            ] as [SettingsTab, string][]
          ).map(([k, label]) => (
            <button
              key={k}
              type="button"
              onClick={() => setTab(k)}
              className={`px-3 py-1.5 rounded-lg text-xs font-medium border transition-colors ${
                tab === k
                  ? "bg-accent-cyan/15 text-accent-cyan border-accent-cyan/40"
                  : "bg-surface-900 text-slate-400 border-surface-700 hover:text-white"
              }`}
            >
              {label}
            </button>
          ))}
        </div>

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={handleImportLegacyConfig}
            className="studio-btn-cyan"
          >
            <Download className="w-3.5 h-3.5" />
            {t("settings.importLegacy")}
          </button>
          <button
            type="button"
            onClick={handleSave}
            disabled={saving}
            className="studio-btn-primary"
          >
            <Save className="w-3.5 h-3.5" />
            {saving ? t("settings.saving") : t("settings.saveSettings")}
          </button>
        </div>
      </div>

      {/* Content */}
      <div className="flex-1 overflow-y-auto space-y-4 pr-1 pb-6">
        {tab === "hardware" && (
          <>
            <div className="studio-card space-y-3">
              <div className="flex items-center justify-between">
                <div className="flex items-center gap-2 text-xs font-semibold uppercase tracking-wider text-slate-300">
                  <Cpu className="w-4 h-4 text-accent-cyan" />
                  {t("settings.toolsHeader")}
                </div>
                <button
                  type="button"
                  onClick={onRefreshTools}
                  className="studio-btn-ghost"
                >
                  <RefreshCw className="w-3.5 h-3.5" />
                  {t("settings.reprobe")}
                </button>
              </div>

              {toolStatus && (
                <div className="grid grid-cols-2 md:grid-cols-4 gap-2">
                  {[
                    ["FFmpeg", toolStatus.ffmpeg_ok, toolStatus.ffmpeg_path],
                    ["FFprobe", toolStatus.ffprobe_ok, toolStatus.ffprobe_path],
                    ["yt-dlp", toolStatus.yt_dlp_ok, toolStatus.yt_dlp_path],
                    ["whisper-cli", toolStatus.whisper_ok, toolStatus.whisper_path],
                  ].map(([name, ok, path]) => (
                    <div
                      key={String(name)}
                      className="p-2.5 rounded-lg bg-surface-900 border border-surface-700"
                    >
                      <div className="flex items-center gap-1.5 text-xs font-semibold">
                        {ok ? (
                          <CheckCircle2 className="w-3.5 h-3.5 text-emerald-400" />
                        ) : (
                          <XCircle className="w-3.5 h-3.5 text-amber-400" />
                        )}
                        <span>{String(name)}</span>
                      </div>
                      <div className="text-[10px] font-mono text-slate-400 truncate mt-1">
                        {String(path || t("settings.notConfigured"))}
                      </div>
                    </div>
                  ))}
                </div>
              )}

              {toolStatus && toolStatus.encoders.length > 0 && (
                <div className="flex flex-wrap gap-2">
                  {toolStatus.encoders.map((enc) => (
                    <span
                      key={enc.id}
                      className={`px-2.5 py-1 rounded-full text-[11px] font-mono border ${
                        enc.available
                          ? enc.hardware
                            ? "bg-emerald-500/15 text-emerald-300 border-emerald-500/40"
                            : "bg-sky-500/15 text-sky-300 border-sky-500/40"
                          : "bg-surface-900 text-slate-500 border-surface-700"
                      }`}
                    >
                      {enc.available ? t("settings.ready") : t("settings.na")} |{" "}
                      {enc.name}
                    </span>
                  ))}
                </div>
              )}
            </div>

            <div className="studio-card grid grid-cols-1 md:grid-cols-3 gap-3">
              <div>
                <label className="text-[11px] text-slate-400 block mb-1">
                  {t("settings.videoEncoder")}
                </label>
                <select
                  className="studio-select"
                  value={draft.hardware.encoder}
                  onChange={(e) =>
                    setDraft({
                      ...draft,
                      hardware: { ...draft.hardware, encoder: e.target.value },
                    })
                  }
                >
                  <option value="auto">{t("settings.encAuto")}</option>
                  <option value="h264_nvenc">NVIDIA NVENC H.264</option>
                  <option value="hevc_nvenc">NVIDIA NVENC HEVC</option>
                  <option value="h264_qsv">Intel QuickSync H.264</option>
                  <option value="h264_amf">AMD AMF H.264</option>
                  <option value="libx264">CPU libx264</option>
                </select>
              </div>
              <div>
                <label className="text-[11px] text-slate-400 block mb-1">
                  {t("settings.maxWorkers")} ({draft.hardware.max_workers})
                </label>
                <input
                  type="number"
                  min={1}
                  max={12}
                  className="studio-input"
                  value={draft.hardware.max_workers}
                  onChange={(e) =>
                    setDraft({
                      ...draft,
                      hardware: {
                        ...draft.hardware,
                        max_workers: parseInt(e.target.value, 10) || 2,
                      },
                    })
                  }
                />
              </div>
              <div>
                <label className="text-[11px] text-slate-400 block mb-1">
                  {t("settings.nvencPreset")}
                </label>
                <select
                  className="studio-select"
                  value={draft.hardware.nvenc_preset}
                  onChange={(e) =>
                    setDraft({
                      ...draft,
                      hardware: { ...draft.hardware, nvenc_preset: e.target.value },
                    })
                  }
                >
                  <option value="p1">{t("settings.p1")}</option>
                  <option value="p2">{t("settings.p2")}</option>
                  <option value="p3">{t("settings.p3")}</option>
                  <option value="p4">{t("settings.p4")}</option>
                  <option value="p5">{t("settings.p5")}</option>
                  <option value="p6">{t("settings.p6")}</option>
                  <option value="p7">{t("settings.p7")}</option>
                </select>
              </div>
              <div>
                <label className="text-[11px] text-slate-400 block mb-1">
                  {t("settings.qualityCq")}
                </label>
                <input
                  type="number"
                  min={14}
                  max={36}
                  className="studio-input"
                  value={draft.hardware.quality_cq}
                  onChange={(e) =>
                    setDraft({
                      ...draft,
                      hardware: {
                        ...draft.hardware,
                        quality_cq: parseInt(e.target.value, 10) || 23,
                      },
                    })
                  }
                />
              </div>
              <div>
                <label className="text-[11px] text-slate-400 block mb-1">
                  {t("settings.audioBitrate")}
                </label>
                <input
                  type="number"
                  min={96}
                  max={320}
                  step={32}
                  className="studio-input"
                  value={draft.hardware.audio_bitrate_kbps}
                  onChange={(e) =>
                    setDraft({
                      ...draft,
                      hardware: {
                        ...draft.hardware,
                        audio_bitrate_kbps: parseInt(e.target.value, 10) || 192,
                      },
                    })
                  }
                />
              </div>
              <div>
                <label className="text-[11px] text-slate-400 block mb-1">
                  {t("settings.cookiesBrowser")}
                </label>
                <select
                  className="studio-select"
                  value={draft.yt_dlp.cookies_browser}
                  onChange={(e) =>
                    setDraft({
                      ...draft,
                      yt_dlp: { ...draft.yt_dlp, cookies_browser: e.target.value },
                    })
                  }
                >
                  <option value="">{t("settings.none")}</option>
                  <option value="chrome">Chrome</option>
                  <option value="edge">Edge</option>
                  <option value="firefox">Firefox</option>
                  <option value="brave">Brave</option>
                </select>
              </div>
            </div>

            <div className="studio-card space-y-3">
              <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-300">
                {t("settings.dirsHeader")}
              </h3>
              {[
                [
                  t("settings.outputDir"),
                  draft.hardware.output_dir,
                  true,
                  (v: string) =>
                    setDraft({
                      ...draft,
                      hardware: { ...draft.hardware, output_dir: v },
                    }),
                ],
                [
                  t("settings.cacheDir"),
                  draft.hardware.cache_dir,
                  true,
                  (v: string) =>
                    setDraft({
                      ...draft,
                      hardware: { ...draft.hardware, cache_dir: v },
                    }),
                ],
                [
                  t("settings.ffmpegBin"),
                  draft.paths.ffmpeg_path,
                  false,
                  (v: string) =>
                    setDraft({
                      ...draft,
                      paths: { ...draft.paths, ffmpeg_path: v },
                    }),
                ],
                [
                  t("settings.ytdlpBin"),
                  draft.paths.yt_dlp_path,
                  false,
                  (v: string) =>
                    setDraft({
                      ...draft,
                      paths: { ...draft.paths, yt_dlp_path: v },
                    }),
                ],
              ].map(([label, val, isDir, setter]) => (
                <div key={String(label)}>
                  <label className="text-[11px] text-slate-400 block mb-1">
                    {String(label)}
                  </label>
                  <div className="flex gap-2">
                    <input
                      className="studio-input flex-1 text-xs font-mono"
                      value={String(val)}
                      onChange={(e) => (setter as (v: string) => void)(e.target.value)}
                    />
                    <button
                      type="button"
                      onClick={() =>
                        pickPath(Boolean(isDir), setter as (v: string) => void)
                      }
                      className="studio-btn-ghost"
                    >
                      <FolderOpen className="w-3.5 h-3.5" />
                      {t("editor.browse")}
                    </button>
                  </div>
                </div>
              ))}
            </div>
          </>
        )}

        {tab === "channels" && (
          <>
            <div className="studio-card space-y-3">
              <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-300">
                {t("settings.empHeader")}
              </h3>
              <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
                <div>
                  <label className="text-[11px] text-slate-400 block mb-1">
                    {t("settings.empName")}
                  </label>
                  <input
                    className="studio-input"
                    value={draft.employee_info.name}
                    onChange={(e) =>
                      setDraft({
                        ...draft,
                        employee_info: {
                          ...draft.employee_info,
                          name: e.target.value,
                        },
                      })
                    }
                  />
                </div>
                <div>
                  <label className="text-[11px] text-slate-400 block mb-1">
                    {t("settings.empCode")}
                  </label>
                  <input
                    className="studio-input"
                    value={draft.employee_info.code}
                    onChange={(e) =>
                      setDraft({
                        ...draft,
                        employee_info: {
                          ...draft.employee_info,
                          code: e.target.value,
                        },
                      })
                    }
                  />
                </div>
                <div>
                  <label className="text-[11px] text-slate-400 block mb-1">
                    {t("settings.empAssetDir")}
                  </label>
                  <div className="flex gap-1">
                    <input
                      className="studio-input"
                      value={draft.employee_info.asset_dir}
                      onChange={(e) =>
                        setDraft({
                          ...draft,
                          employee_info: {
                            ...draft.employee_info,
                            asset_dir: e.target.value,
                          },
                        })
                      }
                    />
                    <button
                      type="button"
                      onClick={() =>
                        pickPath(true, (p) =>
                          setDraft({
                            ...draft,
                            employee_info: {
                              ...draft.employee_info,
                              asset_dir: p,
                            },
                          })
                        )
                      }
                      className="studio-btn-ghost px-2"
                    >
                      <FolderOpen className="w-3.5 h-3.5" />
                    </button>
                  </div>
                </div>
              </div>

              <div className="space-y-1.5 pt-2 border-t border-surface-700">
                {Object.entries(draft.root_map).map(([k, v]) => (
                  <div
                    key={k}
                    className="flex items-center gap-2 p-2 rounded-lg bg-surface-900 border border-surface-700 text-xs"
                  >
                    <span className="font-mono font-bold text-accent-cyan w-12">
                      {k}
                    </span>
                    <span className="font-mono text-slate-300 flex-1 truncate">
                      {v}
                    </span>
                    <button
                      type="button"
                      onClick={() => {
                        const next = { ...draft.root_map };
                        delete next[k];
                        setDraft({ ...draft, root_map: next });
                      }}
                      className="text-slate-400 hover:text-rose-400"
                    >
                      <Trash2 className="w-3.5 h-3.5" />
                    </button>
                  </div>
                ))}
                <div className="flex gap-2">
                  <input
                    className="studio-input w-24 text-xs"
                    value={newMapKey}
                    onChange={(e) => setNewMapKey(e.target.value)}
                    placeholder="N"
                  />
                  <input
                    className="studio-input flex-1 text-xs"
                    value={newMapDir}
                    onChange={(e) => setNewMapDir(e.target.value)}
                    placeholder="D:\Assets\TeamA"
                  />
                  <button type="button" onClick={addRootMap} className="studio-btn-cyan">
                    <Plus className="w-3.5 h-3.5" />
                    {t("settings.addMap")}
                  </button>
                </div>
              </div>
            </div>

            <div className="studio-card space-y-3">
              <div className="flex items-center justify-between gap-2">
                <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-300">
                  {t("settings.channelsHeader")} ({Object.keys(draft.channels).length})
                </h3>
                <div className="flex gap-2">
                  <input
                    className="studio-input w-44 text-xs"
                    value={newChannelId}
                    onChange={(e) => setNewChannelId(e.target.value)}
                    placeholder={t("settings.channelIdPlaceholder")}
                  />
                  <button type="button" onClick={addChannel} className="studio-btn-cyan">
                    <Plus className="w-3.5 h-3.5" />
                    {t("settings.addChannel")}
                  </button>
                </div>
              </div>

              <div className="space-y-2">
                {Object.entries(draft.channels).map(([id, ch]) => (
                  <div
                    key={id}
                    className="p-3 rounded-lg bg-surface-900 border border-surface-700 space-y-2"
                  >
                    <div className="flex items-center justify-between">
                      <span className="text-xs font-mono font-bold text-accent-cyan">
                        {id}
                      </span>
                      <button
                        type="button"
                        onClick={() => {
                          const next = { ...draft.channels };
                          delete next[id];
                          setDraft({ ...draft, channels: next });
                        }}
                        className="text-slate-400 hover:text-rose-400"
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                      </button>
                    </div>
                    <div className="grid grid-cols-2 md:grid-cols-5 gap-2">
                      <input
                        className="studio-input text-xs"
                        value={ch.channel_name}
                        onChange={(e) =>
                          setDraft({
                            ...draft,
                            channels: {
                              ...draft.channels,
                              [id]: { ...ch, channel_name: e.target.value },
                            },
                          })
                        }
                        placeholder={t("settings.channelNamePlaceholder")}
                      />
                      <select
                        className="studio-select text-xs"
                        value={ch.default_template}
                        onChange={(e) =>
                          setDraft({
                            ...draft,
                            channels: {
                              ...draft.channels,
                              [id]: { ...ch, default_template: e.target.value },
                            },
                          })
                        }
                      >
                        {Object.values(draft.templates).map((tpl) => (
                          <option key={tpl.id} value={tpl.id}>
                            {tpl.id}
                          </option>
                        ))}
                      </select>
                      <input
                        className="studio-input text-xs"
                        value={ch.default_crop}
                        onChange={(e) =>
                          setDraft({
                            ...draft,
                            channels: {
                              ...draft.channels,
                              [id]: { ...ch, default_crop: e.target.value },
                            },
                          })
                        }
                        placeholder="4:3"
                      />
                      <input
                        className="studio-input text-xs"
                        value={ch.default_bg_code}
                        onChange={(e) =>
                          setDraft({
                            ...draft,
                            channels: {
                              ...draft.channels,
                              [id]: { ...ch, default_bg_code: e.target.value },
                            },
                          })
                        }
                        placeholder="N.v.1"
                      />
                      <input
                        className="studio-input text-xs"
                        value={ch.watermark_text}
                        onChange={(e) =>
                          setDraft({
                            ...draft,
                            channels: {
                              ...draft.channels,
                              [id]: { ...ch, watermark_text: e.target.value },
                            },
                          })
                        }
                        placeholder="@Watermark"
                      />
                    </div>
                    <div className="flex flex-wrap items-center gap-4 pt-1 border-t border-surface-800 text-[11px] text-slate-300">
                      <label className="flex items-center gap-1.5">
                        <span>{t("editor.speed")}:</span>
                        <input
                          type="number"
                          step="0.05"
                          min="0.5"
                          max="3"
                          className="studio-input w-20 text-xs py-0.5 px-2"
                          value={ch.default_speed}
                          onChange={(e) =>
                            setDraft({
                              ...draft,
                              channels: {
                                ...draft.channels,
                                [id]: {
                                  ...ch,
                                  default_speed: parseFloat(e.target.value) || 1.0,
                                },
                              },
                            })
                          }
                        />
                      </label>
                      <label className="flex items-center gap-1.5 cursor-pointer">
                        <input
                          type="checkbox"
                          checked={ch.default_auto_sub}
                          onChange={(e) =>
                            setDraft({
                              ...draft,
                              channels: {
                                ...draft.channels,
                                [id]: { ...ch, default_auto_sub: e.target.checked },
                              },
                            })
                          }
                          className="accent-accent"
                        />
                        <span>{t("editor.autoSub")}</span>
                      </label>
                      <input
                        className="studio-input text-xs py-0.5 px-2 flex-1 min-w-[180px]"
                        value={ch.default_outro_video || ""}
                        onChange={(e) =>
                          setDraft({
                            ...draft,
                            channels: {
                              ...draft.channels,
                              [id]: { ...ch, default_outro_video: e.target.value },
                            },
                          })
                        }
                        placeholder={t("settings.outroDefaultPlaceholder")}
                      />
                    </div>
                  </div>
                ))}
              </div>
            </div>

            {/* V1 Presets Management (100% parity with TikTok_Tool_Pro v1_presets) */}
            <div className="studio-card space-y-3">
              <div className="flex items-center justify-between gap-2">
                <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-300">
                  {t("settings.v1PresetsHeader")} (
                  {Object.keys(draft.v1_presets).length})
                </h3>
                <div className="flex gap-2">
                  <input
                    className="studio-input w-40 text-xs"
                    value={newV1PresetId}
                    onChange={(e) => setNewV1PresetId(e.target.value)}
                    placeholder="M1K2"
                  />
                  <button
                    type="button"
                    onClick={addV1Preset}
                    className="studio-btn-cyan"
                  >
                    <Plus className="w-3.5 h-3.5" />
                    {t("settings.addV1Preset")}
                  </button>
                </div>
              </div>

              <div className="space-y-2">
                {Object.entries(draft.v1_presets).map(([id, preset]) => (
                  <div
                    key={id}
                    className="grid grid-cols-[72px_1fr_70px_70px_70px_30px] items-center gap-2 p-2 rounded-lg bg-surface-900 border border-surface-700"
                  >
                    <span className="text-xs font-mono font-bold text-accent-cyan truncate">
                      {id}
                    </span>
                    <input
                      className="studio-input text-xs py-1"
                      value={preset.name}
                      onChange={(e) =>
                        setDraft({
                          ...draft,
                          v1_presets: {
                            ...draft.v1_presets,
                            [id]: { ...preset, name: e.target.value },
                          },
                        })
                      }
                    />
                    <input
                      className="studio-input text-xs py-1 text-center font-mono"
                      value={preset.font}
                      onChange={(e) =>
                        setDraft({
                          ...draft,
                          v1_presets: {
                            ...draft.v1_presets,
                            [id]: { ...preset, font: e.target.value },
                          },
                        })
                      }
                      title={t("editor.legacyFont")}
                    />
                    <input
                      className="studio-input text-xs py-1 text-center font-mono"
                      value={preset.color}
                      onChange={(e) =>
                        setDraft({
                          ...draft,
                          v1_presets: {
                            ...draft.v1_presets,
                            [id]: { ...preset, color: e.target.value },
                          },
                        })
                      }
                      title={t("editor.legacyTextColor")}
                    />
                    <input
                      className="studio-input text-xs py-1 text-center font-mono"
                      value={preset.bg}
                      onChange={(e) =>
                        setDraft({
                          ...draft,
                          v1_presets: {
                            ...draft.v1_presets,
                            [id]: { ...preset, bg: e.target.value },
                          },
                        })
                      }
                      title={t("editor.legacyBgColor")}
                    />
                    <button
                      type="button"
                      onClick={() => {
                        const next = { ...draft.v1_presets };
                        delete next[id];
                        setDraft({ ...draft, v1_presets: next });
                      }}
                      className="text-slate-400 hover:text-rose-400"
                    >
                      <Trash2 className="w-3.5 h-3.5" />
                    </button>
                  </div>
                ))}
              </div>
            </div>
          </>
        )}

        {tab === "ai_sub" && (
          <>
            <div className="studio-card space-y-3">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2 text-xs font-semibold uppercase tracking-wider text-slate-300">
                  <Sparkles className="w-4 h-4 text-accent-cyan" />
                  {t("settings.geminiHeader")}
                  {draft.ai.gemini_api_key.trim() && (
                    <span className="px-2 py-0.5 rounded-full text-[10px] font-mono bg-accent-cyan/15 text-accent-cyan border border-accent-cyan/30 normal-case">
                      {draft.ai.gemini_api_key.trim().startsWith("AQ.")
                        ? "AI Studio / Vertex (AQ.)"
                        : "AI Studio (AIza)"}
                    </span>
                  )}
                </div>
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={handleFetchModels}
                    disabled={loadingModels}
                    className="studio-btn-ghost"
                  >
                    <RefreshCw
                      className={`w-3.5 h-3.5 ${loadingModels ? "animate-spin" : ""}`}
                    />
                    {t("settings.fetchModels")}
                  </button>
                  <button
                    type="button"
                    onClick={handleTestGemini}
                    disabled={testingAi}
                    className="studio-btn-cyan"
                  >
                    {testingAi ? t("settings.testing") : t("settings.testGemini")}
                  </button>
                </div>
              </div>
              <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
                <div className="md:col-span-2">
                  <label className="text-[11px] text-slate-400 block mb-1">
                    {t("settings.geminiKeyMulti")}
                  </label>
                  <textarea
                    rows={2}
                    className="studio-input font-mono text-xs"
                    value={draft.ai.gemini_api_key}
                    onChange={(e) =>
                      setDraft({
                        ...draft,
                        ai: { ...draft.ai, gemini_api_key: e.target.value },
                      })
                    }
                    placeholder="AQ.Ab8... (or AIza..., 1 key per line for auto-rotation)"
                  />
                </div>
                <div>
                  <label className="text-[11px] text-slate-400 block mb-1">
                    {t("settings.geminiModel")}
                  </label>
                  <input
                    list="gemini-model-options"
                    className="studio-input font-mono text-xs"
                    value={draft.ai.gemini_model}
                    onChange={(e) =>
                      setDraft({
                        ...draft,
                        ai: { ...draft.ai, gemini_model: e.target.value },
                      })
                    }
                    placeholder="gemini-3.5-flash-lite"
                  />
                  <datalist id="gemini-model-options">
                    {availableModels.map((m) => (
                      <option key={m} value={m} />
                    ))}
                  </datalist>
                </div>
              </div>
            </div>

            <div className="studio-card space-y-3">
              <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-300">
                {t("settings.whisperHeader")}
              </h3>
              <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
                <div>
                  <label className="text-[11px] text-slate-400 block mb-1">
                    {t("settings.subEngine")}
                  </label>
                  <select
                    className="studio-select"
                    value={draft.subtitle.engine}
                    onChange={(e) =>
                      setDraft({
                        ...draft,
                        subtitle: { ...draft.subtitle, engine: e.target.value },
                      })
                    }
                  >
                    <option value="whisper_local">{t("settings.engLocal")}</option>
                    <option value="groq_api">{t("settings.engGroq")}</option>
                    <option value="openai_api">{t("settings.engOpenai")}</option>
                    <option value="custom_api">{t("settings.engCustom")}</option>
                  </select>
                </div>
                <div>
                  <label className="text-[11px] text-slate-400 block mb-1">
                    {t("settings.defaultSubLang")}
                  </label>
                  <input
                    className="studio-input"
                    value={draft.subtitle.language}
                    onChange={(e) =>
                      setDraft({
                        ...draft,
                        subtitle: { ...draft.subtitle, language: e.target.value },
                      })
                    }
                    placeholder="auto, vi, en, es..."
                  />
                </div>
                <div className="flex items-end pb-1">
                  <label className="flex items-center gap-2 text-xs text-slate-200 cursor-pointer">
                    <input
                      type="checkbox"
                      checked={draft.subtitle.use_gpu}
                      onChange={(e) =>
                        setDraft({
                          ...draft,
                          subtitle: {
                            ...draft.subtitle,
                            use_gpu: e.target.checked,
                          },
                        })
                      }
                      className="accent-accent"
                    />
                    {t("settings.useGpuSub")}
                  </label>
                </div>
              </div>

              {draft.subtitle.engine === "whisper_local" ? (
                <div className="space-y-2.5">
                  <div>
                    <label className="text-[11px] text-slate-400 block mb-1">
                      {t("settings.whisperCliPath")}
                    </label>
                    <div className="flex gap-2">
                      <input
                        className="studio-input flex-1 text-xs font-mono"
                        value={draft.paths.whisper_cli_path}
                        onChange={(e) =>
                          setDraft({
                            ...draft,
                            paths: {
                              ...draft.paths,
                              whisper_cli_path: e.target.value,
                            },
                          })
                        }
                        placeholder="whisper-cli.exe"
                      />
                      <button
                        type="button"
                        onClick={() =>
                          pickPath(false, (p) =>
                            setDraft({
                              ...draft,
                              paths: { ...draft.paths, whisper_cli_path: p },
                            })
                          )
                        }
                        className="studio-btn-ghost"
                      >
                        <FolderOpen className="w-3.5 h-3.5" />
                      </button>
                    </div>
                  </div>
                  <div>
                    <label className="text-[11px] text-slate-400 block mb-1">
                      {t("settings.whisperModelPath")}
                    </label>
                    <div className="flex gap-2">
                      <input
                        className="studio-input flex-1 text-xs font-mono"
                        value={draft.paths.whisper_model_path}
                        onChange={(e) =>
                          setDraft({
                            ...draft,
                            paths: {
                              ...draft.paths,
                              whisper_model_path: e.target.value,
                            },
                          })
                        }
                        placeholder="ggml-large-v3-turbo-q5_0.bin"
                      />
                      <button
                        type="button"
                        onClick={() =>
                          pickPath(false, (p) =>
                            setDraft({
                              ...draft,
                              paths: { ...draft.paths, whisper_model_path: p },
                            })
                          )
                        }
                        className="studio-btn-ghost"
                      >
                        <FolderOpen className="w-3.5 h-3.5" />
                      </button>
                    </div>
                  </div>
                </div>
              ) : (
                <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
                  <div>
                    <label className="text-[11px] text-slate-400 block mb-1">
                      {t("settings.whisperApiKey")}
                    </label>
                    <input
                      type="password"
                      className="studio-input font-mono text-xs"
                      value={draft.subtitle.api_key}
                      onChange={(e) =>
                        setDraft({
                          ...draft,
                          subtitle: { ...draft.subtitle, api_key: e.target.value },
                        })
                      }
                      placeholder="gsk_... / sk-..."
                    />
                  </div>
                  <div>
                    <label className="text-[11px] text-slate-400 block mb-1">
                      {t("settings.whisperApiModel")}
                    </label>
                    <input
                      className="studio-input text-xs"
                      value={draft.subtitle.api_model}
                      onChange={(e) =>
                        setDraft({
                          ...draft,
                          subtitle: { ...draft.subtitle, api_model: e.target.value },
                        })
                      }
                      placeholder="whisper-large-v3-turbo"
                    />
                  </div>
                  <div>
                    <label className="text-[11px] text-slate-400 block mb-1">
                      {t("settings.whisperCustomUrl")}
                    </label>
                    <input
                      className="studio-input text-xs font-mono"
                      value={draft.subtitle.api_url}
                      onChange={(e) =>
                        setDraft({
                          ...draft,
                          subtitle: { ...draft.subtitle, api_url: e.target.value },
                        })
                      }
                    />
                  </div>
                </div>
              )}
            </div>
          </>
        )}

        {tab === "monetization" && (
          <>
            <div className="studio-card space-y-3">
              <div className="flex items-center gap-2 text-xs font-semibold uppercase tracking-wider text-emerald-300">
                <ShieldCheck className="w-4 h-4" />
                {t("settings.monCrpHeader")}
              </div>
              <div className="space-y-2.5">
                <label className="flex items-center gap-2 text-xs text-slate-200 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={draft.monetization.crp_guard_enabled}
                    onChange={(e) =>
                      setDraft({
                        ...draft,
                        monetization: {
                          ...draft.monetization,
                          crp_guard_enabled: e.target.checked,
                        },
                      })
                    }
                    className="accent-emerald-500"
                  />
                  {t("settings.monCrpEnable")}
                </label>

                <div className="grid grid-cols-1 md:grid-cols-2 gap-3 items-center">
                  <div>
                    <label className="text-[11px] text-slate-400 block mb-1">
                      {t("settings.monCrpMinSec")}
                    </label>
                    <input
                      type="number"
                      min={60}
                      max={180}
                      step={1}
                      className="studio-input text-xs w-40"
                      value={draft.monetization.crp_min_duration_sec}
                      onChange={(e) =>
                        setDraft({
                          ...draft,
                          monetization: {
                            ...draft.monetization,
                            crp_min_duration_sec: Math.max(
                              60,
                              parseFloat(e.target.value) || 62
                            ),
                          },
                        })
                      }
                    />
                  </div>
                  <label className="flex items-center gap-2 text-xs text-amber-200 cursor-pointer pt-4">
                    <input
                      type="checkbox"
                      checked={draft.monetization.crp_auto_extend}
                      onChange={(e) =>
                        setDraft({
                          ...draft,
                          monetization: {
                            ...draft.monetization,
                            crp_auto_extend: e.target.checked,
                          },
                        })
                      }
                      className="accent-amber-400"
                    />
                    {t("settings.monCrpAutoExtend")}
                  </label>
                </div>
              </div>
            </div>

            <div className="studio-card space-y-3">
              <div className="flex items-center gap-2 text-xs font-semibold uppercase tracking-wider text-accent-cyan">
                <ShieldCheck className="w-4 h-4" />
                {t("settings.monDupHeader")}
              </div>
              <label className="flex items-center gap-2 text-xs text-slate-200 cursor-pointer">
                <input
                  type="checkbox"
                  checked={draft.monetization.duplicate_guard_enabled}
                  onChange={(e) =>
                    setDraft({
                      ...draft,
                      monetization: {
                        ...draft.monetization,
                        duplicate_guard_enabled: e.target.checked,
                      },
                    })
                  }
                  className="accent-accent-cyan"
                />
                {t("settings.monDupEnable")}
              </label>
              <label className="flex items-center gap-2 text-xs text-slate-300 cursor-pointer">
                <input
                  type="checkbox"
                  checked={draft.monetization.skip_duplicate_on_batch}
                  onChange={(e) =>
                    setDraft({
                      ...draft,
                      monetization: {
                        ...draft.monetization,
                        skip_duplicate_on_batch: e.target.checked,
                      },
                    })
                  }
                  className="accent-accent"
                />
                {t("settings.monDupSkipBatch")}
              </label>
            </div>

            <div className="studio-card space-y-3">
              <div className="flex items-center justify-between gap-2">
                <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-300">
                  {t("settings.monLedgerTitle")} ({ledger.length})
                </h3>
                {ledger.length > 0 && (
                  <button
                    type="button"
                    onClick={async () => {
                      await api.clearProcessedSources();
                      setLedger([]);
                      onNotify(t("settings.monLedgerCleared"));
                    }}
                    className="studio-btn-ghost text-rose-400"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                    {t("settings.monLedgerClearAll")}
                  </button>
                )}
              </div>

              {ledger.length === 0 ? (
                <div className="text-xs text-slate-400 py-6 text-center">
                  {t("settings.monLedgerEmpty")}
                </div>
              ) : (
                <div className="space-y-1.5 max-h-72 overflow-y-auto pr-1">
                  {ledger.slice(0, 120).map((item) => (
                    <div
                      key={item.id}
                      className="flex items-center justify-between gap-2 p-2 rounded-lg bg-surface-900 border border-surface-700 text-xs"
                    >
                      <div className="min-w-0">
                        <div className="flex items-center gap-2">
                          <span className="px-1.5 py-0.5 rounded bg-accent-cyan/15 text-accent-cyan font-mono text-[10px]">
                            {item.channel_id}
                          </span>
                          <span className="font-mono text-white font-semibold truncate">
                            {item.source_key}
                          </span>
                          <span className="text-[10px] text-slate-400">
                            ({item.job_name})
                          </span>
                        </div>
                        <div className="text-[10px] text-slate-500 truncate mt-0.5">
                          {item.rendered_at.slice(0, 19).replace("T", " ")} |{" "}
                          {item.output_count} {t("settings.filesUnit")} | {item.source_raw}
                        </div>
                      </div>
                      <button
                        type="button"
                        onClick={async () => {
                          await api.deleteProcessedSource(item.id);
                          setLedger((prev) => prev.filter((x) => x.id !== item.id));
                        }}
                        className="text-slate-400 hover:text-rose-400 shrink-0"
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                      </button>
                    </div>
                  ))}
                </div>
              )}
            </div>
          </>
        )}

        {tab === "notifications" && (
          <>
            {/* 1-Click Sync from video-autopilot */}
            <div className="studio-card flex flex-wrap items-center justify-between gap-3 border border-accent-cyan/30">
              <div className="space-y-0.5">
                <div className="flex items-center gap-2 text-xs font-semibold text-accent-cyan">
                  <Download className="w-4 h-4" />
                  {t("settings.notifAutopilotTitle")}
                </div>
                <p className="text-[11px] text-slate-400">
                  {t("settings.notifAutopilotDesc")}
                </p>
              </div>
              <button
                type="button"
                onClick={handleImportAutopilot}
                disabled={importingAutopilot}
                className="studio-btn-cyan shrink-0"
              >
                <RefreshCw
                  className={`w-3.5 h-3.5 ${importingAutopilot ? "animate-spin" : ""}`}
                />
                {t("settings.notifImportAutopilotBtn")}
              </button>
            </div>

            {/* Zalo Bot Card */}
            <div className="studio-card space-y-3">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2 text-xs font-semibold uppercase tracking-wider text-sky-300">
                  <Bell className="w-4 h-4" />
                  {t("settings.notifZaloHeader")}
                </div>
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={handleDiscoverZalo}
                    disabled={discoveringZalo}
                    className="studio-btn-ghost"
                  >
                    <RefreshCw
                      className={`w-3.5 h-3.5 ${discoveringZalo ? "animate-spin" : ""}`}
                    />
                    {t("settings.notifDiscoverChat")}
                  </button>
                  <button
                    type="button"
                    onClick={handleTestZalo}
                    disabled={testingZalo}
                    className="studio-btn-cyan"
                  >
                    <Send className="w-3.5 h-3.5" />
                    {testingZalo ? t("settings.testing") : t("settings.notifTestZalo")}
                  </button>
                </div>
              </div>

              <label className="flex items-center gap-2 text-xs font-medium text-white cursor-pointer">
                <input
                  type="checkbox"
                  checked={draft.notifications.zalo_enabled}
                  onChange={(e) =>
                    setDraft({
                      ...draft,
                      notifications: {
                        ...draft.notifications,
                        zalo_enabled: e.target.checked,
                      },
                    })
                  }
                  className="accent-sky-400"
                />
                {t("settings.notifZaloEnable")}
              </label>

              <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
                <div>
                  <label className="text-[11px] text-slate-400 block mb-1">
                    {t("settings.notifZaloToken")}
                  </label>
                  <input
                    type="password"
                    className="studio-input font-mono text-xs"
                    value={draft.notifications.zalo_bot_token}
                    onChange={(e) =>
                      setDraft({
                        ...draft,
                        notifications: {
                          ...draft.notifications,
                          zalo_bot_token: e.target.value,
                        },
                      })
                    }
                    placeholder="zalo_bot_token..."
                  />
                </div>
                <div>
                  <label className="text-[11px] text-slate-400 block mb-1">
                    {t("settings.notifZaloBase")}
                  </label>
                  <input
                    className="studio-input font-mono text-xs"
                    value={draft.notifications.zalo_api_base}
                    onChange={(e) =>
                      setDraft({
                        ...draft,
                        notifications: {
                          ...draft.notifications,
                          zalo_api_base: e.target.value,
                        },
                      })
                    }
                    placeholder="https://bot-api.zaloplatforms.com"
                  />
                </div>
              </div>

              <div>
                <label className="text-[11px] text-slate-400 block mb-1">
                  {t("settings.notifZaloChats")}
                </label>
                <textarea
                  rows={2}
                  className="studio-input font-mono text-xs"
                  value={zaloChatText}
                  onChange={(e) => setZaloChatText(e.target.value)}
                  placeholder="your_zalo_chat_id"
                />
              </div>
            </div>

            {/* Telegram Bot Card */}
            <div className="studio-card space-y-3">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2 text-xs font-semibold uppercase tracking-wider text-indigo-300">
                  <Send className="w-4 h-4" />
                  {t("settings.notifTeleHeader")}
                </div>
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={handleDiscoverTelegram}
                    disabled={discoveringTele}
                    className="studio-btn-ghost"
                  >
                    <RefreshCw
                      className={`w-3.5 h-3.5 ${discoveringTele ? "animate-spin" : ""}`}
                    />
                    {t("settings.notifDiscoverChat")}
                  </button>
                  <button
                    type="button"
                    onClick={handleTestTelegram}
                    disabled={testingTele}
                    className="studio-btn-cyan"
                  >
                    <Send className="w-3.5 h-3.5" />
                    {testingTele ? t("settings.testing") : t("settings.notifTestTele")}
                  </button>
                </div>
              </div>

              {!draft.notifications.telegram_bot_token.trim() && (
                <div className="px-3 py-2 rounded-lg bg-amber-500/10 border border-amber-500/30 text-[11px] text-amber-200">
                  {t("settings.notifTeleNotice")}
                </div>
              )}

              <label className="flex items-center gap-2 text-xs font-medium text-white cursor-pointer">
                <input
                  type="checkbox"
                  checked={draft.notifications.telegram_enabled}
                  onChange={(e) =>
                    setDraft({
                      ...draft,
                      notifications: {
                        ...draft.notifications,
                        telegram_enabled: e.target.checked,
                      },
                    })
                  }
                  className="accent-indigo-400"
                />
                {t("settings.notifTeleEnable")}
              </label>

              <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
                <div>
                  <label className="text-[11px] text-slate-400 block mb-1">
                    {t("settings.notifTeleToken")}
                  </label>
                  <input
                    type="password"
                    className="studio-input font-mono text-xs"
                    value={draft.notifications.telegram_bot_token}
                    onChange={(e) =>
                      setDraft({
                        ...draft,
                        notifications: {
                          ...draft.notifications,
                          telegram_bot_token: e.target.value,
                        },
                      })
                    }
                    placeholder="123456789:ABCdefGHIjklMNO..."
                  />
                </div>
                <div>
                  <label className="text-[11px] text-slate-400 block mb-1">
                    {t("settings.notifTeleChat")}
                  </label>
                  <input
                    className="studio-input font-mono text-xs"
                    value={draft.notifications.telegram_chat_id}
                    onChange={(e) =>
                      setDraft({
                        ...draft,
                        notifications: {
                          ...draft.notifications,
                          telegram_chat_id: e.target.value,
                        },
                      })
                    }
                    placeholder="123456789 (or -100... for group)"
                  />
                </div>
              </div>
            </div>

            {/* Event Triggers */}
            <div className="studio-card space-y-2.5">
              <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-300">
                {t("settings.notifTriggersHeader")}
              </h3>
              <label className="flex items-center gap-2 text-xs text-slate-200 cursor-pointer">
                <input
                  type="checkbox"
                  checked={draft.notifications.notify_on_job_complete}
                  onChange={(e) =>
                    setDraft({
                      ...draft,
                      notifications: {
                        ...draft.notifications,
                        notify_on_job_complete: e.target.checked,
                      },
                    })
                  }
                  className="accent-emerald-500"
                />
                {t("settings.notifOnDone")}
              </label>
              <label className="flex items-center gap-2 text-xs text-slate-200 cursor-pointer">
                <input
                  type="checkbox"
                  checked={draft.notifications.notify_on_job_failed}
                  onChange={(e) =>
                    setDraft({
                      ...draft,
                      notifications: {
                        ...draft.notifications,
                        notify_on_job_failed: e.target.checked,
                      },
                    })
                  }
                  className="accent-rose-500"
                />
                {t("settings.notifOnFail")}
              </label>
              <label className="flex items-center gap-2 text-xs text-slate-200 cursor-pointer">
                <input
                  type="checkbox"
                  checked={draft.notifications.notify_on_cron_trigger}
                  onChange={(e) =>
                    setDraft({
                      ...draft,
                      notifications: {
                        ...draft.notifications,
                        notify_on_cron_trigger: e.target.checked,
                      },
                    })
                  }
                  className="accent-accent-cyan"
                />
                {t("settings.notifOnCron")}
              </label>
            </div>
          </>
        )}

        {tab === "history" && (
          <div className="studio-card space-y-3">
            <div className="flex items-center justify-between gap-2">
              <div className="flex items-center gap-2 text-xs font-semibold uppercase tracking-wider text-slate-300">
                <History className="w-4 h-4 text-accent-cyan" />
                {t("settings.historyHeader")}
              </div>
              <button
                type="button"
                onClick={handleImportHistory}
                className="studio-btn-cyan"
              >
                <Download className="w-3.5 h-3.5" />
                {t("settings.importHistory")}
              </button>
            </div>
            {Object.keys(history).length === 0 ? (
              <div className="text-xs text-slate-400 py-8 text-center">
                {t("settings.historyEmpty")}
              </div>
            ) : (
              Object.entries(history)
                .sort((a, b) => b[0].localeCompare(a[0]))
                .map(([date, entries]) => (
                  <div key={date} className="space-y-1.5">
                    <div className="text-xs font-mono font-bold text-accent-cyan">
                      {date} ({entries.length})
                    </div>
                    {entries.map((e, idx) => (
                      <div
                        key={idx}
                        className="flex items-center justify-between gap-3 p-2.5 rounded-lg bg-surface-900 border border-surface-700 text-xs"
                      >
                        <div className="min-w-0">
                          <div className="font-semibold text-white truncate">
                            {e.name}{" "}
                            <span className="text-[10px] font-mono text-slate-400">
                              [{e.format.toUpperCase()} / {e.template}]
                            </span>
                          </div>
                          <div className="text-[11px] text-slate-400 truncate">
                            {e.time} | {e.parts} {t("settings.filesUnit")} |{" "}
                            {e.duration_sec.toFixed(1)}s | {e.url}
                          </div>
                        </div>
                        {e.output_files.length > 0 && (
                          <button
                            type="button"
                            onClick={() => api.openInExplorer(e.output_files[0])}
                            className="studio-btn-ghost shrink-0"
                          >
                            <FolderOpen className="w-3.5 h-3.5 text-emerald-400" />
                            {t("settings.openFolder")}
                          </button>
                        )}
                      </div>
                    ))}
                  </div>
                ))
            )}
          </div>
        )}
      </div>
    </div>
  );
};
