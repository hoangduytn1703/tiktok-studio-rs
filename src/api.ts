import { invoke } from "@tauri-apps/api/core";
import type {
  AiCutSuggestion,
  AiTitleRewrite,
  AppConfig,
  AssetItem,
  AutopilotImportResult,
  DownloadTaskItem,
  DuplicateCheckResult,
  FontEntry,
  HistoryEntry,
  LogLine,
  ProcessedSourceEntry,
  RenderJob,
  ScheduledTask,
  SystemStats,
  ToolStatus,
  TrackedTikTokChannel,
  UpdateCheckResult,
  VideoTemplate,
  WorkspaceDirsInfo,
  WorkspaceJsonEntry,
  WorkspaceUploadResult,
} from "./types";

export const api = {
  getConfig: () => invoke<AppConfig>("get_config"),
  updateConfig: (config: AppConfig) => invoke<AppConfig>("update_config", { config }),
  importLegacyConfig: (path: string) =>
    invoke<[AppConfig, string]>("import_legacy_config", { path }),
  getToolStatus: () => invoke<ToolStatus>("get_tool_status"),
  listFonts: () => invoke<FontEntry[]>("list_fonts"),
  renderPreviewImage: (
    template: VideoTemplate,
    titleTop: string,
    titleBottom: string,
    showSampleSub: boolean
  ) =>
    invoke<string>("render_preview_image", {
      template,
      titleTop,
      titleBottom,
      showSampleSub,
    }),
  getQueue: () => invoke<RenderJob[]>("get_queue"),
  getLogs: () => invoke<LogLine[]>("get_logs"),
  clearLogs: () => invoke<void>("clear_logs"),
  enqueueJob: (job: RenderJob) => invoke<RenderJob>("enqueue_job", { job }),
  importJobFiles: (paths: string[], enqueueImmediately: boolean) =>
    invoke<RenderJob[]>("import_job_files", { paths, enqueueImmediately }),
  parseJobJsonText: (content: string, name: string) =>
    invoke<RenderJob>("parse_job_json_text", { content, name }),
  exportJobJson: (job: RenderJob, format: string, outputPath: string) =>
    invoke<void>("export_job_json", { job, format, outputPath }),
  cancelJob: (jobId: string) => invoke<void>("cancel_job", { jobId }),
  retryJob: (jobId: string) => invoke<void>("retry_job", { jobId }),
  removeJob: (jobId: string) => invoke<void>("remove_job", { jobId }),
  clearFinishedJobs: () => invoke<void>("clear_finished_jobs"),
  setQueuePaused: (paused: boolean) => invoke<boolean>("set_queue_paused", { paused }),
  getQueueFlags: () => invoke<[boolean, boolean]>("get_queue_flags"),
  setWatcherRunning: (running: boolean) =>
    invoke<boolean>("set_watcher_running", { running }),
  scanWatchFoldersNow: () => invoke<number>("scan_watch_folders_now"),
  getHistory: () => invoke<Record<string, HistoryEntry[]>>("get_history"),
  importLegacyHistory: (path: string) =>
    invoke<[Record<string, HistoryEntry[]>, number]>("import_legacy_history", {
      path,
    }),
  getSystemStats: () => invoke<SystemStats>("get_system_stats"),
  aiGenerateCuts: (
    url: string,
    transcript: string,
    customPrompt: string,
    targetLanguage: string,
    partCount: number,
    forceVideoMode = false,
    partLabel = ""
  ) =>
    invoke<AiCutSuggestion>("ai_generate_cuts", {
      url,
      transcript,
      customPrompt,
      targetLanguage,
      partCount,
      forceVideoMode,
      partLabel,
    }),
  aiParseSegmentsText: (text: string) =>
    invoke<AiCutSuggestion>("ai_parse_segments_text", { text }),
  aiBuildCopyablePrompt: (
    customPrompt: string,
    targetLanguage: string,
    exactCount: number,
    appendFormatRules: boolean
  ) =>
    invoke<string>("ai_build_copyable_prompt", {
      customPrompt,
      targetLanguage,
      exactCount,
      appendFormatRules,
    }),
  aiExportBatchJson: (jobs: RenderJob[], format: string, folder: string) =>
    invoke<string[]>("ai_export_batch_json", { jobs, format, folder }),
  requestAppQuit: () => invoke<void>("request_app_quit"),
  getAppVersion: () => invoke<string>("get_app_version"),
  checkForUpdates: (repo?: string) =>
    invoke<UpdateCheckResult>("check_for_updates", { repo: repo || null }),
  installAppUpdate: (downloadUrl: string, expectedSha256?: string | null) =>
    invoke<string>("install_app_update", {
      downloadUrl,
      expectedSha256: expectedSha256 || null,
    }),
  // JSON_V1 / JSON_V2 Workspace (CAN_LAM / DA_XONG / BI_LOI)
  getWorkspaceDirs: () => invoke<WorkspaceDirsInfo>("get_workspace_dirs"),
  listWorkspaceJsons: (versionFilter: string, bucket: string) =>
    invoke<WorkspaceJsonEntry[]>("list_workspace_jsons", {
      versionFilter,
      bucket,
    }),
  uploadJsonsToCanLam: (paths: string[]) =>
    invoke<WorkspaceUploadResult>("upload_jsons_to_can_lam", { paths }),
  saveJobToCanLam: (job: RenderJob, enqueueNow: boolean) =>
    invoke<string>("save_job_to_can_lam", { job, enqueueNow }),
  enqueueAllCanLam: (versionFilter: string, sequential = false) =>
    invoke<number>("enqueue_all_can_lam", { versionFilter, sequential }),
  moveWorkspaceJson: (path: string, targetBucket: string) =>
    invoke<string>("move_workspace_json", { path, targetBucket }),
  retryAllFailedJsons: (versionFilter: string, startNow: boolean) =>
    invoke<number>("retry_all_failed_jsons", { versionFilter, startNow }),
  deleteWorkspaceJson: (path: string) =>
    invoke<void>("delete_workspace_json", { path }),
  // Standalone YouTube Batch Downloader with Rollback Retry
  ytdlGetTasks: () => invoke<[DownloadTaskItem[], boolean]>("ytdl_get_tasks"),
  ytdlAddAndStart: (
    urls: string[],
    outputDir: string,
    quality: string,
    maxRetries?: number
  ) =>
    invoke<DownloadTaskItem[]>("ytdl_add_and_start", {
      urls,
      outputDir,
      quality,
      maxRetries: maxRetries ?? null,
    }),
  ytdlRetryFailed: () => invoke<number>("ytdl_retry_failed"),
  ytdlStop: () => invoke<void>("ytdl_stop"),
  ytdlRemoveTask: (id: string) => invoke<void>("ytdl_remove_task", { id }),
  ytdlClearCompleted: () => invoke<void>("ytdl_clear_completed"),
  aiRewriteTitles: (
    titleTop: string,
    titlesBottom: string[],
    targetLanguage: string,
    customPrompt: string
  ) =>
    invoke<AiTitleRewrite>("ai_rewrite_titles", {
      titleTop,
      titlesBottom,
      targetLanguage,
      customPrompt,
    }),
  aiTestConnection: (apiKey: string, model: string) =>
    invoke<string>("ai_test_connection", { apiKey, model }),
  aiListModels: (apiKey: string) =>
    invoke<string[]>("ai_list_models", { apiKey }),
  openInExplorer: (path: string) => invoke<void>("open_in_explorer", { path }),
  resolveBgPreviewPath: (bgCode: string) =>
    invoke<string | null>("resolve_bg_preview_path", { bgCode }),
  runPipelineSelfTest: () => invoke<string>("run_pipeline_self_test"),
  getSchedules: () => invoke<ScheduledTask[]>("get_schedules"),
  saveSchedules: (schedules: ScheduledTask[]) =>
    invoke<ScheduledTask[]>("save_schedules", { schedules }),
  runScheduleNow: (scheduleId: string) =>
    invoke<string>("run_schedule_now", { scheduleId }),
  validateCronExpr: (expr: string) =>
    invoke<string | null>("validate_cron_expr", { expr }),
  // Group 1: Duplicate Video-ID Guard & Ledger
  checkDuplicateSource: (channelId: string | null, sourceVideo: string) =>
    invoke<DuplicateCheckResult>("check_duplicate_source", {
      channelId,
      sourceVideo,
    }),
  listProcessedSources: () =>
    invoke<ProcessedSourceEntry[]>("list_processed_sources"),
  deleteProcessedSource: (id: string) =>
    invoke<void>("delete_processed_source", { id }),
  clearProcessedSources: () => invoke<void>("clear_processed_sources"),
  // Group 4: Zalo & Telegram Notifications
  testZaloNotify: (apiBase: string, token: string, chatIds: string[]) =>
    invoke<string>("test_zalo_notify", { apiBase, token, chatIds }),
  testTelegramNotify: (token: string, chatId: string) =>
    invoke<string>("test_telegram_notify", { token, chatId }),
  discoverZaloChatIds: (apiBase: string, token: string) =>
    invoke<string[]>("discover_zalo_chat_ids", { apiBase, token }),
  discoverTelegramChatIds: (token: string) =>
    invoke<[string, string][]>("discover_telegram_chat_ids", { token }),
  importAutopilotNotifyConfig: (dbPath?: string) =>
    invoke<[AppConfig, AutopilotImportResult]>("import_autopilot_notify_config", {
      dbPath: dbPath || null,
    }),
  // Group 4: Visual Asset Library
  scanAssetLibrary: () => invoke<AssetItem[]>("scan_asset_library"),
  getAssetThumbnail: (path: string) =>
    invoke<string>("get_asset_thumbnail", { path }),
  initAssetFolders: (baseDir: string) =>
    invoke<string[]>("init_asset_folders", { baseDir }),
  // Group 4: TikTok Channel Tracker
  listTrackedTikTokChannels: () =>
    invoke<TrackedTikTokChannel[]>("list_tracked_tiktok_channels"),
  upsertTrackedTikTokChannel: (channel: TrackedTikTokChannel) =>
    invoke<TrackedTikTokChannel[]>("upsert_tracked_tiktok_channel", { channel }),
  removeTrackedTikTokChannel: (id: string) =>
    invoke<TrackedTikTokChannel[]>("remove_tracked_tiktok_channel", { id }),
  refreshTrackedTikTokChannel: (id: string) =>
    invoke<TrackedTikTokChannel>("refresh_tracked_tiktok_channel", { id }),
  recordManualTikTokStats: (
    id: string,
    followers: number,
    following: number,
    hearts: number,
    videos: number
  ) =>
    invoke<TrackedTikTokChannel>("record_manual_tiktok_stats", {
      id,
      followers,
      following,
      hearts,
      videos,
    }),
};

export function formatEtaDuration(sec: number): string {
  const s = Math.max(0, Math.ceil(sec));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const r = s % 60;
  if (h > 0) return `${h}h ${String(m).padStart(2, "0")}m`;
  if (m > 0) return `${m}m ${String(r).padStart(2, "0")}s`;
  return `${r}s`;
}

export function formatSeconds(sec: number): string {
  const s = Math.max(0, Math.round(sec));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const r = s % 60;
  if (h > 0) {
    return `${String(h).padStart(2, "0")}:${String(m).padStart(2, "0")}:${String(r).padStart(2, "0")}`;
  }
  return `${String(m).padStart(2, "0")}:${String(r).padStart(2, "0")}`;
}

export function parseTimeInput(raw: string): number {
  const trimmed = raw.trim();
  if (!trimmed) return 0;
  if (/^\d+(\.\d+)?$/.test(trimmed)) return Math.max(0, parseFloat(trimmed));
  const parts = trimmed.split(":").map((p) => parseFloat(p.trim()) || 0);
  if (parts.length === 2) return Math.max(0, parts[0] * 60 + parts[1]);
  if (parts.length === 3) return Math.max(0, parts[0] * 3600 + parts[1] * 60 + parts[2]);
  return 0;
}
