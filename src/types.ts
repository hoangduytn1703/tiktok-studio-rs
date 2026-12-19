export interface EmployeeInfo {
  name: string;
  code: string;
  asset_dir: string;
}

export interface HardwareSettings {
  max_workers: number;
  encoder: string;
  nvenc_preset: string;
  quality_cq: number;
  video_bitrate_kbps: number;
  audio_bitrate_kbps: number;
  default_fps: number;
  hwaccel_decode: boolean;
  output_dir: string;
  cache_dir: string;
  temp_dir: string;
}

export interface ToolPaths {
  ffmpeg_path: string;
  ffprobe_path: string;
  yt_dlp_path: string;
  whisper_cli_path: string;
  whisper_model_path: string;
}

export interface YtDlpSettings {
  format_selector: string;
  cookies_browser: string;
  cookies_file: string;
  proxy: string;
  use_section_download: boolean;
  concurrent_fragments: number;
}

export interface AiSettings {
  gemini_api_key: string;
  gemini_api_keys: string[];
  gemini_model: string;
  default_cut_prompt: string;
  default_title_prompt: string;
  default_translate_prompt: string;
}

export interface SubtitleEngineSettings {
  engine: string;
  api_key: string;
  api_url: string;
  api_model: string;
  language: string;
  whisper_threads: number;
  use_gpu: boolean;
}

export interface WatchDirectoryConfig {
  id: string;
  label: string;
  todo_dir: string;
  done_dir: string;
  failed_dir: string;
  default_template: string;
  default_channel: string;
  enabled: boolean;
}

export interface WatcherSettings {
  enabled: boolean;
  watch_dirs: WatchDirectoryConfig[];
  auto_move_completed: boolean;
  poll_interval_ms: number;
}

export interface LegacyStyleRef {
  font: string;
  color: string;
  bg: string;
}

export interface ChannelPreset {
  channel_name: string;
  default_template: string;
  default_crop: string;
  default_bg_type: string;
  default_bg_index: string;
  default_bg_code: string;
  default_speed: number;
  default_auto_sub: boolean;
  default_hook_video: string;
  default_outro_video: string;
  watermark_text: string;
  default_style: LegacyStyleRef;
  is_favorite?: boolean;
}

export interface V1Preset {
  name: string;
  font: string;
  color: string;
  bg: string;
  template: string;
}

export interface LegacyStyleMap {
  fonts: Record<string, string>;
  text_colors: Record<string, string>;
  bg_colors: Record<string, string>;
}

export interface BackgroundConfig {
  mode: string;
  color: string;
  gradient_end: string;
  blur_sigma: number;
  dim_opacity: number;
  asset_path: string;
}

export interface VideoBoxConfig {
  x_pct: number;
  y_pct: number;
  width_pct: number;
  height_pct: number;
  crop_ratio: string;
  fit_mode: string;
  border_radius: number;
  border_width: number;
  border_color: string;
  zoom: number;
  brightness: number;
  contrast: number;
  saturation: number;
  anti_copyright_micro_zoom: boolean;
  anti_copyright_vignette: boolean;
  uniqueify_enabled: boolean;
  uniqueify_zoom_jitter: number;
  uniqueify_color_jitter: boolean;
  uniqueify_audio_pitch: boolean;
  strip_metadata: boolean;
}

export interface RetentionConfig {
  progress_bar_enabled: boolean;
  progress_bar_color: string;
  progress_bar_bg_color: string;
  progress_bar_bg_opacity: number;
  progress_bar_height: number;
  progress_bar_position: "video_bottom" | "bottom" | "top" | string;
  split_screen_enabled: boolean;
  split_screen_ratio_pct: number;
  split_screen_video_path: string;
  split_screen_gap_px: number;
  outro_enabled: boolean;
  outro_video_path: string;
}

export interface MonetizationSettings {
  crp_guard_enabled: boolean;
  crp_min_duration_sec: number;
  crp_auto_extend: boolean;
  duplicate_guard_enabled: boolean;
  skip_duplicate_on_batch: boolean;
}

export interface NotificationSettings {
  zalo_enabled: boolean;
  zalo_bot_token: string;
  zalo_chat_ids: string[];
  zalo_api_base: string;
  telegram_enabled: boolean;
  telegram_bot_token: string;
  telegram_chat_id: string;
  notify_on_job_complete: boolean;
  notify_on_job_failed: boolean;
  notify_on_cron_trigger: boolean;
}

