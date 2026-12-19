import React, { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  CalendarClock,
  Cpu,
  Download,
  FileJson,
  Film,
  FolderKanban,
  Globe,
  Layers,
  ListVideo,
  Moon,
  MoonStar,
  Palette,
  RefreshCw,
  Settings,
  SlidersHorizontal,
  Sparkles,
  Sun,
  TrendingUp,
  Youtube,
} from "lucide-react";
import { api } from "./api";
import { AiStudio } from "./components/AiStudio";
import { AssetLibraryPanel } from "./components/AssetLibraryPanel";
import { BatchWorkspace } from "./components/BatchWorkspace";
import { JobEditor } from "./components/JobEditor";
import { ProcessDock } from "./components/ProcessDock";
import { QueueMonitor } from "./components/QueueMonitor";
import { SchedulerPanel } from "./components/SchedulerPanel";
import { SettingsPanel } from "./components/SettingsPanel";
import { TemplateStudio } from "./components/TemplateStudio";
import { TikTokTrackerPanel } from "./components/TikTokTrackerPanel";
import { UpdateModal } from "./components/UpdateModal";
import { YouTubeDownloader } from "./components/YouTubeDownloader";
import { useI18n } from "./i18n";
import type {
  AppConfig,
  AssetItem,
  FontEntry,
  HistoryEntry,
  LogLine,
  RenderJob,
  ScheduledTask,
  SystemStats,
  ToolStatus,
  UpdateCheckResult,
  UpdateProgressEvent,
} from "./types";

type NavPage =
  | "batch"
  | "editor"
  | "ytdl"
  | "templates"
  | "queue"
  | "scheduler"
  | "ai"
  | "assets"
  | "tracker"
  | "settings";

type ThemeMode = "light" | "dark" | "night";

const THEME_STORAGE_KEY = "tiktok-studio-rs-theme";

function normalizeTheme(raw?: string | null): ThemeMode {
  if (raw === "light" || raw === "dark" || raw === "night") {
    return raw;
  }
  return "dark";
}

function applyDomTheme(mode: ThemeMode) {
  const root = document.documentElement;
  root.setAttribute("data-theme", mode);
  if (mode === "light") {
    root.classList.remove("dark");
  } else {
    root.classList.add("dark");
  }
  try {
    localStorage.setItem(THEME_STORAGE_KEY, mode);
  } catch {
    // Ignore storage write errors
  }
}

function makeInitialDraft(): RenderJob {
  return {
    id: crypto.randomUUID(),
    name: "clip_01",
    source_format: "v1",
    source_json_path: null,
    watch_done_dir: null,
    watch_failed_dir: null,
    source_video: "",
    channel_id: null,
    template_id: "v1_classic",
    template_override: null,
    bg_code: null,
    hook_video: null,
    outro_video: null,
    crop_ratio: "16:9",
    speed_factor: 1.0,
    auto_sub: false,
    sub_language: null,
    title_top: "",
    title_bottom: "",
    legacy_font: null,
    legacy_text_color: null,
    legacy_bg_color: null,
    cuts: [
      {
        start_sec: 0,
        end_sec: 45,
        title_bottom: "",
        flip: false,
        speed_override: null,
      },
    ],
    concat_cuts: false,
    output_dir_override: null,
    status: "pending",
    progress: 0,
    stage: "Queued",
    current_part: 0,
    total_parts: 1,
    fps: 0,
    speed_x: 0,
    eta_sec: null,
    error: null,
    output_files: [],
    created_at: new Date().toISOString(),
    finished_at: null,
  };
}

