import React, { useEffect, useMemo, useState } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import {
  AlertTriangle,
  ArrowLeft,
  Check,
  CheckCircle2,
  Download,
  FileJson,
  FolderOpen,
  Palette,
  Pencil,
  Plus,
  RotateCcw,
  Save,
  ShieldCheck,
  SlidersHorizontal,
  Sparkles,
  Trash2,
  Upload,
  X,
} from "lucide-react";
import { api, formatSeconds, parseTimeInput } from "../api";
import { useI18n } from "../i18n";
import type {
  AppConfig,
  CutSegment,
  DuplicateCheckResult,
  FontEntry,
  RenderJob,
  TextLayerConfig,
  VideoTemplate,
} from "../types";
import { PreviewCanvas } from "./PreviewCanvas";
import { TemplateStudio } from "./TemplateStudio";

interface JobEditorProps {
  config: AppConfig;
  fonts: FontEntry[];
  draft: RenderJob;
  setDraft: React.Dispatch<React.SetStateAction<RenderJob>>;
  onSaveConfig: (next: AppConfig) => Promise<void>;
  onEnqueued: () => void;
  onNotify: (msg: string, isError?: boolean) => void;
}

const JSON_TEMPLATE_ID = "__from_json__";

export const JobEditor: React.FC<JobEditorProps> = ({
  config,
  fonts,
  draft,
  setDraft,
  onSaveConfig,
  onEnqueued,
  onNotify,
}) => {
  const { t } = useI18n();
  const [activeCutIdx, setActiveCutIdx] = useState(0);
  const [styleTarget, setStyleTarget] = useState<"top_text" | "bottom_text">(
    "top_text"
  );
  const [rewriting, setRewriting] = useState(false);
  const [rewriteLang, setRewriteLang] = useState("Vietnamese");
  const [bgResolved, setBgResolved] = useState<string | null>(null);
  const [dupStatus, setDupStatus] = useState<DuplicateCheckResult | null>(null);
  const [renamingTpl, setRenamingTpl] = useState(false);
  const [tplRenameValue, setTplRenameValue] = useState("");
  const [showTplModal, setShowTplModal] = useState(false);
  const [savingTpl, setSavingTpl] = useState(false);
  const [jsonOrigin, setJsonOrigin] = useState<{
    legacy_font: string | null;
    legacy_text_color: string | null;
    legacy_bg_color: string | null;
  } | null>(null);

  useEffect(() => {
    if (draft.template_id === JSON_TEMPLATE_ID) {
      setJsonOrigin({
        legacy_font: draft.legacy_font,
        legacy_text_color: draft.legacy_text_color,
        legacy_bg_color: draft.legacy_bg_color,
      });
    }
  }, [draft.id, draft.source_json_path, draft.template_id]);

  useEffect(() => {
    if (!config.monetization?.duplicate_guard_enabled || !draft.source_video.trim()) {
      setDupStatus(null);
      return;
    }
    const timer = setTimeout(() => {
      api
        .checkDuplicateSource(draft.channel_id, draft.source_video)
        .then(setDupStatus)
        .catch(() => setDupStatus(null));
    }, 350);
    return () => clearTimeout(timer);
  }, [draft.source_video, draft.channel_id, config.monetization?.duplicate_guard_enabled]);

  const isJsonTemplate = draft.template_id === JSON_TEMPLATE_ID;

  const effectiveTemplate: VideoTemplate = useMemo(() => {
    const hasOverride = Boolean(draft.template_override);
    const jsonFallbackId =
      draft.source_format === "v2" ? "tem2" : "v1_classic";
    const base = structuredClone(
      draft.template_override ||
        (isJsonTemplate
          ? config.templates[jsonFallbackId] ||
            Object.values(config.templates)[0]
          : config.templates[draft.template_id] ||
            Object.values(config.templates)[0])
    );
    if (draft.crop_ratio) {
      base.video_box.crop_ratio = draft.crop_ratio;
    }
    if (!hasOverride && draft.channel_id && config.channels[draft.channel_id]) {
      const ch = config.channels[draft.channel_id];
      if (ch.watermark_text.trim()) {
        base.watermark.enabled = true;
        base.watermark.text = ch.watermark_text;
      }
    }
    // Apply legacy 1-10 codes ONLY when using read-only Template from JSON
    if (!hasOverride && isJsonTemplate) {
      if (draft.legacy_font && config.legacy_style_map.fonts[draft.legacy_font]) {
        const f = config.legacy_style_map.fonts[draft.legacy_font];
        base.top_text.font_path = f;
        base.bottom_text.font_path = f;
      }
      if (
        draft.legacy_text_color &&
        config.legacy_style_map.text_colors[draft.legacy_text_color]
      ) {
        const c = config.legacy_style_map.text_colors[draft.legacy_text_color];
        base.top_text.text_color = c;
        base.bottom_text.text_color = c;
      }
      if (
        draft.legacy_bg_color &&
        config.legacy_style_map.bg_colors[draft.legacy_bg_color]
      ) {
        const bg = config.legacy_style_map.bg_colors[draft.legacy_bg_color];
        base.top_text.box_color = bg;
        base.bottom_text.box_color = bg;
      }
    }
    if (base.bottom_same_as_top) {
      const { enabled, text, x_pct, y_pct } = base.bottom_text;
      base.bottom_text = {
        ...structuredClone(base.top_text),
        enabled,
        text,
        x_pct,
        y_pct,
      };
    }
    return base;
  }, [draft, config, isJsonTemplate]);

  const patchInlineTextStyle = (
    layerKey: "top_text" | "bottom_text",
    patch: Partial<TextLayerConfig>
  ) => {
    if (isJsonTemplate) return;
    const nextTpl = structuredClone(effectiveTemplate);
    nextTpl[layerKey] = { ...nextTpl[layerKey], ...patch };
    if (layerKey === "bottom_text" && nextTpl.bottom_same_as_top) {
      nextTpl.bottom_same_as_top = false;
    } else if (layerKey === "top_text" && nextTpl.bottom_same_as_top) {
      const { enabled, text, x_pct, y_pct } = nextTpl.bottom_text;
      nextTpl.bottom_text = {
        ...structuredClone(nextTpl.top_text),
        enabled,
        text,
        x_pct,
        y_pct,
      };
    }
    setDraft((d) => ({ ...d, template_override: nextTpl }));
  };

  const applyChannelPreset = (channelId: string) => {
    const ch = config.channels[channelId];
    if (!ch) {
      setDraft((d) => ({ ...d, channel_id: null }));
      return;
    }
    setDraft((d) => ({
      ...d,
      channel_id: channelId,
      template_id: config.templates[ch.default_template]
        ? ch.default_template
        : Object.keys(config.templates)[0] || "v1_classic",
      template_override: null,
      crop_ratio: ch.default_crop || d.crop_ratio,
      bg_code:
        ch.default_bg_code ||
        `${config.employee_info.code || "N"}.${ch.default_bg_type}.${ch.default_bg_index}`,
      speed_factor: ch.default_speed || 1.0,
      auto_sub: ch.default_auto_sub,
      hook_video: ch.default_hook_video || null,
      outro_video: ch.default_outro_video || null,
      legacy_font: null,
      legacy_text_color: null,
      legacy_bg_color: null,
    }));
  };

  const applyV1Preset = (presetId: string) => {
    const p = config.v1_presets[presetId];
    if (!p) return;
    const targetTplId = config.templates[p.template] ? p.template : "v1_classic";
    const baseTpl = structuredClone(
      config.templates[targetTplId] || Object.values(config.templates)[0]
    );
    const font = config.legacy_style_map.fonts[p.font];
    const color = config.legacy_style_map.text_colors[p.color];
    const bg = config.legacy_style_map.bg_colors[p.bg];
    if (font) {
      baseTpl.top_text.font_path = font;
      baseTpl.bottom_text.font_path = font;
    }
    if (color) {
      baseTpl.top_text.text_color = color;
      baseTpl.bottom_text.text_color = color;
    }
    if (bg) {
      baseTpl.top_text.box_color = bg;
      baseTpl.bottom_text.box_color = bg;
    }
    setDraft((d) => ({
      ...d,
      source_format: "v1",
      concat_cuts: false,
      template_id: targetTplId,
      template_override: baseTpl,
      legacy_font: null,
      legacy_text_color: null,
      legacy_bg_color: null,
    }));
  };

  const pickVideoFile = async (field: "source" | "hook" | "outro") => {
    const selected = await open({
      multiple: false,
      filters: [
        { name: "Video Files", extensions: ["mp4", "mkv", "mov", "webm", "avi"] },
      ],
    });
    if (typeof selected === "string") {
      if (field === "source") {
        setDraft((d) => ({ ...d, source_video: selected }));
      } else if (field === "hook") {
        setDraft((d) => ({ ...d, hook_video: selected }));
      } else {
        setDraft((d) => ({ ...d, outro_video: selected }));
      }
    }
  };

  const patchQuickTemplate = (mutator: (tpl: VideoTemplate) => void) => {
    const nextTpl = structuredClone(effectiveTemplate);
    mutator(nextTpl);
    setDraft((d) => ({ ...d, template_override: nextTpl }));
  };

  const calcCutRealSec = (cut: CutSegment) => {
    const spd = Math.max(0.25, Math.min(4.0, cut.speed_override ?? draft.speed_factor ?? 1.0));
    return Math.max(0, cut.end_sec - cut.start_sec) / spd;
  };

  const crpMinSec = config.monetization?.crp_min_duration_sec ?? 62.0;
  const totalRealDuration = draft.cuts.reduce((acc, c) => acc + calcCutRealSec(c), 0);

  const handleImportJson = async () => {
    const selected = await open({
      multiple: false,
      filters: [{ name: "JSON Job (V1/V2/V3)", extensions: ["json"] }],
    });
    if (typeof selected !== "string") return;
    try {
      const jobs = await api.importJobFiles([selected], false);
      if (jobs.length > 0) {
        setDraft({
          ...jobs[0],
          template_id: JSON_TEMPLATE_ID,
          template_override: null,
        });
        setActiveCutIdx(0);
        onNotify(
          `${t("editor.msgLoadedJob")} ${jobs[0].source_format.toUpperCase()}: ${jobs[0].name}`
        );
      }
    } catch (err) {
      onNotify(`${t("editor.msgImportFailed")}: ${String(err)}`, true);
    }
  };

  const handleExportJson = async (fmt: "v1" | "v2" | "v3") => {
    const outPath = await save({
      defaultPath: `${draft.name || "job"}.json`,
      filters: [{ name: "JSON File", extensions: ["json"] }],
    });
    if (!outPath) return;
    try {
      await api.exportJobJson(draft, fmt, outPath);
      onNotify(`${t("editor.msgExported")} ${fmt.toUpperCase()}: ${outPath}`);
    } catch (err) {
      onNotify(`${t("editor.msgExportFailed")}: ${String(err)}`, true);
    }
  };

  const handleCheckBgCode = async (code: string) => {
    setDraft((d) => ({ ...d, bg_code: code || null }));
    if (!code.trim()) {
      setBgResolved(null);
      return;
    }
    try {
      const res = await api.resolveBgPreviewPath(code);
      setBgResolved(res);
    } catch {
      setBgResolved(null);
    }
  };

  const updateCut = (idx: number, patch: Partial<CutSegment>) => {
    setDraft((d) => {
      const next = [...d.cuts];
      next[idx] = { ...next[idx], ...patch };
      return { ...d, cuts: next };
    });
  };

  const addCut = () => {
    setDraft((d) => {
      const lastEnd = d.cuts.length > 0 ? d.cuts[d.cuts.length - 1].end_sec : 0;
      const nextIdx = d.cuts.length + 1;
      return {
        ...d,
        cuts: [
          ...d.cuts,
          {
            start_sec: lastEnd,
            end_sec: lastEnd + 60,
            title_bottom: `PART ${nextIdx}: `,
            flip: false,
            speed_override: null,
          },
        ],
      };
    });
  };

  const removeCut = (idx: number) => {
    setDraft((d) => {
      if (d.cuts.length <= 1) return d;
      const next = d.cuts.filter((_, i) => i !== idx);
      return { ...d, cuts: next };
    });
    setActiveCutIdx((prev) => Math.max(0, prev - 1));
  };

  const handleAiRewrite = async () => {
    setRewriting(true);
    try {
      const bottoms = draft.cuts.map((c) => c.title_bottom || draft.title_bottom);
      const res = await api.aiRewriteTitles(
        draft.title_top,
        bottoms,
        rewriteLang,
        config.ai.default_title_prompt
      );
      setDraft((d) => ({
        ...d,
        title_top: res.title_top || d.title_top,
        cuts: d.cuts.map((c, i) => ({
          ...c,
          title_bottom: res.titles_bottom[i] ?? c.title_bottom,
        })),
      }));
      onNotify(t("editor.msgAiRewrote"));
    } catch (err) {
      onNotify(`${t("editor.msgAiRewriteErr")}: ${String(err)}`, true);
    } finally {
      setRewriting(false);
    }
  };

  const handleSaveToCanLam = async () => {
    if (!draft.source_video.trim()) {
      onNotify(t("editor.msgNeedSource"), true);
      return;
    }
    if (draft.cuts.length === 0) {
      onNotify(t("editor.msgNeedCut"), true);
      return;
    }
    try {
      const jobToSave: RenderJob = {
        ...draft,
        id: crypto.randomUUID(),
        name: draft.name.trim() || `job_${Date.now()}`,
        created_at: new Date().toISOString(),
      };
      const savedPath = await api.saveJobToCanLam(jobToSave, false);
      onNotify(`${t("editor.msgSavedCanLam")}: ${savedPath}`);
      onEnqueued();
    } catch (err) {
      onNotify(`${t("editor.msgQueueFailed")}: ${String(err)}`, true);
    }
  };

  const isPro = Boolean(config.pro_mode);

  const previewBottomText =
    draft.cuts[activeCutIdx]?.title_bottom ||
    draft.title_bottom ||
    t("preview.sampleBottom");

  const activeStyleLayer = effectiveTemplate[styleTarget];

  return (
    <div className="h-full grid grid-cols-1 xl:grid-cols-[1fr_390px] gap-4 overflow-hidden">
      <div className="overflow-y-auto pr-1 space-y-4 pb-6">
        {/* Top Action Bar */}
        <div className="studio-card flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={onEnqueued}
              className="studio-btn-ghost px-2.5 py-1"
              title={t("editor.backToBatch")}
            >
              <ArrowLeft className="w-3.5 h-3.5" />
              {t("editor.backToBatch")}
            </button>
            {(isPro ? (["v1", "v2", "v3"] as const) : (["v1", "v2"] as const)).map((fmt) => (
              <button
                key={fmt}
                type="button"
                onClick={() =>
                  setDraft((d) => ({
                    ...d,
                    source_format: fmt,
                    concat_cuts: fmt === "v2",
                    template_id:
                      fmt === "v2"
                        ? "tem2"
                        : fmt === "v1"
                        ? "v1_classic"
                        : d.template_id,
                    template_override: null,
                  }))
                }
                className={`px-3 py-1 rounded-lg text-xs font-semibold border transition-colors ${
                  draft.source_format === fmt
                    ? "bg-accent text-white border-accent"
                    : "bg-surface-900 text-slate-400 border-surface-700 hover:text-white"
                }`}
              >
                {fmt === "v1"
                  ? t("editor.modeV1")
                  : fmt === "v2"
                  ? t("editor.modeV2")
                  : t("editor.modeV3")}
              </button>
            ))}
          </div>

          <div className="flex flex-wrap items-center gap-1.5">
            <button type="button" onClick={handleImportJson} className="studio-btn-ghost">
              <Upload className="w-3.5 h-3.5" />
              {t("editor.importJson")}
            </button>
            <button
              type="button"
              onClick={() => handleExportJson(draft.source_format as "v1" | "v2" | "v3")}
              className="studio-btn-ghost"
            >
              <Download className="w-3.5 h-3.5" />
              {t("editor.exportPrefix")} {draft.source_format.toUpperCase()}
            </button>
            <button
              type="button"
              onClick={handleSaveToCanLam}
              className="studio-btn-primary"
            >
              <Save className="w-3.5 h-3.5" />
              {t("editor.saveToCanLam")}
            </button>
          </div>
        </div>

        {/* Source & Preset Section */}
        <div className="studio-card space-y-3">
          <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
            <div>
              <label className="text-[11px] font-medium text-slate-400 mb-1 block">
                {t("editor.jobName")}
              </label>
              <input
                className="studio-input"
                value={draft.name}
                onChange={(e) => setDraft((d) => ({ ...d, name: e.target.value }))}
                placeholder={t("editor.jobNamePlaceholder")}
              />
            </div>
            <div>
              <label className="text-[11px] font-medium text-slate-400 mb-1 block">
                {t("editor.channelPreset")}
              </label>
              <select
                className="studio-select"
                value={draft.channel_id || ""}
                onChange={(e) => applyChannelPreset(e.target.value)}
              >
                <option value="">{t("editor.customNone")}</option>
                {Object.entries(config.channels)
                  .sort(([idA, a], [idB, b]) => {
                    const favDiff =
                      Number(Boolean(b.is_favorite)) - Number(Boolean(a.is_favorite));
                    if (favDiff !== 0) return favDiff;
                    return idA.localeCompare(idB);
                  })
                  .map(([id, ch]) => (
                    <option key={id} value={id}>
                      {ch.is_favorite ? "[*] " : ""}
                      {id} ({ch.channel_name})
                    </option>
                  ))}
              </select>
            </div>
            <div>
              <div className="flex items-center justify-between mb-1">
                <label className="text-[11px] font-medium text-slate-400 block">
                  {t("editor.visualTemplate")}
                </label>
                <div className="flex items-center gap-1">
                  <button
                    type="button"
                    disabled={isJsonTemplate}
                    onClick={() => {
                      const cur = config.templates[draft.template_id];
                      if (!cur) return;
                      setTplRenameValue(cur.name);
                      setRenamingTpl(true);
                    }}
                    className={`px-1.5 py-0.5 rounded text-[10px] flex items-center gap-1 transition-colors ${
                      isJsonTemplate
                        ? "text-slate-600 cursor-not-allowed opacity-50"
                        : "text-slate-300 hover:text-accent-cyan hover:bg-surface-800"
                    }`}
                    title={
                      isJsonTemplate
                        ? t("editor.jsonTemplateDisabledTip")
                        : t("editor.renameTemplate")
                    }
                  >
                    <Pencil className="w-2.5 h-2.5" />
                    {t("editor.renameShort")}
                  </button>
                  <button
                    type="button"
                    disabled={isJsonTemplate}
                    onClick={() => setShowTplModal(true)}
                    className={`px-1.5 py-0.5 rounded text-[10px] border flex items-center gap-1 transition-colors ${
                      isJsonTemplate
                        ? "text-slate-600 bg-surface-900 border-surface-700 cursor-not-allowed opacity-50"
                        : "text-accent-cyan bg-accent-cyan/10 hover:bg-accent-cyan/20 border-accent-cyan/30"
                    }`}
                    title={
                      isJsonTemplate
                        ? t("editor.jsonTemplateDisabledTip")
                        : t("editor.editTemplate")
                    }
                  >
                    <SlidersHorizontal className="w-2.5 h-2.5" />
                    {t("editor.editShort")}
                  </button>
                </div>
              </div>
              {renamingTpl && !isJsonTemplate ? (
                <div className="flex items-center gap-1">
                  <input
                    autoFocus
                    className="studio-input text-xs flex-1"
                    value={tplRenameValue}
                    onChange={(e) => setTplRenameValue(e.target.value)}
                    onKeyDown={async (e) => {
                      if (e.key === "Escape") {
                        setRenamingTpl(false);
                      } else if (e.key === "Enter") {
                        const trimmed = tplRenameValue.trim();
                        const cur = config.templates[draft.template_id];
                        if (!trimmed || !cur) return;
                        setSavingTpl(true);
                        try {
                          await onSaveConfig({
                            ...config,
                            templates: {
                              ...config.templates,
                              [cur.id]: { ...cur, name: trimmed },
                            },
                          });
                          setRenamingTpl(false);
                          onNotify(`${t("editor.templateRenamed")}: ${trimmed}`);
                        } catch (err) {
                          onNotify(String(err), true);
                        } finally {
                          setSavingTpl(false);
                        }
                      }
                    }}
                    placeholder={t("templates.templateName")}
                  />
                  <button
                    type="button"
                    disabled={savingTpl}
                    onClick={async () => {
                      const trimmed = tplRenameValue.trim();
                      const cur = config.templates[draft.template_id];
                      if (!trimmed || !cur) return;
                      setSavingTpl(true);
                      try {
                        await onSaveConfig({
                          ...config,
                          templates: {
                            ...config.templates,
                            [cur.id]: { ...cur, name: trimmed },
                          },
                        });
                        setRenamingTpl(false);
                        onNotify(`${t("editor.templateRenamed")}: ${trimmed}`);
                      } catch (err) {
                        onNotify(String(err), true);
                      } finally {
                        setSavingTpl(false);
                      }
                    }}
                    className="studio-btn-cyan px-2 py-1.5"
                    title={t("settings.saveChanges")}
                  >
                    <Check className="w-3.5 h-3.5" />
                  </button>
                  <button
                    type="button"
                    onClick={() => setRenamingTpl(false)}
                    className="studio-btn-ghost px-2 py-1.5"
                    title={t("tracker.cancel")}
                  >
                    <X className="w-3.5 h-3.5" />
                  </button>
                </div>
              ) : (
                <select
                  className="studio-select"
                  value={draft.template_id}
                  onChange={(e) => {
                    const nextId = e.target.value;
                    if (nextId === JSON_TEMPLATE_ID) {
                      setDraft((d) => ({
                        ...d,
                        template_id: JSON_TEMPLATE_ID,
                        template_override: null,
                        legacy_font: jsonOrigin?.legacy_font ?? d.legacy_font,
                        legacy_text_color:
                          jsonOrigin?.legacy_text_color ?? d.legacy_text_color,
                        legacy_bg_color:
                          jsonOrigin?.legacy_bg_color ?? d.legacy_bg_color,
                      }));
                    } else {
                      setDraft((d) => ({
                        ...d,
                        template_id: nextId,
                        template_override: null,
                        legacy_font: null,
                        legacy_text_color: null,
                        legacy_bg_color: null,
                      }));
                    }
                  }}
                >
                  {(isJsonTemplate || Boolean(draft.source_json_path)) && (
                    <option value={JSON_TEMPLATE_ID}>
                      {t("editor.templateFromJson")}
                    </option>
                  )}
                  {Object.values(config.templates).map((tpl) => (
                    <option key={tpl.id} value={tpl.id}>
                      {tpl.name} ({tpl.id})
                    </option>
                  ))}
                </select>
              )}
            </div>
          </div>

          <div>
            <label className="text-[11px] font-medium text-slate-400 mb-1 block">
              {t("editor.sourceVideo")}
            </label>
            <div className="flex gap-2">
              <input
                className="studio-input flex-1"
                value={draft.source_video}
                onChange={(e) =>
                  setDraft((d) => ({ ...d, source_video: e.target.value }))
                }
                placeholder={t("editor.sourcePlaceholder")}
              />
              <button
                type="button"
                onClick={() => pickVideoFile("source")}
                className="studio-btn-ghost shrink-0"
              >
                <FolderOpen className="w-3.5 h-3.5" />
                {t("editor.browse")}
              </button>
            </div>
            {dupStatus?.is_duplicate && (
              <div className="mt-1.5 px-2.5 py-1.5 rounded-lg bg-amber-500/15 border border-amber-500/40 text-amber-200 text-[11px] flex items-center gap-2">
                <AlertTriangle className="w-3.5 h-3.5 text-amber-400 shrink-0" />
                <span className="font-semibold">{t("editor.dupWarnTitle")}</span>
                <span className="text-amber-300/90 truncate">
                  ({t("editor.dupWarnDetail")}: {dupStatus.matches[0]?.job_name} |{" "}
                  {dupStatus.matches[0]?.rendered_at.slice(0, 10)})
                </span>
              </div>
            )}
            {!dupStatus?.is_duplicate &&
              dupStatus &&
              dupStatus.other_channel_matches.length > 0 && (
                <div className="mt-1.5 px-2.5 py-1 rounded-lg bg-sky-500/10 border border-sky-500/30 text-sky-300 text-[11px] flex items-center gap-1.5">
                  <ShieldCheck className="w-3.5 h-3.5 shrink-0" />
                  <span>
                    {t("editor.dupOtherChannel")}:{" "}
                    {dupStatus.other_channel_matches.map((m) => m.channel_id).join(", ")}
                  </span>
                </div>
              )}
          </div>

          <div className={`grid grid-cols-2 ${isPro ? "md:grid-cols-5" : "md:grid-cols-4"} gap-3 pt-1`}>
            <div>
              <label className="text-[11px] font-medium text-slate-400 mb-1 block">
                {t("editor.cropRatio")}
              </label>
              <select
                className="studio-select"
                value={draft.crop_ratio || effectiveTemplate.video_box.crop_ratio}
                onChange={(e) =>
                  setDraft((d) => ({ ...d, crop_ratio: e.target.value }))
                }
              >
                <option value="16:9">{t("editor.crop169")}</option>
                <option value="4:3">{t("editor.crop43")}</option>
                <option value="1:1">{t("editor.crop11")}</option>
                <option value="3:4">{t("editor.crop34")}</option>
                <option value="9:16">{t("editor.crop916")}</option>
                <option value="original">{t("editor.cropOriginal")}</option>
              </select>
            </div>

            <div>
              <label className="text-[11px] font-medium text-slate-400 mb-1 block">
                {t("editor.speed")} ({draft.speed_factor.toFixed(2)}x)
              </label>
              <select
                className="studio-select"
                value={String(draft.speed_factor)}
                onChange={(e) =>
                  setDraft((d) => ({
                    ...d,
                    speed_factor: parseFloat(e.target.value) || 1.0,
                  }))
                }
              >
                {![0.75, 0.85, 0.9, 1.0, 1.05, 1.1, 1.15, 1.2, 1.25, 1.3, 1.4, 1.5, 1.75, 2.0].some(
                  (s) => Math.abs(s - draft.speed_factor) < 0.001
                ) && (
                  <option value={String(draft.speed_factor)}>
                    {draft.speed_factor}x
                  </option>
                )}
                {[0.75, 0.85, 0.9, 1.0, 1.05, 1.1, 1.15, 1.2, 1.25, 1.3, 1.4, 1.5, 1.75, 2.0].map(
                  (spd) => (
                    <option key={spd} value={String(spd)}>
                      {spd === 1.0
                        ? `1.0x (${t("settings.speedNormal")})`
                        : `${spd}x`}
                    </option>
                  )
                )}
              </select>
            </div>

            <div>
              <label className="text-[11px] font-medium text-slate-400 mb-1 block">
                {t("editor.bgCode")}
              </label>
              <input
                className="studio-input"
                value={draft.bg_code || ""}
                onChange={(e) => handleCheckBgCode(e.target.value)}
                placeholder={t("editor.bgCodePlaceholder")}
              />
              {bgResolved && (
                <div className="text-[10px] text-emerald-400 truncate mt-0.5">
                  {t("editor.found")}: {bgResolved}
                </div>
              )}
            </div>

            <div>
              <label className="text-[11px] font-medium text-slate-400 mb-1 block">
                {t("editor.hookVideo")}
              </label>
              <div className="flex gap-1">
                <input
                  className="studio-input"
                  value={draft.hook_video || ""}
                  onChange={(e) =>
                    setDraft((d) => ({
                      ...d,
                      hook_video: e.target.value || null,
                    }))
                  }
                  placeholder={t("editor.optional")}
                />
                <button
                  type="button"
                  onClick={() => pickVideoFile("hook")}
                  className="studio-btn-ghost px-2"
                >
                  <FolderOpen className="w-3.5 h-3.5" />
                </button>
              </div>
            </div>

            {isPro && (
              <div>
                <label className="text-[11px] font-medium text-slate-400 mb-1 block">
                  {t("editor.outroVideo")}
                </label>
                <div className="flex gap-1">
                  <input
                    className="studio-input"
                    value={draft.outro_video || ""}
                    onChange={(e) =>
                      setDraft((d) => ({
                        ...d,
                        outro_video: e.target.value || null,
                      }))
                    }
                    placeholder={t("editor.optional")}
                  />
                  <button
                    type="button"
                    onClick={() => pickVideoFile("outro")}
                    className="studio-btn-ghost px-2"
                  >
                    <FolderOpen className="w-3.5 h-3.5" />
                  </button>
                </div>
              </div>
            )}
          </div>

          {/* Quick Optional Protection & Retention Toggles (Pro mode only) */}
          {isPro && (
            <div className="flex flex-wrap items-center gap-3 px-2.5 py-1.5 rounded-lg bg-surface-900/70 border border-surface-700/60 text-[11px]">
              <span className="text-slate-400 font-medium">
                {t("editor.quickRetentionStrip")}
              </span>
              <label className="flex items-center gap-1.5 text-emerald-300 cursor-pointer">
                <input
                  type="checkbox"
                  checked={Boolean(effectiveTemplate.video_box.uniqueify_enabled)}
                  onChange={(e) =>
                    patchQuickTemplate((tpl) => {
                      tpl.video_box.uniqueify_enabled = e.target.checked;
                    })
                  }
                  className="accent-emerald-500"
                />
                {t("editor.quickUniqueify")}
              </label>
              <label className="flex items-center gap-1.5 text-rose-300 cursor-pointer">
                <input
                  type="checkbox"
                  checked={Boolean(effectiveTemplate.retention?.progress_bar_enabled)}
                  onChange={(e) =>
                    patchQuickTemplate((tpl) => {
                      tpl.retention.progress_bar_enabled = e.target.checked;
                    })
                  }
                  className="accent-accent"
                />
                {t("editor.quickProgressBar")}
              </label>
              <label className="flex items-center gap-1.5 text-accent-cyan cursor-pointer">
                <input
                  type="checkbox"
                  checked={Boolean(effectiveTemplate.retention?.split_screen_enabled)}
                  onChange={(e) =>
                    patchQuickTemplate((tpl) => {
                      tpl.retention.split_screen_enabled = e.target.checked;
                    })
                  }
                  className="accent-accent-cyan"
                />
                {t("editor.quickSplitScreen")}
              </label>
            </div>
          )}

          <div className="flex flex-wrap items-center gap-4 pt-1 border-t border-surface-700/70">
            <label className="flex items-center gap-2 text-xs text-slate-200 cursor-pointer">
              <input
                type="checkbox"
                checked={draft.auto_sub}
                onChange={(e) =>
                  setDraft((d) => ({ ...d, auto_sub: e.target.checked }))
                }
                className="rounded accent-accent"
              />
              {t("editor.autoSub")}
            </label>

            <label className="flex items-center gap-2 text-xs text-slate-200 cursor-pointer">
              <input
                type="checkbox"
                checked={draft.concat_cuts}
                onChange={(e) =>
                  setDraft((d) => ({ ...d, concat_cuts: e.target.checked }))
                }
                className="rounded accent-accent"
              />
              {t("editor.concatCuts")}
            </label>

            {draft.source_format === "v1" && Object.keys(config.v1_presets).length > 0 && (
              <div className="flex items-center gap-1.5 ml-auto">
                <span className="text-[11px] text-slate-400">{t("editor.v1Preset")}</span>
                {Object.entries(config.v1_presets).map(([id]) => (
                  <button
                    key={id}
                    type="button"
                    onClick={() => applyV1Preset(id)}
                    className="px-2 py-0.5 rounded bg-surface-800 hover:bg-surface-700 border border-surface-600 text-[11px]"
                  >
                    {id}
                  </button>
                ))}
              </div>
            )}
          </div>

          {isJsonTemplate && (
            <div className="rounded-lg p-2.5 bg-amber-950/30 border border-amber-500/40 space-y-2">
              <div className="flex flex-wrap items-center justify-between gap-2 text-[11px] text-amber-200">
                <span>{t("editor.jsonTemplateLockedHint")}</span>
                <button
                  type="button"
                  onClick={() => {
                    const fallbackId =
                      draft.source_format === "v2" && config.templates["tem2"]
                        ? "tem2"
                        : Object.keys(config.templates)[0] || "v1_classic";
                    setDraft((d) => ({
                      ...d,
                      template_id: fallbackId,
                      template_override: null,
                      legacy_font: null,
                      legacy_text_color: null,
                      legacy_bg_color: null,
                    }));
                  }}
                  className="studio-btn-cyan text-[11px] py-1 px-2.5 shrink-0"
                >
                  {t("editor.switchToSavedTemplateBtn")}
                </button>
              </div>
              <div className="grid grid-cols-3 gap-2 text-[10px] font-mono text-slate-300 opacity-80">
                <div className="px-2 py-1 rounded bg-surface-900 border border-surface-700 truncate">
                  {t("editor.legacyFont")}: #{draft.legacy_font || "1"} (
                  {config.legacy_style_map.fonts[draft.legacy_font || "1"] || "-"})
                </div>
                <div className="px-2 py-1 rounded bg-surface-900 border border-surface-700 truncate">
                  {t("editor.legacyTextColor")}: #{draft.legacy_text_color || "1"} (
                  {config.legacy_style_map.text_colors[
                    draft.legacy_text_color || "1"
                  ] || "-"}
                  )
                </div>
                <div className="px-2 py-1 rounded bg-surface-900 border border-surface-700 truncate">
                  {t("editor.legacyBgColor")}: #{draft.legacy_bg_color || "1"} (
                  {config.legacy_style_map.bg_colors[draft.legacy_bg_color || "1"] ||
                    "-"}
                  )
                </div>
              </div>
            </div>
          )}
        </div>

        {/* Headlines + Direct Inline Banner Style Editor */}
        <div className="studio-card space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-300">
              {t("editor.headlinesSection")}
            </h3>
            {isPro && (
              <div className="flex items-center gap-2">
                <select
                  className="studio-select w-36 py-1 text-xs"
                  value={rewriteLang}
                  onChange={(e) => setRewriteLang(e.target.value)}
                >
                  <option value="Vietnamese">{t("editor.langVi")}</option>
                  <option value="English">{t("editor.langEn")}</option>
                  <option value="Spanish">{t("editor.langEs")}</option>
                  <option value="French">{t("editor.langFr")}</option>
                </select>
                <button
                  type="button"
                  onClick={handleAiRewrite}
                  disabled={rewriting}
                  className="studio-btn-cyan"
                >
                  <Sparkles className="w-3.5 h-3.5" />
                  {rewriting ? t("editor.aiRewriting") : t("editor.aiRewrite")}
                </button>
              </div>
            )}
          </div>

          <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
            <div>
              <label className="text-[11px] font-medium text-slate-400 mb-1 block">
                {t("editor.topBannerLabel")}
              </label>
              <input
                className="studio-input"
                value={draft.title_top}
                onChange={(e) =>
                  setDraft((d) => ({ ...d, title_top: e.target.value }))
                }
                placeholder={t("editor.topBannerPlaceholder")}
              />
            </div>
            <div>
              <label className="text-[11px] font-medium text-slate-400 mb-1 block">
                {t("editor.bottomBannerLabel")}
              </label>
              <input
                className="studio-input"
                value={draft.title_bottom}
                onChange={(e) =>
                  setDraft((d) => ({ ...d, title_bottom: e.target.value }))
                }
                placeholder={t("editor.bottomBannerPlaceholder")}
              />
            </div>
          </div>

          {/* Direct Inline Style Controls for Top & Bottom Banners (Locked when Template from JSON) */}
          <div
            className={`rounded-xl bg-surface-900/90 border border-surface-700/80 p-3 space-y-3 ${
              isJsonTemplate ? "opacity-50 pointer-events-none select-none" : ""
            }`}
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-1.5">
                <Palette className="w-3.5 h-3.5 text-accent-cyan" />
                <span className="text-[11px] font-semibold text-slate-300">
                  {t("editor.inlineStyleTitle")}
                </span>
                <div className="flex rounded-lg overflow-hidden border border-surface-700 ml-1">
                  <button
                    type="button"
                    onClick={() => setStyleTarget("top_text")}
                    className={`px-2.5 py-0.5 text-[11px] font-medium transition-colors ${
                      styleTarget === "top_text"
                        ? "bg-accent text-white"
                        : "bg-surface-850 text-slate-400 hover:text-white"
                    }`}
                  >
                    {t("templates.tabTop")}
                  </button>
                  <button
                    type="button"
                    onClick={() => setStyleTarget("bottom_text")}
                    className={`px-2.5 py-0.5 text-[11px] font-medium transition-colors ${
                      styleTarget === "bottom_text"
                        ? "bg-accent text-white"
                        : "bg-surface-850 text-slate-400 hover:text-white"
                    }`}
                  >
                    {t("templates.tabBottom")}
                  </button>
                </div>
              </div>

              {draft.template_override && (
                <button
                  type="button"
                  onClick={() =>
                    setDraft((d) => ({ ...d, template_override: null }))
                  }
                  className="inline-flex items-center gap-1 text-[11px] text-amber-400 hover:underline"
                >
                  <RotateCcw className="w-3 h-3" />
                  {t("editor.resetStyleDefault")}
                </button>
              )}
            </div>

            <div className="grid grid-cols-2 md:grid-cols-4 gap-2.5">
              <div>
                <label className="text-[10px] text-slate-400 block mb-1">
                  {t("templates.textColor")}
                </label>
                <div className="flex items-center gap-1.5">
                  <input
                    type="color"
                    value={activeStyleLayer.text_color}
                    onChange={(e) =>
                      patchInlineTextStyle(styleTarget, {
                        text_color: e.target.value,
                      })
                    }
                    className="w-7 h-7 rounded bg-transparent cursor-pointer shrink-0"
                  />
                  <input
                    className="studio-input text-xs font-mono px-2 py-1"
                    value={activeStyleLayer.text_color}
                    onChange={(e) =>
                      patchInlineTextStyle(styleTarget, {
                        text_color: e.target.value,
                      })
                    }
                  />
                </div>
              </div>

              <div>
                <label className="text-[10px] text-slate-400 block mb-1">
                  {t("templates.boxColor")}
                </label>
                <div className="flex items-center gap-1.5">
                  <input
                    type="color"
                    value={activeStyleLayer.box_color}
                    onChange={(e) =>
                      patchInlineTextStyle(styleTarget, {
                        box_color: e.target.value,
                        box_enabled: true,
                      })
                    }
                    className="w-7 h-7 rounded bg-transparent cursor-pointer shrink-0"
                  />
                  <input
                    className="studio-input text-xs font-mono px-2 py-1"
                    value={activeStyleLayer.box_color}
                    onChange={(e) =>
                      patchInlineTextStyle(styleTarget, {
                        box_color: e.target.value,
                        box_enabled: true,
                      })
                    }
                  />
                </div>
              </div>

              <div>
                <label className="text-[10px] text-slate-400 block mb-1">
                  {t("templates.fontSize")} ({activeStyleLayer.font_size}px)
                </label>
                <input
                  type="range"
                  min={20}
                  max={100}
                  value={activeStyleLayer.font_size}
                  onChange={(e) =>
                    patchInlineTextStyle(styleTarget, {
                      font_size: parseFloat(e.target.value),
                    })
                  }
                  className="w-full accent-accent mt-1.5"
                />
              </div>

              <div>
                <label className="text-[10px] text-slate-400 block mb-1">
                  {t("templates.boxOpacity")} (
                  {Math.round(activeStyleLayer.box_opacity * 100)}%)
                </label>
                <input
                  type="range"
                  min={0}
                  max={1}
                  step={0.02}
                  value={activeStyleLayer.box_opacity}
                  onChange={(e) =>
                    patchInlineTextStyle(styleTarget, {
                      box_opacity: parseFloat(e.target.value),
                      box_enabled: parseFloat(e.target.value) > 0,
                    })
                  }
                  className="w-full accent-accent-cyan mt-1.5"
                />
              </div>
            </div>

            <div className="grid grid-cols-2 md:grid-cols-4 gap-2.5 items-center pt-1 border-t border-surface-800">
              <div>
                <label className="text-[10px] text-slate-400 block mb-1">
                  {t("templates.fontFile")}
                </label>
                <select
                  className="studio-select text-xs py-1"
                  value={activeStyleLayer.font_path}
                  onChange={(e) =>
                    patchInlineTextStyle(styleTarget, {
                      font_path: e.target.value,
                    })
                  }
                >
                  <option value={activeStyleLayer.font_path}>
                    {activeStyleLayer.font_path}
                  </option>
                  {fonts.map((f) => (
                    <option key={f.path} value={f.filename}>
                      {f.name}
                    </option>
                  ))}
                </select>
              </div>

              <div>
                <label className="text-[10px] text-slate-400 block mb-1">
                  {t("templates.boxRadius")} ({activeStyleLayer.box_radius}px)
                </label>
                <input
                  type="range"
                  min={0}
                  max={50}
                  value={activeStyleLayer.box_radius}
                  onChange={(e) =>
                    patchInlineTextStyle(styleTarget, {
                      box_radius: parseInt(e.target.value, 10),
                    })
                  }
                  className="w-full accent-accent"
                />
              </div>

              <div className="flex flex-wrap items-center gap-3 col-span-2 pt-3">
                <label className="flex items-center gap-1.5 text-[11px] text-slate-300 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={activeStyleLayer.box_enabled}
                    onChange={(e) =>
                      patchInlineTextStyle(styleTarget, {
                        box_enabled: e.target.checked,
                      })
                    }
                    className="accent-accent"
                  />
                  {t("templates.pillBox")}
                </label>
                <label className="flex items-center gap-1.5 text-[11px] text-slate-300 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={activeStyleLayer.uppercase}
                    onChange={(e) =>
                      patchInlineTextStyle(styleTarget, {
                        uppercase: e.target.checked,
                      })
                    }
                    className="accent-accent"
                  />
                  {t("templates.uppercase")}
                </label>
                <label className="flex items-center gap-1.5 text-[11px] text-slate-300 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={activeStyleLayer.shadow_enabled}
                    onChange={(e) =>
                      patchInlineTextStyle(styleTarget, {
                        shadow_enabled: e.target.checked,
                      })
                    }
                    className="accent-accent"
                  />
                  {t("templates.dropShadow")}
                </label>
              </div>
            </div>
          </div>
        </div>

        {/* Cut Segments Table */}
        <div className="studio-card space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <FileJson className="w-4 h-4 text-accent-cyan" />
              <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-300">
                {t("editor.segmentsTitle")} ({draft.cuts.length})
              </h3>
              {config.monetization?.crp_guard_enabled && draft.concat_cuts && (
                <span
                  className={`inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[10px] font-mono border ${
                    totalRealDuration >= 60
                      ? "bg-emerald-500/15 text-emerald-300 border-emerald-500/40"
                      : "bg-amber-500/15 text-amber-300 border-amber-500/40"
                  }`}
                >
                  {totalRealDuration >= 60 ? (
                    <CheckCircle2 className="w-3 h-3" />
                  ) : (
                    <AlertTriangle className="w-3 h-3" />
                  )}
                  {t("editor.totalDurationLabel")}: {totalRealDuration.toFixed(1)}s (
                  {totalRealDuration >= 60 ? t("editor.crpOk") : t("editor.crpShort")})
                </span>
              )}
            </div>
            <button type="button" onClick={addCut} className="studio-btn-ghost">
              <Plus className="w-3.5 h-3.5" />
              {t("editor.addSegment")}
            </button>
          </div>

          <div className="space-y-2">
            {draft.cuts.map((cut, idx) => {
              const realSec = calcCutRealSec(cut);
              const crpPass = realSec >= 60.0;
              const crpIdeal = realSec >= crpMinSec;
              return (
              <div
                key={idx}
                onClick={() => setActiveCutIdx(idx)}
                className={`grid ${
                  isPro
                    ? "grid-cols-[26px_78px_78px_72px_1fr_48px_56px_30px]"
                    : "grid-cols-[26px_80px_80px_1fr_48px_56px_30px]"
                } items-center gap-1.5 p-2 rounded-lg border transition-colors ${
                  activeCutIdx === idx
                    ? "bg-surface-800 border-accent-cyan/50"
                    : "bg-surface-900/70 border-surface-700/70 hover:border-surface-600"
                }`}
              >
                <span className="text-xs font-mono text-slate-400 text-center">
                  #{idx + 1}
                </span>
                <input
                  className="studio-input text-xs font-mono px-2 py-1"
                  defaultValue={formatSeconds(cut.start_sec)}
                  key={`s-${idx}-${cut.start_sec}`}
                  onBlur={(e) =>
                    updateCut(idx, { start_sec: parseTimeInput(e.target.value) })
                  }
                  placeholder="00:00"
                />
                <input
                  className="studio-input text-xs font-mono px-2 py-1"
                  defaultValue={formatSeconds(cut.end_sec)}
                  key={`e-${idx}-${cut.end_sec}`}
                  onBlur={(e) =>
                    updateCut(idx, { end_sec: parseTimeInput(e.target.value) })
                  }
                  placeholder="01:00"
                />
                {isPro && (
                  <span
                    title={`${realSec.toFixed(1)}s`}
                    className={`px-1.5 py-1 rounded text-[10px] font-mono text-center border ${
                      !config.monetization?.crp_guard_enabled
                        ? "bg-surface-900 text-slate-400 border-surface-700"
                        : crpIdeal
                        ? "bg-emerald-500/15 text-emerald-300 border-emerald-500/40"
                        : crpPass
                        ? "bg-sky-500/15 text-sky-300 border-sky-500/40"
                        : "bg-amber-500/15 text-amber-300 border-amber-500/40"
                    }`}
                  >
                    {realSec.toFixed(0)}s {crpPass ? "CRP" : "<60s"}
                  </span>
                )}
                <input
                  className="studio-input text-xs px-2 py-1"
                  value={cut.title_bottom}
                  onChange={(e) =>
                    updateCut(idx, { title_bottom: e.target.value })
                  }
                  placeholder={t("editor.partBottomPlaceholder")}
                />
                <label className="flex items-center justify-center gap-1 text-[11px] text-slate-300 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={cut.flip}
                    onChange={(e) => updateCut(idx, { flip: e.target.checked })}
                    className="accent-accent"
                  />
                  {t("editor.flip")}
                </label>
                <input
                  type="number"
                  step="0.1"
                  min="0.5"
                  max="3.0"
                  className="studio-input text-xs px-1.5 py-1 text-center"
                  value={cut.speed_override ?? ""}
                  onChange={(e) =>
                    updateCut(idx, {
                      speed_override: e.target.value
                        ? parseFloat(e.target.value)
                        : null,
                    })
                  }
                  placeholder={`${draft.speed_factor}x`}
                />
                <button
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation();
                    removeCut(idx);
                  }}
                  className="p-1.5 rounded text-slate-400 hover:text-rose-400 hover:bg-rose-500/10"
                  title={t("editor.removeSegment")}
                >
                  <Trash2 className="w-3.5 h-3.5" />
                </button>
              </div>
              );
            })}
          </div>
        </div>
      </div>

      {/* Right: Wider Live 9:16 Interactive Preview */}
      <div className="studio-card flex flex-col items-center justify-start overflow-y-auto px-3.5">
        <PreviewCanvas
          template={effectiveTemplate}
          titleTop={draft.title_top}
          titleBottom={previewBottomText}
          showSubtitles={
            draft.auto_sub && effectiveTemplate.subtitle_style.enabled !== false
          }
          onChangeTemplate={
            isJsonTemplate
              ? undefined
              : (updated) =>
                  setDraft((d) => ({ ...d, template_override: updated }))
          }
        />
        {!isJsonTemplate && draft.template_override && (
          <div className="mt-2 flex flex-wrap items-center justify-center gap-2">
            <button
              type="button"
              disabled={savingTpl}
              onClick={async () => {
                const targetId = draft.template_id;
                const base = config.templates[targetId];
                if (!base || !draft.template_override) return;
                setSavingTpl(true);
                try {
                  const merged: VideoTemplate = {
                    ...structuredClone(draft.template_override),
                    id: base.id,
                    name: base.name,
                  };
                  await onSaveConfig({
                    ...config,
                    templates: {
                      ...config.templates,
                      [base.id]: merged,
                    },
                  });
                  setDraft((d) => ({ ...d, template_override: null }));
                  onNotify(`${t("editor.savedIntoTemplate")}: ${base.name}`);
                } catch (err) {
                  onNotify(String(err), true);
                } finally {
                  setSavingTpl(false);
                }
              }}
              className="studio-btn-cyan text-[11px] py-1 px-2.5"
            >
              <Save className="w-3 h-3" />
              {t("editor.saveLayoutToTemplate")}
            </button>
            <button
              type="button"
              onClick={() => setDraft((d) => ({ ...d, template_override: null }))}
              className="text-[11px] text-amber-400 hover:underline"
            >
              {t("editor.resetDrag")}
            </button>
          </div>
        )}
      </div>

      {/* Full Visual Template Editor Modal (Rename, Edit, Duplicate, Create) */}
      {showTplModal && (
        <div className="fixed inset-0 z-50 bg-black/70 backdrop-blur-sm flex items-center justify-center p-4">
          <div className="w-full h-full max-w-[1400px] max-h-[92vh] rounded-2xl bg-surface-950 border border-surface-700 shadow-2xl flex flex-col overflow-hidden">
            <div className="flex items-center justify-between px-4 py-3 bg-surface-900 border-b border-surface-700 shrink-0">
              <div className="flex items-center gap-2">
                <Palette className="w-4 h-4 text-accent-cyan" />
                <span className="text-sm font-bold text-white">
                  {t("editor.templateModalTitle")}
                </span>
              </div>
              <button
                type="button"
                onClick={() => setShowTplModal(false)}
                className="studio-btn-ghost px-2.5 py-1"
              >
                <X className="w-4 h-4" />
                {t("editor.closeModal")}
              </button>
            </div>
            <div className="flex-1 p-4 overflow-hidden">
              <TemplateStudio
                config={config}
                fonts={fonts}
                initialTemplateId={draft.template_id}
                initialSampleTop={draft.title_top}
                initialSampleBottom={previewBottomText}
                onSelectTemplateId={(nextId) => {
                  setDraft((d) => ({
                    ...d,
                    template_id: nextId,
                    template_override: null,
                    legacy_font: null,
                    legacy_text_color: null,
                    legacy_bg_color: null,
                  }));
                }}
                onSaveConfig={onSaveConfig}
                onNotify={onNotify}
              />
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