export interface TextLayerConfig {
  enabled: boolean;
  text: string;
  x_pct: number;
  y_pct: number;
  max_width_pct: number;
  font_path: string;
  font_size: number;
  uppercase: boolean;
  align: string;
  line_height: number;
  text_color: string;
  stroke_width: number;
  stroke_color: string;
  shadow_enabled: boolean;
  shadow_color: string;
  shadow_offset_x: number;
  shadow_offset_y: number;
  box_enabled: boolean;
  box_color: string;
  box_opacity: number;
  box_radius: number;
  box_padding_x: number;
  box_padding_y: number;
  box_fit_text?: boolean;
  box_border_width?: number;
  box_border_color?: string;
}

export interface SubtitleStyleConfig {
  enabled?: boolean;
  font_name: string;
  font_size: number;
  primary_color: string;
  highlight_color: string;
  outline_color: string;
  outline_width: number;
  shadow_depth: number;
  back_color: string;
  back_opacity: number;
  y_pct: number;
  max_words_per_line: number;
  karaoke_highlight: boolean;
  uppercase: boolean;
  bold: boolean;
}

export interface AudioConfig {
  volume: number;
  normalize: boolean;
  preserve_pitch: boolean;
  bgm_path: string;
  bgm_volume: number;
}

export interface VideoTemplate {
  id: string;
  name: string;
  description: string;
  canvas_width: number;
  canvas_height: number;
  fps: number;
  background: BackgroundConfig;
  video_box: VideoBoxConfig;
  top_text: TextLayerConfig;
  bottom_text: TextLayerConfig;
  bottom_same_as_top?: boolean;
  watermark: TextLayerConfig;
  subtitle_style: SubtitleStyleConfig;
  audio: AudioConfig;
  retention: RetentionConfig;
}

export interface AppConfig {
  employee_info: EmployeeInfo;
  root_map: Record<string, string>;
  hardware: HardwareSettings;
  paths: ToolPaths;
  yt_dlp: YtDlpSettings;
  ai: AiSettings;
  subtitle: SubtitleEngineSettings;
  channels: Record<string, ChannelPreset>;
  v1_presets: Record<string, V1Preset>;
  legacy_style_map: LegacyStyleMap;
  templates: Record<string, VideoTemplate>;
  watcher: WatcherSettings;
  schedules: ScheduledTask[];
  monetization: MonetizationSettings;
  notifications: NotificationSettings;
  workspace_dir: string;
  pro_mode: boolean;
  download_max_retries: number;
  theme?: "light" | "dark" | "night";
}

export interface ScheduledTask {
  id: string;
  name: string;
  enabled: boolean;
  trigger_type: "daily" | "interval" | "once" | "cron";
  time_hhmm: string;
  date_ymd: string;
  days_of_week: number[];
  interval_minutes: number;
  cron_expr: string;
  action_type:
    | "scan_watch_folders"
    | "run_json_list"
    | "run_json_folder"
    | "run_json_file"
    | "resume_queue"
    | "pause_queue";
  target_path: string;
  json_files?: string[];
  channel_override_id?: string;
  template_override_id: string;
  sequential_mode?: boolean;
  last_run_at: string | null;
  last_status: string | null;
  run_count: number;
  next_run_at: string | null;
}

export type JobStatus =
  | "pending"
  | "downloading"
  | "transcribing"
  | "rendering"
  | "completed"
  | "failed"
  | "cancelled";

export interface CutSegment {
  start_sec: number;
  end_sec: number;
  title_bottom: string;
  flip: boolean;
  speed_override: number | null;
}

export interface RenderJob {
  id: string;
  name: string;
  source_format: string;
  source_json_path: string | null;
  watch_done_dir: string | null;
  watch_failed_dir: string | null;
  source_video: string;
  channel_id: string | null;
  template_id: string;
  template_override: VideoTemplate | null;
  bg_code: string | null;
  hook_video: string | null;
  outro_video: string | null;
  crop_ratio: string | null;
  speed_factor: number;
  auto_sub: boolean;
  sub_language: string | null;
  title_top: string;
  title_bottom: string;
  legacy_font: string | null;
  legacy_text_color: string | null;
  legacy_bg_color: string | null;
  cuts: CutSegment[];
  concat_cuts: boolean;
  output_dir_override: string | null;
  status: JobStatus;
  progress: number;
  stage: string;
  current_part: number;
  total_parts: number;
  fps: number;
  speed_x: number;
  eta_sec: number | null;
  error: string | null;
  output_files: string[];
  download_retry_count?: number;
  max_download_retries?: number;
  deferred_reason?: string | null;
  created_at: string;
  finished_at: string | null;
}

