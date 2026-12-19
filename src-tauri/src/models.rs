use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub employee_info: EmployeeInfo,
    pub root_map: HashMap<String, String>,
    pub hardware: HardwareSettings,
    pub paths: ToolPaths,
    pub yt_dlp: YtDlpSettings,
    pub ai: AiSettings,
    pub subtitle: SubtitleEngineSettings,
    pub channels: HashMap<String, ChannelPreset>,
    pub v1_presets: HashMap<String, V1Preset>,
    pub legacy_style_map: LegacyStyleMap,
    pub templates: HashMap<String, VideoTemplate>,
    pub watcher: WatcherSettings,
    pub schedules: Vec<ScheduledTask>,
    pub monetization: MonetizationSettings,
    pub notifications: NotificationSettings,
    pub workspace_dir: String,
    pub pro_mode: bool,
    pub download_max_retries: u32,
    pub theme: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MonetizationSettings {
    pub crp_guard_enabled: bool,
    pub crp_min_duration_sec: f64,
    pub crp_auto_extend: bool,
    pub duplicate_guard_enabled: bool,
    pub skip_duplicate_on_batch: bool,
}

impl Default for MonetizationSettings {
    fn default() -> Self {
        Self {
            crp_guard_enabled: true,
            crp_min_duration_sec: 62.0,
            crp_auto_extend: false,
            duplicate_guard_enabled: true,
            skip_duplicate_on_batch: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct NotificationSettings {
    pub zalo_enabled: bool,
    pub zalo_bot_token: String,
    pub zalo_chat_ids: Vec<String>,
    pub zalo_api_base: String,
    pub telegram_enabled: bool,
    pub telegram_bot_token: String,
    pub telegram_chat_id: String,
    pub notify_on_job_complete: bool,
    pub notify_on_job_failed: bool,
    pub notify_on_cron_trigger: bool,
}

impl Default for NotificationSettings {
    fn default() -> Self {
        Self {
            zalo_enabled: false,
            zalo_bot_token: String::new(),
            zalo_chat_ids: Vec::new(),
            zalo_api_base: "https://bot-api.zaloplatforms.com".to_string(),
            telegram_enabled: false,
            telegram_bot_token: String::new(),
            telegram_chat_id: String::new(),
            notify_on_job_complete: true,
            notify_on_job_failed: true,
            notify_on_cron_trigger: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct EmployeeInfo {
    pub name: String,
    pub code: String,
    pub asset_dir: String,
}

impl Default for EmployeeInfo {
    fn default() -> Self {
        Self {
            name: "Default".to_string(),
            code: "N".to_string(),
            asset_dir: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HardwareSettings {
    pub max_workers: usize,
    pub encoder: String,
    pub nvenc_preset: String,
    pub quality_cq: u32,
    pub video_bitrate_kbps: u32,
    pub audio_bitrate_kbps: u32,
    pub default_fps: u32,
    pub hwaccel_decode: bool,
    pub output_dir: String,
    pub cache_dir: String,
    pub temp_dir: String,
}

impl Default for HardwareSettings {
    fn default() -> Self {
        Self {
            max_workers: 2,
            encoder: "auto".to_string(),
            nvenc_preset: "p4".to_string(),
            quality_cq: 23,
            video_bitrate_kbps: 0,
            audio_bitrate_kbps: 192,
            default_fps: 30,
            hwaccel_decode: true,
            output_dir: String::new(),
            cache_dir: String::new(),
            temp_dir: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ToolPaths {
    pub ffmpeg_path: String,
    pub ffprobe_path: String,
    pub yt_dlp_path: String,
    pub whisper_cli_path: String,
    pub whisper_model_path: String,
}

impl Default for ToolPaths {
    fn default() -> Self {
        Self {
            ffmpeg_path: String::new(),
            ffprobe_path: String::new(),
            yt_dlp_path: String::new(),
            whisper_cli_path: String::new(),
            whisper_model_path: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct YtDlpSettings {
    pub format_selector: String,
    pub cookies_browser: String,
    pub cookies_file: String,
    pub proxy: String,
    pub use_section_download: bool,
    pub concurrent_fragments: u32,
}

impl Default for YtDlpSettings {
    fn default() -> Self {
        Self {
            format_selector: "bestvideo[height<=1080][ext=mp4]+bestaudio[ext=m4a]/best[height<=1080][ext=mp4]/best".to_string(),
            cookies_browser: String::new(),
            cookies_file: String::new(),
            proxy: String::new(),
            use_section_download: false,
            concurrent_fragments: 4,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AiSettings {
    pub gemini_api_key: String,
    pub gemini_api_keys: Vec<String>,
    pub gemini_model: String,
    pub default_cut_prompt: String,
    pub default_title_prompt: String,
    pub default_translate_prompt: String,
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            gemini_api_key: String::new(),
            gemini_api_keys: Vec::new(),
            gemini_model: "gemini-3.5-flash-lite".to_string(),
            default_cut_prompt: "Suggest the strongest viral TikTok series title (name, 3 to 8 words, high curiosity hook, no proper character names - use generic roles instead). Scan the entire timeline from start to finish and extract ALL qualifying high-retention segments (2 or more, do not arbitrarily stop early). Mandatory rules: 1) Every segment must open with a strong hook in the first 1-2 sentences, otherwise skip it. 2) Duration of each segment must be strictly between 70 seconds and 150 seconds (70s < duration < 150s). 3) Skip repetitive intro previews (first 15-30s) and closing outros (last 20s). 4) Every segment title must be 3-8 words, punchy hook, no proper names, written strictly in the requested output language.".to_string(),
            default_title_prompt: "Rewrite the given top title and bottom titles to be punchy, curiosity-driven, and optimized for TikTok retention. Keep each title concise (max 8 words). Return strictly valid JSON with title_top and titles_bottom array.".to_string(),
            default_translate_prompt: "Translate the subtitles naturally for short-form video viewers while keeping each line concise and preserving exact item count and indices. Return strictly valid JSON array of objects with index and text.".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SubtitleEngineSettings {
    pub engine: String,
    pub api_key: String,
    pub api_url: String,
    pub api_model: String,
    pub language: String,
    pub whisper_threads: u32,
    pub use_gpu: bool,
}

impl Default for SubtitleEngineSettings {
    fn default() -> Self {
        Self {
            engine: "whisper_local".to_string(),
            api_key: String::new(),
            api_url: "https://api.groq.com/openai/v1/audio/transcriptions".to_string(),
            api_model: "whisper-large-v3-turbo".to_string(),
            language: "auto".to_string(),
            whisper_threads: 4,
            use_gpu: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WatcherSettings {
    pub enabled: bool,
    pub watch_dirs: Vec<WatchDirectoryConfig>,
    pub auto_move_completed: bool,
    pub poll_interval_ms: u64,
}

impl Default for WatcherSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            watch_dirs: Vec::new(),
            auto_move_completed: true,
            poll_interval_ms: 2000,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WatchDirectoryConfig {
    pub id: String,
    pub label: String,
    pub todo_dir: String,
    pub done_dir: String,
    pub failed_dir: String,
    pub default_template: String,
    pub default_channel: String,
    pub enabled: bool,
}

impl Default for WatchDirectoryConfig {
    fn default() -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            label: "Watch Folder".to_string(),
            todo_dir: String::new(),
            done_dir: String::new(),
            failed_dir: String::new(),
            default_template: "v1_classic".to_string(),
            default_channel: String::new(),
            enabled: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ChannelPreset {
    pub channel_name: String,
    pub default_template: String,
    pub default_crop: String,
    pub default_bg_type: String,
    pub default_bg_index: String,
    pub default_bg_code: String,
    pub default_speed: f64,
    pub default_auto_sub: bool,
    pub default_hook_video: String,
    pub default_outro_video: String,
    pub watermark_text: String,
    pub default_style: LegacyStyleRef,
    pub is_favorite: bool,
}

impl Default for ChannelPreset {
    fn default() -> Self {
        Self {
            channel_name: "New Channel".to_string(),
            default_template: "tem2".to_string(),
            default_crop: "4:3".to_string(),
            default_bg_type: "v".to_string(),
            default_bg_index: "1".to_string(),
            default_bg_code: "N.v.1".to_string(),
            default_speed: 1.0,
            default_auto_sub: false,
            default_hook_video: String::new(),
            default_outro_video: String::new(),
            watermark_text: String::new(),
            default_style: LegacyStyleRef::default(),
            is_favorite: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct V1Preset {
    pub name: String,
    pub font: String,
    pub color: String,
    pub bg: String,
    pub template: String,
}

impl Default for V1Preset {
    fn default() -> Self {
        Self {
            name: "Default V1 Preset".to_string(),
            font: "1".to_string(),
            color: "1".to_string(),
            bg: "1".to_string(),
            template: "v1_classic".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LegacyStyleRef {
    pub font: String,
    pub color: String,
    pub bg: String,
}

impl Default for LegacyStyleRef {
    fn default() -> Self {
        Self {
            font: "1".to_string(),
            color: "1".to_string(),
            bg: "1".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LegacyStyleMap {
    pub fonts: HashMap<String, String>,
    pub text_colors: HashMap<String, String>,
    pub bg_colors: HashMap<String, String>,
}

impl Default for LegacyStyleMap {
    fn default() -> Self {
        let mut fonts = HashMap::new();
        fonts.insert("1".into(), "arialbd.ttf".into());
        fonts.insert("2".into(), "impact.ttf".into());
        fonts.insert("3".into(), "segoeuib.ttf".into());
        fonts.insert("4".into(), "calibrib.ttf".into());
        fonts.insert("5".into(), "verdanab.ttf".into());
        fonts.insert("6".into(), "tahomabd.ttf".into());
        fonts.insert("7".into(), "trebucbd.ttf".into());
        fonts.insert("8".into(), "georgiab.ttf".into());
        fonts.insert("9".into(), "consolab.ttf".into());
        fonts.insert("10".into(), "ariblk.ttf".into());

        let mut text_colors = HashMap::new();
        text_colors.insert("1".into(), "#FFFFFF".into());
        text_colors.insert("2".into(), "#FFE600".into());
        text_colors.insert("3".into(), "#00F5D4".into());
        text_colors.insert("4".into(), "#FF2A55".into());
        text_colors.insert("5".into(), "#111111".into());
        text_colors.insert("6".into(), "#FF9F1C".into());
        text_colors.insert("7".into(), "#38BDF8".into());
        text_colors.insert("8".into(), "#A3E635".into());
        text_colors.insert("9".into(), "#F472B6".into());
        text_colors.insert("10".into(), "#FEF08A".into());

        let mut bg_colors = HashMap::new();
        bg_colors.insert("1".into(), "#000000".into());
        bg_colors.insert("2".into(), "#DC2626".into());
        bg_colors.insert("3".into(), "#1D4ED8".into());
        bg_colors.insert("4".into(), "#15803D".into());
        bg_colors.insert("5".into(), "#FFFFFF".into());
        bg_colors.insert("6".into(), "#7E22CE".into());
        bg_colors.insert("7".into(), "#EA580C".into());
        bg_colors.insert("8".into(), "#0F172A".into());
        bg_colors.insert("9".into(), "#BE185D".into());
        bg_colors.insert("10".into(), "#CA8A04".into());

        Self {
            fonts,
            text_colors,
            bg_colors,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct VideoTemplate {
    pub id: String,
    pub name: String,
    pub description: String,
    pub canvas_width: u32,
    pub canvas_height: u32,
    pub fps: u32,
    pub background: BackgroundConfig,
    pub video_box: VideoBoxConfig,
    pub top_text: TextLayerConfig,
    pub bottom_text: TextLayerConfig,
    pub bottom_same_as_top: bool,
    pub watermark: TextLayerConfig,
    pub subtitle_style: SubtitleStyleConfig,
    pub audio: AudioConfig,
    pub retention: RetentionConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RetentionConfig {
    pub progress_bar_enabled: bool,
    pub progress_bar_color: String,
    pub progress_bar_bg_color: String,
    pub progress_bar_bg_opacity: f32,
    pub progress_bar_height: u32,
    pub progress_bar_position: String,
    pub split_screen_enabled: bool,
    pub split_screen_ratio_pct: f32,
    pub split_screen_video_path: String,
    pub split_screen_gap_px: u32,
    pub outro_enabled: bool,
    pub outro_video_path: String,
}

impl Default for RetentionConfig {
    fn default() -> Self {
        Self {
            progress_bar_enabled: false,
            progress_bar_color: "#FE2C55".into(),
            progress_bar_bg_color: "#FFFFFF".into(),
            progress_bar_bg_opacity: 0.28,
            progress_bar_height: 10,
            progress_bar_position: "video_bottom".into(),
            split_screen_enabled: false,
            split_screen_ratio_pct: 55.0,
            split_screen_video_path: String::new(),
            split_screen_gap_px: 6,
            outro_enabled: false,
            outro_video_path: String::new(),
        }
    }
}

impl Default for VideoTemplate {
    fn default() -> Self {
        Self::v1_classic()
    }
}

impl VideoTemplate {
    pub fn v1_classic() -> Self {
        Self {
            id: "v1_classic".into(),
            name: "V1 Classic Banner".into(),
            description: "Clean dark frame with bold top series banner and per-part bottom banner".into(),
            canvas_width: 1080,
            canvas_height: 1920,
            fps: 30,
            background: BackgroundConfig {
                mode: "solid".into(),
                color: "#09090B".into(),
                gradient_end: "#18181B".into(),
                blur_sigma: 28.0,
                dim_opacity: 0.45,
                asset_path: String::new(),
            },
            video_box: VideoBoxConfig {
                x_pct: 50.0,
                y_pct: 50.0,
                width_pct: 100.0,
                height_pct: 42.0,
                crop_ratio: "16:9".into(),
                fit_mode: "cover".into(),
                border_radius: 18,
                border_width: 0,
                border_color: "#FFFFFF".into(),
                zoom: 1.0,
                brightness: 0.0,
                contrast: 1.02,
                saturation: 1.05,
                anti_copyright_micro_zoom: false,
                anti_copyright_vignette: false,
                uniqueify_enabled: false,
                uniqueify_zoom_jitter: 0.04,
                uniqueify_color_jitter: true,
                uniqueify_audio_pitch: true,
                strip_metadata: true,
            },
            top_text: TextLayerConfig {
                enabled: true,
                text: String::new(),
                x_pct: 50.0,
                y_pct: 19.0,
                max_width_pct: 88.0,
                font_path: "arialbd.ttf".into(),
                font_size: 56.0,
                uppercase: false,
                align: "center".into(),
                line_height: 1.25,
                text_color: "#FFFFFF".into(),
                stroke_width: 2.0,
                stroke_color: "#000000".into(),
                shadow_enabled: true,
                shadow_color: "#000000".into(),
                shadow_offset_x: 3,
                shadow_offset_y: 4,
                box_enabled: true,
                box_color: "#DC2626".into(),
                box_opacity: 0.94,
                box_radius: 22,
                box_padding_x: 34,
                box_padding_y: 22,
                box_fit_text: false,
                box_border_width: 0,
                box_border_color: "#FFFFFF".into(),
            },
            bottom_text: TextLayerConfig {
                enabled: true,
                text: String::new(),
                x_pct: 50.0,
                y_pct: 79.0,
                max_width_pct: 88.0,
                font_path: "arialbd.ttf".into(),
                font_size: 46.0,
                uppercase: false,
                align: "center".into(),
                line_height: 1.25,
                text_color: "#FFE600".into(),
                stroke_width: 2.0,
                stroke_color: "#000000".into(),
                shadow_enabled: true,
                shadow_color: "#000000".into(),
                shadow_offset_x: 3,
                shadow_offset_y: 4,
                box_enabled: true,
                box_color: "#111827".into(),
                box_opacity: 0.90,
                box_radius: 20,
                box_padding_x: 30,
                box_padding_y: 18,
                box_fit_text: false,
                box_border_width: 0,
                box_border_color: "#FFFFFF".into(),
            },
            bottom_same_as_top: false,
            watermark: TextLayerConfig {
                enabled: false,
                text: "@channel".into(),
                x_pct: 50.0,
                y_pct: 93.0,
                max_width_pct: 60.0,
                font_path: "segoeuib.ttf".into(),
                font_size: 30.0,
                uppercase: false,
                align: "center".into(),
                line_height: 1.2,
                text_color: "#FFFFFF".into(),
                stroke_width: 1.0,
                stroke_color: "#000000".into(),
                shadow_enabled: true,
                shadow_color: "#000000".into(),
                shadow_offset_x: 2,
                shadow_offset_y: 2,
                box_enabled: false,
                box_color: "#000000".into(),
                box_opacity: 0.4,
                box_radius: 12,
                box_padding_x: 16,
                box_padding_y: 8,
                box_fit_text: false,
                box_border_width: 0,
                box_border_color: "#FFFFFF".into(),
            },
            subtitle_style: SubtitleStyleConfig::default(),
            audio: AudioConfig::default(),
            retention: RetentionConfig::default(),
        }
    }

    pub fn sync_bottom_from_top(&mut self) {
        if !self.bottom_same_as_top {
            return;
        }
        let enabled = self.bottom_text.enabled;
        let text = self.bottom_text.text.clone();
        let x_pct = self.bottom_text.x_pct;
        let y_pct = self.bottom_text.y_pct;
        self.bottom_text = self.top_text.clone();
        self.bottom_text.enabled = enabled;
        self.bottom_text.text = text;
        self.bottom_text.x_pct = x_pct;
        self.bottom_text.y_pct = y_pct;
    }

    pub fn tem2_v2_card() -> Self {
        let mut t = Self::v1_classic();
        t.id = "tem2".into();
        t.name = "Template 2 (V2 Framed 4:3 + Asset BG)".into();
        t.description = "4:3 rounded video card over custom asset or blurred background with top headline, bottom part badge, and auto-subtitles".into();
        t.background.mode = "blur_source".into();
        t.background.blur_sigma = 24.0;
        t.background.dim_opacity = 0.35;
        t.video_box.y_pct = 50.0;
        t.video_box.width_pct = 92.0;
        t.video_box.height_pct = 44.0;
        t.video_box.crop_ratio = "4:3".into();
        t.video_box.border_radius = 28;
        t.video_box.border_width = 4;
        t.video_box.border_color = "#FFFFFF".into();
        t.top_text.y_pct = 17.5;
        t.top_text.font_size = 52.0;
        t.top_text.box_color = "#000000".into();
        t.top_text.box_opacity = 0.85;
        t.top_text.text_color = "#FFFFFF".into();
        t.bottom_text.y_pct = 78.5;
        t.bottom_text.font_size = 44.0;
        t.bottom_text.box_color = "#FE2C55".into();
        t.bottom_text.text_color = "#FFFFFF".into();
        t.subtitle_style.y_pct = 69.0;
        t
    }

    pub fn viral_blur_cinema() -> Self {
        let mut t = Self::v1_classic();
        t.id = "viral_blur".into();
        t.name = "Viral Blurred Cinema".into();
        t.description = "Full-bleed blurred source background with floating 16:9 card and Hormozi karaoke subtitles".into();
        t.background.mode = "blur_source".into();
        t.background.blur_sigma = 35.0;
        t.background.dim_opacity = 0.45;
        t.video_box.width_pct = 94.0;
        t.video_box.height_pct = 36.0;
        t.video_box.crop_ratio = "16:9".into();
        t.video_box.border_radius = 26;
        t.video_box.border_width = 3;
        t.video_box.border_color = "#25F4EE".into();
        t.top_text.y_pct = 20.0;
        t.top_text.box_color = "#FFFFFF".into();
        t.top_text.text_color = "#0F172A".into();
        t.top_text.stroke_width = 0.0;
        t.top_text.shadow_enabled = false;
        t.bottom_text.y_pct = 82.0;
        t.bottom_text.box_color = "#0F172A".into();
        t.bottom_text.text_color = "#25F4EE".into();
        t.subtitle_style.y_pct = 71.0;
        t.subtitle_style.karaoke_highlight = true;
        t
    }

    pub fn tem1_fullscreen() -> Self {
        let mut t = Self::v1_classic();
        t.id = "tem1".into();
        t.name = "Template 1 (Fullscreen 9:16)".into();
        t.description = "Full-height vertical crop with floating top title and bottom CTA badge".into();
        t.background.mode = "solid".into();
        t.video_box.width_pct = 100.0;
        t.video_box.height_pct = 100.0;
        t.video_box.crop_ratio = "9:16".into();
        t.video_box.border_radius = 0;
        t.video_box.border_width = 0;
        t.top_text.y_pct = 14.0;
        t.top_text.box_opacity = 0.78;
        t.bottom_text.y_pct = 86.0;
        t.bottom_text.box_opacity = 0.78;
        t.subtitle_style.y_pct = 75.0;
        t
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BackgroundConfig {
    pub mode: String,
    pub color: String,
    pub gradient_end: String,
    pub blur_sigma: f32,
    pub dim_opacity: f32,
    pub asset_path: String,
}

impl Default for BackgroundConfig {
    fn default() -> Self {
        Self {
            mode: "solid".into(),
            color: "#09090B".into(),
            gradient_end: "#1E1B4B".into(),
            blur_sigma: 28.0,
            dim_opacity: 0.4,
            asset_path: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct VideoBoxConfig {
    pub x_pct: f32,
    pub y_pct: f32,
    pub width_pct: f32,
    pub height_pct: f32,
    pub crop_ratio: String,
    pub fit_mode: String,
    pub border_radius: u32,
    pub border_width: u32,
    pub border_color: String,
    pub zoom: f32,
    pub brightness: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub anti_copyright_micro_zoom: bool,
    pub anti_copyright_vignette: bool,
    pub uniqueify_enabled: bool,
    pub uniqueify_zoom_jitter: f32,
    pub uniqueify_color_jitter: bool,
    pub uniqueify_audio_pitch: bool,
    pub strip_metadata: bool,
}

impl Default for VideoBoxConfig {
    fn default() -> Self {
        Self {
            x_pct: 50.0,
            y_pct: 50.0,
            width_pct: 100.0,
            height_pct: 42.0,
            crop_ratio: "16:9".into(),
            fit_mode: "cover".into(),
            border_radius: 16,
            border_width: 0,
            border_color: "#FFFFFF".into(),
            zoom: 1.0,
            brightness: 0.0,
            contrast: 1.0,
            saturation: 1.0,
            anti_copyright_micro_zoom: false,
            anti_copyright_vignette: false,
            uniqueify_enabled: false,
            uniqueify_zoom_jitter: 0.04,
            uniqueify_color_jitter: true,
            uniqueify_audio_pitch: true,
            strip_metadata: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TextLayerConfig {
    pub enabled: bool,
    pub text: String,
    pub x_pct: f32,
    pub y_pct: f32,
    pub max_width_pct: f32,
    pub font_path: String,
    pub font_size: f32,
    pub uppercase: bool,
    pub align: String,
    pub line_height: f32,
    pub text_color: String,
    pub stroke_width: f32,
    pub stroke_color: String,
    pub shadow_enabled: bool,
    pub shadow_color: String,
    pub shadow_offset_x: i32,
    pub shadow_offset_y: i32,
    pub box_enabled: bool,
    pub box_color: String,
    pub box_opacity: f32,
    pub box_radius: u32,
    pub box_padding_x: u32,
    pub box_padding_y: u32,
    pub box_fit_text: bool,
    pub box_border_width: u32,
    pub box_border_color: String,
}

impl Default for TextLayerConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            text: String::new(),
            x_pct: 50.0,
            y_pct: 20.0,
            max_width_pct: 88.0,
            font_path: "arialbd.ttf".into(),
            font_size: 52.0,
            uppercase: false,
            align: "center".into(),
            line_height: 1.25,
            text_color: "#FFFFFF".into(),
            stroke_width: 2.0,
            stroke_color: "#000000".into(),
            shadow_enabled: true,
            shadow_color: "#000000".into(),
            shadow_offset_x: 3,
            shadow_offset_y: 3,
            box_enabled: true,
            box_color: "#000000".into(),
            box_opacity: 0.85,
            box_radius: 18,
            box_padding_x: 28,
            box_padding_y: 16,
            box_fit_text: false,
            box_border_width: 0,
            box_border_color: "#FFFFFF".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SubtitleStyleConfig {
    pub enabled: bool,
    pub font_name: String,
    pub font_size: u32,
    pub primary_color: String,
    pub highlight_color: String,
    pub outline_color: String,
    pub outline_width: f32,
    pub shadow_depth: f32,
    pub back_color: String,
    pub back_opacity: f32,
    pub y_pct: f32,
    pub max_words_per_line: usize,
    pub karaoke_highlight: bool,
    pub uppercase: bool,
    pub bold: bool,
}

impl Default for SubtitleStyleConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            font_name: "Arial".into(),
            font_size: 64,
            primary_color: "#FFFFFF".into(),
            highlight_color: "#FFE600".into(),
            outline_color: "#000000".into(),
            outline_width: 5.0,
            shadow_depth: 2.0,
            back_color: "#000000".into(),
            back_opacity: 0.0,
            y_pct: 70.0,
            max_words_per_line: 4,
            karaoke_highlight: true,
            uppercase: true,
            bold: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioConfig {
    pub volume: f32,
    pub normalize: bool,
    pub preserve_pitch: bool,
    pub bgm_path: String,
    pub bgm_volume: f32,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            volume: 1.0,
            normalize: false,
            preserve_pitch: true,
            bgm_path: String::new(),
            bgm_volume: 0.15,
        }
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        let mut templates = HashMap::new();
        templates.insert("v1_classic".into(), VideoTemplate::v1_classic());
        templates.insert("tem1".into(), VideoTemplate::tem1_fullscreen());
        templates.insert("tem2".into(), VideoTemplate::tem2_v2_card());
        templates.insert("viral_blur".into(), VideoTemplate::viral_blur_cinema());

        let mut v1_presets = HashMap::new();
        v1_presets.insert("M1K1".into(), V1Preset::default());

        let mut channels = HashMap::new();
        channels.insert(
            "CH01-DramaVN".into(),
            ChannelPreset {
                channel_name: "Drama Gia Toc VN".into(),
                default_template: "v1_classic".into(),
                default_crop: "16:9".into(),
                default_bg_type: "v".into(),
                default_bg_index: "1".into(),
                default_bg_code: String::new(),
                default_speed: 1.0,
                default_auto_sub: false,
                default_hook_video: String::new(),
                default_outro_video: String::new(),
                watermark_text: "@DramaGiaTocVN".into(),
                default_style: LegacyStyleRef {
                    font: "1".into(),
                    color: "1".into(),
                    bg: "2".into(),
                },
                is_favorite: true,
            },
        );
        channels.insert(
            "CH02-TechBrief".into(),
            ChannelPreset {
                channel_name: "Tech & Docs 4:3".into(),
                default_template: "tem2".into(),
                default_crop: "4:3".into(),
                default_bg_type: "v".into(),
                default_bg_index: "1".into(),
                default_bg_code: "N.v.1".into(),
                default_speed: 1.2,
                default_auto_sub: true,
                default_hook_video: String::new(),
                default_outro_video: String::new(),
                watermark_text: "@TechBriefVN".into(),
                default_style: LegacyStyleRef {
                    font: "3".into(),
                    color: "1".into(),
                    bg: "1".into(),
                },
                is_favorite: false,
            },
        );
        channels.insert(
            "CH03-CinemaViral".into(),
            ChannelPreset {
                channel_name: "Review Phim 60s".into(),
                default_template: "viral_blur".into(),
                default_crop: "16:9".into(),
                default_bg_type: "v".into(),
                default_bg_index: "2".into(),
                default_bg_code: String::new(),
                default_speed: 1.15,
                default_auto_sub: true,
                default_hook_video: String::new(),
                default_outro_video: String::new(),
                watermark_text: "@ReviewPhim60s".into(),
                default_style: LegacyStyleRef {
                    font: "4".into(),
                    color: "2".into(),
                    bg: "8".into(),
                },
                is_favorite: false,
            },
        );

        Self {
            employee_info: EmployeeInfo::default(),
            root_map: HashMap::new(),
            hardware: HardwareSettings::default(),
            paths: ToolPaths::default(),
            yt_dlp: YtDlpSettings::default(),
            ai: AiSettings::default(),
            subtitle: SubtitleEngineSettings::default(),
            channels,
            v1_presets,
            legacy_style_map: LegacyStyleMap::default(),
            templates,
            watcher: WatcherSettings::default(),
            schedules: Vec::new(),
            monetization: MonetizationSettings::default(),
            notifications: NotificationSettings::default(),
            workspace_dir: String::new(),
            pro_mode: false,
            download_max_retries: 2,
            theme: "dark".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ScheduledTask {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    /// Trigger kind: "daily" | "interval" | "once" | "cron"
    pub trigger_type: String,
    /// HH:MM for daily or once
    pub time_hhmm: String,
    /// YYYY-MM-DD for once
    pub date_ymd: String,
    /// Days of week for daily (1=Mon .. 7=Sun), empty means every day
    pub days_of_week: Vec<u8>,
    /// Interval in minutes for "interval"
    pub interval_minutes: u32,
    /// Standard 5-field cron expression for "cron": "min hour dom month dow"
    pub cron_expr: String,
    /// Action kind: "scan_watch_folders" | "run_json_list" | "run_json_folder" | "run_json_file" | "resume_queue" | "pause_queue"
    pub action_type: String,
    /// Target path for run_json_folder or run_json_file
    pub target_path: String,
    /// Pre-attached list of JSON file paths for run_json_list
    pub json_files: Vec<String>,
    /// Optional channel preset override for queued JSONs (empty = keep JSON)
    pub channel_override_id: String,
    /// Optional template override for queued JSONs (empty = keep JSON)
    pub template_override_id: String,
    /// Run queued jobs sequentially (1 worker) instead of parallel workers
    pub sequential_mode: bool,
    pub last_run_at: Option<String>,
    pub last_status: Option<String>,
    pub run_count: u32,
    pub next_run_at: Option<String>,
}

impl Default for ScheduledTask {
    fn default() -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            name: "Scheduled Render".into(),
            enabled: true,
            trigger_type: "daily".into(),
            time_hhmm: "01:00".into(),
            date_ymd: chrono::Local::now().format("%Y-%m-%d").to_string(),
            days_of_week: vec![1, 2, 3, 4, 5, 6, 7],
            interval_minutes: 60,
            cron_expr: "0 1 * * *".into(),
            action_type: "scan_watch_folders".into(),
            target_path: String::new(),
            json_files: Vec::new(),
            channel_override_id: String::new(),
            template_override_id: String::new(),
            sequential_mode: false,
            last_run_at: None,
            last_status: None,
            run_count: 0,
            next_run_at: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum JobStatus {
    Pending,
    Downloading,
    Transcribing,
    Rendering,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CutSegment {
    pub start_sec: f64,
    pub end_sec: f64,
    pub title_bottom: String,
    pub flip: bool,
    pub speed_override: Option<f64>,
}

impl Default for CutSegment {
    fn default() -> Self {
        Self {
            start_sec: 0.0,
            end_sec: 60.0,
            title_bottom: String::new(),
            flip: false,
            speed_override: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RenderJob {
    pub id: String,
    pub name: String,
    pub source_format: String,
    pub source_json_path: Option<String>,
    pub watch_done_dir: Option<String>,
    pub watch_failed_dir: Option<String>,
    pub source_video: String,
    pub channel_id: Option<String>,
    pub template_id: String,
    pub template_override: Option<VideoTemplate>,
    pub bg_code: Option<String>,
    pub hook_video: Option<String>,
    pub outro_video: Option<String>,
    pub crop_ratio: Option<String>,
    pub speed_factor: f64,
    pub auto_sub: bool,
    pub sub_language: Option<String>,
    pub title_top: String,
    pub title_bottom: String,
    pub legacy_font: Option<String>,
    pub legacy_text_color: Option<String>,
    pub legacy_bg_color: Option<String>,
    pub cuts: Vec<CutSegment>,
    pub concat_cuts: bool,
    pub output_dir_override: Option<String>,
    pub status: JobStatus,
    pub progress: f32,
    pub stage: String,
    pub current_part: usize,
    pub total_parts: usize,
    pub fps: f32,
    pub speed_x: f32,
    pub eta_sec: Option<f64>,
    pub error: Option<String>,
    pub output_files: Vec<String>,
    pub download_retry_count: u32,
    pub max_download_retries: u32,
    pub deferred_reason: Option<String>,
    pub created_at: String,
    pub finished_at: Option<String>,
}

impl Default for RenderJob {
    fn default() -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            name: "Untitled Job".into(),
            source_format: "v3".into(),
            source_json_path: None,
            watch_done_dir: None,
            watch_failed_dir: None,
            source_video: String::new(),
            channel_id: None,
            template_id: "v1_classic".into(),
            template_override: None,
            bg_code: None,
            hook_video: None,
            outro_video: None,
            crop_ratio: None,
            speed_factor: 1.0,
            auto_sub: false,
            sub_language: None,
            title_top: String::new(),
            title_bottom: String::new(),
            legacy_font: None,
            legacy_text_color: None,
            legacy_bg_color: None,
            cuts: vec![CutSegment::default()],
            concat_cuts: false,
            output_dir_override: None,
            status: JobStatus::Pending,
            progress: 0.0,
            stage: "Queued".into(),
            current_part: 0,
            total_parts: 1,
            fps: 0.0,
            speed_x: 0.0,
            eta_sec: None,
            error: None,
            output_files: Vec::new(),
            download_retry_count: 0,
            max_download_retries: 2,
            deferred_reason: None,
            created_at: chrono::Local::now().to_rfc3339(),
            finished_at: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub name: String,
    pub url: String,
    pub parts: usize,
    pub status: String,
    pub time: String,
    pub format: String,
    pub template: String,
    pub duration_sec: f64,
    pub output_files: Vec<String>,
    pub font_choice: Option<String>,
    pub text_color: Option<String>,
    pub bg_color: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemStats {
    pub cpu_usage: f32,
    pub memory_used_mb: u64,
    pub memory_total_mb: u64,
    pub active_workers: usize,
    pub pending_jobs: usize,
    pub completed_jobs: usize,
    pub failed_jobs: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EncoderInfo {
    pub id: String,
    pub name: String,
    pub hardware: bool,
    pub available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolStatus {
    pub ffmpeg_ok: bool,
    pub ffmpeg_path: String,
    pub ffprobe_ok: bool,
    pub ffprobe_path: String,
    pub yt_dlp_ok: bool,
    pub yt_dlp_path: String,
    pub whisper_ok: bool,
    pub whisper_path: String,
    pub encoders: Vec<EncoderInfo>,
    pub recommended_encoder: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FontEntry {
    pub name: String,
    pub filename: String,
    pub path: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaInfo {
    pub duration_sec: f64,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub has_audio: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogLine {
    pub timestamp: String,
    pub level: String,
    pub job_id: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiCutSuggestion {
    pub title_top: String,
    pub cuts: Vec<AiCutItem>,
    #[serde(default)]
    pub mode_used: String,
    #[serde(default)]
    pub pipe_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiCutItem {
    pub start: String,
    pub end: String,
    pub title_bottom: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiTitleRewrite {
    pub title_top: String,
    pub titles_bottom: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessedSourceEntry {
    pub id: String,
    pub channel_id: String,
    pub source_key: String,
    pub source_raw: String,
    pub job_name: String,
    pub rendered_at: String,
    pub output_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DuplicateCheckResult {
    pub is_duplicate: bool,
    pub source_key: String,
    pub matches: Vec<ProcessedSourceEntry>,
    pub other_channel_matches: Vec<ProcessedSourceEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetItem {
    pub id: String,
    pub category: String,
    pub name: String,
    pub path: String,
    pub bg_code: Option<String>,
    pub size_bytes: u64,
    pub root_code: String,
    pub is_video: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TikTokStatSnapshot {
    pub day: String,
    pub at: String,
    pub followers: u64,
    pub following: u64,
    pub hearts: u64,
    pub videos: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TrackedTikTokChannel {
    pub id: String,
    pub handle: String,
    pub url: String,
    pub nickname: String,
    pub avatar: String,
    pub verified: bool,
    pub linked_channel_id: String,
    pub niche: String,
    pub winning_template_id: String,
    pub notes: String,
    pub added_at: String,
    pub last_checked_at: Option<String>,
    pub last_error: Option<String>,
    pub history: Vec<TikTokStatSnapshot>,
}

impl Default for TrackedTikTokChannel {
    fn default() -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            handle: String::new(),
            url: String::new(),
            nickname: String::new(),
            avatar: String::new(),
            verified: false,
            linked_channel_id: String::new(),
            niche: String::new(),
            winning_template_id: String::new(),
            notes: String::new(),
            added_at: chrono::Local::now().to_rfc3339(),
            last_checked_at: None,
            last_error: None,
            history: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutopilotImportResult {
    pub db_path: String,
    pub zalo_found: bool,
    pub zalo_chat_count: usize,
    pub telegram_found: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceDirsInfo {
    pub root_dir: String,
    pub v1_can_lam: String,
    pub v1_da_xong: String,
    pub v1_bi_loi: String,
    pub v2_can_lam: String,
    pub v2_da_xong: String,
    pub v2_bi_loi: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceJsonEntry {
    pub filename: String,
    pub path: String,
    pub version: String,
    pub bucket: String,
    pub title_top: String,
    pub source_video: String,
    pub cuts_count: usize,
    pub size_bytes: u64,
    pub modified_at: String,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceUploadResult {
    pub uploaded_v1: usize,
    pub uploaded_v2: usize,
    pub errors: Vec<String>,
    pub files: Vec<WorkspaceJsonEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadTaskItem {
    pub id: String,
    pub url: String,
    pub title: String,
    pub status: String,
    pub progress: f32,
    pub speed_text: String,
    pub output_path: Option<String>,
    pub retry_count: u32,
    pub max_retries: u32,
    pub last_error: Option<String>,
    pub quality: String,
    pub output_dir: String,
}
