import React, { useEffect, useRef, useState } from "react";
import { Eye, Layers, Magnet, RefreshCw, Smartphone } from "lucide-react";
import { api } from "../api";
import { useI18n } from "../i18n";
import type { VideoTemplate } from "../types";

interface PreviewCanvasProps {
  template: VideoTemplate;
  titleTop: string;
  titleBottom: string;
  showSubtitles: boolean;
  onChangeTemplate?: (updated: VideoTemplate) => void;
}

type DragTarget = "video" | "top" | "bottom" | "watermark" | "sub" | null;

interface SnapState {
  active: boolean;
  xPct: number;
  yPct: number;
  snappedX: number | null;
  snappedY: number | null;
  label: string;
}

const SNAP_THRESHOLD = 1.6;

export const PreviewCanvas: React.FC<PreviewCanvasProps> = ({
  template,
  titleTop,
  titleBottom,
  showSubtitles,
  onChangeTemplate,
}) => {
  const { t } = useI18n();
  const frameRef = useRef<HTMLDivElement>(null);
  const [dragTarget, setDragTarget] = useState<DragTarget>(null);
  const [snapState, setSnapState] = useState<SnapState>({
    active: false,
    xPct: 50,
    yPct: 50,
    snappedX: null,
    snappedY: null,
    label: "",
  });
  const [snapEnabled, setSnapEnabled] = useState(true);
  const [showSafeZone, setShowSafeZone] = useState(true);
  const [useNativePng, setUseNativePng] = useState(false);
  const [nativePngUrl, setNativePngUrl] = useState<string | null>(null);
  const [loadingPng, setLoadingPng] = useState(false);

  const effectiveTopText = titleTop.trim() || t("preview.sampleTop");
  const effectiveBottomText = titleBottom.trim() || t("preview.sampleBottom");
  const subtitlesVisible =
    showSubtitles && template.subtitle_style?.enabled !== false;
  const effectiveBottomLayer = template.bottom_same_as_top
    ? {
        ...template.top_text,
        enabled: template.bottom_text.enabled,
        text: template.bottom_text.text,
        x_pct: template.bottom_text.x_pct,
        y_pct: template.bottom_text.y_pct,
      }
    : template.bottom_text;

  const refreshNativePreview = async () => {
    setLoadingPng(true);
    try {
      const url = await api.renderPreviewImage(
        template,
        effectiveTopText,
        effectiveBottomText,
        subtitlesVisible
      );
      setNativePngUrl(url);
    } catch (err) {
      console.error("Failed to render native preview", err);
    } finally {
      setLoadingPng(false);
    }
  };

  useEffect(() => {
    if (!useNativePng) return;
    const timer = setTimeout(() => {
      refreshNativePreview();
    }, 180);
    return () => clearTimeout(timer);
  }, [useNativePng, template, effectiveTopText, effectiveBottomText, subtitlesVisible]);

  const computeSnapTargets = (target: DragTarget) => {
    const xTargets: number[] = [50, 25, 75];
    const yTargets: number[] = [50, 18, 25, 75, 82];

    // Add sibling element centers so elements magnetically align with each other like CapCut
    if (target !== "video") {
      xTargets.push(template.video_box.x_pct);
      yTargets.push(template.video_box.y_pct);
      const vidTop = template.video_box.y_pct - template.video_box.height_pct / 2;
      const vidBot = template.video_box.y_pct + template.video_box.height_pct / 2;
      if (vidTop > 8) yTargets.push(Math.round((vidTop - 7) * 2) / 2);
      if (vidBot < 92) yTargets.push(Math.round((vidBot + 7) * 2) / 2);
    }
    if (target !== "top" && template.top_text.enabled) {
      xTargets.push(template.top_text.x_pct);
      yTargets.push(template.top_text.y_pct);
    }
    if (target !== "bottom" && template.bottom_text.enabled) {
      xTargets.push(template.bottom_text.x_pct);
      yTargets.push(template.bottom_text.y_pct);
    }
    if (target !== "watermark" && template.watermark.enabled) {
      xTargets.push(template.watermark.x_pct);
      yTargets.push(template.watermark.y_pct);
    }
    if (target !== "sub" && showSubtitles) {
      yTargets.push(template.subtitle_style.y_pct);
    }
    return { xTargets, yTargets };
  };

  const snapAxis = (raw: number, targets: number[]): [number, number | null] => {
    if (!snapEnabled) return [Math.round(raw * 2) / 2, null];
    let bestTarget: number | null = null;
    let bestDist = SNAP_THRESHOLD;
    for (const candidate of targets) {
      const dist = Math.abs(raw - candidate);
      if (dist <= bestDist) {
        bestDist = dist;
        bestTarget = candidate;
      }
    }
    if (bestTarget !== null) {
      return [bestTarget, bestTarget];
    }
    return [Math.round(raw * 2) / 2, null];
  };

  const targetLabel = (tgt: DragTarget): string => {
    switch (tgt) {
      case "video":
        return "VIDEO";
      case "top":
        return "TOP";
      case "bottom":
        return "BOTTOM";
      case "watermark":
        return "MARK";
      case "sub":
        return "SUB";
      default:
        return "";
    }
  };

  const beginDrag = (e: React.PointerEvent, tgt: DragTarget) => {
    if (!onChangeTemplate) return;
    e.stopPropagation();
    (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId);
    setDragTarget(tgt);
    let initX = 50;
    let initY = 50;
    if (tgt === "video") {
      initX = template.video_box.x_pct;
      initY = template.video_box.y_pct;
    } else if (tgt === "top") {
      initX = template.top_text.x_pct;
      initY = template.top_text.y_pct;
    } else if (tgt === "bottom") {
      initX = template.bottom_text.x_pct;
      initY = template.bottom_text.y_pct;
    } else if (tgt === "watermark") {
      initX = template.watermark.x_pct;
      initY = template.watermark.y_pct;
    } else if (tgt === "sub") {
      initX = 50;
      initY = template.subtitle_style.y_pct;
    }
    setSnapState({
      active: true,
      xPct: initX,
      yPct: initY,
      snappedX: Math.abs(initX - 50) < 0.2 ? 50 : null,
      snappedY: Math.abs(initY - 50) < 0.2 ? 50 : null,
      label: targetLabel(tgt),
    });
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!dragTarget || !onChangeTemplate || !frameRef.current) return;
    const rect = frameRef.current.getBoundingClientRect();
    const rawX = Math.min(
      95,
      Math.max(5, ((e.clientX - rect.left) / rect.width) * 100)
    );
    const rawY = Math.min(
      95,
      Math.max(5, ((e.clientY - rect.top) / rect.height) * 100)
    );

    const { xTargets, yTargets } = computeSnapTargets(dragTarget);
    const [xPct, snappedX] =
      dragTarget === "sub" ? [50, 50] : snapAxis(rawX, xTargets);
    const [yPct, snappedY] = snapAxis(rawY, yTargets);

    setSnapState({
      active: true,
      xPct,
      yPct,
      snappedX,
      snappedY,
      label: targetLabel(dragTarget),
    });

    const next: VideoTemplate = structuredClone(template);
    if (dragTarget === "video") {
      next.video_box.x_pct = xPct;
      next.video_box.y_pct = yPct;
    } else if (dragTarget === "top") {
      next.top_text.x_pct = xPct;
      next.top_text.y_pct = yPct;
    } else if (dragTarget === "bottom") {
      next.bottom_text.x_pct = xPct;
      next.bottom_text.y_pct = yPct;
    } else if (dragTarget === "watermark") {
      next.watermark.x_pct = xPct;
      next.watermark.y_pct = yPct;
    } else if (dragTarget === "sub") {
      next.subtitle_style.y_pct = yPct;
    }
    onChangeTemplate(next);
  };

  const endDrag = () => {
    if (!dragTarget) return;
    setDragTarget(null);
    setSnapState((prev) => ({ ...prev, active: false }));
  };

  const bgStyle: React.CSSProperties =
    template.background.mode === "gradient"
      ? {
          background: `linear-gradient(180deg, ${template.background.color}, ${template.background.gradient_end})`,
        }
      : template.background.mode === "blur_source"
      ? {
          background:
            "radial-gradient(circle at 30% 35%, #2a3352 0%, #111524 65%, #090a0f 100%)",
        }
      : template.background.mode === "asset_video" ||
        template.background.mode === "asset_image"
      ? {
          background:
            "linear-gradient(135deg, #1b2238 0%, #142a2e 50%, #24172b 100%)",
        }
      : { backgroundColor: template.background.color };

  const frameWidth = 316;
  const frameHeight = 562;
  const previewScale = frameWidth / Math.max(1, template.canvas_width);

  return (
    <div className="w-full flex flex-col items-center gap-2.5">
      {/* Compact Non-Wrapping Header Bar */}
      <div className="w-full flex flex-col gap-1.5">
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-1.5 text-xs font-medium text-slate-300 whitespace-nowrap">
            <Smartphone className="w-3.5 h-3.5 text-accent-cyan shrink-0" />
            <span>
              {template.canvas_width}x{template.canvas_height} ({template.fps}fps)
            </span>
          </div>
          <button
            type="button"
            onClick={() => setSnapEnabled((v) => !v)}
            className={`studio-btn px-2 py-1 text-[11px] whitespace-nowrap shrink-0 border ${
              snapEnabled
                ? "bg-amber-500/15 text-amber-300 border-amber-500/40"
                : "bg-surface-800 text-slate-400 border-surface-700"
            }`}
            title={t("preview.snapTitle")}
          >
            <Magnet className="w-3 h-3 shrink-0" />
            {t("preview.snap")}
          </button>
        </div>

        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={() => setShowSafeZone((v) => !v)}
            className={`studio-btn flex-1 px-2.5 py-1 text-[11px] whitespace-nowrap border ${
              showSafeZone
                ? "bg-accent-cyan/15 text-accent-cyan border-accent-cyan/40"
                : "bg-surface-800 text-slate-400 border-surface-700"
            }`}
            title={t("preview.safeZoneTitle")}
          >
            <Layers className="w-3 h-3 shrink-0" />
            {t("preview.safeZone")}
          </button>
          <button
            type="button"
            onClick={() => setUseNativePng((v) => !v)}
            className={`studio-btn flex-1 px-2.5 py-1 text-[11px] whitespace-nowrap border ${
              useNativePng
                ? "bg-accent/20 text-accent border-accent/40"
                : "bg-surface-800 text-slate-300 border-surface-700"
            }`}
            title={t("preview.rustPngTitle")}
          >
            <Eye className="w-3 h-3 shrink-0" />
            {t("preview.rustPng")}
          </button>
          {useNativePng && (
            <button
              type="button"
              onClick={refreshNativePreview}
              className="studio-btn-ghost px-2 py-1 shrink-0"
              title={t("preview.refreshPng")}
            >
              <RefreshCw
                className={`w-3.5 h-3.5 ${loadingPng ? "animate-spin" : ""}`}
              />
            </button>
          )}
        </div>
      </div>

      {/* 9:16 Interactive Phone Canvas */}
      <div
        ref={frameRef}
        onPointerMove={handlePointerMove}
        onPointerUp={endDrag}
        onPointerCancel={endDrag}
        onPointerLeave={endDrag}
        style={{
          width: frameWidth,
          height: frameHeight,
          ...bgStyle,
        }}
        className="keep-dark relative rounded-[22px] overflow-hidden border-2 border-surface-600 shadow-2xl shadow-black/70 select-none touch-none"
      >
        {useNativePng && nativePngUrl ? (
          <img
            src={nativePngUrl}
            alt="Native Rust Preview"
            className="w-full h-full object-cover pointer-events-none"
          />
        ) : (
          <>
            <div className="absolute top-2 left-2 z-10 px-1.5 py-0.5 rounded bg-black/50 text-[9px] text-slate-300 uppercase tracking-wider pointer-events-none">
              BG: {template.retention?.split_screen_enabled ? "SPLIT-SCREEN" : template.background.mode}
            </div>

            {template.retention?.split_screen_enabled ? (
              <>
                <div
                  style={{
                    left: 0,
                    top: 0,
                    width: "100%",
                    height: `${Math.min(75, Math.max(30, template.retention.split_screen_ratio_pct))}%`,
                  }}
                  className="absolute bg-slate-800/90 flex flex-col items-center justify-center border-b border-white/15"
                >
                  <div className="text-[11px] font-semibold text-slate-200 tracking-wide">
                    MAIN VIDEO ({Math.round(template.retention.split_screen_ratio_pct)}%)
                  </div>
                </div>
                <div
                  style={{
                    left: 0,
                    top: `calc(${Math.min(75, Math.max(30, template.retention.split_screen_ratio_pct))}% + ${Math.max(1, Math.round((template.retention.split_screen_gap_px || 0) * previewScale))}px)`,
                    width: "100%",
                    bottom: 0,
                  }}
                  className="absolute bg-teal-950/90 flex flex-col items-center justify-center"
                >
                  <div className="text-[10px] font-semibold text-teal-200 tracking-wide uppercase">
                    SPLIT-SCREEN RETENTION ({100 - Math.round(template.retention.split_screen_ratio_pct)}%)
                  </div>
                  <div className="text-[9px] text-teal-300/70 px-3 truncate max-w-full">
                    {template.retention.split_screen_video_path || "Looped retention video"}
                  </div>
                </div>
              </>
            ) : (
              <div
                onPointerDown={(e) => beginDrag(e, "video")}
                style={{
                  left: `${template.video_box.x_pct}%`,
                  top: `${template.video_box.y_pct}%`,
                  width: `${template.video_box.width_pct}%`,
                  height: `${template.video_box.height_pct}%`,
                  transform: "translate(-50%, -50%)",
                  borderRadius: `${Math.round(template.video_box.border_radius * previewScale)}px`,
                  border:
                    template.video_box.border_width > 0
                      ? `${Math.max(1, Math.round(template.video_box.border_width * previewScale))}px solid ${template.video_box.border_color}`
                      : "1px dashed rgba(255,255,255,0.22)",
                }}
                className={`absolute bg-slate-800/85 flex flex-col items-center justify-center overflow-hidden ${
                  onChangeTemplate
                    ? "cursor-move hover:ring-2 hover:ring-accent-cyan/70"
                    : ""
                }`}
              >
                <div className="text-[11px] font-semibold text-slate-200 tracking-wide">
                  VIDEO ({template.video_box.crop_ratio})
                </div>
                <div className="text-[10px] text-slate-400">
                  {Math.round(template.video_box.width_pct)}% x{" "}
                  {Math.round(template.video_box.height_pct)}%
                </div>
              </div>
            )}

            {/* Optional Animated Progress Bar Preview (62% sample progress) */}
            {template.retention?.progress_bar_enabled && (() => {
              const barH = Math.max(3, Math.round((template.retention.progress_bar_height || 10) * previewScale));
              const pos = template.retention.progress_bar_position || "video_bottom";
              const isSplit = Boolean(template.retention.split_screen_enabled);
              const style: React.CSSProperties = {
                height: `${barH}px`,
                backgroundColor: hexToRgba(
                  template.retention.progress_bar_bg_color || "#FFFFFF",
                  template.retention.progress_bar_bg_opacity ?? 0.28
                ),
              };
              if (pos === "top") {
                style.left = "0%";
                style.top = "0%";
                style.width = "100%";
              } else if (pos === "bottom") {
                style.left = "0%";
                style.bottom = "0%";
                style.width = "100%";
              } else if (isSplit) {
                style.left = "0%";
                style.top = `${Math.min(75, Math.max(30, template.retention.split_screen_ratio_pct))}%`;
                style.width = "100%";
                style.transform = "translateY(-50%)";
              } else {
                style.left = `${template.video_box.x_pct}%`;
                style.top = `${template.video_box.y_pct + template.video_box.height_pct / 2}%`;
                style.width = `${template.video_box.width_pct}%`;
                style.transform = "translate(-50%, -100%)";
              }
              return (
                <div
                  style={style}
                  className="absolute z-20 overflow-hidden pointer-events-none"
                >
                  <div
                    style={{
                      width: "62%",
                      height: "100%",
                      backgroundColor: template.retention.progress_bar_color || "#FE2C55",
                    }}
                  />
                </div>
              );
            })()}

            {template.top_text.enabled && (
              <div
                onPointerDown={(e) => beginDrag(e, "top")}
                style={{
                  left: `${template.top_text.x_pct}%`,
                  top: `${template.top_text.y_pct}%`,
                  maxWidth: `${template.top_text.max_width_pct}%`,
                  width: template.top_text.box_fit_text ? "max-content" : undefined,
                  transform: "translate(-50%, -50%)",
                  backgroundColor: template.top_text.box_enabled
                    ? hexToRgba(
                        template.top_text.box_color,
                        template.top_text.box_opacity
                      )
                    : "transparent",
                  border:
                    template.top_text.box_enabled &&
                    (template.top_text.box_border_width || 0) > 0
                      ? `${Math.max(1, Math.round((template.top_text.box_border_width || 0) * previewScale))}px solid ${template.top_text.box_border_color || "#FFFFFF"}`
                      : "none",
                  borderRadius: `${Math.round(template.top_text.box_radius * previewScale)}px`,
                  padding: template.top_text.box_fit_text
                    ? `${Math.max(2, Math.round(template.top_text.font_size * 0.14 * previewScale))}px ${Math.max(4, Math.round(template.top_text.font_size * 0.22 * previewScale))}px`
                    : `${Math.max(3, Math.round(template.top_text.box_padding_y * previewScale))}px ${Math.max(6, Math.round(template.top_text.box_padding_x * previewScale))}px`,
                  color: template.top_text.text_color,
                  fontSize: `${Math.max(9, Math.round(template.top_text.font_size * previewScale))}px`,
                  lineHeight: template.top_text.line_height,
                  textAlign: template.top_text.align as "left" | "center" | "right",
                  textShadow: template.top_text.shadow_enabled
                    ? `1px 1px 2px ${template.top_text.shadow_color}`
                    : "none",
                }}
                className={`absolute z-20 font-bold break-words ${
                  onChangeTemplate
                    ? "cursor-move hover:ring-2 hover:ring-accent"
                    : ""
                }`}
              >
                {template.top_text.uppercase
                  ? effectiveTopText.toUpperCase()
                  : effectiveTopText}
              </div>
            )}

            {effectiveBottomLayer.enabled && (
              <div
                onPointerDown={(e) => beginDrag(e, "bottom")}
                style={{
                  left: `${effectiveBottomLayer.x_pct}%`,
                  top: `${effectiveBottomLayer.y_pct}%`,
                  maxWidth: `${effectiveBottomLayer.max_width_pct}%`,
                  width: effectiveBottomLayer.box_fit_text ? "max-content" : undefined,
                  transform: "translate(-50%, -50%)",
                  backgroundColor: effectiveBottomLayer.box_enabled
                    ? hexToRgba(
                        effectiveBottomLayer.box_color,
                        effectiveBottomLayer.box_opacity
                      )
                    : "transparent",
                  border:
                    effectiveBottomLayer.box_enabled &&
                    (effectiveBottomLayer.box_border_width || 0) > 0
                      ? `${Math.max(1, Math.round((effectiveBottomLayer.box_border_width || 0) * previewScale))}px solid ${effectiveBottomLayer.box_border_color || "#FFFFFF"}`
                      : "none",
                  borderRadius: `${Math.round(effectiveBottomLayer.box_radius * previewScale)}px`,
                  padding: effectiveBottomLayer.box_fit_text
                    ? `${Math.max(2, Math.round(effectiveBottomLayer.font_size * 0.14 * previewScale))}px ${Math.max(4, Math.round(effectiveBottomLayer.font_size * 0.22 * previewScale))}px`
                    : `${Math.max(3, Math.round(effectiveBottomLayer.box_padding_y * previewScale))}px ${Math.max(6, Math.round(effectiveBottomLayer.box_padding_x * previewScale))}px`,
                  color: effectiveBottomLayer.text_color,
                  fontSize: `${Math.max(8, Math.round(effectiveBottomLayer.font_size * previewScale))}px`,
                  lineHeight: effectiveBottomLayer.line_height,
                  textAlign: effectiveBottomLayer.align as "left" | "center" | "right",
                  textShadow: effectiveBottomLayer.shadow_enabled
                    ? `1px 1px 2px ${effectiveBottomLayer.shadow_color}`
                    : "none",
                }}
                className={`absolute z-20 font-bold break-words ${
                  onChangeTemplate
                    ? "cursor-move hover:ring-2 hover:ring-accent"
                    : ""
                }`}
              >
                {effectiveBottomLayer.uppercase
                  ? effectiveBottomText.toUpperCase()
                  : effectiveBottomText}
              </div>
            )}

            {template.watermark.enabled && (
              <div
                onPointerDown={(e) => beginDrag(e, "watermark")}
                style={{
                  left: `${template.watermark.x_pct}%`,
                  top: `${template.watermark.y_pct}%`,
                  transform: "translate(-50%, -50%)",
                  color: template.watermark.text_color,
                  fontSize: `${Math.max(8, Math.round(template.watermark.font_size * previewScale))}px`,
                }}
                className={`absolute z-20 font-semibold opacity-85 ${
                  onChangeTemplate
                    ? "cursor-move hover:ring-1 hover:ring-white/60"
                    : ""
                }`}
              >
                {template.watermark.text || "@channel"}
              </div>
            )}

            {subtitlesVisible && (
              <div
                onPointerDown={(e) => beginDrag(e, "sub")}
                style={{
                  left: "50%",
                  top: `${template.subtitle_style.y_pct}%`,
                  transform: "translate(-50%, -50%)",
                  fontSize: `${Math.max(10, Math.round(template.subtitle_style.font_size * previewScale))}px`,
                  textShadow: `0 0 4px ${template.subtitle_style.outline_color}, 1px 1px 2px #000`,
                }}
                className={`absolute z-20 font-extrabold whitespace-nowrap px-2 py-0.5 rounded ${
                  onChangeTemplate
                    ? "cursor-ns-resize hover:ring-1 hover:ring-yellow-400"
                    : ""
                }`}
              >
                <span style={{ color: template.subtitle_style.primary_color }}>
                  {template.subtitle_style.uppercase
                    ? t("preview.subWord1").toUpperCase()
                    : t("preview.subWord1")}
                </span>
                <span style={{ color: template.subtitle_style.highlight_color }}>
                  {template.subtitle_style.uppercase
                    ? t("preview.subWord2").toUpperCase()
                    : t("preview.subWord2")}
                </span>
                <span style={{ color: template.subtitle_style.primary_color }}>
                  {template.subtitle_style.uppercase
                    ? t("preview.subWord3").toUpperCase()
                    : t("preview.subWord3")}
                </span>
              </div>
            )}
          </>
        )}

        {/* CapCut-style Alignment Crosshairs & Magnetic Snap Lines (ONLY visible while dragging) */}
        {snapState.active && (
          <div className="pointer-events-none absolute inset-0 z-40">
            {/* Subtle canvas center reference crosshair */}
            <div
              className="absolute top-0 bottom-0 left-1/2 -translate-x-1/2 border-l border-dashed border-white/25"
            />
            <div
              className="absolute left-0 right-0 top-1/2 -translate-y-1/2 border-t border-dashed border-white/25"
            />

            {/* Active Element Vertical Guide Line */}
            <div
              style={{ left: `${snapState.xPct}%` }}
              className={`absolute top-0 bottom-0 -translate-x-1/2 ${
                snapState.snappedX !== null
                  ? "w-[1.5px] bg-accent-cyan shadow-[0_0_8px_#25f4ee]"
                  : "w-px bg-rose-400/75"
              }`}
            />

            {/* Active Element Horizontal Guide Line */}
            <div
              style={{ top: `${snapState.yPct}%` }}
              className={`absolute left-0 right-0 -translate-y-1/2 ${
                snapState.snappedY !== null
                  ? "h-[1.5px] bg-accent-cyan shadow-[0_0_8px_#25f4ee]"
                  : "h-px bg-rose-400/75"
              }`}
            />

            {/* Live Coordinate & Snap Readout Pill */}
            <div className="absolute top-2.5 right-2.5 px-2 py-0.5 rounded-md bg-black/80 border border-accent-cyan/60 text-[10px] font-mono text-white flex items-center gap-1.5 shadow-lg">
              <span className="text-accent-cyan font-bold">{snapState.label}</span>
              <span>
                X:{snapState.xPct.toFixed(1)}% Y:{snapState.yPct.toFixed(1)}%
              </span>
              {(snapState.snappedX !== null || snapState.snappedY !== null) && (
                <span className="px-1 rounded bg-accent-cyan/25 text-accent-cyan font-bold">
                  SNAP
                </span>
              )}
            </div>
          </div>
        )}

        {showSafeZone && (
          <div className="pointer-events-none absolute inset-0 z-30">
            <div className="absolute right-2 bottom-20 flex flex-col items-center gap-3 opacity-40">
              <div className="w-6 h-6 rounded-full border border-white/70 bg-white/10" />
              <div className="w-5 h-5 rounded-full border border-white/70 bg-white/10" />
              <div className="w-5 h-5 rounded-full border border-white/70 bg-white/10" />
              <div className="w-5 h-5 rounded-full border border-white/70 bg-white/10" />
            </div>
            <div className="absolute left-3 right-12 bottom-3 h-10 rounded border border-dashed border-white/30 bg-black/20 flex items-center px-2 text-[9px] text-white/50">
              {t("preview.safeAreaLabel")}
            </div>
          </div>
        )}
      </div>

      {onChangeTemplate && (
        <p className="text-[11px] text-slate-400 text-center leading-snug">
          {t("preview.dragHint")}
        </p>
      )}
    </div>
  );
};

function hexToRgba(hex: string, opacity: number): string {
  const clean = hex.replace("#", "").trim();
  if (clean.length !== 6) return `rgba(0,0,0,${opacity})`;
  const r = parseInt(clean.slice(0, 2), 16);
  const g = parseInt(clean.slice(2, 4), 16);
  const b = parseInt(clean.slice(4, 6), 16);
  return `rgba(${r}, ${g}, ${b}, ${Math.min(1, Math.max(0, opacity))})`;
}