export interface HistoryEntry {
  name: string;
  url: string;
  parts: number;
  status: string;
  time: string;
  format: string;
  template: string;
  duration_sec: number;
  output_files: string[];
  font_choice?: string | null;
  text_color?: string | null;
  bg_color?: string | null;
}

export interface SystemStats {
  cpu_usage: number;
  memory_used_mb: number;
  memory_total_mb: number;
  active_workers: number;
  pending_jobs: number;
  completed_jobs: number;
  failed_jobs: number;
}

export interface EncoderInfo {
  id: string;
  name: string;
  hardware: boolean;
  available: boolean;
}

export interface ToolStatus {
  ffmpeg_ok: boolean;
  ffmpeg_path: string;
  ffprobe_ok: boolean;
  ffprobe_path: string;
  yt_dlp_ok: boolean;
  yt_dlp_path: string;
  whisper_ok: boolean;
  whisper_path: string;
  encoders: EncoderInfo[];
  recommended_encoder: string;
}

export interface FontEntry {
  name: string;
  filename: string;
  path: string;
  source: string;
}

export interface LogLine {
  timestamp: string;
  level: string;
  job_id: string | null;
  message: string;
}

export interface AiCutItem {
  start: string;
  end: string;
  title_bottom: string;
}

export interface AiCutSuggestion {
  title_top: string;
  cuts: AiCutItem[];
  mode_used?: string;
  pipe_text?: string;
}

export interface AiTitleRewrite {
  title_top: string;
  titles_bottom: string[];
}

export interface ProcessedSourceEntry {
  id: string;
  channel_id: string;
  source_key: string;
  source_raw: string;
  job_name: string;
  rendered_at: string;
  output_count: number;
}

export interface DuplicateCheckResult {
  is_duplicate: boolean;
  source_key: string;
  matches: ProcessedSourceEntry[];
  other_channel_matches: ProcessedSourceEntry[];
}

export interface AssetItem {
  id: string;
  category:
    | "bg_video"
    | "bg_image"
    | "hook"
    | "outro"
    | "retention"
    | "bgm"
    | "font"
    | string;
  name: string;
  path: string;
  bg_code: string | null;
  size_bytes: number;
  root_code: string;
  is_video: boolean;
}

export interface TikTokStatSnapshot {
  day: string;
  at: string;
  followers: number;
  following: number;
  hearts: number;
  videos: number;
}

export interface TrackedTikTokChannel {
  id: string;
  handle: string;
  url: string;
  nickname: string;
  avatar: string;
  verified: boolean;
  linked_channel_id: string;
  niche: string;
  winning_template_id: string;
  notes: string;
  added_at: string;
  last_checked_at: string | null;
  last_error: string | null;
  history: TikTokStatSnapshot[];
}

export interface AutopilotImportResult {
  db_path: string;
  zalo_found: boolean;
  zalo_chat_count: number;
  telegram_found: boolean;
  message: string;
}

export interface UpdateCheckResult {
  current_version: string;
  latest_version: string;
  has_update: boolean;
  release_notes: string;
  pub_date: string;
  download_url: string;
  sha256: string | null;
  size_bytes: number;
  release_page_url: string;
}

export interface UpdateProgressEvent {
  stage: "downloading" | "verifying" | "applying" | string;
  downloaded_bytes: number;
  total_bytes: number;
  percent: number;
}

export interface WorkspaceDirsInfo {
  root_dir: string;
  v1_can_lam: string;
  v1_da_xong: string;
  v1_bi_loi: string;
  v2_can_lam: string;
  v2_da_xong: string;
  v2_bi_loi: string;
}

export interface WorkspaceJsonEntry {
  filename: string;
  path: string;
  version: "v1" | "v2" | string;
  bucket: "CAN_LAM" | "DA_XONG" | "BI_LOI" | string;
  title_top: string;
  source_video: string;
  cuts_count: number;
  size_bytes: number;
  modified_at: string;
  last_error: string | null;
}

export interface WorkspaceUploadResult {
  uploaded_v1: number;
  uploaded_v2: number;
  errors: string[];
  files: WorkspaceJsonEntry[];
}

export interface DownloadTaskItem {
  id: string;
  url: string;
  title: string;
  status: "pending" | "downloading" | "deferred" | "completed" | "failed" | "cancelled" | string;
  progress: number;
  speed_text: string;
  output_path: string | null;
  retry_count: number;
  max_retries: number;
  last_error: string | null;
  quality: string;
  output_dir: string;
}
