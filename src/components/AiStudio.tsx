import React, { useState } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import {
  ArrowRight,
  CheckCircle2,
  ClipboardCopy,
  ClipboardPaste,
  Download,
  FileJson,
  FolderOpen,
  Layers,
  Play,
  Plus,
  Sparkles,
  Trash2,
  Wand2,
  XCircle,
} from "lucide-react";
import { api, parseTimeInput } from "../api";
import { useI18n } from "../i18n";
import type { AiCutSuggestion, AppConfig, RenderJob } from "../types";

interface AiStudioProps {
  config: AppConfig;
  onLoadIntoEditor: (job: RenderJob) => void;
  onQueued: () => void;
  onNotify: (msg: string, isError?: boolean) => void;
}

interface BatchItem {
  id: string;
  url: string;
  customName: string;
  status: "idle" | "analyzing" | "done" | "error";
  error?: string;
  result?: AiCutSuggestion;
  exportedPath?: string;
  queued?: boolean;
}

export const AiStudio: React.FC<AiStudioProps> = ({
  config,
  onLoadIntoEditor,
  onQueued,
  onNotify,
}) => {
  const { t } = useI18n();
  const [urlsText, setUrlsText] = useState("");
  const [rawTranscript, setRawTranscript] = useState("");
  const [pasteAiOutput, setPasteAiOutput] = useState("");
  const [showPasteBox, setShowPasteBox] = useState(false);

  const [targetLang, setTargetLang] = useState("Vietnamese");
  const [countMode, setCountMode] = useState<"auto" | "fixed">("auto");
  const [partCount, setPartCount] = useState(6);
  const [partLabel, setPartLabel] = useState("PHẦN");
  const [forceVideoMode, setForceVideoMode] = useState(false);
  const [customPrompt, setCustomPrompt] = useState(config.ai.default_cut_prompt);

  // Output & Pipeline configuration
  const [exportFormat, setExportFormat] = useState<"v1" | "v2" | "v3">("v1");
  const [colorMode, setColorMode] = useState<"default" | "random" | "channel">("random");
  const [selectedChannel, setSelectedChannel] = useState<string>(
    Object.keys(config.channels)[0] || ""
  );
  const [exportDir, setExportDir] = useState<string>(
    config.watcher.watch_dirs[0]?.todo_dir || ""
  );
  const [autoSaveJson, setAutoSaveJson] = useState(false);
  const [autoRenderClips, setAutoRenderClips] = useState(false);

  const [items, setItems] = useState<BatchItem[]>([]);
  const [selectedItemId, setSelectedItemId] = useState<string | null>(null);
  const [runningBatch, setRunningBatch] = useState(false);

  const selectedItem = items.find((i) => i.id === selectedItemId) || items[0] || null;

  const parseInputUrls = (): BatchItem[] => {
    const lines = urlsText
      .split(/\r?\n/)
      .map((l) => l.trim())
      .filter(Boolean);
    return lines.map((line, idx) => {
      const [urlPart, namePart] = line.split("|").map((s) => s.trim());
      return {
        id: crypto.randomUUID(),
        url: urlPart || "",
        customName: namePart || `clip_${String(idx + 1).padStart(2, "0")}`,
        status: "idle" as const,
      };
    });
  };

  const makeStyleCodes = () => {
    if (colorMode === "random") {
      const r = () => String(1 + Math.floor(Math.random() * 10));
      return { font: r(), color: r(), bg: r() };
    }
    if (colorMode === "channel" && selectedChannel && config.channels[selectedChannel]) {
      const st = config.channels[selectedChannel].default_style;
      return { font: st.font, color: st.color, bg: st.bg };
    }
    return { font: "1", color: "1", bg: "2" };
  };

  const buildRenderJobFromItem = (item: BatchItem): RenderJob => {
    const res = item.result;
    const ch = selectedChannel ? config.channels[selectedChannel] : undefined;
    const style = makeStyleCodes();
    const cuts = (res?.cuts || []).map((c) => ({
      start_sec: parseTimeInput(c.start),
      end_sec: parseTimeInput(c.end),
      title_bottom: c.title_bottom,
      flip: false,
      speed_override: null,
    }));

    const cleanName = (
      item.customName ||
      res?.title_top ||
      "ai_video"
    )
      .replace(/[^a-zA-Z0-9_-]+/g, "_")
      .slice(0, 48);

    return {
      id: crypto.randomUUID(),
      name: cleanName || "ai_video",
      source_format: exportFormat,
      source_json_path: item.exportedPath || null,
      watch_done_dir: null,
      watch_failed_dir: null,
      source_video: item.url,
      channel_id: ch ? selectedChannel : null,
      template_id:
        ch?.default_template ||
        (exportFormat === "v2"
          ? "tem2"
          : exportFormat === "v3"
          ? "viral_blur"
          : "v1_classic"),
      template_override: null,
      bg_code: ch?.default_bg_code || null,
      hook_video: ch?.default_hook_video || null,
      outro_video: ch?.default_outro_video || null,
      crop_ratio: ch?.default_crop || (exportFormat === "v2" ? "4:3" : "16:9"),
      speed_factor: ch?.default_speed || 1.0,
      auto_sub: ch?.default_auto_sub || false,
      sub_language: targetLang === "auto" ? null : targetLang,
      title_top: res?.title_top || "",
      title_bottom: res?.cuts[0]?.title_bottom || "",
      legacy_font: style.font,
      legacy_text_color: style.color,
      legacy_bg_color: style.bg,
      cuts,
      concat_cuts: exportFormat === "v2",
      output_dir_override: null,
      status: "pending",
      progress: 0,
      stage: "Queued",
      current_part: 0,
      total_parts: exportFormat === "v2" ? 1 : cuts.length,
      fps: 0,
      speed_x: 0,
      eta_sec: null,
      error: null,
      output_files: [],
      created_at: new Date().toISOString(),
      finished_at: null,
    };
  };

  const handleRunAnalysis = async () => {
    let workingList = parseInputUrls();
    if (workingList.length === 0 && rawTranscript.trim()) {
      workingList = [
        {
          id: crypto.randomUUID(),
          url: "",
          customName: "manual_transcript",
          status: "idle",
        },
      ];
    }
    if (workingList.length === 0) {
      onNotify(t("ai.msgNeedInput"), true);
      return;
    }

    setItems(workingList);
    setSelectedItemId(workingList[0].id);
    setRunningBatch(true);

    const exactCount = countMode === "fixed" ? partCount : 0;
    let okCount = 0;
    let queuedCount = 0;

    for (let i = 0; i < workingList.length; i++) {
      const current = workingList[i];
      setItems((prev) =>
        prev.map((x) =>
          x.id === current.id ? { ...x, status: "analyzing", error: undefined } : x
        )
      );

      try {
        const suggestion = await api.aiGenerateCuts(
          current.url,
          workingList.length === 1 ? rawTranscript : "",
          customPrompt,
          targetLang,
          exactCount,
          forceVideoMode,
          partLabel
        );

        const updatedItem: BatchItem = {
          ...current,
          status: "done",
          result: suggestion,
        };
        okCount += 1;

        // Optional Step A in pipeline: auto-save JSON to folder
        if (autoSaveJson && exportDir.trim()) {
          try {
            const jobObj = buildRenderJobFromItem(updatedItem);
            const written = await api.aiExportBatchJson(
              [jobObj],
              exportFormat,
              exportDir.trim()
            );
            if (written[0]) updatedItem.exportedPath = written[0];
          } catch (saveErr) {
            onNotify(`${t("editor.msgExportFailed")}: ${String(saveErr)}`, true);
          }
        }

        // Optional Step B in pipeline: auto-enqueue into GPU Render Queue
        if (autoRenderClips && updatedItem.url.trim()) {
          try {
            const jobObj = buildRenderJobFromItem(updatedItem);
            await api.enqueueJob(jobObj);
            updatedItem.queued = true;
            queuedCount += 1;
          } catch (qErr) {
            onNotify(`${t("editor.msgQueueFailed")}: ${String(qErr)}`, true);
          }
        }

        setItems((prev) =>
          prev.map((x) => (x.id === current.id ? updatedItem : x))
        );
        setSelectedItemId(current.id);
      } catch (err) {
        setItems((prev) =>
          prev.map((x) =>
            x.id === current.id
              ? { ...x, status: "error", error: String(err) }
              : x
          )
        );
      }
    }

    setRunningBatch(false);
    if (queuedCount > 0) {
      onNotify(
        `${t("ai.msgPipelineDone")}: ${okCount}/${workingList.length} JSON, ${queuedCount} render`
      );
      onQueued();
    } else if (okCount > 0) {
      onNotify(`${t("ai.msgGenerated")}: ${okCount}/${workingList.length}`);
    } else {
      onNotify(t("ai.msgGenFailed"), true);
    }
  };

  const handleCopyPrompt = async () => {
    try {
      const text = await api.aiBuildCopyablePrompt(
        customPrompt,
        targetLang,
        countMode === "fixed" ? partCount : 0,
        true
      );
      await navigator.clipboard.writeText(text);
      onNotify(t("ai.msgCopiedPrompt"));
    } catch (err) {
      onNotify(String(err), true);
    }
  };

  const handleParsePastedText = async () => {
    if (!pasteAiOutput.trim()) return;
    try {
      const parsed = await api.aiParseSegmentsText(pasteAiOutput);
      const firstUrl =
        urlsText
          .split(/\r?\n/)
          .map((l) => l.split("|")[0].trim())
          .find(Boolean) || "";
      const newItem: BatchItem = {
        id: crypto.randomUUID(),
        url: firstUrl,
        customName: parsed.title_top || "parsed_ai",
        status: "done",
        result: parsed,
      };
      setItems((prev) => [newItem, ...prev]);
      setSelectedItemId(newItem.id);
      setPasteAiOutput("");
      setShowPasteBox(false);
      onNotify(`${t("ai.msgParsedCount")}: ${parsed.cuts.length}`);
    } catch (err) {
      onNotify(`${t("ai.msgParseFailed")}: ${String(err)}`, true);
    }
  };

  const pickExportFolder = async () => {
    const picked = await open({ directory: true, multiple: false });
    if (typeof picked === "string") setExportDir(picked);
  };

  const handleExportSingleJson = async (item: BatchItem) => {
    if (!item.result) return;
    const job = buildRenderJobFromItem(item);
    const outPath = await save({
      defaultPath: `${job.name}.json`,
      filters: [{ name: "JSON File", extensions: ["json"] }],
    });
    if (!outPath) return;
    try {
      await api.exportJobJson(job, exportFormat, outPath);
      onNotify(`${t("editor.msgExported")} ${exportFormat.toUpperCase()}: ${outPath}`);
    } catch (err) {
      onNotify(`${t("editor.msgExportFailed")}: ${String(err)}`, true);
    }
  };

  const handleExportAllToFolder = async () => {
    const ready = items.filter((i) => i.status === "done" && i.result);
    if (ready.length === 0) return;
    let targetFolder = exportDir.trim();
    if (!targetFolder) {
      const picked = await open({ directory: true, multiple: false });
      if (typeof picked !== "string") return;
      targetFolder = picked;
      setExportDir(picked);
    }
    try {
      const jobs = ready.map(buildRenderJobFromItem);
      const files = await api.aiExportBatchJson(jobs, exportFormat, targetFolder);
      onNotify(`${t("ai.msgBatchExported")}: ${files.length} JSON -> ${targetFolder}`);
    } catch (err) {
      onNotify(`${t("editor.msgExportFailed")}: ${String(err)}`, true);
    }
  };

  const handleQueueItems = async (targetItems: BatchItem[]) => {
    const ready = targetItems.filter(
      (i) => i.status === "done" && i.result && i.url.trim()
    );
    if (ready.length === 0) {
      onNotify(t("ai.msgNeedUrlQueue"), true);
      return;
    }
    for (const item of ready) {
      await api.enqueueJob(buildRenderJobFromItem(item));
    }
    onNotify(`${t("ai.msgQueued")}: ${ready.length}`);
    onQueued();
  };

  const handleCopyPipe = async (item: BatchItem) => {
    if (!item.result) return;
    const pipe =
      item.result.pipe_text ||
      `Name: ${item.result.title_top} | ` +
        item.result.cuts
          .map(
            (c, i) =>
              `start_${i + 1}: ${c.start} | end_${i + 1}: ${c.end} | title_bottom_${i + 1}: ${c.title_bottom}`
          )
          .join(" | ");
    await navigator.clipboard.writeText(pipe);
    onNotify(t("ai.msgCopiedPipe"));
  };

  const updateSelectedResult = (updater: (res: AiCutSuggestion) => AiCutSuggestion) => {
    if (!selectedItem || !selectedItem.result) return;
    setItems((prev) =>
      prev.map((x) =>
        x.id === selectedItem.id && x.result
          ? { ...x, result: updater(x.result) }
          : x
      )
    );
  };

  const doneCount = items.filter((i) => i.status === "done").length;

  return (
    <div className="h-full grid grid-cols-1 lg:grid-cols-[440px_1fr] gap-4 overflow-hidden">
      {/* Left: Video-to-JSON Prompt & Pipeline Controls */}
      <div className="studio-card overflow-y-auto space-y-3.5 pr-2">
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Sparkles className="w-4 h-4 text-accent-cyan" />
            <h2 className="text-sm font-bold text-white">{t("ai.title")}</h2>
          </div>
          <span className="text-[10px] font-mono px-2 py-0.5 rounded bg-surface-900 border border-surface-700 text-accent-cyan">
            {config.ai.gemini_model}
          </span>
        </div>

        {/* Multi-URL Input */}
        <div>
          <label className="text-[11px] text-slate-400 block mb-1">
            {t("ai.batchUrlLabel")}
          </label>
          <textarea
            rows={3}
            className="studio-input font-mono text-xs"
            value={urlsText}
            onChange={(e) => setUrlsText(e.target.value)}
            placeholder={t("ai.batchUrlPlaceholder")}
          />
        </div>

        {/* Language, Segment Count, Part Prefix */}
        <div className="grid grid-cols-3 gap-2">
          <div>
            <label className="text-[10px] text-slate-400 block mb-1">
              {t("ai.outputLang")}
            </label>
            <select
              className="studio-select text-xs"
              value={targetLang}
              onChange={(e) => setTargetLang(e.target.value)}
            >
              <option value="Vietnamese">{t("editor.langVi")}</option>
              <option value="Spanish">{t("editor.langEs")}</option>
              <option value="English">{t("editor.langEn")}</option>
              <option value="French">{t("editor.langFr")}</option>
              <option value="auto">{t("ai.langAuto")}</option>
            </select>
          </div>

          <div>
            <label className="text-[10px] text-slate-400 block mb-1">
              {t("ai.segmentCountMode")}
            </label>
            <div className="flex gap-1">
              <select
                className="studio-select text-xs flex-1"
                value={countMode}
                onChange={(e) =>
                  setCountMode(e.target.value as "auto" | "fixed")
                }
              >
                <option value="auto">{t("ai.countAuto")}</option>
                <option value="fixed">{t("ai.countFixed")}</option>
              </select>
              {countMode === "fixed" && (
                <input
                  type="number"
                  min={2}
                  max={20}
                  className="studio-input w-12 text-xs text-center px-1"
                  value={partCount}
                  onChange={(e) =>
                    setPartCount(Math.max(2, parseInt(e.target.value, 10) || 2))
                  }
                />
              )}
            </div>
          </div>

          <div>
            <label className="text-[10px] text-slate-400 block mb-1">
              {t("ai.partLabelField")}
            </label>
            <input
              className="studio-input text-xs"
              value={partLabel}
              onChange={(e) => setPartLabel(e.target.value)}
              placeholder="PHẦN / PARTE"
            />
          </div>
        </div>

        {/* Export JSON & Pipeline Automation Box */}
        <div className="rounded-xl bg-surface-900/90 border border-surface-700/80 p-3 space-y-2.5">
          <div className="flex items-center gap-1.5 text-[11px] font-semibold text-accent-cyan uppercase tracking-wider">
            <Layers className="w-3.5 h-3.5" />
            {t("ai.pipelineSection")}
          </div>

          <div className="grid grid-cols-3 gap-2">
            <div>
              <label className="text-[10px] text-slate-400 block mb-1">
                {t("ai.exportFormat")}
              </label>
              <select
                className="studio-select text-xs py-1"
                value={exportFormat}
                onChange={(e) =>
                  setExportFormat(e.target.value as "v1" | "v2" | "v3")
                }
              >
                <option value="v1">JSON V1</option>
                <option value="v2">JSON V2</option>
                <option value="v3">JSON V3</option>
              </select>
            </div>
            <div>
              <label className="text-[10px] text-slate-400 block mb-1">
                {t("ai.colorStyleMode")}
              </label>
              <select
                className="studio-select text-xs py-1"
                value={colorMode}
                onChange={(e) =>
                  setColorMode(e.target.value as "default" | "random" | "channel")
                }
              >
                <option value="random">{t("ai.colorRandom")}</option>
                <option value="default">{t("ai.colorDefault")}</option>
                <option value="channel">{t("ai.colorChannel")}</option>
              </select>
            </div>
            <div>
              <label className="text-[10px] text-slate-400 block mb-1">
                {t("editor.channelPreset")}
              </label>
              <select
                className="studio-select text-xs py-1"
                value={selectedChannel}
                onChange={(e) => setSelectedChannel(e.target.value)}
              >
                <option value="">-- None --</option>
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
          </div>

          <div>
            <label className="text-[10px] text-slate-400 block mb-1">
              {t("ai.exportFolderLabel")}
            </label>
            <div className="flex gap-1.5">
              <input
                className="studio-input flex-1 text-xs font-mono py-1"
                value={exportDir}
                onChange={(e) => setExportDir(e.target.value)}
                placeholder="JSON_V1\CAN_LAM..."
              />
              <button
                type="button"
                onClick={pickExportFolder}
                className="studio-btn-ghost px-2 py-1"
              >
                <FolderOpen className="w-3.5 h-3.5" />
              </button>
            </div>
          </div>

          <div className="space-y-1.5 pt-1 border-t border-surface-800">
            <label className="flex items-center gap-2 text-xs text-slate-200 cursor-pointer">
              <input
                type="checkbox"
                checked={autoSaveJson}
                onChange={(e) => setAutoSaveJson(e.target.checked)}
                className="accent-accent-cyan"
              />
              {t("ai.autoSaveJsonToggle")}
            </label>
            <label className="flex items-center gap-2 text-xs text-emerald-300 font-medium cursor-pointer">
              <input
                type="checkbox"
                checked={autoRenderClips}
                onChange={(e) => setAutoRenderClips(e.target.checked)}
                className="accent-accent"
              />
              {t("ai.autoRenderToggle")}
            </label>
            <label className="flex items-center gap-2 text-[11px] text-slate-400 cursor-pointer">
              <input
                type="checkbox"
                checked={forceVideoMode}
                onChange={(e) => setForceVideoMode(e.target.checked)}
                className="accent-accent"
              />
              {t("ai.forceVideoMode")}
            </label>
          </div>
        </div>

        {/* Prompt Editor */}
        <div>
          <div className="flex items-center justify-between mb-1">
            <label className="text-[11px] text-slate-400">
              {t("ai.promptLabel")}
            </label>
            <div className="flex items-center gap-1.5">
              <button
                type="button"
                onClick={handleCopyPrompt}
                className="text-[11px] text-accent-cyan hover:underline inline-flex items-center gap-1"
              >
                <ClipboardCopy className="w-3 h-3" />
                {t("ai.copyPrompt")}
              </button>
              <button
                type="button"
                onClick={() => setShowPasteBox((v) => !v)}
                className="text-[11px] text-amber-300 hover:underline inline-flex items-center gap-1"
              >
                <ClipboardPaste className="w-3 h-3" />
                {t("ai.pasteExternal")}
              </button>
            </div>
          </div>
          <textarea
            rows={4}
            className="studio-input text-xs"
            value={customPrompt}
            onChange={(e) => setCustomPrompt(e.target.value)}
          />
        </div>

        {/* Optional Paste External Browser AI Output (Pipe / JSON / Table / Lines) */}
        {showPasteBox && (
          <div className="rounded-lg bg-surface-900 border border-amber-500/40 p-2.5 space-y-2">
            <label className="text-[11px] text-amber-300 font-medium block">
              {t("ai.pasteBoxHint")}
            </label>
            <textarea
              rows={3}
              className="studio-input font-mono text-xs"
              value={pasteAiOutput}
              onChange={(e) => setPasteAiOutput(e.target.value)}
              placeholder="Name: ... | start_1: 00:46 | end_1: 02:46 | title_bottom_1: ..."
            />
            <button
              type="button"
              onClick={handleParsePastedText}
              className="studio-btn-cyan w-full"
            >
              <FileJson className="w-3.5 h-3.5" />
              {t("ai.parseBtn")}
            </button>
          </div>
        )}

        {/* Optional Manual Transcript */}
        <details className="text-xs text-slate-400">
          <summary className="cursor-pointer hover:text-slate-200 select-none">
            {t("ai.rawTranscriptLabel")}
          </summary>
          <textarea
            rows={3}
            className="studio-input font-mono text-xs mt-1.5"
            value={rawTranscript}
            onChange={(e) => setRawTranscript(e.target.value)}
            placeholder={t("ai.rawTranscriptPlaceholder")}
          />
        </details>

        <button
          type="button"
          onClick={handleRunAnalysis}
          disabled={runningBatch}
          className="studio-btn-primary w-full py-2.5 text-sm"
        >
          <Wand2 className="w-4 h-4" />
          {runningBatch
            ? t("ai.generating")
            : autoRenderClips
            ? t("ai.runFullPipelineBtn")
            : t("ai.generateBtn")}
        </button>
      </div>

      {/* Right: Batch Results, JSON Export & Cut Editor */}
      <div className="studio-card flex flex-col overflow-hidden gap-3">
        {/* Top Batch Action Bar */}
        <div className="flex flex-wrap items-center justify-between gap-2 pb-2.5 border-b border-surface-700 shrink-0">
          <div className="flex items-center gap-2">
            <FileJson className="w-4 h-4 text-accent-cyan" />
            <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-300">
              {t("ai.storyboardTitle")} ({doneCount}/{items.length})
            </h3>
          </div>
          {doneCount > 0 && (
            <div className="flex flex-wrap gap-1.5">
              <button
                type="button"
                onClick={handleExportAllToFolder}
                className="studio-btn-ghost"
              >
                <Download className="w-3.5 h-3.5 text-accent-cyan" />
                {t("ai.exportAllJson")} ({doneCount})
              </button>
              <button
                type="button"
                onClick={() => handleQueueItems(items)}
                className="studio-btn-primary"
              >
                <Play className="w-3.5 h-3.5 fill-current" />
                {t("ai.queueAllRender")} ({doneCount})
              </button>
            </div>
          )}
        </div>

        {items.length === 0 ? (
          <div className="flex-1 flex flex-col items-center justify-center text-center text-slate-400 px-8">
            <Sparkles className="w-10 h-10 text-surface-600 mb-2" />
            <div className="text-sm font-medium text-slate-300">
              {t("ai.emptyTitle")}
            </div>
            <p className="text-xs mt-1 max-w-md">{t("ai.emptyDesc")}</p>
          </div>
        ) : (
          <div className="flex-1 flex flex-col gap-3 overflow-hidden">
            {/* Batch Items Strip */}
            <div className="flex gap-2 overflow-x-auto pb-1 shrink-0">
              {items.map((it) => (
                <button
                  key={it.id}
                  type="button"
                  onClick={() => setSelectedItemId(it.id)}
                  className={`px-3 py-1.5 rounded-lg border text-left min-w-[160px] max-w-[220px] shrink-0 transition-colors ${
                    selectedItem?.id === it.id
                      ? "bg-accent/15 border-accent text-white"
                      : "bg-surface-900 border-surface-700 text-slate-300 hover:border-surface-500"
                  }`}
                >
                  <div className="flex items-center justify-between gap-1 text-xs font-semibold">
                    <span className="truncate">{it.customName}</span>
                    {it.status === "done" && (
                      <CheckCircle2 className="w-3.5 h-3.5 text-emerald-400 shrink-0" />
                    )}
                    {it.status === "error" && (
                      <XCircle className="w-3.5 h-3.5 text-rose-400 shrink-0" />
                    )}
                    {it.status === "analyzing" && (
                      <span className="w-2.5 h-2.5 rounded-full bg-accent-cyan animate-ping shrink-0" />
                    )}
                  </div>
                  <div className="text-[10px] font-mono text-slate-400 truncate mt-0.5">
                    {it.status === "done"
                      ? `${it.result?.cuts.length ?? 0} cuts${it.queued ? " | QUEUED" : ""}`
                      : it.status === "error"
                      ? "Error"
                      : it.status}
                  </div>
                </button>
              ))}
            </div>

            {/* Selected Item Detail */}
            {selectedItem && (
              <div className="flex-1 overflow-y-auto space-y-3 pr-1">
                {selectedItem.status === "error" && (
                  <div className="p-3 rounded-lg bg-rose-950/60 border border-rose-700 text-xs text-rose-200 font-mono">
                    {selectedItem.error}
                  </div>
                )}

                {selectedItem.status === "analyzing" && (
                  <div className="p-6 text-center text-xs text-accent-cyan">
                    {t("ai.generating")}
                  </div>
                )}

                {selectedItem.result && (
                  <>
                    <div className="flex flex-wrap items-center justify-between gap-2 bg-surface-900/80 border border-surface-700 rounded-lg p-2.5">
                      <div className="text-[11px] font-mono text-slate-400">
                        Mode:{" "}
                        <span className="text-accent-cyan">
                          {selectedItem.result.mode_used || "gemini"}
                        </span>
                        {selectedItem.exportedPath && (
                          <span className="ml-2 text-emerald-400">
                            | Saved: {selectedItem.exportedPath}
                          </span>
                        )}
                      </div>
                      <div className="flex flex-wrap gap-1.5">
                        <button
                          type="button"
                          onClick={() => handleCopyPipe(selectedItem)}
                          className="studio-btn-ghost px-2 py-1 text-[11px]"
                        >
                          <ClipboardCopy className="w-3 h-3" />
                          Pipe
                        </button>
                        <button
                          type="button"
                          onClick={() => handleExportSingleJson(selectedItem)}
                          className="studio-btn-ghost px-2 py-1 text-[11px]"
                        >
                          <Download className="w-3 h-3 text-accent-cyan" />
                          JSON {exportFormat.toUpperCase()}
                        </button>
                        <button
                          type="button"
                          onClick={() =>
                            onLoadIntoEditor(buildRenderJobFromItem(selectedItem))
                          }
                          className="studio-btn-cyan px-2 py-1 text-[11px]"
                        >
                          {t("ai.openInEditor")}
                          <ArrowRight className="w-3 h-3" />
                        </button>
                        <button
                          type="button"
                          onClick={() => handleQueueItems([selectedItem])}
                          className="studio-btn-primary px-2 py-1 text-[11px]"
                        >
                          <Play className="w-3 h-3 fill-current" />
                          {t("ai.queueNow")}
                        </button>
                      </div>
                    </div>

                    <div className="grid grid-cols-1 md:grid-cols-2 gap-2.5">
                      <div>
                        <label className="text-[11px] text-slate-400 block mb-1">
                          {t("ai.seriesHeadline")}
                        </label>
                        <input
                          className="studio-input font-semibold text-xs"
                          value={selectedItem.result.title_top}
                          onChange={(e) =>
                            updateSelectedResult((r) => ({
                              ...r,
                              title_top: e.target.value,
                            }))
                          }
                        />
                      </div>
                      <div>
                        <label className="text-[11px] text-slate-400 block mb-1">
                          {t("editor.jobName")}
                        </label>
                        <input
                          className="studio-input font-mono text-xs"
                          value={selectedItem.customName}
                          onChange={(e) =>
                            setItems((prev) =>
                              prev.map((x) =>
                                x.id === selectedItem.id
                                  ? { ...x, customName: e.target.value }
                                  : x
                              )
                            )
                          }
                        />
                      </div>
                    </div>

                    <div className="space-y-1.5">
                      <div className="flex items-center justify-between">
                        <span className="text-[11px] text-slate-400 font-semibold">
                          {t("editor.segmentsTitle")} (
                          {selectedItem.result.cuts.length})
                        </span>
                        <button
                          type="button"
                          onClick={() =>
                            updateSelectedResult((r) => ({
                              ...r,
                              cuts: [
                                ...r.cuts,
                                {
                                  start: "00:00",
                                  end: "01:30",
                                  title_bottom: `${partLabel} ${r.cuts.length + 1}: `,
                                },
                              ],
                            }))
                          }
                          className="studio-btn-ghost px-2 py-0.5 text-[11px]"
                        >
                          <Plus className="w-3 h-3" />
                          {t("editor.addSegment")}
                        </button>
                      </div>

                      {selectedItem.result.cuts.map((c, idx) => {
                        const spd =
                          (selectedChannel
                            ? config.channels[selectedChannel]?.default_speed
                            : 1.0) || 1.0;
                        const realSec = Math.max(
                          0,
                          (parseTimeInput(c.end) - parseTimeInput(c.start)) /
                            Math.max(0.25, spd)
                        );
                        const crpPass = realSec >= 60.0;
                        return (
                        <div
                          key={idx}
                          className="grid grid-cols-[64px_64px_66px_1fr_28px] gap-1.5 p-2 rounded-lg bg-surface-900 border border-surface-700 items-center"
                        >
                          <input
                            className="studio-input text-xs font-mono px-2 py-1"
                            value={c.start}
                            onChange={(e) =>
                              updateSelectedResult((r) => {
                                const next = [...r.cuts];
                                next[idx] = { ...next[idx], start: e.target.value };
                                return { ...r, cuts: next };
                              })
                            }
                          />
                          <input
                            className="studio-input text-xs font-mono px-2 py-1"
                            value={c.end}
                            onChange={(e) =>
                              updateSelectedResult((r) => {
                                const next = [...r.cuts];
                                next[idx] = { ...next[idx], end: e.target.value };
                                return { ...r, cuts: next };
                              })
                            }
                          />
                          <span
                            className={`px-1.5 py-1 rounded text-[10px] font-mono text-center border ${
                              crpPass
                                ? "bg-emerald-500/15 text-emerald-300 border-emerald-500/40"
                                : "bg-amber-500/15 text-amber-300 border-amber-500/40"
                            }`}
                          >
                            {realSec.toFixed(0)}s {crpPass ? "CRP" : "<60s"}
                          </span>
                          <input
                            className="studio-input text-xs px-2 py-1"
                            value={c.title_bottom}
                            onChange={(e) =>
                              updateSelectedResult((r) => {
                                const next = [...r.cuts];
                                next[idx] = {
                                  ...next[idx],
                                  title_bottom: e.target.value,
                                };
                                return { ...r, cuts: next };
                              })
                            }
                          />
                          <button
                            type="button"
                            onClick={() =>
                              updateSelectedResult((r) => ({
                                ...r,
                                cuts: r.cuts.filter((_, k) => k !== idx),
                              }))
                            }
                            className="text-slate-400 hover:text-rose-400 p-1"
                          >
                            <Trash2 className="w-3.5 h-3.5" />
                          </button>
                        </div>
                        );
                      })}
                    </div>
                  </>
                )}
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  );
};
