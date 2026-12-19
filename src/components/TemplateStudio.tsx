import React, { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import {
  Copy,
  Film,
  FolderOpen,
  Palette,
  Plus,
  Save,
  ShieldCheck,
  Sparkles,
  Trash2,
  Type,
  Volume2,
} from "lucide-react";
import { useI18n } from "../i18n";
import type {
  AppConfig,
  FontEntry,
  TextLayerConfig,
  VideoTemplate,
} from "../types";
import { PreviewCanvas } from "./PreviewCanvas";

interface TemplateStudioProps {
  config: AppConfig;
  fonts: FontEntry[];
  initialTemplateId?: string;
  initialSampleTop?: string;
  initialSampleBottom?: string;
  onSelectTemplateId?: (id: string) => void;
  onSaveConfig: (next: AppConfig) => Promise<void>;
  onNotify: (msg: string, isError?: boolean) => void;
}

const ToggleSwitch: React.FC<{
  checked: boolean;
  onChange: (next: boolean) => void;
  disabled?: boolean;
}> = ({ checked, onChange, disabled }) => (
  <button
    type="button"
    role="switch"
    aria-checked={checked}
    disabled={disabled}
    onClick={() => onChange(!checked)}
    className={`relative inline-flex h-5 w-9 shrink-0 items-center rounded-full border transition-colors ${
      checked
        ? "bg-accent border-accent"
        : "bg-surface-800 border-surface-600"
    } ${disabled ? "opacity-50 cursor-not-allowed" : "cursor-pointer"}`}
  >
    <span
      className={`inline-block h-3.5 w-3.5 rounded-full bg-white shadow transition-transform ${
        checked ? "translate-x-4" : "translate-x-0.5"
      }`}
    />
  </button>
);

function mirrorBottomFromTop(tpl: VideoTemplate): VideoTemplate {
  if (!tpl.bottom_same_as_top) return tpl;
  const next = structuredClone(tpl);
  const { enabled, text, x_pct, y_pct } = next.bottom_text;
  next.bottom_text = {
    ...structuredClone(next.top_text),
    enabled,
    text,
    x_pct,
    y_pct,
  };
  return next;
}

type InspectorTab =
  | "bg"
  | "video"
  | "top"
  | "bottom"
  | "watermark"
  | "sub"
  | "retention"
  | "legacy";

export const TemplateStudio: React.FC<TemplateStudioProps> = ({
  config,
  fonts,
  initialTemplateId,
  initialSampleTop,
  initialSampleBottom,
  onSelectTemplateId,
  onSaveConfig,
  onNotify,
}) => {
  const { t } = useI18n();
  const templateKeys = Object.keys(config.templates);
  const [selectedId, setSelectedId] = useState<string>(
    (initialTemplateId && config.templates[initialTemplateId]
      ? initialTemplateId
      : templateKeys[0]) || "v1_classic"
  );
  const [tab, setTab] = useState<InspectorTab>("video");
  const [sampleTop, setSampleTop] = useState(initialSampleTop || "");
  const [sampleBottom, setSampleBottom] = useState(initialSampleBottom || "");
  const [draftConfig, setDraftConfig] = useState<AppConfig>(config);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    setDraftConfig(config);
  }, [config]);

  useEffect(() => {
    if (initialTemplateId && config.templates[initialTemplateId]) {
      setSelectedId(initialTemplateId);
    }
  }, [initialTemplateId, config.templates]);

  const tpl: VideoTemplate =
    draftConfig.templates[selectedId] || Object.values(draftConfig.templates)[0];

  const updateTemplate = (nextTpl: VideoTemplate) => {
    setDraftConfig((prev) => ({
      ...prev,
      templates: {
        ...prev.templates,
        [nextTpl.id]: nextTpl,
      },
    }));
  };

  const createNewTemplate = (duplicateCurrent: boolean) => {
    const newId = `custom_${Date.now().toString().slice(-5)}`;
    const base: VideoTemplate = duplicateCurrent
      ? structuredClone(tpl)
      : structuredClone(draftConfig.templates["v1_classic"] || tpl);
    base.id = newId;
    base.name = duplicateCurrent ? `${tpl.name} Copy` : "Custom Template";
    setDraftConfig((prev) => ({
      ...prev,
      templates: {
        ...prev.templates,
        [newId]: base,
      },
    }));
    setSelectedId(newId);
  };

  const deleteTemplate = (id: string) => {
    if (["v1_classic", "tem1", "tem2", "viral_blur"].includes(id)) {
      onNotify(t("templates.builtinProtected"), true);
      return;
    }
    const nextMap = { ...draftConfig.templates };
    delete nextMap[id];
    setDraftConfig((prev) => ({ ...prev, templates: nextMap }));
    setSelectedId(Object.keys(nextMap)[0] || "v1_classic");
  };

  const handleSaveAll = async () => {
    setSaving(true);
    try {
      await onSaveConfig(draftConfig);
      onSelectTemplateId?.(selectedId);
      onNotify(t("templates.savedMsg"));
    } catch (err) {
      onNotify(`${t("templates.saveFailed")}: ${String(err)}`, true);
    } finally {
      setSaving(false);
    }
  };

  const pickFile = async (
    target: "bg_asset" | "bgm" | "split_file" | "split_dir" | "outro",
    extensions: string[]
  ) => {
    const picked = await open({
      directory: target === "split_dir",
      multiple: false,
      filters: target === "split_dir" ? undefined : [{ name: "Media", extensions }],
    });
    if (typeof picked !== "string") return;
    const next = structuredClone(tpl);
    if (target === "bg_asset") {
      next.background.asset_path = picked;
    } else if (target === "bgm") {
      next.audio.bgm_path = picked;
    } else if (target === "split_file" || target === "split_dir") {
      next.retention.split_screen_video_path = picked;
      next.retention.split_screen_enabled = true;
    } else if (target === "outro") {
      next.retention.outro_video_path = picked;
      next.retention.outro_enabled = true;
    }
    updateTemplate(next);
  };

  const renderTextLayerControls = (
    layerKey: "top_text" | "bottom_text" | "watermark"
  ) => {
    const isBottom = layerKey === "bottom_text";
    const isMirroredFromTop = isBottom && Boolean(tpl.bottom_same_as_top);
    const layer: TextLayerConfig = isMirroredFromTop
      ? {
          ...tpl.top_text,
          enabled: tpl.bottom_text.enabled,
          text: tpl.bottom_text.text,
          x_pct: tpl.bottom_text.x_pct,
          y_pct: tpl.bottom_text.y_pct,
        }
      : tpl[layerKey];

    const patchLayer = (patch: Partial<TextLayerConfig>) => {
      const next = structuredClone(tpl);
      next[layerKey] = { ...next[layerKey], ...patch };
      updateTemplate(
        layerKey === "top_text" && next.bottom_same_as_top
          ? mirrorBottomFromTop(next)
          : next
      );
    };

    const fitTextOn = Boolean(layer.box_fit_text);
    const boxBorderWidth = layer.box_border_width ?? 0;
    const boxBorderColor = layer.box_border_color || "#FFFFFF";

    return (
      <div className="space-y-3">
        {/* Bottom Banner: "Same as Top Banner" Switch Button */}
        {isBottom && (
          <div className="flex items-center justify-between gap-3 px-3 py-2.5 rounded-xl bg-surface-900 border border-accent-cyan/40">
            <div>
              <div className="text-xs font-semibold text-white">
                {t("templates.sameAsTopBanner")}
              </div>
              <div className="text-[11px] text-slate-400">
                {t("templates.sameAsTopBannerHint")}
              </div>
            </div>
            <ToggleSwitch
              checked={Boolean(tpl.bottom_same_as_top)}
              onChange={(checked) => {
                const next = structuredClone(tpl);
                next.bottom_same_as_top = checked;
                updateTemplate(checked ? mirrorBottomFromTop(next) : next);
              }}
            />
          </div>
        )}

        {/* Always-active layer enable & position controls */}
        <div className="flex flex-wrap items-center justify-between gap-2">
          <label className="flex items-center gap-2 text-xs font-medium text-slate-200 cursor-pointer">
            <input
              type="checkbox"
              checked={layer.enabled}
              onChange={(e) => patchLayer({ enabled: e.target.checked })}
              className="accent-accent"
            />
            {t("templates.enableLayer")}
          </label>
          <div
            className={`flex flex-wrap items-center gap-3 ${
              isMirroredFromTop ? "opacity-45 pointer-events-none select-none" : ""
            }`}
          >
            <label className="flex items-center gap-2 text-xs text-slate-300 cursor-pointer">
              <input
                type="checkbox"
                checked={layer.uppercase}
                disabled={isMirroredFromTop}
                onChange={(e) => patchLayer({ uppercase: e.target.checked })}
                className="accent-accent"
              />
              {t("templates.uppercase")}
            </label>
            <label className="flex items-center gap-2 text-xs text-slate-300 cursor-pointer">
              <input
                type="checkbox"
                checked={layer.shadow_enabled}
                disabled={isMirroredFromTop}
                onChange={(e) => patchLayer({ shadow_enabled: e.target.checked })}
                className="accent-accent"
              />
              {t("templates.dropShadow")}
            </label>
            <label className="flex items-center gap-2 text-xs text-slate-300 cursor-pointer">
              <input
                type="checkbox"
                checked={layer.box_enabled}
                disabled={isMirroredFromTop}
                onChange={(e) => patchLayer({ box_enabled: e.target.checked })}
                className="accent-accent"
              />
              {t("templates.pillBox")}
            </label>
          </div>
        </div>

        {/* Position X / Y (always editable even when bottom mirrors top style) */}
        <div className="grid grid-cols-3 gap-3">
          <div>
            <label className="text-[11px] text-slate-400 block mb-1">
              {t("templates.posX")} ({layer.x_pct}%)
            </label>
            <input
              type="range"
              min={5}
              max={95}
              step={0.5}
              value={layer.x_pct}
              onChange={(e) => patchLayer({ x_pct: parseFloat(e.target.value) })}
              className="w-full accent-accent-cyan"
            />
          </div>
          <div>
            <label className="text-[11px] text-slate-400 block mb-1">
              {t("templates.posY")} ({layer.y_pct}%)
            </label>
            <input
              type="range"
              min={5}
              max={95}
              step={0.5}
              value={layer.y_pct}
              onChange={(e) => patchLayer({ y_pct: parseFloat(e.target.value) })}
              className="w-full accent-accent-cyan"
            />
          </div>
          <div className={isMirroredFromTop ? "opacity-45 pointer-events-none select-none" : ""}>
            <label className="text-[11px] text-slate-400 block mb-1">
              {t("templates.maxWidth")} ({layer.max_width_pct}%)
            </label>
            <input
              type="range"
              min={30}
              max={98}
              disabled={isMirroredFromTop}
              value={layer.max_width_pct}
              onChange={(e) =>
                patchLayer({ max_width_pct: parseFloat(e.target.value) })
              }
              className="w-full accent-accent-cyan"
            />
          </div>
        </div>

        {layerKey === "watermark" && (
          <div>
            <label className="text-[11px] text-slate-400 block mb-1">
              {t("templates.watermarkText")}
            </label>
            <input
              className="studio-input"
              value={layer.text}
              onChange={(e) => patchLayer({ text: e.target.value })}
              placeholder="@channel"
            />
          </div>
        )}

        {/* Style & Box Controls (automatically disabled when Bottom mirrors Top) */}
        <div
          className={`space-y-3 ${
            isMirroredFromTop ? "opacity-45 pointer-events-none select-none" : ""
          }`}
        >
          <div className="grid grid-cols-2 md:grid-cols-3 gap-3">
            <div className="col-span-2 md:col-span-1">
              <label className="text-[11px] text-slate-400 block mb-1">
                {t("templates.fontFile")}
              </label>
              <select
                className="studio-select text-xs"
                disabled={isMirroredFromTop}
                value={layer.font_path}
                onChange={(e) => patchLayer({ font_path: e.target.value })}
              >
                <option value={layer.font_path}>{layer.font_path}</option>
                {fonts.map((f) => (
                  <option key={f.path} value={f.filename}>
                    {f.name} ({f.source})
                  </option>
                ))}
              </select>
            </div>
            <div>
              <label className="text-[11px] text-slate-400 block mb-1">
                {t("templates.fontSize")} ({layer.font_size}px)
              </label>
              <input
                type="range"
                min={18}
                max={110}
                disabled={isMirroredFromTop}
                value={layer.font_size}
                onChange={(e) =>
                  patchLayer({ font_size: parseFloat(e.target.value) })
                }
                className="w-full accent-accent"
              />
            </div>
            <div>
              <label className="text-[11px] text-slate-400 block mb-1">
                {t("templates.align")}
              </label>
              <select
                className="studio-select text-xs"
                disabled={isMirroredFromTop}
                value={layer.align}
                onChange={(e) => patchLayer({ align: e.target.value })}
              >
                <option value="center">{t("templates.alignCenter")}</option>
                <option value="left">{t("templates.alignLeft")}</option>
                <option value="right">{t("templates.alignRight")}</option>
              </select>
            </div>
          </div>

          <div className="grid grid-cols-2 md:grid-cols-4 gap-3">
            <div>
              <label className="text-[11px] text-slate-400 block mb-1">
                {t("templates.textColor")}
              </label>
              <div className="flex items-center gap-1.5">
                <input
                  type="color"
                  disabled={isMirroredFromTop}
                  value={layer.text_color}
                  onChange={(e) => patchLayer({ text_color: e.target.value })}
                  className="w-8 h-8 rounded bg-transparent cursor-pointer"
                />
                <input
                  className="studio-input text-xs font-mono"
                  disabled={isMirroredFromTop}
                  value={layer.text_color}
                  onChange={(e) => patchLayer({ text_color: e.target.value })}
                />
              </div>
            </div>
            <div>
              <label className="text-[11px] text-slate-400 block mb-1">
                {t("templates.strokeColor")}
              </label>
              <div className="flex items-center gap-1.5">
                <input
                  type="color"
                  disabled={isMirroredFromTop}
                  value={layer.stroke_color}
                  onChange={(e) => patchLayer({ stroke_color: e.target.value })}
                  className="w-8 h-8 rounded bg-transparent cursor-pointer"
                />
                <input
                  type="number"
                  step={0.5}
                  min={0}
                  max={10}
                  disabled={isMirroredFromTop}
                  className="studio-input text-xs"
                  value={layer.stroke_width}
                  onChange={(e) =>
                    patchLayer({ stroke_width: parseFloat(e.target.value) || 0 })
                  }
                />
              </div>
            </div>
            <div>
              <label className="text-[11px] text-slate-400 block mb-1">
                {t("templates.boxColor")}
              </label>
              <div className="flex items-center gap-1.5">
                <input
                  type="color"
                  disabled={isMirroredFromTop}
                  value={layer.box_color}
                  onChange={(e) => patchLayer({ box_color: e.target.value })}
                  className="w-8 h-8 rounded bg-transparent cursor-pointer"
                />
                <input
                  className="studio-input text-xs font-mono"
                  disabled={isMirroredFromTop}
                  value={layer.box_color}
                  onChange={(e) => patchLayer({ box_color: e.target.value })}
                />
              </div>
            </div>
            <div>
              <label className="text-[11px] text-slate-400 block mb-1">
                {t("templates.boxOpacity")} ({Math.round(layer.box_opacity * 100)}%)
              </label>
              <input
                type="range"
                min={0}
                max={1}
                step={0.02}
                disabled={isMirroredFromTop}
                value={layer.box_opacity}
                onChange={(e) =>
                  patchLayer({ box_opacity: parseFloat(e.target.value) })
                }
                className="w-full accent-accent"
              />
            </div>
          </div>

          {/* Box Frame Section: Fit-Text Switch + Box Border Color/Width + Radius & Padding */}
          <div className="p-3 rounded-xl bg-surface-900/70 border border-surface-700/80 space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-3 pb-2 border-b border-surface-700/70">
              <div className="flex items-center gap-2.5">
                <ToggleSwitch
                  checked={fitTextOn}
                  disabled={isMirroredFromTop}
                  onChange={(checked) => patchLayer({ box_fit_text: checked })}
                />
                <div>
                  <div className="text-xs font-semibold text-white">
                    {t("templates.boxFitText")}
                  </div>
                  <div className="text-[10px] text-slate-400">
                    {t("templates.boxFitTextHint")}
                  </div>
                </div>
              </div>

              <div className="flex flex-wrap items-center gap-3">
                <div>
                  <label className="text-[10px] text-slate-400 block mb-0.5">
                    {t("templates.boxBorderColor")}
                  </label>
                  <div className="flex items-center gap-1.5">
                    <input
                      type="color"
                      disabled={isMirroredFromTop}
                      value={boxBorderColor}
                      onChange={(e) =>
                        patchLayer({
                          box_border_color: e.target.value,
                          box_border_width:
                            boxBorderWidth === 0 ? 2 : boxBorderWidth,
                        })
                      }
                      className="w-7 h-7 rounded bg-transparent cursor-pointer"
                    />
                    <input
                      className="studio-input text-xs font-mono w-24 py-1"
                      disabled={isMirroredFromTop}
                      value={boxBorderColor}
                      onChange={(e) =>
                        patchLayer({
                          box_border_color: e.target.value,
                          box_border_width:
                            boxBorderWidth === 0 ? 2 : boxBorderWidth,
                        })
                      }
                    />
                  </div>
                </div>
                <div className="w-32">
                  <label className="text-[10px] text-slate-400 block mb-0.5">
                    {t("templates.boxBorderWidth")} ({boxBorderWidth}px)
                  </label>
                  <input
                    type="range"
                    min={0}
                    max={10}
                    step={1}
                    disabled={isMirroredFromTop}
                    value={boxBorderWidth}
                    onChange={(e) =>
                      patchLayer({
                        box_border_width: parseInt(e.target.value, 10) || 0,
                      })
                    }
                    className="w-full accent-accent-cyan"
                  />
                </div>
              </div>
            </div>

            <div className="grid grid-cols-3 gap-3">
              <div>
                <label className="text-[11px] text-slate-400 block mb-1">
                  {t("templates.boxRadius")} ({layer.box_radius}px)
                </label>
                <input
                  type="range"
                  min={0}
                  max={60}
                  disabled={isMirroredFromTop}
                  value={layer.box_radius}
                  onChange={(e) =>
                    patchLayer({ box_radius: parseInt(e.target.value, 10) })
                  }
                  className="w-full accent-accent"
                />
              </div>
              <div
                className={
                  fitTextOn ? "opacity-40 pointer-events-none select-none" : ""
                }
              >
                <label className="text-[11px] text-slate-400 block mb-1">
                  {t("templates.padX")} ({layer.box_padding_x}px)
                </label>
                <input
                  type="range"
                  min={6}
                  max={80}
                  disabled={isMirroredFromTop || fitTextOn}
                  value={layer.box_padding_x}
                  onChange={(e) =>
                    patchLayer({ box_padding_x: parseInt(e.target.value, 10) })
                  }
                  className="w-full accent-accent"
                />
              </div>
              <div
                className={
                  fitTextOn ? "opacity-40 pointer-events-none select-none" : ""
                }
              >
                <label className="text-[11px] text-slate-400 block mb-1">
                  {t("templates.padY")} ({layer.box_padding_y}px)
                </label>
                <input
                  type="range"
                  min={4}
                  max={60}
                  disabled={isMirroredFromTop || fitTextOn}
                  value={layer.box_padding_y}
                  onChange={(e) =>
                    patchLayer({ box_padding_y: parseInt(e.target.value, 10) })
                  }
                  className="w-full accent-accent"
                />
              </div>
            </div>
          </div>
        </div>
      </div>
    );
  };

  return (
    <div className="h-full grid grid-cols-1 xl:grid-cols-[210px_1fr_390px] gap-4 overflow-hidden">
      {/* Left: Template Selector List */}
      <div className="studio-card flex flex-col gap-2 overflow-y-auto">
        <div className="flex items-center justify-between">
          <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-300">
            {t("templates.title")}
          </h3>
          <div className="flex gap-1">
            <button
              type="button"
              onClick={() => createNewTemplate(false)}
              className="studio-btn-ghost p-1"
              title={t("templates.newTooltip")}
            >
              <Plus className="w-3.5 h-3.5" />
            </button>
            <button
              type="button"
              onClick={() => createNewTemplate(true)}
              className="studio-btn-ghost p-1"
              title={t("templates.duplicateTooltip")}
            >
              <Copy className="w-3.5 h-3.5" />
            </button>
          </div>
        </div>

        <div className="space-y-1.5 flex-1">
          {Object.values(draftConfig.templates).map((item) => (
            <div
              key={item.id}
              onClick={() => setSelectedId(item.id)}
              className={`p-2.5 rounded-lg border cursor-pointer transition-colors ${
                selectedId === item.id
                  ? "bg-accent/15 border-accent text-white"
                  : "bg-surface-900/70 border-surface-700 text-slate-300 hover:border-surface-500"
              }`}
            >
              <div className="flex items-center justify-between gap-1">
                <span className="text-xs font-semibold truncate">{item.name}</span>
                {!["v1_classic", "tem1", "tem2", "viral_blur"].includes(item.id) && (
                  <button
                    type="button"
                    onClick={(e) => {
                      e.stopPropagation();
                      deleteTemplate(item.id);
                    }}
                    className="text-slate-400 hover:text-rose-400"
                  >
                    <Trash2 className="w-3 h-3" />
                  </button>
                )}
              </div>
              <div className="text-[10px] text-slate-400 font-mono mt-0.5">
                {item.id} | {item.video_box.crop_ratio} | {item.background.mode}
              </div>
            </div>
          ))}
        </div>

        <button
          type="button"
          onClick={handleSaveAll}
          disabled={saving}
          className="studio-btn-primary w-full py-2"
        >
          <Save className="w-3.5 h-3.5" />
          {saving ? t("templates.saving") : t("templates.saveAll")}
        </button>
      </div>

      {/* Center: Deep Property Inspector */}
      <div className="studio-card overflow-y-auto space-y-4">
        <div className="grid grid-cols-1 md:grid-cols-3 gap-3 pb-3 border-b border-surface-700">
          <div>
            <label className="text-[11px] text-slate-400 block mb-1">
              {t("templates.templateName")}
            </label>
            <input
              className="studio-input"
              value={tpl.name}
              onChange={(e) => updateTemplate({ ...tpl, name: e.target.value })}
            />
          </div>
          <div>
            <label className="text-[11px] text-slate-400 block mb-1">
              {t("templates.canvasRes")}
            </label>
            <select
              className="studio-select"
              value={`${tpl.canvas_width}x${tpl.canvas_height}`}
              onChange={(e) => {
                const [w, h] = e.target.value.split("x").map(Number);
                updateTemplate({ ...tpl, canvas_width: w, canvas_height: h });
              }}
            >
              <option value="1080x1920">{t("templates.resFhd")}</option>
              <option value="720x1280">{t("templates.resHd")}</option>
              <option value="1080x1350">{t("templates.res45")}</option>
              <option value="1080x1080">{t("templates.res11")}</option>
            </select>
          </div>
          <div>
            <label className="text-[11px] text-slate-400 block mb-1">
              {t("templates.outputFps")}
            </label>
            <select
              className="studio-select"
              value={tpl.fps}
              onChange={(e) =>
                updateTemplate({ ...tpl, fps: parseInt(e.target.value, 10) })
              }
            >
              <option value={24}>{t("templates.fps24")}</option>
              <option value={30}>{t("templates.fps30")}</option>
              <option value={60}>{t("templates.fps60")}</option>
            </select>
          </div>
        </div>

        {/* Inspector Sub-Tabs */}
        <div className="flex flex-wrap gap-1.5">
          {(
            [
              ["video", t("templates.tabVideo")],
              ["bg", t("templates.tabBg")],
              ["top", t("templates.tabTop")],
              ["bottom", t("templates.tabBottom")],
              ["watermark", t("templates.tabWatermark")],
              ["sub", t("templates.tabSub")],
              ["retention", t("templates.tabRetention")],
              ["legacy", t("templates.tabLegacy")],
            ] as [InspectorTab, string][]
          ).map(([key, label]) => (
            <button
              key={key}
              type="button"
              onClick={() => setTab(key)}
              className={`px-2.5 py-1 rounded-lg text-xs font-medium border transition-colors ${
                tab === key
                  ? "bg-accent-cyan/15 text-accent-cyan border-accent-cyan/40"
                  : "bg-surface-900 text-slate-400 border-surface-700 hover:text-white"
              }`}
            >
              {label}
            </button>
          ))}
        </div>

        {tab === "bg" && (
          <div className="space-y-3">
            <div className="grid grid-cols-2 gap-3">
              <div>
                <label className="text-[11px] text-slate-400 block mb-1">
                  {t("templates.bgMode")}
                </label>
                <select
                  className="studio-select"
                  value={tpl.background.mode}
                  onChange={(e) => {
                    const next = structuredClone(tpl);
                    next.background.mode = e.target.value;
                    updateTemplate(next);
                  }}
                >
                  <option value="solid">{t("templates.bgSolid")}</option>
                  <option value="gradient">{t("templates.bgGradient")}</option>
                  <option value="blur_source">{t("templates.bgBlur")}</option>
                  <option value="asset_video">{t("templates.bgVideo")}</option>
                  <option value="asset_image">{t("templates.bgImage")}</option>
                </select>
              </div>
              <div>
                <label className="text-[11px] text-slate-400 block mb-1">
                  {t("templates.dimOverlay")} ({Math.round(tpl.background.dim_opacity * 100)}%)
                </label>
                <input
                  type="range"
                  min={0}
                  max={0.9}
                  step={0.02}
                  value={tpl.background.dim_opacity}
                  onChange={(e) => {
                    const next = structuredClone(tpl);
                    next.background.dim_opacity = parseFloat(e.target.value);
                    updateTemplate(next);
                  }}
                  className="w-full accent-accent"
                />
              </div>
            </div>

            <div className="grid grid-cols-2 md:grid-cols-3 gap-3">
              <div>
                <label className="text-[11px] text-slate-400 block mb-1">
                  {t("templates.primaryColor")}
                </label>
                <div className="flex gap-1.5">
                  <input
                    type="color"
                    value={tpl.background.color}
                    onChange={(e) => {
                      const next = structuredClone(tpl);
                      next.background.color = e.target.value;
                      updateTemplate(next);
                    }}
                    className="w-8 h-8 rounded bg-transparent cursor-pointer"
                  />
                  <input
                    className="studio-input text-xs font-mono"
                    value={tpl.background.color}
                    onChange={(e) => {
                      const next = structuredClone(tpl);
                      next.background.color = e.target.value;
                      updateTemplate(next);
                    }}
                  />
                </div>
              </div>
              <div>
                <label className="text-[11px] text-slate-400 block mb-1">
                  {t("templates.gradientEnd")}
                </label>
                <div className="flex gap-1.5">
                  <input
                    type="color"
                    value={tpl.background.gradient_end}
                    onChange={(e) => {
                      const next = structuredClone(tpl);
                      next.background.gradient_end = e.target.value;
                      updateTemplate(next);
                    }}
                    className="w-8 h-8 rounded bg-transparent cursor-pointer"
                  />
                  <input
                    className="studio-input text-xs font-mono"
                    value={tpl.background.gradient_end}
                    onChange={(e) => {
                      const next = structuredClone(tpl);
                      next.background.gradient_end = e.target.value;
                      updateTemplate(next);
                    }}
                  />
                </div>
              </div>
              <div>
                <label className="text-[11px] text-slate-400 block mb-1">
                  {t("templates.blurSigma")} ({tpl.background.blur_sigma})
                </label>
                <input
                  type="range"
                  min={4}
                  max={60}
                  value={tpl.background.blur_sigma}
                  onChange={(e) => {
                    const next = structuredClone(tpl);
                    next.background.blur_sigma = parseFloat(e.target.value);
                    updateTemplate(next);
                  }}
                  className="w-full accent-accent-cyan"
                />
              </div>
            </div>

            <div>
              <label className="text-[11px] text-slate-400 block mb-1">
                {t("templates.defaultBgAsset")}
              </label>
              <div className="flex gap-2">
                <input
                  className="studio-input flex-1"
                  value={tpl.background.asset_path}
                  onChange={(e) => {
                    const next = structuredClone(tpl);
                    next.background.asset_path = e.target.value;
                    updateTemplate(next);
                  }}
                  placeholder={t("templates.bgAssetPlaceholder")}
                />
                <button
                  type="button"
                  onClick={() =>
                    pickFile("bg_asset", ["mp4", "mov", "png", "jpg", "jpeg", "webp"])
                  }
                  className="studio-btn-ghost"
                >
                  <FolderOpen className="w-3.5 h-3.5" />
                  {t("editor.browse")}
                </button>
              </div>
            </div>
          </div>
        )}

        {tab === "video" && (
          <div className="space-y-3">
            <div className="grid grid-cols-2 md:grid-cols-4 gap-3">
              <div>
                <label className="text-[11px] text-slate-400 block mb-1">
                  {t("templates.width")} ({tpl.video_box.width_pct}%)
                </label>
                <input
                  type="range"
                  min={30}
                  max={100}
                  value={tpl.video_box.width_pct}
                  onChange={(e) => {
                    const next = structuredClone(tpl);
                    next.video_box.width_pct = parseFloat(e.target.value);
                    updateTemplate(next);
                  }}
                  className="w-full accent-accent-cyan"
                />
              </div>
              <div>
                <label className="text-[11px] text-slate-400 block mb-1">
                  {t("templates.height")} ({tpl.video_box.height_pct}%)
                </label>
                <input
                  type="range"
                  min={20}
                  max={100}
                  value={tpl.video_box.height_pct}
                  onChange={(e) => {
                    const next = structuredClone(tpl);
                    next.video_box.height_pct = parseFloat(e.target.value);
                    updateTemplate(next);
                  }}
                  className="w-full accent-accent-cyan"
                />
              </div>
              <div>
                <label className="text-[11px] text-slate-400 block mb-1">
                  {t("templates.cornerRadius")} ({tpl.video_box.border_radius}px)
                </label>
                <input
                  type="range"
                  min={0}
                  max={80}
                  value={tpl.video_box.border_radius}
                  onChange={(e) => {
                    const next = structuredClone(tpl);
                    next.video_box.border_radius = parseInt(e.target.value, 10);
                    updateTemplate(next);
                  }}
                  className="w-full accent-accent"
                />
              </div>
              <div>
                <label className="text-[11px] text-slate-400 block mb-1">
                  {t("templates.borderWidth")} ({tpl.video_box.border_width}px)
                </label>
                <input
                  type="range"
                  min={0}
                  max={16}
                  value={tpl.video_box.border_width}
                  onChange={(e) => {
                    const next = structuredClone(tpl);
                    next.video_box.border_width = parseInt(e.target.value, 10);
                    updateTemplate(next);
                  }}
                  className="w-full accent-accent"
                />
              </div>
            </div>

            <div className="grid grid-cols-2 md:grid-cols-4 gap-3">
              <div>
                <label className="text-[11px] text-slate-400 block mb-1">
                  {t("templates.cropAspect")}
                </label>
                <select
                  className="studio-select text-xs"
                  value={tpl.video_box.crop_ratio}
                  onChange={(e) => {
                    const next = structuredClone(tpl);
                    next.video_box.crop_ratio = e.target.value;
                    updateTemplate(next);
                  }}
                >
                  <option value="16:9">16:9</option>
                  <option value="4:3">4:3</option>
                  <option value="1:1">1:1</option>
                  <option value="3:4">3:4</option>
                  <option value="9:16">9:16</option>
                  <option value="original">{t("editor.cropOriginal")}</option>
                </select>
              </div>
              <div>
                <label className="text-[11px] text-slate-400 block mb-1">
                  {t("templates.fitMode")}
                </label>
                <select
                  className="studio-select text-xs"
                  value={tpl.video_box.fit_mode}
                  onChange={(e) => {
                    const next = structuredClone(tpl);
                    next.video_box.fit_mode = e.target.value;
                    updateTemplate(next);
                  }}
                >
                  <option value="cover">{t("templates.fitCover")}</option>
                  <option value="contain">{t("templates.fitContain")}</option>
                </select>
              </div>
              <div>
                <label className="text-[11px] text-slate-400 block mb-1">
                  {t("templates.borderColor")}
                </label>
                <div className="flex gap-1.5">
                  <input
                    type="color"
                    value={tpl.video_box.border_color}
                    onChange={(e) => {
                      const next = structuredClone(tpl);
                      next.video_box.border_color = e.target.value;
                      updateTemplate(next);
                    }}
                    className="w-8 h-8 rounded bg-transparent cursor-pointer"
                  />
                  <input
                    className="studio-input text-xs font-mono"
                    value={tpl.video_box.border_color}
                    onChange={(e) => {
                      const next = structuredClone(tpl);
                      next.video_box.border_color = e.target.value;
                      updateTemplate(next);
                    }}
                  />
                </div>
              </div>
              <div>
                <label className="text-[11px] text-slate-400 block mb-1">
                  {t("templates.zoom")} ({tpl.video_box.zoom.toFixed(2)}x)
                </label>
                <input
                  type="range"
                  min={1}
                  max={2}
                  step={0.02}
                  value={tpl.video_box.zoom}
                  onChange={(e) => {
                    const next = structuredClone(tpl);
                    next.video_box.zoom = parseFloat(e.target.value);
                    updateTemplate(next);
                  }}
                  className="w-full accent-accent-cyan"
                />
              </div>
            </div>

            <div className="grid grid-cols-3 gap-3 pt-1 border-t border-surface-700/60">
              <div>
                <label className="text-[11px] text-slate-400 block mb-1">
                  {t("templates.brightness")} ({tpl.video_box.brightness.toFixed(2)})
                </label>
                <input
                  type="range"
                  min={-0.3}
                  max={0.3}
                  step={0.01}
                  value={tpl.video_box.brightness}
                  onChange={(e) => {
                    const next = structuredClone(tpl);
                    next.video_box.brightness = parseFloat(e.target.value);
                    updateTemplate(next);
                  }}
                  className="w-full accent-accent"
                />
              </div>
              <div>
                <label className="text-[11px] text-slate-400 block mb-1">
                  {t("templates.contrast")} ({tpl.video_box.contrast.toFixed(2)})
                </label>
                <input
                  type="range"
                  min={0.7}
                  max={1.5}
                  step={0.02}
                  value={tpl.video_box.contrast}
                  onChange={(e) => {
                    const next = structuredClone(tpl);
                    next.video_box.contrast = parseFloat(e.target.value);
                    updateTemplate(next);
                  }}
                  className="w-full accent-accent"
                />
              </div>
              <div>
                <label className="text-[11px] text-slate-400 block mb-1">
                  {t("templates.saturation")} ({tpl.video_box.saturation.toFixed(2)})
                </label>
                <input
                  type="range"
                  min={0.5}
                  max={1.8}
                  step={0.02}
                  value={tpl.video_box.saturation}
                  onChange={(e) => {
                    const next = structuredClone(tpl);
                    next.video_box.saturation = parseFloat(e.target.value);
                    updateTemplate(next);
                  }}
                  className="w-full accent-accent"
                />
              </div>
            </div>

            <div className="flex flex-wrap gap-4 pt-1">
              <label className="flex items-center gap-2 text-xs text-slate-300 cursor-pointer">
                <input
                  type="checkbox"
                  checked={tpl.video_box.anti_copyright_micro_zoom}
                  onChange={(e) => {
                    const next = structuredClone(tpl);
                    next.video_box.anti_copyright_micro_zoom = e.target.checked;
                    updateTemplate(next);
                  }}
                  className="accent-accent"
                />
                {t("templates.microZoom")}
              </label>
              <label className="flex items-center gap-2 text-xs text-slate-300 cursor-pointer">
                <input
                  type="checkbox"
                  checked={tpl.video_box.anti_copyright_vignette}
                  onChange={(e) => {
                    const next = structuredClone(tpl);
                    next.video_box.anti_copyright_vignette = e.target.checked;
                    updateTemplate(next);
                  }}
                  className="accent-accent"
                />
                {t("templates.vignette")}
              </label>
            </div>

            {/* Anti-Fingerprint / Unique-ify Protection Card */}
            <div className="rounded-xl bg-surface-900/90 border border-emerald-500/30 p-3 space-y-2.5 mt-2">
              <div className="flex items-center gap-2 text-xs font-semibold text-emerald-300">
                <ShieldCheck className="w-4 h-4" />
                {t("templates.uniqueifyHeader")}
              </div>
              <label className="flex items-center gap-2 text-xs font-medium text-white cursor-pointer">
                <input
                  type="checkbox"
                  checked={Boolean(tpl.video_box.uniqueify_enabled)}
                  onChange={(e) => {
                    const next = structuredClone(tpl);
                    next.video_box.uniqueify_enabled = e.target.checked;
                    updateTemplate(next);
                  }}
                  className="accent-emerald-500"
                />
                {t("templates.uniqueifyMaster")}
              </label>
              <div className="grid grid-cols-1 md:grid-cols-2 gap-2.5 pt-1">
                <div>
                  <label className="text-[11px] text-slate-400 block mb-1">
                    {t("templates.uniqueifyZoom")} (+2% .. +
                    {Math.round((0.02 + (tpl.video_box.uniqueify_zoom_jitter ?? 0.04)) * 100)}%)
                  </label>
                  <input
                    type="range"
                    min={0.01}
                    max={0.1}
                    step={0.01}
                    value={tpl.video_box.uniqueify_zoom_jitter ?? 0.04}
                    onChange={(e) => {
                      const next = structuredClone(tpl);
                      next.video_box.uniqueify_zoom_jitter = parseFloat(e.target.value);
                      updateTemplate(next);
                    }}
                    className="w-full accent-emerald-500"
                  />
                </div>
                <div className="space-y-1.5">
                  <label className="flex items-center gap-2 text-xs text-slate-300 cursor-pointer">
                    <input
                      type="checkbox"
                      checked={tpl.video_box.uniqueify_color_jitter ?? true}
                      onChange={(e) => {
                        const next = structuredClone(tpl);
                        next.video_box.uniqueify_color_jitter = e.target.checked;
                        updateTemplate(next);
                      }}
                      className="accent-emerald-500"
                    />
                    {t("templates.uniqueifyColor")}
                  </label>
                  <label className="flex items-center gap-2 text-xs text-slate-300 cursor-pointer">
                    <input
                      type="checkbox"
                      checked={tpl.video_box.uniqueify_audio_pitch ?? true}
                      onChange={(e) => {
                        const next = structuredClone(tpl);
                        next.video_box.uniqueify_audio_pitch = e.target.checked;
                        updateTemplate(next);
                      }}
                      className="accent-emerald-500"
                    />
                    {t("templates.uniqueifyPitch")}
                  </label>
                  <label className="flex items-center gap-2 text-xs text-slate-300 cursor-pointer">
                    <input
                      type="checkbox"
                      checked={tpl.video_box.strip_metadata ?? true}
                      onChange={(e) => {
                        const next = structuredClone(tpl);
                        next.video_box.strip_metadata = e.target.checked;
                        updateTemplate(next);
                      }}
                      className="accent-emerald-500"
                    />
                    {t("templates.stripMetadata")}
                  </label>
                </div>
              </div>
            </div>
          </div>
        )}

        {tab === "top" && renderTextLayerControls("top_text")}
        {tab === "bottom" && renderTextLayerControls("bottom_text")}
        {tab === "watermark" && renderTextLayerControls("watermark")}

        {tab === "sub" && (
          <div className="space-y-4">
            <div className="space-y-3">
              <div className="flex items-center justify-between gap-2 px-3 py-2 rounded-xl bg-surface-900 border border-surface-700">
                <div className="flex items-center gap-2 text-xs font-semibold text-white">
                  <Type className="w-3.5 h-3.5 text-accent-cyan" />
                  {t("templates.subStyleHeader")}
                </div>
                <div className="flex items-center gap-2">
                  <span className="text-[11px] text-slate-400">
                    {tpl.subtitle_style.enabled !== false
                      ? t("templates.subVisible")
                      : t("templates.subHidden")}
                  </span>
                  <ToggleSwitch
                    checked={tpl.subtitle_style.enabled !== false}
                    onChange={(checked) => {
                      const next = structuredClone(tpl);
                      next.subtitle_style.enabled = checked;
                      updateTemplate(next);
                    }}
                  />
                </div>
              </div>

              <div
                className={`space-y-3 ${
                  tpl.subtitle_style.enabled === false
                    ? "opacity-45 pointer-events-none select-none"
                    : ""
                }`}
              >
              <div className="flex flex-wrap gap-4">
                <label className="flex items-center gap-2 text-xs text-slate-200 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={tpl.subtitle_style.karaoke_highlight}
                    onChange={(e) => {
                      const next = structuredClone(tpl);
                      next.subtitle_style.karaoke_highlight = e.target.checked;
                      updateTemplate(next);
                    }}
                    className="accent-accent"
                  />
                  {t("templates.karaokePop")}
                </label>
                <label className="flex items-center gap-2 text-xs text-slate-200 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={tpl.subtitle_style.uppercase}
                    onChange={(e) => {
                      const next = structuredClone(tpl);
                      next.subtitle_style.uppercase = e.target.checked;
                      updateTemplate(next);
                    }}
                    className="accent-accent"
                  />
                  {t("templates.subUppercase")}
                </label>
                <label className="flex items-center gap-2 text-xs text-slate-200 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={tpl.subtitle_style.bold}
                    onChange={(e) => {
                      const next = structuredClone(tpl);
                      next.subtitle_style.bold = e.target.checked;
                      updateTemplate(next);
                    }}
                    className="accent-accent"
                  />
                  {t("templates.subBold")}
                </label>
              </div>

              <div className="grid grid-cols-2 md:grid-cols-4 gap-3">
                <div>
                  <label className="text-[11px] text-slate-400 block mb-1">
                    {t("templates.assFont")}
                  </label>
                  <input
                    className="studio-input text-xs"
                    value={tpl.subtitle_style.font_name}
                    onChange={(e) => {
                      const next = structuredClone(tpl);
                      next.subtitle_style.font_name = e.target.value;
                      updateTemplate(next);
                    }}
                  />
                </div>
                <div>
                  <label className="text-[11px] text-slate-400 block mb-1">
                    {t("templates.size")} ({tpl.subtitle_style.font_size}px)
                  </label>
                  <input
                    type="range"
                    min={28}
                    max={110}
                    value={tpl.subtitle_style.font_size}
                    onChange={(e) => {
                      const next = structuredClone(tpl);
                      next.subtitle_style.font_size = parseInt(e.target.value, 10);
                      updateTemplate(next);
                    }}
                    className="w-full accent-accent"
                  />
                </div>
                <div>
                  <label className="text-[11px] text-slate-400 block mb-1">
                    {t("templates.wordsPerLine")} ({tpl.subtitle_style.max_words_per_line})
                  </label>
                  <input
                    type="range"
                    min={1}
                    max={8}
                    value={tpl.subtitle_style.max_words_per_line}
                    onChange={(e) => {
                      const next = structuredClone(tpl);
                      next.subtitle_style.max_words_per_line = parseInt(
                        e.target.value,
                        10
                      );
                      updateTemplate(next);
                    }}
                    className="w-full accent-accent-cyan"
                  />
                </div>
                <div>
                  <label className="text-[11px] text-slate-400 block mb-1">
                    {t("templates.posY")} ({tpl.subtitle_style.y_pct}%)
                  </label>
                  <input
                    type="range"
                    min={15}
                    max={92}
                    value={tpl.subtitle_style.y_pct}
                    onChange={(e) => {
                      const next = structuredClone(tpl);
                      next.subtitle_style.y_pct = parseFloat(e.target.value);
                      updateTemplate(next);
                    }}
                    className="w-full accent-accent-cyan"
                  />
                </div>
              </div>

              <div className="grid grid-cols-3 gap-3">
                <div>
                  <label className="text-[11px] text-slate-400 block mb-1">
                    {t("templates.baseTextColor")}
                  </label>
                  <input
                    type="color"
                    value={tpl.subtitle_style.primary_color}
                    onChange={(e) => {
                      const next = structuredClone(tpl);
                      next.subtitle_style.primary_color = e.target.value;
                      updateTemplate(next);
                    }}
                    className="w-full h-8 rounded bg-transparent cursor-pointer"
                  />
                </div>
                <div>
                  <label className="text-[11px] text-slate-400 block mb-1">
                    {t("templates.activeWordColor")}
                  </label>
                  <input
                    type="color"
                    value={tpl.subtitle_style.highlight_color}
                    onChange={(e) => {
                      const next = structuredClone(tpl);
                      next.subtitle_style.highlight_color = e.target.value;
                      updateTemplate(next);
                    }}
                    className="w-full h-8 rounded bg-transparent cursor-pointer"
                  />
                </div>
                <div>
                  <label className="text-[11px] text-slate-400 block mb-1">
                    {t("templates.outlineColor")}
                  </label>
                  <input
                    type="color"
                    value={tpl.subtitle_style.outline_color}
                    onChange={(e) => {
                      const next = structuredClone(tpl);
                      next.subtitle_style.outline_color = e.target.value;
                      updateTemplate(next);
                    }}
                    className="w-full h-8 rounded bg-transparent cursor-pointer"
                  />
                </div>
              </div>
              </div>
            </div>

            <div className="pt-3 border-t border-surface-700 space-y-3">
              <div className="flex items-center gap-2 text-xs font-semibold text-slate-300">
                <Volume2 className="w-3.5 h-3.5 text-accent-cyan" />
                {t("templates.audioHeader")}
              </div>
              <div className="grid grid-cols-2 md:grid-cols-3 gap-3">
                <div>
                  <label className="text-[11px] text-slate-400 block mb-1">
                    {t("templates.mainVolume")} ({Math.round(tpl.audio.volume * 100)}%)
                  </label>
                  <input
                    type="range"
                    min={0}
                    max={2}
                    step={0.05}
                    value={tpl.audio.volume}
                    onChange={(e) => {
                      const next = structuredClone(tpl);
                      next.audio.volume = parseFloat(e.target.value);
                      updateTemplate(next);
                    }}
                    className="w-full accent-accent"
                  />
                </div>
                <div>
                  <label className="text-[11px] text-slate-400 block mb-1">
                    {t("templates.bgmVolume")} ({Math.round(tpl.audio.bgm_volume * 100)}%)
                  </label>
                  <input
                    type="range"
                    min={0}
                    max={1}
                    step={0.02}
                    value={tpl.audio.bgm_volume}
                    onChange={(e) => {
                      const next = structuredClone(tpl);
                      next.audio.bgm_volume = parseFloat(e.target.value);
                      updateTemplate(next);
                    }}
                    className="w-full accent-accent-cyan"
                  />
                </div>
                <label className="flex items-center gap-2 text-xs text-slate-200 cursor-pointer pt-4">
                  <input
                    type="checkbox"
                    checked={tpl.audio.normalize}
                    onChange={(e) => {
                      const next = structuredClone(tpl);
                      next.audio.normalize = e.target.checked;
                      updateTemplate(next);
                    }}
                    className="accent-accent"
                  />
                  {t("templates.normalizeAudio")}
                </label>
              </div>
              <div className="flex gap-2">
                <input
                  className="studio-input flex-1 text-xs"
                  value={tpl.audio.bgm_path}
                  onChange={(e) => {
                    const next = structuredClone(tpl);
                    next.audio.bgm_path = e.target.value;
                    updateTemplate(next);
                  }}
                  placeholder={t("templates.bgmPlaceholder")}
                />
                <button
                  type="button"
                  onClick={() => pickFile("bgm", ["mp3", "wav", "m4a", "aac", "ogg"])}
                  className="studio-btn-ghost"
                >
                  <FolderOpen className="w-3.5 h-3.5" />
                  {t("editor.browse")}
                </button>
              </div>
            </div>
          </div>
        )}

        {tab === "retention" && (
          <div className="space-y-4">
            {/* 1. Optional Animated Progress Bar */}
            <div className="rounded-xl bg-surface-900/90 border border-surface-700 p-3 space-y-3">
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2 text-xs font-semibold text-rose-300">
                  <Sparkles className="w-4 h-4" />
                  {t("templates.retProgressHeader")}
                </div>
                <label className="flex items-center gap-2 text-xs font-medium text-white cursor-pointer">
                  <input
                    type="checkbox"
                    checked={Boolean(tpl.retention?.progress_bar_enabled)}
                    onChange={(e) => {
                      const next = structuredClone(tpl);
                      next.retention.progress_bar_enabled = e.target.checked;
                      updateTemplate(next);
                    }}
                    className="accent-accent"
                  />
                  {t("templates.retProgressEnable")}
                </label>
              </div>
              <div className="grid grid-cols-2 md:grid-cols-4 gap-3">
                <div>
                  <label className="text-[11px] text-slate-400 block mb-1">
                    {t("templates.retProgressPos")}
                  </label>
                  <select
                    className="studio-select text-xs"
                    value={tpl.retention?.progress_bar_position || "video_bottom"}
                    onChange={(e) => {
                      const next = structuredClone(tpl);
                      next.retention.progress_bar_position = e.target.value;
                      updateTemplate(next);
                    }}
                  >
                    <option value="video_bottom">{t("templates.retPosVideoBottom")}</option>
                    <option value="bottom">{t("templates.retPosBottom")}</option>
                    <option value="top">{t("templates.retPosTop")}</option>
                  </select>
                </div>
                <div>
                  <label className="text-[11px] text-slate-400 block mb-1">
                    {t("templates.retProgressColor")}
                  </label>
                  <div className="flex items-center gap-1.5">
                    <input
                      type="color"
                      value={tpl.retention?.progress_bar_color || "#FE2C55"}
                      onChange={(e) => {
                        const next = structuredClone(tpl);
                        next.retention.progress_bar_color = e.target.value;
                        updateTemplate(next);
                      }}
                      className="w-8 h-8 rounded bg-transparent cursor-pointer"
                    />
                    <input
                      className="studio-input text-xs font-mono"
                      value={tpl.retention?.progress_bar_color || "#FE2C55"}
                      onChange={(e) => {
                        const next = structuredClone(tpl);
                        next.retention.progress_bar_color = e.target.value;
                        updateTemplate(next);
                      }}
                    />
                  </div>
                </div>
                <div>
                  <label className="text-[11px] text-slate-400 block mb-1">
                    {t("templates.retProgressBgColor")}
                  </label>
                  <div className="flex items-center gap-1.5">
                    <input
                      type="color"
                      value={tpl.retention?.progress_bar_bg_color || "#FFFFFF"}
                      onChange={(e) => {
                        const next = structuredClone(tpl);
                        next.retention.progress_bar_bg_color = e.target.value;
                        updateTemplate(next);
                      }}
                      className="w-8 h-8 rounded bg-transparent cursor-pointer"
                    />
                    <input
                      type="range"
                      min={0}
                      max={1}
                      step={0.05}
                      value={tpl.retention?.progress_bar_bg_opacity ?? 0.28}
                      onChange={(e) => {
                        const next = structuredClone(tpl);
                        next.retention.progress_bar_bg_opacity = parseFloat(e.target.value);
                        updateTemplate(next);
                      }}
                      className="w-full accent-accent-cyan"
                    />
                  </div>
                </div>
                <div>
                  <label className="text-[11px] text-slate-400 block mb-1">
                    {t("templates.retProgressHeight")} ({tpl.retention?.progress_bar_height ?? 10}px)
                  </label>
                  <input
                    type="range"
                    min={4}
                    max={30}
                    value={tpl.retention?.progress_bar_height ?? 10}
                    onChange={(e) => {
                      const next = structuredClone(tpl);
                      next.retention.progress_bar_height = parseInt(e.target.value, 10);
                      updateTemplate(next);
                    }}
                    className="w-full accent-accent"
                  />
                </div>
              </div>
            </div>

            {/* 2. Optional Split-Screen Retention Mode */}
            <div className="rounded-xl bg-surface-900/90 border border-surface-700 p-3 space-y-3">
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2 text-xs font-semibold text-accent-cyan">
                  <Film className="w-4 h-4" />
                  {t("templates.retSplitHeader")}
                </div>
                <label className="flex items-center gap-2 text-xs font-medium text-white cursor-pointer">
                  <input
                    type="checkbox"
                    checked={Boolean(tpl.retention?.split_screen_enabled)}
                    onChange={(e) => {
                      const next = structuredClone(tpl);
                      next.retention.split_screen_enabled = e.target.checked;
                      updateTemplate(next);
                    }}
                    className="accent-accent-cyan"
                  />
                  {t("templates.retSplitEnable")}
                </label>
              </div>

              <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
                <div>
                  <label className="text-[11px] text-slate-400 block mb-1">
                    {t("templates.retSplitRatio")} ({Math.round(tpl.retention?.split_screen_ratio_pct ?? 55)}% /{" "}
                    {100 - Math.round(tpl.retention?.split_screen_ratio_pct ?? 55)}%)
                  </label>
                  <input
                    type="range"
                    min={35}
                    max={70}
                    value={tpl.retention?.split_screen_ratio_pct ?? 55}
                    onChange={(e) => {
                      const next = structuredClone(tpl);
                      next.retention.split_screen_ratio_pct = parseFloat(e.target.value);
                      updateTemplate(next);
                    }}
                    className="w-full accent-accent-cyan"
                  />
                </div>
                <div>
                  <label className="text-[11px] text-slate-400 block mb-1">
                    {t("templates.retSplitGap")} ({tpl.retention?.split_screen_gap_px ?? 6}px)
                  </label>
                  <input
                    type="range"
                    min={0}
                    max={24}
                    step={2}
                    value={tpl.retention?.split_screen_gap_px ?? 6}
                    onChange={(e) => {
                      const next = structuredClone(tpl);
                      next.retention.split_screen_gap_px = parseInt(e.target.value, 10);
                      updateTemplate(next);
                    }}
                    className="w-full accent-accent"
                  />
                </div>
              </div>

              <div>
                <label className="text-[11px] text-slate-400 block mb-1">
                  {t("templates.retSplitPath")}
                </label>
                <div className="flex gap-1.5">
                  <input
                    className="studio-input flex-1 text-xs font-mono"
                    value={tpl.retention?.split_screen_video_path || ""}
                    onChange={(e) => {
                      const next = structuredClone(tpl);
                      next.retention.split_screen_video_path = e.target.value;
                      updateTemplate(next);
                    }}
                    placeholder={t("templates.retSplitPlaceholder")}
                  />
                  <button
                    type="button"
                    onClick={() =>
                      pickFile("split_file", ["mp4", "mov", "mkv", "webm"])
                    }
                    className="studio-btn-ghost shrink-0"
                  >
                    <FolderOpen className="w-3.5 h-3.5" />
                    {t("editor.browse")}
                  </button>
                  <button
                    type="button"
                    onClick={() => pickFile("split_dir", [])}
                    className="studio-btn-cyan shrink-0"
                  >
                    {t("templates.retPickFolder")}
                  </button>
                </div>
              </div>
            </div>

            {/* 3. Optional Auto Outro CTA */}
            <div className="rounded-xl bg-surface-900/90 border border-surface-700 p-3 space-y-3">
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2 text-xs font-semibold text-amber-300">
                  <Film className="w-4 h-4" />
                  {t("templates.retOutroHeader")}
                </div>
                <label className="flex items-center gap-2 text-xs font-medium text-white cursor-pointer">
                  <input
                    type="checkbox"
                    checked={Boolean(tpl.retention?.outro_enabled)}
                    onChange={(e) => {
                      const next = structuredClone(tpl);
                      next.retention.outro_enabled = e.target.checked;
                      updateTemplate(next);
                    }}
                    className="accent-amber-400"
                  />
                  {t("templates.retOutroEnable")}
                </label>
              </div>
              <div>
                <label className="text-[11px] text-slate-400 block mb-1">
                  {t("templates.retOutroPath")}
                </label>
                <div className="flex gap-1.5">
                  <input
                    className="studio-input flex-1 text-xs font-mono"
                    value={tpl.retention?.outro_video_path || ""}
                    onChange={(e) => {
                      const next = structuredClone(tpl);
                      next.retention.outro_video_path = e.target.value;
                      updateTemplate(next);
                    }}
                    placeholder={t("templates.retOutroPlaceholder")}
                  />
                  <button
                    type="button"
                    onClick={() =>
                      pickFile("outro", ["mp4", "mov", "mkv", "webm"])
                    }
                    className="studio-btn-ghost shrink-0"
                  >
                    <FolderOpen className="w-3.5 h-3.5" />
                    {t("editor.browse")}
                  </button>
                </div>
              </div>
            </div>
          </div>
        )}

        {tab === "legacy" && (
          <div className="space-y-3">
            <div className="flex items-center gap-2 text-xs text-slate-300">
              <Palette className="w-4 h-4 text-accent-cyan" />
              <span>{t("templates.legacyDesc")}</span>
            </div>
            <div className="space-y-1.5">
              {["1", "2", "3", "4", "5", "6", "7", "8", "9", "10"].map((code) => (
                <div
                  key={code}
                  className="grid grid-cols-[36px_1fr_115px_115px] items-center gap-2 p-2 rounded-lg bg-surface-900 border border-surface-700"
                >
                  <span className="text-xs font-mono text-accent-cyan font-bold text-center">
                    #{code}
                  </span>
                  <select
                    className="studio-select text-xs"
                    value={draftConfig.legacy_style_map.fonts[code] || "arialbd.ttf"}
                    onChange={(e) =>
                      setDraftConfig((prev) => ({
                        ...prev,
                        legacy_style_map: {
                          ...prev.legacy_style_map,
                          fonts: {
                            ...prev.legacy_style_map.fonts,
                            [code]: e.target.value,
                          },
                        },
                      }))
                    }
                  >
                    <option value={draftConfig.legacy_style_map.fonts[code] || "arialbd.ttf"}>
                      {draftConfig.legacy_style_map.fonts[code] || "arialbd.ttf"}
                    </option>
                    {fonts.map((f) => (
                      <option key={f.path} value={f.filename}>
                        {f.name}
                      </option>
                    ))}
                  </select>
                  <div className="flex items-center gap-1">
                    <input
                      type="color"
                      value={draftConfig.legacy_style_map.text_colors[code] || "#FFFFFF"}
                      onChange={(e) =>
                        setDraftConfig((prev) => ({
                          ...prev,
                          legacy_style_map: {
                            ...prev.legacy_style_map,
                            text_colors: {
                              ...prev.legacy_style_map.text_colors,
                              [code]: e.target.value,
                            },
                          },
                        }))
                      }
                      className="w-6 h-6 bg-transparent cursor-pointer"
                    />
                    <span className="text-[10px] font-mono text-slate-300">
                      {t("templates.legacyTextLabel")}
                    </span>
                  </div>
                  <div className="flex items-center gap-1">
                    <input
                      type="color"
                      value={draftConfig.legacy_style_map.bg_colors[code] || "#000000"}
                      onChange={(e) =>
                        setDraftConfig((prev) => ({
                          ...prev,
                          legacy_style_map: {
                            ...prev.legacy_style_map,
                            bg_colors: {
                              ...prev.legacy_style_map.bg_colors,
                              [code]: e.target.value,
                            },
                          },
                        }))
                      }
                      className="w-6 h-6 bg-transparent cursor-pointer"
                    />
                    <span className="text-[10px] font-mono text-slate-300">
                      {t("templates.legacyBoxLabel")}
                    </span>
                  </div>
                </div>
              ))}
            </div>
          </div>
        )}
      </div>

      {/* Right: Interactive Preview */}
      <div className="studio-card flex flex-col gap-3 overflow-y-auto items-center">
        <PreviewCanvas
          template={tpl}
          titleTop={sampleTop}
          titleBottom={sampleBottom}
          showSubtitles={tpl.subtitle_style.enabled !== false}
          onChangeTemplate={(updated) => {
            updateTemplate(
              updated.bottom_same_as_top ? mirrorBottomFromTop(updated) : updated
            );
          }}
        />
        <div className="w-full space-y-1.5 pt-2 border-t border-surface-700">
          <input
            className="studio-input text-xs"
            value={sampleTop}
            onChange={(e) => setSampleTop(e.target.value)}
            placeholder={t("templates.sampleTopPlaceholder")}
          />
          <input
            className="studio-input text-xs"
            value={sampleBottom}
            onChange={(e) => setSampleBottom(e.target.value)}
            placeholder={t("templates.sampleBottomPlaceholder")}
          />
        </div>
      </div>
    </div>
  );
};
