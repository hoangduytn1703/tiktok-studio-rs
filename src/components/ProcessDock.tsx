import React, { useEffect, useMemo, useRef, useState } from "react";
import {
  Activity,
  ChevronDown,
  ChevronUp,
  Clock,
  Pause,
  Play,
  Terminal,
  Trash2,
  XCircle,
} from "lucide-react";
import { api, formatEtaDuration } from "../api";
import { useI18n } from "../i18n";
import type { LogLine, RenderJob, ScheduledTask } from "../types";

interface ProcessDockProps {
  jobs: RenderJob[];
  logs: LogLine[];
  schedules: ScheduledTask[];
  maxWorkers: number;
  paused: boolean;
  onTogglePause: () => Promise<void>;
  onJumpQueue: () => void;
  onJumpScheduler: () => void;
}

type LogFilter = "all" | "gpu" | "cron" | "error";

export const ProcessDock: React.FC<ProcessDockProps> = ({
  jobs,
  logs,
  schedules,
  maxWorkers,
  paused,
  onTogglePause,
  onJumpQueue,
  onJumpScheduler,
}) => {
  const { t } = useI18n();
  const [expanded, setExpanded] = useState(true);
  const [logFilter, setLogFilter] = useState<LogFilter>("all");
  const [autoScroll, setAutoScroll] = useState(true);
  const [nowMs, setNowMs] = useState(() => Date.now());
  const logEndRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const id = setInterval(() => setNowMs(Date.now()), 1000);
    return () => clearInterval(id);
  }, []);

  const activeJobs = useMemo(
    () =>
      jobs.filter(
        (j) =>
          j.status === "downloading" ||
          j.status === "transcribing" ||
          j.status === "rendering"
      ),
    [jobs]
  );

  const pendingJobs = useMemo(
    () => jobs.filter((j) => j.status === "pending"),
    [jobs]
  );
  const doneJobs = useMemo(
    () => jobs.filter((j) => j.status === "completed"),
    [jobs]
  );

  const batchJobs = useMemo(
    () =>
      jobs.filter(
        (j) =>
          j.status === "pending" ||
          j.status === "downloading" ||
          j.status === "transcribing" ||
          j.status === "rendering" ||
          j.status === "completed"
      ),
    [jobs]
  );

  const overallPercent = useMemo(() => {
    if (batchJobs.length === 0) return 0;
    const sum = batchJobs.reduce(
      (acc, j) => acc + (j.status === "completed" ? 100 : j.progress),
      0
    );
    return Math.min(100, Math.max(0, sum / batchJobs.length));
  }, [batchJobs]);

  const totalFps = useMemo(
    () => activeJobs.reduce((acc, j) => acc + (j.fps || 0), 0),
    [activeJobs]
  );

  const avgSpeed = useMemo(() => {
    const withSpeed = activeJobs.filter((j) => j.speed_x > 0);
    if (withSpeed.length === 0) return 0;
    return withSpeed.reduce((acc, j) => acc + j.speed_x, 0) / withSpeed.length;
  }, [activeJobs]);

  const totalEtaSec = useMemo(() => {
    const activeEtas = activeJobs
      .map((j) => j.eta_sec ?? 0)
      .filter((v) => v > 0);
    if (activeEtas.length === 0) return null;
    const activeMax = Math.max(...activeEtas);
    const avgJobSec = activeEtas.reduce((a, b) => a + b, 0) / activeEtas.length;
    const pendingWaves = Math.ceil(pendingJobs.length / Math.max(1, maxWorkers));
    return activeMax + pendingWaves * avgJobSec;
  }, [activeJobs, pendingJobs.length, maxWorkers]);

  const nextSchedule = useMemo(() => {
    const upcoming = schedules
      .filter((s) => s.enabled && s.next_run_at)
      .map((s) => ({ task: s, ts: new Date(s.next_run_at as string).getTime() }))
      .filter((x) => !Number.isNaN(x.ts) && x.ts > nowMs)
      .sort((a, b) => a.ts - b.ts);
    return upcoming[0] ?? null;
  }, [schedules, nowMs]);

  const filteredLogs = useMemo(() => {
    if (logFilter === "all") return logs;
    if (logFilter === "error") {
      return logs.filter((l) => l.level === "error" || l.level === "warn");
    }
    return logs.filter((l) => l.level === logFilter);
  }, [logs, logFilter]);

  useEffect(() => {
    if (expanded && autoScroll && logEndRef.current) {
      logEndRef.current.scrollIntoView({ behavior: "smooth" });
    }
  }, [filteredLogs.length, expanded, autoScroll]);

  const isRunning = activeJobs.length > 0;
  const hasWork = activeJobs.length > 0 || pendingJobs.length > 0;

  return (
    <div className="shrink-0 border-t border-surface-700/90 bg-surface-900/95 backdrop-blur-md">
      {/* Always-visible Live Process Progress Strip */}
      <div className="px-4 py-2 flex flex-wrap items-center gap-3">
        <button
          type="button"
          onClick={() => setExpanded((v) => !v)}
          className="flex items-center gap-2 text-xs font-semibold text-white hover:text-accent-cyan transition-colors"
        >
          <span className="relative flex h-2.5 w-2.5">
            {isRunning && (
              <span className="animate-ping absolute inline-flex h-full w-full rounded-full bg-accent-cyan opacity-75" />
            )}
            <span
              className={`relative inline-flex rounded-full h-2.5 w-2.5 ${
                isRunning
                  ? "bg-accent-cyan"
                  : paused
                  ? "bg-amber-400"
                  : "bg-emerald-400"
              }`}
            />
          </span>
          <Activity className="w-3.5 h-3.5 text-accent-cyan" />
          <span>
            {isRunning
              ? `${t("dock.running")}: ${activeJobs.length}/${maxWorkers}`
              : paused
              ? t("dock.paused")
              : t("dock.idle")}
          </span>
          {expanded ? (
            <ChevronDown className="w-3.5 h-3.5 text-slate-400" />
          ) : (
            <ChevronUp className="w-3.5 h-3.5 text-slate-400" />
          )}
        </button>

        {/* Global Progress Bar */}
        <div
          onClick={onJumpQueue}
          className="flex-1 min-w-[180px] flex items-center gap-2.5 cursor-pointer group"
          title={t("dock.openQueueHint")}
        >
          <div className="relative flex-1 h-2.5 rounded-full bg-surface-800 border border-surface-700 overflow-hidden">
            <div
              className={`relative h-full transition-all duration-300 ${
                isRunning
                  ? "bg-gradient-to-r from-accent via-fuchsia-500 to-accent-cyan progress-shimmer"
                  : overallPercent >= 99.9 && doneJobs.length > 0
                  ? "bg-emerald-500"
                  : "bg-surface-600"
              }`}
              style={{ width: `${hasWork || doneJobs.length > 0 ? overallPercent : 0}%` }}
            />
          </div>
          <span className="text-xs font-mono font-bold text-slate-200 w-10 text-right">
            {hasWork || doneJobs.length > 0 ? `${overallPercent.toFixed(0)}%` : "0%"}
          </span>
        </div>

        {/* Live Speed, FPS & ETA Telemetry */}
        <div className="flex flex-wrap items-center gap-2 text-[11px] font-mono">
          {pendingJobs.length > 0 && (
            <span className="px-2 py-0.5 rounded bg-surface-800 border border-surface-700 text-slate-300">
              {t("dock.pending")}: {pendingJobs.length}
            </span>
          )}
          {totalFps > 0 && (
            <span className="px-2 py-0.5 rounded bg-fuchsia-500/15 border border-fuchsia-500/30 text-fuchsia-300">
              {totalFps.toFixed(0)} fps
            </span>
          )}
          {avgSpeed > 0 && (
            <span className="px-2 py-0.5 rounded bg-accent-cyan/15 border border-accent-cyan/30 text-accent-cyan">
              {avgSpeed.toFixed(2)}x
            </span>
          )}
          {totalEtaSec != null && totalEtaSec > 0 ? (
            <span className="px-2 py-0.5 rounded bg-accent/15 border border-accent/40 text-accent font-semibold">
              {t("dock.eta")}: ~{formatEtaDuration(totalEtaSec)}
            </span>
          ) : nextSchedule ? (
            <button
              type="button"
              onClick={onJumpScheduler}
              className="flex items-center gap-1 px-2 py-0.5 rounded bg-cyan-500/10 border border-cyan-500/30 text-cyan-300 hover:bg-cyan-500/20"
            >
              <Clock className="w-3 h-3" />
              <span>
                {nextSchedule.task.name}:{" "}
                {formatEtaDuration((nextSchedule.ts - nowMs) / 1000)}
              </span>
            </button>
          ) : null}

          <button
            type="button"
            onClick={onTogglePause}
            className="studio-btn-ghost px-2 py-1 text-[11px]"
            title={paused ? t("queue.resumeWorkers") : t("queue.pauseWorkers")}
          >
            {paused ? (
              <Play className="w-3 h-3 text-emerald-400" />
            ) : (
              <Pause className="w-3 h-3 text-amber-400" />
            )}
          </button>
        </div>
      </div>

      {/* Expandable Active Processes + Lively Log Terminal */}
      {expanded && (
        <div className="border-t border-surface-700/80 grid grid-cols-1 lg:grid-cols-[340px_1fr] h-44 bg-surface-950/90">
          {/* Left: Running Process Mini-Bars */}
          <div className="border-r border-surface-700/70 p-2.5 overflow-y-auto space-y-2">
            <div className="flex items-center justify-between text-[11px] font-semibold text-slate-400 uppercase tracking-wider">
              <span>
                {t("dock.activeProcesses")} ({activeJobs.length})
              </span>
              <span className="font-mono text-emerald-400">
                {t("dock.doneCount")}: {doneJobs.length}
              </span>
            </div>

            {activeJobs.length === 0 ? (
              <div className="h-24 flex flex-col items-center justify-center text-center text-[11px] text-slate-500">
                <span>{t("dock.noActiveProcess")}</span>
              </div>
            ) : (
              activeJobs.map((job) => (
                <div
                  key={job.id}
                  className="p-2 rounded-lg bg-surface-900 border border-surface-700/80 space-y-1"
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-xs font-semibold text-white truncate">
                      {job.name}
                    </span>
                    <button
                      type="button"
                      onClick={() => api.cancelJob(job.id)}
                      className="text-slate-400 hover:text-rose-400 shrink-0"
                      title={t("queue.cancel")}
                    >
                      <XCircle className="w-3.5 h-3.5" />
                    </button>
                  </div>
                  <div className="h-1.5 rounded-full bg-surface-800 overflow-hidden">
                    <div
                      className="relative h-full bg-gradient-to-r from-accent to-accent-cyan progress-shimmer transition-all duration-300"
                      style={{
                        width: `${Math.min(100, Math.max(2, job.progress))}%`,
                      }}
                    />
                  </div>
                  <div className="flex items-center justify-between text-[10px] font-mono text-slate-400">
                    <span className="truncate max-w-[175px]">
                      {job.stage} ({job.current_part}/{job.total_parts})
                    </span>
                    <span className="text-accent-cyan shrink-0">
                      {job.progress.toFixed(0)}%
                      {job.eta_sec != null && job.eta_sec > 0
                        ? ` | ${formatEtaDuration(job.eta_sec)}`
                        : ""}
                    </span>
                  </div>
                </div>
              ))
            )}
          </div>

          {/* Right: Lively Color-Coded Streaming Log Console */}
          <div className="flex flex-col overflow-hidden">
            <div className="px-3 py-1.5 bg-surface-900/90 border-b border-surface-800 flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2 text-[11px] font-semibold text-slate-300">
                <Terminal className="w-3.5 h-3.5 text-accent-cyan" />
                <span>{t("dock.liveConsole")}</span>
                <span className="px-1.5 py-0.2 rounded bg-surface-800 font-mono text-[10px] text-slate-400">
                  {filteredLogs.length}
                </span>
              </div>

              <div className="flex items-center gap-1.5">
                {(["all", "gpu", "cron", "error"] as LogFilter[]).map((f) => (
                  <button
                    key={f}
                    type="button"
                    onClick={() => setLogFilter(f)}
                    className={`px-2 py-0.5 rounded text-[10px] font-mono uppercase border transition-colors ${
                      logFilter === f
                        ? "bg-accent-cyan/20 text-accent-cyan border-accent-cyan/40"
                        : "bg-surface-850 text-slate-400 border-surface-700 hover:text-white"
                    }`}
                  >
                    {f}
                  </button>
                ))}
                <label className="flex items-center gap-1 text-[10px] text-slate-400 cursor-pointer ml-1">
                  <input
                    type="checkbox"
                    checked={autoScroll}
                    onChange={(e) => setAutoScroll(e.target.checked)}
                    className="accent-accent-cyan"
                  />
                  {t("dock.autoScroll")}
                </label>
                <button
                  type="button"
                  onClick={() => api.clearLogs()}
                  className="p-1 rounded text-slate-400 hover:text-white hover:bg-surface-800"
                  title={t("queue.clearLogs")}
                >
                  <Trash2 className="w-3 h-3" />
                </button>
              </div>
            </div>

            <div className="flex-1 overflow-y-auto px-3 py-1.5 font-mono text-[11px] space-y-1 bg-[#07080d]">
              {filteredLogs.length === 0 ? (
                <div className="text-slate-600 py-4">{t("queue.waitingLogs")}</div>
              ) : (
                filteredLogs.map((line, idx) => (
                  <div
                    key={idx}
                    className="flex items-start gap-2 leading-snug hover:bg-white/[0.02] rounded px-1"
                  >
                    <span className="text-slate-600 shrink-0">
                      [{line.timestamp}]
                    </span>
                    <LogLevelPill level={line.level} />
                    <span className={logTextClass(line.level)}>{line.message}</span>
                  </div>
                ))
              )}
              <div ref={logEndRef} />
            </div>
          </div>
        </div>
      )}
    </div>
  );
};

const LogLevelPill: React.FC<{ level: string }> = ({ level }) => {
  const styles: Record<string, string> = {
    gpu: "bg-fuchsia-500/20 text-fuchsia-300 border-fuchsia-500/40",
    success: "bg-emerald-500/20 text-emerald-300 border-emerald-500/40",
    cron: "bg-cyan-500/20 text-cyan-300 border-cyan-500/40",
    warn: "bg-amber-500/20 text-amber-300 border-amber-500/40",
    error: "bg-rose-500/20 text-rose-300 border-rose-500/40",
    info: "bg-sky-500/15 text-sky-300 border-sky-500/30",
  };
  return (
    <span
      className={`px-1.5 rounded text-[9px] font-bold uppercase border shrink-0 mt-0.5 ${
        styles[level] || styles.info
      }`}
    >
      {level}
    </span>
  );
};

function logTextClass(level: string): string {
  switch (level) {
    case "error":
      return "text-rose-300 break-words";
    case "warn":
      return "text-amber-200 break-words";
    case "success":
      return "text-emerald-300 break-words";
    case "gpu":
      return "text-fuchsia-200 break-words";
    case "cron":
      return "text-cyan-200 break-words";
    default:
      return "text-slate-200 break-words";
  }
}
