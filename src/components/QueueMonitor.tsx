import React, { useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import {
  CheckCircle2,
  Eye,
  FolderOpen,
  Pause,
  Play,
  Plus,
  RefreshCw,
  RotateCcw,
  Terminal,
  Trash2,
  Upload,
  XCircle,
  Zap,
} from "lucide-react";
import { api } from "../api";
import { useI18n } from "../i18n";
import type {
  AppConfig,
  LogLine,
  RenderJob,
  WatchDirectoryConfig,
} from "../types";

interface QueueMonitorProps {
  config: AppConfig;
  jobs: RenderJob[];
  logs: LogLine[];
  paused: boolean;
  watcherRunning: boolean;
  onTogglePause: () => Promise<void>;
  onToggleWatcher: () => Promise<void>;
  onSaveConfig: (next: AppConfig) => Promise<void>;
  onNotify: (msg: string, isError?: boolean) => void;
}

export const QueueMonitor: React.FC<QueueMonitorProps> = ({
  config,
  jobs,
  logs,
  paused,
  watcherRunning,
  onTogglePause,
  onToggleWatcher,
  onSaveConfig,
  onNotify,
}) => {
  const { t } = useI18n();
  const [testingGpu, setTestingGpu] = useState(false);
  const [showWatchConfig, setShowWatchConfig] = useState(false);

  const handleBatchImport = async () => {
    const selected = await open({
      multiple: true,
      filters: [{ name: "JSON Jobs (V1/V2/V3)", extensions: ["json"] }],
    });
    if (!selected) return;
    const paths = Array.isArray(selected) ? selected : [selected];
    try {
      const added = await api.importJobFiles(paths, true);
      onNotify(`${t("queue.msgBatchQueued")}: ${added.length} JSON`);
    } catch (err) {
      onNotify(`${t("queue.msgBatchErr")}: ${String(err)}`, true);
    }
  };

  const handleScanNow = async () => {
    try {
      const count = await api.scanWatchFoldersNow();
      onNotify(`${t("queue.msgScanQueued")}: ${count} JSON`);
    } catch (err) {
      onNotify(`${t("queue.msgScanFailed")}: ${String(err)}`, true);
    }
  };

  const handleSelfTest = async () => {
    setTestingGpu(true);
    try {
      const report = await api.runPipelineSelfTest();
      onNotify(report);
    } catch (err) {
      onNotify(`${t("queue.msgSelfTestFailed")}: ${String(err)}`, true);
    } finally {
      setTestingGpu(false);
    }
  };

  const addWatchFolder = async () => {
    const picked = await open({ directory: true, multiple: false });
    if (typeof picked !== "string") return;
    const parent = picked.replace(/[\\/][^\\/]+$/, "");
    const nextDir: WatchDirectoryConfig = {
      id: crypto.randomUUID(),
      label: `Watch (${picked.split(/[\\/]/).pop() || "Folder"})`,
      todo_dir: picked,
      done_dir: `${parent}\\DA_XONG`,
      failed_dir: `${parent}\\BI_LOI`,
      default_template: "v1_classic",
      default_channel: "",
      enabled: true,
    };
    const nextCfg: AppConfig = {
      ...config,
      watcher: {
        ...config.watcher,
        watch_dirs: [...config.watcher.watch_dirs, nextDir],
      },
    };
    await onSaveConfig(nextCfg);
    onNotify(t("queue.msgAddedWatch"));
  };

  const removeWatchFolder = async (id: string) => {
    const nextCfg: AppConfig = {
      ...config,
      watcher: {
        ...config.watcher,
        watch_dirs: config.watcher.watch_dirs.filter((w) => w.id !== id),
      },
    };
    await onSaveConfig(nextCfg);
  };

  return (
    <div className="h-full flex flex-col gap-4 overflow-hidden">
      {/* Control Bar */}
      <div className="studio-card flex flex-wrap items-center justify-between gap-2 shrink-0">
        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={onTogglePause}
            className={paused ? "studio-btn-primary" : "studio-btn-ghost"}
          >
            {paused ? <Play className="w-3.5 h-3.5" /> : <Pause className="w-3.5 h-3.5" />}
            {paused ? t("queue.resumeWorkers") : t("queue.pauseWorkers")}
          </button>

          <button
            type="button"
            onClick={onToggleWatcher}
            className={watcherRunning ? "studio-btn-cyan" : "studio-btn-ghost"}
          >
            <Eye className="w-3.5 h-3.5" />
            {watcherRunning ? t("queue.watcherActive") : t("queue.startWatcher")}
          </button>

          <button type="button" onClick={handleScanNow} className="studio-btn-ghost">
            <RefreshCw className="w-3.5 h-3.5" />
            {t("queue.scanNow")}
          </button>

          <button
            type="button"
            onClick={() => setShowWatchConfig((v) => !v)}
            className="studio-btn-ghost"
          >
            <FolderOpen className="w-3.5 h-3.5" />
            {t("queue.watchFolders")} ({config.watcher.watch_dirs.length})
          </button>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <button type="button" onClick={handleBatchImport} className="studio-btn-cyan">
            <Upload className="w-3.5 h-3.5" />
            {t("queue.batchAdd")}
          </button>
          <button
            type="button"
            onClick={handleSelfTest}
            disabled={testingGpu}
            className="studio-btn-ghost"
          >
            <Zap className="w-3.5 h-3.5 text-amber-400" />
            {testingGpu ? t("queue.testingGpu") : t("queue.runSelfTest")}
          </button>
          <button
            type="button"
            onClick={() => api.clearFinishedJobs()}
            className="studio-btn-ghost"
          >
            <Trash2 className="w-3.5 h-3.5" />
            {t("queue.clearDone")}
          </button>
        </div>
      </div>

      {/* Expandable Watch Folders Drawer */}
      {showWatchConfig && (
        <div className="studio-card space-y-2 shrink-0">
          <div className="flex items-center justify-between">
            <span className="text-xs font-semibold text-slate-300">
              {t("queue.watchHeader")}
            </span>
            <button type="button" onClick={addWatchFolder} className="studio-btn-cyan">
              <Plus className="w-3.5 h-3.5" />
              {t("queue.addWatchFolder")}
            </button>
          </div>
          {config.watcher.watch_dirs.length === 0 ? (
            <p className="text-xs text-slate-400">{t("queue.noWatchFolders")}</p>
          ) : (
            <div className="space-y-1.5">
              {config.watcher.watch_dirs.map((w) => (
                <div
                  key={w.id}
                  className="flex items-center justify-between gap-3 p-2 rounded-lg bg-surface-900 border border-surface-700 text-xs"
                >
                  <div className="min-w-0 flex-1">
                    <div className="font-semibold text-slate-200">{w.label}</div>
                    <div className="text-[11px] font-mono text-slate-400 truncate">
                      IN: {w.todo_dir} | DONE: {w.done_dir} | ERR: {w.failed_dir}
                    </div>
                  </div>
                  <button
                    type="button"
                    onClick={() => removeWatchFolder(w.id)}
                    className="p-1 text-slate-400 hover:text-rose-400"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                  </button>
                </div>
              ))}
            </div>
          )}
        </div>
      )}

      {/* Main Split: Job Cards + Live Log Console */}
      <div className="flex-1 grid grid-cols-1 lg:grid-cols-[1fr_380px] gap-4 overflow-hidden">
        <div className="studio-card overflow-y-auto space-y-2.5">
          {jobs.length === 0 ? (
            <div className="h-full flex flex-col items-center justify-center text-center text-slate-400 py-12">
              <Play className="w-10 h-10 text-surface-600 mb-2" />
              <div className="text-sm font-medium text-slate-300">
                {t("queue.emptyTitle")}
              </div>
              <p className="text-xs max-w-sm mt-1">{t("queue.emptyDesc")}</p>
            </div>
          ) : (
            [...jobs].reverse().map((job) => (
              <div
                key={job.id}
                className="p-3 rounded-xl bg-surface-900 border border-surface-700 space-y-2"
              >
                <div className="flex items-start justify-between gap-2">
                  <div className="min-w-0">
                    <div className="flex items-center gap-2">
                      <StatusBadge
                        status={job.status}
                        label={t(`queue.status.${job.status}`)}
                      />
                      <span className="text-xs px-1.5 py-0.5 rounded bg-surface-800 border border-surface-600 font-mono text-slate-300 uppercase">
                        {job.source_format}
                      </span>
                      <span className="text-sm font-semibold text-white truncate">
                        {job.name}
                      </span>
                    </div>
                    <div className="text-[11px] text-slate-400 truncate mt-0.5">
                      {job.source_video}
                    </div>
                  </div>

                  <div className="flex items-center gap-1 shrink-0">
                    {job.output_files.length > 0 && (
                      <button
                        type="button"
                        onClick={() => api.openInExplorer(job.output_files[0])}
                        className="studio-btn-ghost px-2 py-1"
                        title={t("queue.openOutput")}
                      >
                        <FolderOpen className="w-3.5 h-3.5 text-emerald-400" />
                      </button>
                    )}
                    {(job.status === "failed" || job.status === "cancelled") && (
                      <button
                        type="button"
                        onClick={() => api.retryJob(job.id)}
                        className="studio-btn-ghost px-2 py-1"
                        title={t("queue.retry")}
                      >
                        <RotateCcw className="w-3.5 h-3.5 text-accent-cyan" />
                      </button>
                    )}
                    {(job.status === "pending" ||
                      job.status === "downloading" ||
                      job.status === "transcribing" ||
                      job.status === "rendering") && (
                      <button
                        type="button"
                        onClick={() => api.cancelJob(job.id)}
                        className="studio-btn-ghost px-2 py-1"
                        title={t("queue.cancel")}
                      >
                        <XCircle className="w-3.5 h-3.5 text-amber-400" />
                      </button>
                    )}
                    <button
                      type="button"
                      onClick={() => api.removeJob(job.id)}
                      className="studio-btn-ghost px-2 py-1"
                      title={t("queue.remove")}
                    >
                      <Trash2 className="w-3.5 h-3.5 text-slate-400 hover:text-rose-400" />
                    </button>
                  </div>
                </div>

                {/* Progress Bar & Telemetry */}
                <div className="space-y-1">
                  <div className="h-1.5 rounded-full bg-surface-800 overflow-hidden">
                    <div
                      className={`h-full transition-all duration-300 ${
                        job.status === "completed"
                          ? "bg-emerald-500"
                          : job.status === "failed"
                          ? "bg-rose-500"
                          : "bg-gradient-to-r from-accent to-accent-cyan"
                      }`}
                      style={{ width: `${Math.min(100, Math.max(0, job.progress))}%` }}
                    />
                  </div>
                  <div className="flex items-center justify-between text-[11px] text-slate-400 font-mono">
                    <span>
                      {job.stage} ({job.current_part}/{job.total_parts})
                    </span>
                    <div className="flex items-center gap-3">
                      {job.fps > 0 && <span>{job.fps.toFixed(0)} fps</span>}
                      {job.speed_x > 0 && (
                        <span className="text-accent-cyan">{job.speed_x.toFixed(2)}x</span>
                      )}
                      {job.eta_sec != null && job.eta_sec > 0 && (
                        <span>ETA {Math.ceil(job.eta_sec)}s</span>
                      )}
                      <span className="text-slate-200 font-semibold">
                        {job.progress.toFixed(0)}%
                      </span>
                    </div>
                  </div>
                </div>

                {job.error && (
                  <div className="text-[11px] text-rose-300 bg-rose-950/50 border border-rose-800/60 rounded-lg px-2.5 py-1.5 font-mono break-all">
                    {job.error}
                  </div>
                )}
              </div>
            ))
          )}
        </div>

        {/* Live Worker Log Console */}
        <div className="studio-card flex flex-col overflow-hidden">
          <div className="flex items-center justify-between pb-2 mb-2 border-b border-surface-700">
            <div className="flex items-center gap-1.5 text-xs font-semibold text-slate-300">
              <Terminal className="w-3.5 h-3.5 text-accent-cyan" />
              {t("queue.logsTitle")} ({logs.length})
            </div>
            <button
              type="button"
              onClick={() => api.clearLogs()}
              className="text-[11px] text-slate-400 hover:text-white"
            >
              {t("queue.clearLogs")}
            </button>
          </div>
          <div className="flex-1 overflow-y-auto font-mono text-[11px] space-y-1 pr-1">
            {logs.length === 0 ? (
              <div className="text-slate-500">{t("queue.waitingLogs")}</div>
            ) : (
              logs.map((line, i) => (
                <div key={i} className="leading-snug break-words">
                  <span className="text-slate-500">[{line.timestamp}] </span>
                  <span
                    className={
                      line.level === "error"
                        ? "text-rose-400"
                        : line.level === "warn"
                        ? "text-amber-400"
                        : line.level === "success"
                        ? "text-emerald-400"
                        : line.level === "gpu"
                        ? "text-fuchsia-300"
                        : line.level === "cron"
                        ? "text-cyan-300"
                        : "text-slate-300"
                    }
                  >
                    {line.message}
                  </span>
                </div>
              ))
            )}
          </div>
        </div>
      </div>
    </div>
  );
};

const StatusBadge: React.FC<{ status: RenderJob["status"]; label: string }> = ({
  status,
  label,
}) => {
  const styles: Record<RenderJob["status"], string> = {
    pending: "bg-slate-700/60 text-slate-300",
    downloading: "bg-sky-500/20 text-sky-300",
    transcribing: "bg-purple-500/20 text-purple-300",
    rendering: "bg-accent/20 text-accent",
    completed: "bg-emerald-500/20 text-emerald-300",
    failed: "bg-rose-500/20 text-rose-300",
    cancelled: "bg-amber-500/20 text-amber-300",
  };
  return (
    <span
      className={`inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[10px] font-semibold uppercase ${styles[status]}`}
    >
      {status === "completed" && <CheckCircle2 className="w-3 h-3" />}
      {label}
    </span>
  );
};