export default function App() {
  const { locale, setLocale, t } = useI18n();
  const [page, setPage] = useState<NavPage>("batch");
  const [theme, setTheme] = useState<ThemeMode>(() => {
    try {
      return normalizeTheme(localStorage.getItem(THEME_STORAGE_KEY));
    } catch {
      return "dark";
    }
  });
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [fonts, setFonts] = useState<FontEntry[]>([]);
  const [toolStatus, setToolStatus] = useState<ToolStatus | null>(null);
  const [jobs, setJobs] = useState<RenderJob[]>([]);
  const [logs, setLogs] = useState<LogLine[]>([]);
  const [schedules, setSchedules] = useState<ScheduledTask[]>([]);
  const [history, setHistory] = useState<Record<string, HistoryEntry[]>>({});
  const [stats, setStats] = useState<SystemStats | null>(null);
  const [paused, setPaused] = useState(false);
  const [watcherRunning, setWatcherRunning] = useState(false);
  const [draft, setDraft] = useState<RenderJob>(makeInitialDraft);
  const [toast, setToast] = useState<{ msg: string; err: boolean } | null>(null);
  const [bootError, setBootError] = useState<string | null>(null);
  const [appVersion, setAppVersion] = useState<string>("1.0.0");
  const [updateInfo, setUpdateInfo] = useState<UpdateCheckResult | null>(null);
  const [showUpdateModal, setShowUpdateModal] = useState(false);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [installingUpdate, setInstallingUpdate] = useState(false);
  const [updateProgress, setUpdateProgress] = useState<UpdateProgressEvent | null>(
    null
  );

  const handleCheckUpdate = async (silent = false) => {
    setCheckingUpdate(true);
    try {
      const res = await api.checkForUpdates();
      setUpdateInfo(res);
      setAppVersion(res.current_version);
      if (!silent) {
        setShowUpdateModal(true);
      } else if (res.has_update) {
        notify(`${t("update.availableBadge")}: v${res.latest_version}`);
      }
    } catch (err) {
      if (!silent) {
        notify(`${t("update.checkFailed")}: ${String(err)}`, true);
      }
    } finally {
      setCheckingUpdate(false);
    }
  };

  const handleInstallUpdate = async () => {
    if (!updateInfo || !updateInfo.download_url) return;
    setInstallingUpdate(true);
    setUpdateProgress({
      stage: "downloading",
      downloaded_bytes: 0,
      total_bytes: updateInfo.size_bytes,
      percent: 0,
    });
    try {
      const msg = await api.installAppUpdate(
        updateInfo.download_url,
        updateInfo.sha256
      );
      notify(msg);
    } catch (err) {
      setInstallingUpdate(false);
      notify(`${t("update.installFailed")}: ${String(err)}`, true);
    }
  };

  const notify = (msg: string, isError = false) => {
    setToast({ msg, err: isError });
    setTimeout(() => {
      setToast((cur) => (cur?.msg === msg ? null : cur));
    }, 5000);
  };

  useEffect(() => {
    const hasTauri =
      typeof window !== "undefined" &&
      ("__TAURI_INTERNALS__" in window || "__TAURI__" in window);

    if (!hasTauri) {
      setBootError(t("app.desktopHint"));
      return;
    }

    const boot = async () => {
      try {
        const [cfg, fList, qList, lList, flags, hist, schedList] = await Promise.all([
          api.getConfig(),
          api.listFonts(),
          api.getQueue(),
          api.getLogs(),
          api.getQueueFlags(),
          api.getHistory(),
          api.getSchedules(),
        ]);
        setConfig(cfg);
        const cfgTheme = normalizeTheme(cfg.theme);
        setTheme(cfgTheme);
        applyDomTheme(cfgTheme);
        setFonts(fList);
        setJobs(qList);
        setLogs(lList);
        setPaused(flags[0]);
        setWatcherRunning(flags[1]);
        setHistory(hist);
        setSchedules(schedList);
        api.getToolStatus().then(setToolStatus).catch(() => {});
        api.getAppVersion().then(setAppVersion).catch(() => {});
        setTimeout(() => {
          handleCheckUpdate(true);
        }, 2500);
      } catch (err) {
        const message = `${t("app.initFailed")}: ${String(err)}`;
        setBootError(message);
        notify(message, true);
      }
    };
    boot();

    const unlistenQueue = listen<RenderJob[]>("queue-updated", (ev) => {
      setJobs(ev.payload);
      api.getHistory().then(setHistory).catch(() => {});
    });
    const unlistenLog = listen<LogLine>("log-entry", (ev) => {
      setLogs((prev) => [...prev.slice(-300), ev.payload]);
    });
    const unlistenSched = listen<ScheduledTask[]>("schedules-updated", (ev) => {
      setSchedules(ev.payload);
    });
    const unlistenFlags = listen<[boolean, boolean]>("queue-flags-changed", (ev) => {
      setPaused(ev.payload[0]);
      setWatcherRunning(ev.payload[1]);
    });
    const unlistenUpd = listen<UpdateProgressEvent>("update-progress", (ev) => {
      setUpdateProgress(ev.payload);
    });

    const statsTimer = setInterval(() => {
      api.getSystemStats().then(setStats).catch(() => {});
    }, 2000);

    return () => {
      clearInterval(statsTimer);
      unlistenQueue.then((fn) => fn());
      unlistenLog.then((fn) => fn());
      unlistenSched.then((fn) => fn());
      unlistenFlags.then((fn) => fn());
      unlistenUpd.then((fn) => fn());
    };
  }, []);

  const handleSaveConfig = async (next: AppConfig) => {
    const saved = await api.updateConfig(next);
    setConfig(saved);
  };

  const handleTogglePause = async () => {
    const next = await api.setQueuePaused(!paused);
    setPaused(next);
  };

  const handleToggleWatcher = async () => {
    const next = await api.setWatcherRunning(!watcherRunning);
    setWatcherRunning(next);
  };

  const handleApplyAssetToJob = (asset: AssetItem) => {
    setDraft((prev) => {
      if (asset.category === "hook") {
        return { ...prev, hook_video: asset.path };
      }
      if (asset.category === "outro") {
        return { ...prev, outro_video: asset.path };
      }
      if (asset.category === "retention") {
        const baseTpl = structuredClone(
          prev.template_override ||
            config?.templates[prev.template_id] ||
            Object.values(config?.templates || {})[0]
        );
        if (baseTpl) {
          baseTpl.retention.split_screen_enabled = true;
          baseTpl.retention.split_screen_video_path = asset.path;
          return { ...prev, template_override: baseTpl };
        }
        return prev;
      }
      return { ...prev, bg_code: asset.bg_code || asset.path };
    });
    notify(`${t("assets.appliedToJob")}: ${asset.bg_code || asset.name}`);
    setPage("editor");
  };

  if (!config) {
    return (
      <div className="h-screen w-screen bg-surface-950 flex flex-col items-center justify-center p-6 text-center text-slate-300 text-sm gap-3">
        <div className="font-semibold text-white">
          {bootError ? t("app.desktopRequired") : t("app.booting")}
        </div>
        {bootError && (
          <div className="max-w-lg rounded-xl bg-surface-900 border border-surface-700 p-4 text-xs text-slate-300 leading-relaxed">
            {bootError}
          </div>
        )}
      </div>
    );
  }

  const activeCount = stats?.active_workers ?? 0;
  const pendingCount = stats?.pending_jobs ?? 0;
  const enabledSchedCount = schedules.filter((s) => s.enabled).length;
  const isPro = Boolean(config.pro_mode);

  const navItems: [NavPage, string, React.ElementType][] = isPro
    ? [
        ["batch", t("nav.batch"), FileJson],
        ["editor", t("nav.editor"), Film],
        ["ytdl", t("nav.ytdl"), Youtube],
        ["templates", t("nav.templates"), Palette],
        ["queue", t("nav.queue"), ListVideo],
        ["scheduler", t("nav.scheduler"), CalendarClock],
        ["ai", t("nav.ai"), Sparkles],
        ["assets", t("nav.assets"), FolderKanban],
        ["tracker", t("nav.tracker"), TrendingUp],
        ["settings", t("nav.settings"), Settings],
      ]
    : [
        ["batch", t("nav.batch"), FileJson],
        ["editor", t("nav.editor"), Film],
        ["ytdl", t("nav.ytdl"), Youtube],
        ["scheduler", t("nav.scheduler"), CalendarClock],
        ["settings", t("nav.settings"), Settings],
      ];

  const handleToggleProMode = async () => {
    const nextPro = !isPro;
    const saved = await api.updateConfig({ ...config, pro_mode: nextPro });
    setConfig(saved);
    if (
      !nextPro &&
      !["batch", "editor", "ytdl", "scheduler", "settings"].includes(page)
    ) {
      setPage("batch");
    }
  };

  const handleSetTheme = async (next: ThemeMode) => {
    setTheme(next);
    applyDomTheme(next);
    try {
      const saved = await api.updateConfig({ ...config, theme: next });
      setConfig(saved);
    } catch (err) {
      notify(String(err), true);
    }
  };

  return (
    <div className="h-screen w-screen bg-surface-950 text-slate-100 flex overflow-hidden">
      {/* Sidebar Navigation */}
      <aside className="w-56 bg-surface-900 border-r border-surface-700/80 flex flex-col shrink-0">
        <div className="p-4 border-b border-surface-700/70">
          <div className="flex items-center gap-2.5">
            <div className="w-8 h-8 rounded-lg bg-gradient-to-br from-accent to-accent-cyan flex items-center justify-center text-surface-950 font-black text-sm shadow-lg shadow-accent/20">
              RS
            </div>
            <div>
              <div className="text-sm font-bold tracking-tight text-white">
                {t("app.title")}
              </div>
              <div className="text-[10px] font-mono text-accent-cyan">
                {t("app.subtitle")}
              </div>
            </div>
          </div>
        </div>

        <nav className="p-2.5 space-y-1 flex-1 overflow-y-auto">
          {navItems.map(([id, label, Icon]) => (
            <button
              key={id}
              type="button"
              onClick={() => setPage(id)}
              className={`w-full flex items-center justify-between px-3 py-2 rounded-lg text-xs font-medium transition-colors ${
                page === id
                  ? "bg-accent text-white shadow-md shadow-accent/20"
                  : "text-slate-300 hover:bg-surface-800 hover:text-white"
              }`}
            >
              <span className="flex items-center gap-2.5">
                <Icon className="w-4 h-4" />
                {label}
              </span>
              {(id === "batch" || id === "queue") && (activeCount > 0 || pendingCount > 0) && (
                <span className="px-1.5 py-0.5 rounded-full text-[10px] font-mono bg-black/30">
                  {activeCount}/{pendingCount + activeCount}
                </span>
              )}
              {id === "scheduler" && enabledSchedCount > 0 && (
                <span className="px-1.5 py-0.5 rounded-full text-[10px] font-mono bg-accent-cyan/20 text-accent-cyan">
                  {enabledSchedCount}
                </span>
              )}
            </button>
          ))}
        </nav>

        {/* Simple / Pro Mode Switch + Language + Live Telemetry Footer */}
        <div className="p-3 m-2.5 rounded-xl bg-surface-850 border border-surface-700/70 space-y-2 text-[11px]">
          <div className="flex items-center justify-between pb-1.5 border-b border-surface-700/70">
            <span className="flex items-center gap-1.5 text-slate-300">
              <SlidersHorizontal className="w-3.5 h-3.5 text-accent" />
              {t("app.proMode")}
            </span>
            <button
              type="button"
              onClick={handleToggleProMode}
              className={`px-2 py-0.5 rounded-md text-[10px] font-bold uppercase border transition-colors ${
                isPro
                  ? "bg-accent/20 border-accent text-accent"
                  : "bg-surface-900 border-surface-700 text-slate-400 hover:text-white"
              }`}
            >
              {isPro ? "PRO" : t("app.simpleMode")}
            </button>
          </div>
          <div className="pb-1.5 border-b border-surface-700/70 space-y-1.5">
            <div className="flex items-center justify-between">
              <span className="flex items-center gap-1.5 text-slate-400">
                {theme === "light" ? (
                  <Sun className="w-3.5 h-3.5 text-amber-400" />
                ) : theme === "night" ? (
                  <MoonStar className="w-3.5 h-3.5 text-accent-cyan" />
                ) : (
                  <Moon className="w-3.5 h-3.5 text-accent-cyan" />
                )}
                {t("app.theme")}
              </span>
            </div>
            <div className="grid grid-cols-3 rounded-md overflow-hidden border border-surface-700">
              {(
                [
                  ["light", t("app.themeLight"), Sun],
                  ["dark", t("app.themeDark"), Moon],
                  ["night", t("app.themeNight"), MoonStar],
                ] as [ThemeMode, string, React.ElementType][]
              ).map(([mode, label, Icon]) => (
                <button
                  key={mode}
                  type="button"
                  title={label}
                  onClick={() => handleSetTheme(mode)}
                  className={`py-1 text-[10px] font-bold flex items-center justify-center gap-1 transition-colors ${
                    theme === mode
                      ? "bg-accent text-white"
                      : "bg-surface-900 text-slate-400 hover:text-white"
                  }`}
                >
                  <Icon className="w-3 h-3 shrink-0" />
                  <span className="truncate">{label}</span>
                </button>
              ))}
            </div>
          </div>

          <div className="flex items-center justify-between pb-1.5 border-b border-surface-700/70">
            <span className="flex items-center gap-1.5 text-slate-400">
              <Globe className="w-3.5 h-3.5 text-accent-cyan" />
              {t("app.language")}
            </span>
            <div className="flex rounded-md overflow-hidden border border-surface-700">
              {(["vi", "en"] as const).map((code) => (
                <button
                  key={code}
                  type="button"
                  onClick={() => setLocale(code)}
                  className={`px-2 py-0.5 text-[10px] font-bold uppercase transition-colors ${
                    locale === code
                      ? "bg-accent text-white"
                      : "bg-surface-900 text-slate-400 hover:text-white"
                  }`}
                >
                  {code}
                </button>
              ))}
            </div>
          </div>

          <div className="flex items-center justify-between text-slate-300">
            <span className="flex items-center gap-1.5">
              <Cpu className="w-3.5 h-3.5 text-accent-cyan" />
              {t("app.cpuRam")}
            </span>
            <span className="font-mono text-slate-200">
              {stats ? `${stats.cpu_usage.toFixed(0)}%` : "--"}
            </span>
          </div>
          {stats && (
            <div className="text-[10px] font-mono text-slate-400">
              RAM: {(stats.memory_used_mb / 1024).toFixed(1)} /{" "}
              {(stats.memory_total_mb / 1024).toFixed(1)} GB
            </div>
          )}
          <div className="flex items-center justify-between pt-1 border-t border-surface-700/70">
            <span className="flex items-center gap-1.5 text-slate-400">
              <Layers className="w-3 h-3 text-emerald-400" />
              {t("app.encoder")}
            </span>
            <span className="font-mono text-emerald-400 text-[10px]">
              {config.hardware.encoder === "auto"
                ? toolStatus?.recommended_encoder || t("app.detecting")
                : config.hardware.encoder}
            </span>
          </div>

          {/* Version & 1-Click Update Button (DFlow-style) */}
          <div className="pt-1.5 border-t border-surface-700/70">
            <button
              type="button"
              onClick={() =>
                updateInfo?.has_update
                  ? setShowUpdateModal(true)
                  : handleCheckUpdate(false)
              }
              disabled={checkingUpdate}
              className={`w-full flex items-center justify-between px-2 py-1.5 rounded-lg text-[11px] font-medium border transition-colors ${
                updateInfo?.has_update
                  ? "bg-emerald-500/20 border-emerald-500/50 text-emerald-200 hover:bg-emerald-500/30"
                  : "bg-surface-900 border-surface-700 text-slate-300 hover:border-accent-cyan/50 hover:text-white"
              }`}
            >
              <span className="flex items-center gap-1.5 truncate">
                {updateInfo?.has_update ? (
                  <Download className="w-3.5 h-3.5 text-emerald-400 shrink-0 animate-bounce" />
                ) : (
                  <RefreshCw
                    className={`w-3 h-3 text-accent-cyan shrink-0 ${
                      checkingUpdate ? "animate-spin" : ""
                    }`}
                  />
                )}
                <span className="truncate">
                  {updateInfo?.has_update
                    ? `${t("update.availableBadge")} v${updateInfo.latest_version}`
                    : checkingUpdate
                    ? t("update.checking")
                    : t("update.btnCheck")}
                </span>
              </span>
              <span className="font-mono text-[10px] text-slate-400 ml-1 shrink-0">
                v{appVersion}
              </span>
            </button>
          </div>
        </div>
      </aside>

      {/* Main Content Area */}
      <main className="flex-1 flex flex-col overflow-hidden relative">
        <div className="flex-1 p-4 overflow-hidden">
          {page === "batch" && (
            <BatchWorkspace
              config={config}
              jobs={jobs}
              paused={paused}
              onTogglePause={handleTogglePause}
              onEditJob={(j) => {
                const hasLegacyStyle = Boolean(
                  j.legacy_font || j.legacy_text_color || j.legacy_bg_color
                );
                const hasSavedTpl = Boolean(config.templates[j.template_id]);
                setDraft({
                  ...j,
                  template_id:
                    hasLegacyStyle || !hasSavedTpl ? "__from_json__" : j.template_id,
                });
                setPage("editor");
              }}
              onNotify={notify}
            />
          )}
          {page === "editor" && (
            <JobEditor
              config={config}
              fonts={fonts}
              draft={draft}
              setDraft={setDraft}
              onSaveConfig={handleSaveConfig}
              onEnqueued={() => setPage("batch")}
              onNotify={notify}
            />
          )}
          {page === "ytdl" && (
            <YouTubeDownloader config={config} onNotify={notify} />
          )}
          {page === "templates" && (
            <TemplateStudio
              config={config}
              fonts={fonts}
              onSaveConfig={handleSaveConfig}
              onNotify={notify}
            />
          )}
          {page === "queue" && (
            <QueueMonitor
              config={config}
              jobs={jobs}
              logs={logs}
              paused={paused}
              watcherRunning={watcherRunning}
              onTogglePause={handleTogglePause}
              onToggleWatcher={handleToggleWatcher}
              onSaveConfig={handleSaveConfig}
              onNotify={notify}
            />
          )}
          {page === "scheduler" && (
            <SchedulerPanel
              config={config}
              fonts={fonts}
              schedules={schedules}
              onSchedulesChange={setSchedules}
              onSaveConfig={handleSaveConfig}
              onNotify={notify}
            />
          )}
          {page === "ai" && (
            <AiStudio
              config={config}
              onLoadIntoEditor={(j) => {
                setDraft(j);
                setPage("editor");
              }}
              onQueued={() => setPage("queue")}
              onNotify={notify}
            />
          )}
          {page === "assets" && (
            <AssetLibraryPanel
              config={config}
              onApplyAssetToJob={handleApplyAssetToJob}
              onNotify={notify}
            />
          )}
          {page === "tracker" && (
            <TikTokTrackerPanel config={config} onNotify={notify} />
          )}
          {page === "settings" && (
            <SettingsPanel
              config={config}
              fonts={fonts}
              toolStatus={toolStatus}
              history={history}
              onHistoryChange={setHistory}
              onSaveConfig={handleSaveConfig}
              onRefreshTools={async () => {
                const st = await api.getToolStatus();
                setToolStatus(st);
                notify(`${t("app.probedHardware")}: ${st.recommended_encoder}`);
              }}
              onNotify={notify}
            />
          )}
        </div>

        {/* Always-Visible Live Process Progress Bar & Log Console Dock */}
        <ProcessDock
          jobs={jobs}
          logs={logs}
          schedules={schedules}
          maxWorkers={config.hardware.max_workers}
          paused={paused}
          onTogglePause={handleTogglePause}
          onJumpQueue={() => setPage(isPro ? "queue" : "batch")}
          onJumpScheduler={() => setPage("scheduler")}
        />

        {/* Update Modal */}
        {showUpdateModal && updateInfo && (
          <UpdateModal
            info={updateInfo}
            installing={installingUpdate}
            progress={updateProgress}
            onInstall={handleInstallUpdate}
            onRecheck={() => handleCheckUpdate(false)}
            onClose={() => setShowUpdateModal(false)}
          />
        )}

        {/* Toast Notification */}
        {toast && (
          <div
            className={`fixed bottom-4 right-4 z-50 max-w-md px-4 py-2.5 rounded-xl border text-xs font-medium shadow-2xl ${
              toast.err
                ? "bg-rose-950/95 border-rose-700 text-rose-100"
                : "bg-surface-800/95 border-accent-cyan/50 text-slate-100"
            }`}
          >
            {toast.msg}
          </div>
        )}
      </main>
    </div>
  );
}
