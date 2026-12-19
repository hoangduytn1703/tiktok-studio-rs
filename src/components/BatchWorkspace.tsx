import React, { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open } from "@tauri-apps/plugin-dialog";
import {
  AlertTriangle,
  CheckCircle2,
  Clock,
  Edit3,
  FileJson,
  FolderOpen,
  Pause,
  Play,
  RefreshCw,
  RotateCcw,
  Square,
  Trash2,
  Upload,
  XCircle,
} from "lucide-react";
import { api, formatEtaDuration } from "../api";
import { useI18n } from "../i18n";
import type {
  AppConfig,
  RenderJob,
  WorkspaceDirsInfo,
  WorkspaceJsonEntry,
} from "../types";

interface BatchWorkspaceProps {
  config: AppConfig;
  jobs: RenderJob[];
  paused: boolean;
  onTogglePause: () => Promise<void>;
  onEditJob: (job: RenderJob) => void;
  onNotify: (msg: string, isError?: boolean) => void;
}

type BucketTab = "CAN_LAM" | "DA_XONG" | "BI_LOI";
type VersionFilter = "all" | "v1" | "v2";

export const BatchWorkspace: React.FC<BatchWorkspaceProps> = ({
  config,
  jobs,
  paused,
  onTogglePause,
  onEditJob,
  onNotify,
}) => {
  const { t } = useI18n();
  const [dirs, setDirs] = useState<WorkspaceDirsInfo | null>(null);
  const [versionFilter, setVersionFilter] = useState<VersionFilter>("all");
  const [bucket, setBucket] = useState<BucketTab>("CAN_LAM");
  const [canLamList, setCanLamList] = useState<WorkspaceJsonEntry[]>([]);
  const [daXongList, setDaXongList] = useState<WorkspaceJsonEntry[]>([]);
  const [biLoiList, setBiLoiList] = useState<WorkspaceJsonEntry[]>([]);
  const [isDragging, setIsDragging] = useState(false);
  const [busy, setBusy] = useState(false);
  const [runMode, setRunMode] = useState<"full" | "sequential">("full");

  const refreshWorkspace = async (vf: VersionFilter = versionFilter) => {
    try {
      const [d, c, ok, err] = await Promise.all([
        api.getWorkspaceDirs(),
        api.listWorkspaceJsons(vf, "CAN_LAM"),
        api.listWorkspaceJsons(vf, "DA_XONG"),
        api.listWorkspaceJsons(vf, "BI_LOI"),
      ]);
      setDirs(d);
      setCanLamList(c);
      setDaXongList(ok);
      setBiLoiList(err);
    } catch (e) {
      onNotify(String(e), true);
    }
  };

  useEffect(() => {
    refreshWorkspace(versionFilter);
  }, [versionFilter, config.workspace_dir]);

  useEffect(() => {
    const unlistenWs = listen("workspace-updated", () => {
      refreshWorkspace(versionFilter);
    });

    // Native OS Explorer drag-and-drop for multiple JSON files
    let unlistenDrop: (() => void) | null = null;
    try {
      getCurrentWebview()
        .onDragDropEvent(async (ev) => {
          if (ev.payload.type === "over" || ev.payload.type === "enter") {
            setIsDragging(true);
          } else if (ev.payload.type === "leave") {
            setIsDragging(false);
          } else if (ev.payload.type === "drop") {
            setIsDragging(false);
            const droppedPaths = ev.payload.paths.filter((p) =>
              p.toLowerCase().endsWith(".json")
            );
            if (droppedPaths.length > 0) {
              await handleUploadPaths(droppedPaths);
            }
          }
        })
        .then((fn) => {
          unlistenDrop = fn;
        })
        .catch(() => {});
    } catch {
      // Ignore if webview drag hook unavailable
    }

    return () => {
      unlistenWs.then((fn) => fn());
      if (unlistenDrop) unlistenDrop();
    };
  }, [versionFilter]);

  const handleUploadPaths = async (paths: string[]) => {
    if (paths.length === 0) return;
    setBusy(true);
    try {
      const res = await api.uploadJsonsToCanLam(paths);
      const total = res.uploaded_v1 + res.uploaded_v2;
      if (total > 0) {
        onNotify(
          `${t("batch.uploadedMsg")}: ${total} (V1: ${res.uploaded_v1}, V2: ${res.uploaded_v2})`
        );
        setBucket("CAN_LAM");
      }
      if (res.errors.length > 0) {
        onNotify(`${t("batch.uploadErrors")}: ${res.errors.slice(0, 2).join(" | ")}`, true);
      }
      await refreshWorkspace(versionFilter);
    } catch (err) {
      onNotify(String(err), true);
    } finally {
      setBusy(false);
    }
  };

  const pickMultipleJsons = async () => {
    const picked = await open({
      multiple: true,
      filters: [{ name: "JSON (V1 / V2)", extensions: ["json"] }],
    });
    if (!picked) return;
    const paths = Array.isArray(picked) ? picked : [picked];
    await handleUploadPaths(paths);
  };

  const pickJsonFolder = async () => {
    const picked = await open({
      directory: true,
      multiple: false,
    });
    if (typeof picked === "string") {
      await handleUploadPaths([picked]);
    }
  };

  const handleStartAll = async () => {
    setBusy(true);
    try {
      const count = await api.enqueueAllCanLam(
        versionFilter,
        runMode === "sequential"
      );
      if (count === 0) {
        onNotify(t("batch.noPendingToRun"));
      } else {
        onNotify(
          `${t("batch.startedMsg")}: ${count} JSON (${
            runMode === "sequential"
              ? t("batch.runModeSeq")
              : `${t("batch.runModeFull")} ${config.hardware.max_workers}x`
          })`
        );
      }
    } catch (err) {
      onNotify(String(err), true);
    } finally {
      setBusy(false);
    }
  };

  const handleRetryAllFailed = async () => {
    setBusy(true);
    try {
      const count = await api.retryAllFailedJsons(versionFilter, true);
      if (count > 0) {
        onNotify(`${t("batch.retriedFailedMsg")}: ${count} JSON`);
        setBucket("CAN_LAM");
      }
      await refreshWorkspace(versionFilter);
    } catch (err) {
      onNotify(String(err), true);
    } finally {
      setBusy(false);
    }
  };

  const handleEditEntry = async (entry: WorkspaceJsonEntry) => {
    try {
      const loaded = await api.importJobFiles([entry.path], false);
      if (loaded.length > 0) {
        onEditJob(loaded[0]);
      }
    } catch (err) {
      onNotify(String(err), true);
    }
  };

  const handleRunSingle = async (entry: WorkspaceJsonEntry) => {
    try {
      if (entry.bucket !== "CAN_LAM") {
        await api.moveWorkspaceJson(entry.path, "CAN_LAM");
        await refreshWorkspace(versionFilter);
      }
      const jobsLoaded = await api.importJobFiles([entry.path], false);
      if (jobsLoaded.length > 0 && dirs) {
        const j = jobsLoaded[0];
        const isV1 = entry.version === "v1";
        j.source_json_path = entry.path;
        j.watch_done_dir = isV1 ? dirs.v1_da_xong : dirs.v2_da_xong;
        j.watch_failed_dir = isV1 ? dirs.v1_bi_loi : dirs.v2_bi_loi;
        await api.enqueueJob(j);
        onNotify(`${t("editor.msgQueued")}: ${entry.filename}`);
      }
    } catch (err) {
      onNotify(String(err), true);
    }
  };

  const activeList =
    bucket === "CAN_LAM"
      ? canLamList
      : bucket === "DA_XONG"
      ? daXongList
      : biLoiList;

  const openCurrentBucketDir = () => {
    if (!dirs) return;
    const isV2 = versionFilter === "v2";
    const target =
      bucket === "CAN_LAM"
        ? isV2
          ? dirs.v2_can_lam
          : dirs.v1_can_lam
        : bucket === "DA_XONG"
        ? isV2
          ? dirs.v2_da_xong
          : dirs.v1_da_xong
        : isV2
        ? dirs.v2_bi_loi
        : dirs.v1_bi_loi;
    api.openInExplorer(target).catch(() => {});
  };

  const activeJobs = jobs.filter(
    (j) =>
      j.status === "downloading" ||
      j.status === "transcribing" ||
      j.status === "rendering" ||
      j.status === "pending"
  );
  const recentFinished = jobs
    .filter((j) => j.status === "completed" || j.status === "failed")
    .slice(-15)
    .reverse();

  return (
    <div className="h-full flex flex-col gap-3 overflow-hidden">
      {/* Multi-JSON Upload Dropzone + Primary Run Bar */}
      <div
        onClick={pickMultipleJsons}
        className={`rounded-xl border-2 border-dashed p-3.5 transition-all cursor-pointer shrink-0 ${
          isDragging
            ? "bg-accent-cyan/15 border-accent-cyan scale-[1.005]"
            : "bg-surface-900/90 border-surface-600 hover:border-accent-cyan/70"
        }`}
      >
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-3">
            <div className="w-10 h-10 rounded-xl bg-accent/15 border border-accent/40 flex items-center justify-center text-accent shrink-0">
              <Upload className="w-5 h-5" />
            </div>
            <div>
              <div className="text-sm font-bold text-white">
                {t("batch.dropTitle")}
              </div>
              <div className="text-xs text-slate-400">
                {t("batch.dropSubtitle")}
              </div>
            </div>
          </div>

          <div
            className="flex flex-wrap items-center gap-2"
            onClick={(e) => e.stopPropagation()}
          >
            <button
              type="button"
              onClick={pickMultipleJsons}
              disabled={busy}
              className="studio-btn-cyan"
            >
              <Upload className="w-3.5 h-3.5" />
              {t("batch.pickMultiBtn")}
            </button>
            <button
              type="button"
              onClick={pickJsonFolder}
              disabled={busy}
              className="studio-btn-ghost"
            >
              <FolderOpen className="w-3.5 h-3.5" />
              {t("batch.pickFolderBtn")}
            </button>
          </div>
        </div>
      </div>

      {/* Main Split: Left JSON Folder Manager (CAN_LAM / DA_XONG / BI_LOI), Right Live Render Progress */}
      <div className="flex-1 grid grid-cols-1 lg:grid-cols-[1.2fr_1fr] gap-3 overflow-hidden">
        {/* Left: Exact TikTok_Tool_Pro JSON Folders */}
        <div className="studio-card flex flex-col overflow-hidden gap-3">
          {/* Toolbar */}
          <div className="flex flex-wrap items-center justify-between gap-2 shrink-0">
            <div className="flex items-center gap-1 rounded-lg bg-surface-950 p-1 border border-surface-700">
              {(
                [
                  ["all", t("batch.filterAll")],
                  ["v1", "JSON_V1"],
                  ["v2", "JSON_V2"],
                ] as [VersionFilter, string][]
              ).map(([vf, label]) => (
                <button
                  key={vf}
                  type="button"
                  onClick={() => setVersionFilter(vf)}
                  className={`px-2.5 py-1 rounded text-xs font-semibold transition-colors ${
                    versionFilter === vf
                      ? "bg-accent-cyan/20 text-accent-cyan"
                      : "text-slate-400 hover:text-white"
                  }`}
                >
                  {label}
                </button>
              ))}
            </div>

            <div className="flex flex-wrap items-center gap-1.5">
              <div className="flex rounded-lg overflow-hidden border border-surface-700 text-[11px]">
                <button
                  type="button"
                  onClick={() => setRunMode("sequential")}
                  title={t("batch.runModeSeqTip")}
                  className={`px-2 py-1 font-medium transition-colors ${
                    runMode === "sequential"
                      ? "bg-accent-cyan/20 text-accent-cyan"
                      : "bg-surface-900 text-slate-400 hover:text-white"
                  }`}
                >
                  {t("batch.runModeSeq")}
                </button>
                <button
                  type="button"
                  onClick={() => setRunMode("full")}
                  title={t("batch.runModeFullTip")}
                  className={`px-2 py-1 font-medium transition-colors ${
                    runMode === "full"
                      ? "bg-accent-cyan/20 text-accent-cyan"
                      : "bg-surface-900 text-slate-400 hover:text-white"
                  }`}
                >
                  {t("batch.runModeFull")} ({config.hardware.max_workers}x)
                </button>
              </div>
              <button
                type="button"
                onClick={handleStartAll}
                disabled={busy || canLamList.length === 0}
                className="studio-btn-primary"
              >
                <Play className="w-3.5 h-3.5 fill-current" />
                {t("batch.startAllBtn")} ({canLamList.length})
              </button>
              <button
                type="button"
                onClick={onTogglePause}
                className="studio-btn-ghost"
              >
                {paused ? (
                  <>
                    <Play className="w-3.5 h-3.5 text-emerald-400" />
                    {t("queue.resumeWorkers")}
                  </>
                ) : (
                  <>
                    <Pause className="w-3.5 h-3.5 text-amber-400" />
                    {t("queue.pauseWorkers")}
                  </>
                )}
              </button>
              <button
                type="button"
                onClick={openCurrentBucketDir}
                className="studio-btn-ghost px-2"
                title={t("batch.openFolderTooltip")}
              >
                <FolderOpen className="w-3.5 h-3.5 text-accent-cyan" />
              </button>
              <button
                type="button"
                onClick={() => refreshWorkspace(versionFilter)}
                className="studio-btn-ghost px-2"
                title={t("batch.refreshBtn")}
              >
                <RefreshCw className="w-3.5 h-3.5" />
              </button>
            </div>
          </div>

          {/* 3 Bucket Tabs: CAN_LAM / DA_XONG / BI_LOI */}
          <div className="grid grid-cols-3 gap-2 shrink-0">
            <button
              type="button"
              onClick={() => setBucket("CAN_LAM")}
              className={`p-2 rounded-xl border text-left transition-colors ${
                bucket === "CAN_LAM"
                  ? "bg-accent-cyan/15 border-accent-cyan/50 text-white"
                  : "bg-surface-900 border-surface-700 text-slate-400 hover:text-white"
              }`}
            >
              <div className="flex items-center justify-between">
                <span className="text-xs font-bold flex items-center gap-1.5">
                  <Clock className="w-3.5 h-3.5 text-accent-cyan" />
                  CAN_LAM
                </span>
                <span className="px-2 py-0.5 rounded-full text-[11px] font-mono font-bold bg-black/40 text-accent-cyan">
                  {canLamList.length}
                </span>
              </div>
              <div className="text-[10px] text-slate-400 mt-0.5">
                {t("batch.bucketPendingSub")}
              </div>
            </button>

            <button
              type="button"
              onClick={() => setBucket("DA_XONG")}
              className={`p-2 rounded-xl border text-left transition-colors ${
                bucket === "DA_XONG"
                  ? "bg-emerald-500/15 border-emerald-500/50 text-white"
                  : "bg-surface-900 border-surface-700 text-slate-400 hover:text-white"
              }`}
            >
              <div className="flex items-center justify-between">
                <span className="text-xs font-bold flex items-center gap-1.5">
                  <CheckCircle2 className="w-3.5 h-3.5 text-emerald-400" />
                  DA_XONG
                </span>
                <span className="px-2 py-0.5 rounded-full text-[11px] font-mono font-bold bg-black/40 text-emerald-300">
                  {daXongList.length}
                </span>
              </div>
              <div className="text-[10px] text-slate-400 mt-0.5">
                {t("batch.bucketDoneSub")}
              </div>
            </button>

            <button
              type="button"
              onClick={() => setBucket("BI_LOI")}
              className={`p-2 rounded-xl border text-left transition-colors ${
                bucket === "BI_LOI"
                  ? "bg-rose-500/15 border-rose-500/50 text-white"
                  : "bg-surface-900 border-surface-700 text-slate-400 hover:text-white"
              }`}
            >
              <div className="flex items-center justify-between">
                <span className="text-xs font-bold flex items-center gap-1.5">
                  <XCircle className="w-3.5 h-3.5 text-rose-400" />
                  BI_LOI
                </span>
                <span className="px-2 py-0.5 rounded-full text-[11px] font-mono font-bold bg-black/40 text-rose-300">
                  {biLoiList.length}
                </span>
              </div>
              <div className="text-[10px] text-slate-400 mt-0.5">
                {t("batch.bucketFailedSub")}
              </div>
            </button>
          </div>

          {bucket === "BI_LOI" && biLoiList.length > 0 && (
            <div className="flex items-center justify-between px-3 py-2 rounded-lg bg-rose-950/50 border border-rose-700/50 shrink-0">
              <span className="text-xs text-rose-200">
                {t("batch.failedRetryHint")}
              </span>
              <button
                type="button"
                onClick={handleRetryAllFailed}
                disabled={busy}
                className="studio-btn-primary py-1 text-xs"
              >
                <RotateCcw className="w-3.5 h-3.5" />
                {t("batch.retryAllFailedBtn")} ({biLoiList.length})
              </button>
            </div>
          )}

          {/* JSON File List */}
          <div className="flex-1 overflow-y-auto space-y-1.5 pr-1">
            {activeList.length === 0 ? (
              <div className="h-full flex flex-col items-center justify-center text-center text-slate-400 py-8">
                <FileJson className="w-9 h-9 text-surface-600 mb-2" />
                <div className="text-xs font-semibold text-slate-300">
                  {t("batch.emptyBucketTitle")} ({bucket})
                </div>
                <div className="text-[11px] text-slate-500 mt-1 max-w-xs">
                  {dirs?.root_dir}
                </div>
              </div>
            ) : (
              activeList.map((entry) => (
                <div
                  key={entry.path}
                  className="p-2.5 rounded-lg bg-surface-900 border border-surface-700/80 hover:border-surface-500 transition-colors space-y-1"
                >
                  <div className="flex items-center justify-between gap-2">
                    <div className="flex items-center gap-2 min-w-0">
                      <span
                        className={`px-1.5 py-0.5 rounded text-[10px] font-mono font-bold uppercase shrink-0 ${
                          entry.version === "v1"
                            ? "bg-accent/20 text-accent"
                            : "bg-accent-cyan/20 text-accent-cyan"
                        }`}
                      >
                        {entry.version}
                      </span>
                      <span className="text-xs font-semibold text-white truncate">
                        {entry.filename}
                      </span>
                      <span className="text-[10px] font-mono text-slate-400 shrink-0">
                        ({entry.cuts_count} cut)
                      </span>
                    </div>

                    <div className="flex items-center gap-1 shrink-0">
                      {bucket === "CAN_LAM" && (
                        <button
                          type="button"
                          onClick={() => handleRunSingle(entry)}
                          className="p-1 rounded bg-surface-800 hover:bg-emerald-500/20 text-emerald-400"
                          title={t("batch.runOneTooltip")}
                        >
                          <Play className="w-3.5 h-3.5" />
                        </button>
                      )}
                      {bucket !== "CAN_LAM" && (
                        <button
                          type="button"
                          onClick={async () => {
                            await api.moveWorkspaceJson(entry.path, "CAN_LAM");
                            onNotify(`${t("batch.movedToCanLam")}: ${entry.filename}`);
                            await refreshWorkspace(versionFilter);
                          }}
                          className="px-2 py-0.5 rounded bg-surface-800 hover:bg-accent-cyan/20 text-accent-cyan text-[10px] font-medium"
                        >
                          {t("batch.moveToCanLam")}
                        </button>
                      )}
                      <button
                        type="button"
                        onClick={() => handleEditEntry(entry)}
                        className="p-1 rounded bg-surface-800 hover:bg-surface-700 text-slate-300"
                        title={t("batch.editJsonTooltip")}
                      >
                        <Edit3 className="w-3.5 h-3.5" />
                      </button>
                      <button
                        type="button"
                        onClick={async () => {
                          await api.deleteWorkspaceJson(entry.path);
                          await refreshWorkspace(versionFilter);
                        }}
                        className="p-1 rounded bg-surface-800 hover:bg-rose-500/20 text-slate-400 hover:text-rose-400"
                        title={t("queue.remove")}
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                      </button>
                    </div>
                  </div>

                  {entry.title_top && (
                    <div className="text-[11px] text-slate-300 truncate">
                      {entry.title_top}
                    </div>
                  )}
                  <div className="text-[10px] font-mono text-slate-500 truncate">
                    {entry.source_video || "--"}
                  </div>
                  {entry.last_error && (
                    <div className="text-[11px] text-rose-300 bg-rose-950/60 border border-rose-800/60 rounded px-2 py-1 mt-1">
                      {entry.last_error}
                    </div>
                  )}
                </div>
              ))
            )}
          </div>
        </div>

        {/* Right: Active Processing & Rollback Queue */}
        <div className="studio-card flex flex-col overflow-hidden gap-3">
          <div className="flex items-center justify-between shrink-0">
            <h3 className="text-xs font-bold uppercase tracking-wider text-slate-200">
              {t("batch.liveQueueTitle")} ({activeJobs.length})
            </h3>
            {recentFinished.length > 0 && (
              <button
                type="button"
                onClick={() => api.clearFinishedJobs()}
                className="text-[11px] text-slate-400 hover:text-white"
              >
                {t("queue.clearDone")}
              </button>
            )}
          </div>

          <div className="flex-1 overflow-y-auto space-y-2 pr-1">
            {activeJobs.length === 0 && recentFinished.length === 0 ? (
              <div className="h-full flex flex-col items-center justify-center text-center text-slate-400 py-8">
                <Play className="w-9 h-9 text-surface-600 mb-2" />
                <div className="text-xs font-medium text-slate-300">
                  {t("batch.liveQueueEmpty")}
                </div>
                <p className="text-[11px] text-slate-500 mt-1 max-w-xs">
                  {t("batch.rollbackExplainer")}
                </p>
              </div>
            ) : (
              <>
                {activeJobs.map((job) => {
                  const isDeferred =
                    job.status === "pending" && (job.download_retry_count ?? 0) > 0;
                  return (
                    <div
                      key={job.id}
                      className={`p-2.5 rounded-xl border space-y-1.5 ${
                        isDeferred
                          ? "bg-amber-950/30 border-amber-500/40"
                          : "bg-surface-900 border-surface-700"
                      }`}
                    >
                      <div className="flex items-center justify-between gap-2">
                        <div className="min-w-0">
                          <div className="text-xs font-bold text-white truncate">
                            {job.name}
                          </div>
                          <div className="text-[10px] font-mono text-slate-400 truncate">
                            {job.stage}
                            {job.fps > 0 ? ` | ${job.fps.toFixed(0)} FPS` : ""}
                            {job.eta_sec && job.eta_sec > 0
                              ? ` | ETA ${formatEtaDuration(job.eta_sec)}`
                              : ""}
                          </div>
                        </div>
                        <button
                          type="button"
                          onClick={() => api.cancelJob(job.id)}
                          className="p-1 rounded bg-surface-800 hover:bg-rose-500/20 text-slate-400 hover:text-rose-400 shrink-0"
                          title={t("queue.cancel")}
                        >
                          <Square className="w-3 h-3" />
                        </button>
                      </div>

                      {isDeferred ? (
                        <div className="flex items-center gap-1.5 text-[11px] text-amber-300">
                          <AlertTriangle className="w-3.5 h-3.5 shrink-0" />
                          <span>
                            {t("batch.deferredRetryBadge")} ({job.download_retry_count}/
                            {job.max_download_retries})
                          </span>
                        </div>
                      ) : (
                        <div className="h-1.5 rounded-full bg-surface-950 overflow-hidden">
                          <div
                            className="h-full bg-gradient-to-r from-accent to-accent-cyan transition-all duration-300"
                            style={{ width: `${Math.max(4, job.progress)}%` }}
                          />
                        </div>
                      )}
                    </div>
                  );
                })}

                {recentFinished.map((job) => (
                  <div
                    key={job.id}
                    className="p-2.5 rounded-xl bg-surface-900/70 border border-surface-700/70 flex items-center justify-between gap-2"
                  >
                    <div className="min-w-0">
                      <div className="flex items-center gap-1.5">
                        {job.status === "completed" ? (
                          <CheckCircle2 className="w-3.5 h-3.5 text-emerald-400 shrink-0" />
                        ) : (
                          <XCircle className="w-3.5 h-3.5 text-rose-400 shrink-0" />
                        )}
                        <span className="text-xs font-semibold text-white truncate">
                          {job.name}
                        </span>
                      </div>
                      <div className="text-[10px] text-slate-400 truncate mt-0.5">
                        {job.error ? job.error : job.stage}
                      </div>
                    </div>
                    <div className="flex items-center gap-1 shrink-0">
                      {job.output_files.length > 0 && (
                        <button
                          type="button"
                          onClick={() => api.openInExplorer(job.output_files[0])}
                          className="studio-btn-ghost px-2 py-1 text-[10px]"
                        >
                          <FolderOpen className="w-3 h-3 text-emerald-400" />
                          {t("settings.openFolder")}
                        </button>
                      )}
                      {job.status === "failed" && (
                        <button
                          type="button"
                          onClick={() => api.retryJob(job.id)}
                          className="studio-btn-ghost px-2 py-1 text-[10px] text-amber-300"
                        >
                          <RotateCcw className="w-3 h-3" />
                        </button>
                      )}
                    </div>
                  </div>
                ))}
              </>
            )}
          </div>
        </div>
      </div>
    </div>
  );
};
