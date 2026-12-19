import React, { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import {
  AlertTriangle,
  CheckCircle2,
  Download,
  FolderOpen,
  RotateCcw,
  Square,
  Trash2,
  XCircle,
  Youtube,
} from "lucide-react";
import { api } from "../api";
import { useI18n } from "../i18n";
import type { AppConfig, DownloadTaskItem } from "../types";

interface YouTubeDownloaderProps {
  config: AppConfig;
  onNotify: (msg: string, isError?: boolean) => void;
}

export const YouTubeDownloader: React.FC<YouTubeDownloaderProps> = ({
  config,
  onNotify,
}) => {
  const { t } = useI18n();
  const [urlsText, setUrlsText] = useState("");
  const [outputDir, setOutputDir] = useState(
    config.hardware.output_dir
      ? `${config.hardware.output_dir}\\YouTube_Downloads`
      : ""
  );
  const [quality, setQuality] = useState("1080p");
  const [maxRetries, setMaxRetries] = useState(config.download_max_retries ?? 2);
  const [tasks, setTasks] = useState<DownloadTaskItem[]>([]);
  const [isRunning, setIsRunning] = useState(false);

  useEffect(() => {
    api
      .ytdlGetTasks()
      .then(([list, running]) => {
        setTasks(list);
        setIsRunning(running);
      })
      .catch(() => {});

    const unlisten = listen<DownloadTaskItem[]>("ytdl-updated", (ev) => {
      setTasks(ev.payload);
      const active = ev.payload.some(
        (x) => x.status === "downloading" || x.status === "pending" || x.status === "deferred"
      );
      setIsRunning(active);
    });
    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  const pickOutputFolder = async () => {
    const picked = await open({ directory: true, multiple: false });
    if (typeof picked === "string") setOutputDir(picked);
  };

  const handleStart = async () => {
    const urls = urlsText
      .split(/\r?\n/)
      .map((s) => s.trim())
      .filter(Boolean);
    if (urls.length === 0) {
      onNotify(t("ytdl.needUrls"), true);
      return;
    }
    try {
      await api.ytdlAddAndStart(urls, outputDir, quality, maxRetries);
      setUrlsText("");
      setIsRunning(true);
      onNotify(`${t("ytdl.startedMsg")}: ${urls.length}`);
    } catch (err) {
      onNotify(String(err), true);
    }
  };

  const failedCount = tasks.filter(
    (x) => x.status === "failed" || x.status === "cancelled"
  ).length;
  const doneCount = tasks.filter((x) => x.status === "completed").length;
  const deferredCount = tasks.filter((x) => x.status === "deferred").length;

  return (
    <div className="h-full grid grid-cols-1 lg:grid-cols-[420px_1fr] gap-4 overflow-hidden">
      {/* Left: Paste URLs & Options */}
      <div className="studio-card flex flex-col gap-3 overflow-y-auto">
        <div className="flex items-center gap-2">
          <Youtube className="w-5 h-5 text-rose-500" />
          <div>
            <h2 className="text-sm font-bold text-white">{t("ytdl.title")}</h2>
            <p className="text-[11px] text-slate-400">{t("ytdl.subtitle")}</p>
          </div>
        </div>

        <div className="flex-1 flex flex-col">
          <label className="text-[11px] text-slate-400 mb-1 block">
            {t("ytdl.urlsLabel")}
          </label>
          <textarea
            rows={8}
            className="studio-input font-mono text-xs flex-1 min-h-[160px]"
            value={urlsText}
            onChange={(e) => setUrlsText(e.target.value)}
            placeholder={t("ytdl.urlsPlaceholder")}
          />
        </div>

        <div>
          <label className="text-[11px] text-slate-400 mb-1 block">
            {t("ytdl.outputDirLabel")}
          </label>
          <div className="flex gap-1.5">
            <input
              className="studio-input flex-1 text-xs font-mono"
              value={outputDir}
              onChange={(e) => setOutputDir(e.target.value)}
              placeholder={t("ytdl.outputDirPlaceholder")}
            />
            <button
              type="button"
              onClick={pickOutputFolder}
              className="studio-btn-ghost px-2.5"
            >
              <FolderOpen className="w-3.5 h-3.5" />
            </button>
          </div>
        </div>

        <div className="grid grid-cols-2 gap-2.5">
          <div>
            <label className="text-[11px] text-slate-400 mb-1 block">
              {t("ytdl.qualityLabel")}
            </label>
            <select
              className="studio-select text-xs"
              value={quality}
              onChange={(e) => setQuality(e.target.value)}
            >
              <option value="1080p">Full HD 1080p (MP4)</option>
              <option value="720p">HD 720p (MP4)</option>
              <option value="best">{t("ytdl.qualBest")}</option>
              <option value="audio_mp3">{t("ytdl.qualMp3")}</option>
            </select>
          </div>
          <div>
            <label className="text-[11px] text-slate-400 mb-1 block">
              {t("ytdl.rollbackRetriesLabel")}
            </label>
            <input
              type="number"
              min={0}
              max={5}
              className="studio-input text-xs"
              value={maxRetries}
              onChange={(e) =>
                setMaxRetries(Math.max(0, Math.min(5, parseInt(e.target.value, 10) || 0)))
              }
            />
          </div>
        </div>

        <div className="p-2.5 rounded-lg bg-amber-500/10 border border-amber-500/30 text-[11px] text-amber-200 leading-relaxed">
          {t("ytdl.rollbackHint")}
        </div>

        <div className="flex gap-2">
          <button
            type="button"
            onClick={handleStart}
            className="studio-btn-primary flex-1 py-2.5"
          >
            <Download className="w-4 h-4" />
            {t("ytdl.startBtn")}
          </button>
          {isRunning && (
            <button
              type="button"
              onClick={() => api.ytdlStop()}
              className="studio-btn-ghost text-rose-400 px-3"
            >
              <Square className="w-4 h-4" />
            </button>
          )}
        </div>
      </div>

      {/* Right: Download Queue & Rollback Status */}
      <div className="studio-card flex flex-col overflow-hidden gap-3">
        <div className="flex flex-wrap items-center justify-between gap-2 pb-2 border-b border-surface-700 shrink-0">
          <div className="flex items-center gap-2 text-xs font-bold text-white">
            <span>
              {t("ytdl.queueTitle")} ({doneCount}/{tasks.length})
            </span>
            {deferredCount > 0 && (
              <span className="px-2 py-0.5 rounded-full text-[10px] font-mono bg-amber-500/20 text-amber-300 border border-amber-500/40">
                {t("ytdl.deferredCount")}: {deferredCount}
              </span>
            )}
          </div>
          <div className="flex items-center gap-1.5">
            {failedCount > 0 && (
              <button
                type="button"
                onClick={async () => {
                  const n = await api.ytdlRetryFailed();
                  if (n > 0) onNotify(`${t("ytdl.retryingFailed")}: ${n}`);
                }}
                className="studio-btn-cyan text-xs py-1"
              >
                <RotateCcw className="w-3.5 h-3.5" />
                {t("ytdl.retryFailedBtn")} ({failedCount})
              </button>
            )}
            {doneCount > 0 && (
              <button
                type="button"
                onClick={() => api.ytdlClearCompleted()}
                className="studio-btn-ghost text-xs py-1"
              >
                {t("queue.clearDone")}
              </button>
            )}
            {outputDir && (
              <button
                type="button"
                onClick={() => api.openInExplorer(outputDir)}
                className="studio-btn-ghost text-xs py-1"
              >
                <FolderOpen className="w-3.5 h-3.5 text-emerald-400" />
                {t("settings.openFolder")}
              </button>
            )}
          </div>
        </div>

        <div className="flex-1 overflow-y-auto space-y-2 pr-1">
          {tasks.length === 0 ? (
            <div className="h-full flex flex-col items-center justify-center text-center text-slate-400">
              <Download className="w-10 h-10 text-surface-600 mb-2" />
              <div className="text-sm font-medium text-slate-300">
                {t("ytdl.emptyTitle")}
              </div>
              <p className="text-xs text-slate-500 mt-1 max-w-md">
                {t("ytdl.emptyDesc")}
              </p>
            </div>
          ) : (
            tasks.map((item) => (
              <div
                key={item.id}
                className={`p-3 rounded-xl border space-y-1.5 ${
                  item.status === "deferred"
                    ? "bg-amber-950/30 border-amber-500/40"
                    : item.status === "failed"
                    ? "bg-rose-950/30 border-rose-700/50"
                    : item.status === "completed"
                    ? "bg-emerald-950/20 border-emerald-700/40"
                    : "bg-surface-900 border-surface-700"
                }`}
              >
                <div className="flex items-center justify-between gap-2">
                  <div className="flex items-center gap-2 min-w-0">
                    {item.status === "completed" && (
                      <CheckCircle2 className="w-4 h-4 text-emerald-400 shrink-0" />
                    )}
                    {item.status === "failed" && (
                      <XCircle className="w-4 h-4 text-rose-400 shrink-0" />
                    )}
                    {item.status === "deferred" && (
                      <AlertTriangle className="w-4 h-4 text-amber-400 shrink-0" />
                    )}
                    <div className="min-w-0">
                      <div className="text-xs font-semibold text-white truncate">
                        {item.title}
                      </div>
                      <div className="text-[10px] font-mono text-slate-400 truncate">
                        {item.url}
                      </div>
                    </div>
                  </div>

                  <div className="flex items-center gap-1.5 shrink-0">
                    <span className="text-[10px] font-mono px-2 py-0.5 rounded bg-black/40 text-slate-200">
                      {item.status === "downloading"
                        ? `${item.progress.toFixed(0)}% ${item.speed_text}`
                        : item.status === "deferred"
                        ? `${t("ytdl.statusDeferred")} (${item.retry_count}/${item.max_retries})`
                        : t(`ytdl.status.${item.status}`)}
                    </span>
                    {item.output_path && (
                      <button
                        type="button"
                        onClick={() => api.openInExplorer(item.output_path!)}
                        className="p-1 rounded bg-surface-800 hover:bg-surface-700 text-emerald-400"
                        title={t("settings.openFolder")}
                      >
                        <FolderOpen className="w-3.5 h-3.5" />
                      </button>
                    )}
                    <button
                      type="button"
                      onClick={() => api.ytdlRemoveTask(item.id)}
                      className="p-1 rounded bg-surface-800 hover:bg-rose-500/20 text-slate-400 hover:text-rose-400"
                    >
                      <Trash2 className="w-3.5 h-3.5" />
                    </button>
                  </div>
                </div>

                {item.status === "downloading" && (
                  <div className="h-1.5 rounded-full bg-surface-950 overflow-hidden">
                    <div
                      className="h-full bg-gradient-to-r from-accent to-accent-cyan transition-all duration-200"
                      style={{ width: `${Math.max(3, item.progress)}%` }}
                    />
                  </div>
                )}

                {item.last_error && (
                  <div className="text-[11px] text-amber-200/90 truncate">
                    {item.last_error}
                  </div>
                )}
              </div>
            ))
          )}
        </div>
      </div>
    </div>
  );
};
