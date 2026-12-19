import React, { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import {
  CalendarClock,
  CheckCircle2,
  Clock,
  FileJson,
  FolderOpen,
  Palette,
  Play,
  Plus,
  Power,
  Save,
  SlidersHorizontal,
  Trash2,
  Upload,
  X,
  Zap,
} from "lucide-react";
import { api, formatEtaDuration } from "../api";
import { useI18n } from "../i18n";
import type { AppConfig, FontEntry, ScheduledTask } from "../types";
import { TemplateStudio } from "./TemplateStudio";

interface SchedulerPanelProps {
  config: AppConfig;
  fonts: FontEntry[];
  schedules: ScheduledTask[];
  onSchedulesChange: (next: ScheduledTask[]) => void;
  onSaveConfig: (next: AppConfig) => Promise<void>;
  onNotify: (msg: string, isError?: boolean) => void;
}

const WEEKDAY_NUMS = [1, 2, 3, 4, 5, 6, 7];

function shortFileName(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

function makeNewTask(): ScheduledTask {
  const today = new Date();
  const ymd = `${today.getFullYear()}-${String(today.getMonth() + 1).padStart(2, "0")}-${String(today.getDate()).padStart(2, "0")}`;
  return {
    id: crypto.randomUUID(),
    name: "Auto Render Batch",
    enabled: true,
    trigger_type: "daily",
    time_hhmm: "01:00",
    date_ymd: ymd,
    days_of_week: [1, 2, 3, 4, 5, 6, 7],
    interval_minutes: 60,
    cron_expr: "0 1 * * *",
    action_type: "scan_watch_folders",
    target_path: "",
    json_files: [],
    channel_override_id: "",
    template_override_id: "",
    sequential_mode: false,
    last_run_at: null,
    last_status: null,
    run_count: 0,
    next_run_at: null,
  };
}

export const SchedulerPanel: React.FC<SchedulerPanelProps> = ({
  config,
  fonts,
  schedules,
  onSchedulesChange,
  onSaveConfig,
  onNotify,
}) => {
  const { t } = useI18n();
  const [editing, setEditing] = useState<ScheduledTask>(makeNewTask);
  const [isEditingExisting, setIsEditingExisting] = useState(false);
  const [cronPreview, setCronPreview] = useState<string | null>(null);
  const [cronError, setCronError] = useState<string | null>(null);
  const [nowMs, setNowMs] = useState(() => Date.now());
  const [saving, setSaving] = useState(false);
  const [canLamCount, setCanLamCount] = useState(0);
  const [showTplModal, setShowTplModal] = useState(false);

  const refreshCanLamCount = () => {
    api
      .listWorkspaceJsons("all", "CAN_LAM")
      .then((list) => setCanLamCount(list.length))
      .catch(() => {});
  };

  useEffect(() => {
    refreshCanLamCount();
    const unlisten = listen("workspace-updated", () => refreshCanLamCount());
    const timer = setInterval(() => setNowMs(Date.now()), 1000);
    return () => {
      clearInterval(timer);
      unlisten.then((fn) => fn());
    };
  }, []);

  useEffect(() => {
    if (editing.trigger_type !== "cron") {
      setCronPreview(null);
      setCronError(null);
      return;
    }
    const timer = setTimeout(async () => {
      try {
        const nextIso = await api.validateCronExpr(editing.cron_expr);
        setCronError(null);
        setCronPreview(
          nextIso ? new Date(nextIso).toLocaleString() : t("scheduler.noUpcoming")
        );
      } catch (err) {
        setCronPreview(null);
        setCronError(String(err));
      }
    }, 220);
    return () => clearTimeout(timer);
  }, [editing.trigger_type, editing.cron_expr]);

  const persistList = async (nextList: ScheduledTask[], toastMsg?: string) => {
    setSaving(true);
    try {
      const saved = await api.saveSchedules(nextList);
      onSchedulesChange(saved);
      if (toastMsg) onNotify(toastMsg);
    } catch (err) {
      onNotify(`${t("scheduler.saveErr")}: ${String(err)}`, true);
    } finally {
      setSaving(false);
    }
  };

  const handleSaveTask = async () => {
    if (!editing.name.trim()) {
      onNotify(t("scheduler.needName"), true);
      return;
    }
    if (
      (editing.action_type === "run_json_folder" ||
        editing.action_type === "run_json_file") &&
      !editing.target_path.trim()
    ) {
      onNotify(t("scheduler.needTarget"), true);
      return;
    }
    if (
      editing.action_type === "run_json_list" &&
      (!editing.json_files || editing.json_files.length === 0)
    ) {
      onNotify(t("scheduler.needJsonList"), true);
      return;
    }
    if (editing.trigger_type === "cron" && cronError) {
      onNotify(cronError, true);
      return;
    }

    const exists = schedules.some((s) => s.id === editing.id);
    const nextList = exists
      ? schedules.map((s) => (s.id === editing.id ? editing : s))
      : [...schedules, editing];
    await persistList(nextList, t("scheduler.savedMsg"));
    setEditing(makeNewTask());
    setIsEditingExisting(false);
  };

  const handleToggleEnabled = async (id: string) => {
    const nextList = schedules.map((s) =>
      s.id === id ? { ...s, enabled: !s.enabled } : s
    );
    await persistList(nextList);
  };

  const handleDelete = async (id: string) => {
    const nextList = schedules.filter((s) => s.id !== id);
    await persistList(nextList, t("scheduler.deletedMsg"));
    if (editing.id === id) {
      setEditing(makeNewTask());
      setIsEditingExisting(false);
    }
  };

  const handleRunNow = async (id: string) => {
    try {
      const msg = await api.runScheduleNow(id);
      onNotify(msg);
    } catch (err) {
      onNotify(`${t("scheduler.runNowErr")}: ${String(err)}`, true);
    }
  };

  const addQuickPreset = async (
    preset: "night_scan" | "every_30m" | "morning_pause"
  ) => {
    const task = makeNewTask();
    if (preset === "night_scan") {
      task.name = t("scheduler.presetNight");
      task.trigger_type = "daily";
      task.time_hhmm = "01:00";
      task.action_type = "scan_watch_folders";
    } else if (preset === "every_30m") {
      task.name = t("scheduler.preset30m");
      task.trigger_type = "interval";
      task.interval_minutes = 30;
      task.action_type = "scan_watch_folders";
    } else {
      task.name = t("scheduler.presetPause");
      task.trigger_type = "daily";
      task.time_hhmm = "08:00";
      task.action_type = "pause_queue";
    }
    await persistList([...schedules, task], t("scheduler.savedMsg"));
  };

  const pickTarget = async () => {
    const isDir = editing.action_type === "run_json_folder";
    const picked = await open({
      directory: isDir,
      multiple: false,
      filters: isDir
        ? undefined
        : [{ name: "JSON Job", extensions: ["json"] }],
    });
    if (typeof picked === "string") {
      setEditing((prev) => ({ ...prev, target_path: picked }));
    }
  };

  const pickMultipleJsonsForTask = async () => {
    const picked = await open({
      multiple: true,
      filters: [{ name: "JSON Job (V1 / V2)", extensions: ["json"] }],
    });
    if (!picked) return;
    const paths = Array.isArray(picked) ? picked : [picked];
    setEditing((prev) => {
      const existing = prev.json_files || [];
      const merged = Array.from(new Set([...existing, ...paths]));
      return { ...prev, json_files: merged };
    });
  };

  const uploadQuickToCanLam = async () => {
    const picked = await open({
      multiple: true,
      filters: [{ name: "JSON Job (V1 / V2)", extensions: ["json"] }],
    });
    if (!picked) return;
    const paths = Array.isArray(picked) ? picked : [picked];
    try {
      const res = await api.uploadJsonsToCanLam(paths);
      const total = res.uploaded_v1 + res.uploaded_v2;
      if (total > 0) {
        onNotify(`${t("batch.uploadedMsg")}: ${total}`);
      }
      refreshCanLamCount();
    } catch (err) {
      onNotify(String(err), true);
    }
  };

  const toggleWeekday = (d: number) => {
    setEditing((prev) => {
      const has = prev.days_of_week.includes(d);
      const next = has
        ? prev.days_of_week.filter((x) => x !== d)
        : [...prev.days_of_week, d].sort((a, b) => a - b);
      return { ...prev, days_of_week: next };
    });
  };

  const activeCount = schedules.filter((s) => s.enabled).length;
  const clockStr = new Date(nowMs).toLocaleTimeString();

  return (
    <div className="h-full flex flex-col gap-4 overflow-hidden">
      {/* Top Status Banner */}
      <div className="studio-card flex flex-wrap items-center justify-between gap-3 shrink-0">
        <div className="flex items-center gap-3">
          <div className="w-9 h-9 rounded-xl bg-accent-cyan/15 border border-accent-cyan/30 flex items-center justify-center">
            <CalendarClock className="w-5 h-5 text-accent-cyan" />
          </div>
          <div>
            <div className="text-sm font-bold text-white flex items-center gap-2">
              <span>{t("scheduler.headerTitle")}</span>
              <span className="px-2 py-0.5 rounded-full text-[10px] font-mono bg-emerald-500/15 text-emerald-300 border border-emerald-500/30">
                {activeCount} {t("scheduler.activeBadge")}
              </span>
            </div>
            <div className="text-[11px] text-slate-400">
              {t("scheduler.headerSubtitle")}
            </div>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <div className="px-3 py-1.5 rounded-lg bg-surface-900 border border-surface-700 font-mono text-xs text-accent-cyan flex items-center gap-1.5">
            <Clock className="w-3.5 h-3.5" />
            {clockStr}
          </div>
          <button
            type="button"
            onClick={() => addQuickPreset("night_scan")}
            className="studio-btn-ghost text-[11px]"
          >
            <Zap className="w-3 h-3 text-amber-400" />
            {t("scheduler.presetNight")}
          </button>
          <button
            type="button"
            onClick={() => addQuickPreset("every_30m")}
            className="studio-btn-ghost text-[11px]"
          >
            <Zap className="w-3 h-3 text-accent-cyan" />
            {t("scheduler.preset30m")}
          </button>
          <button
            type="button"
            onClick={() => addQuickPreset("morning_pause")}
            className="studio-btn-ghost text-[11px]"
          >
            <Zap className="w-3 h-3 text-rose-400" />
            {t("scheduler.presetPause")}
          </button>
        </div>
      </div>

      {/* Main Split: Form Editor + Active Schedules List */}
      <div className="flex-1 grid grid-cols-1 lg:grid-cols-[540px_1fr] xl:grid-cols-[580px_1fr] gap-4 overflow-hidden">
        {/* Left: Create / Edit Form */}
        <div className="studio-card overflow-y-auto space-y-3.5">
          <div className="flex items-center justify-between pb-2 border-b border-surface-700">
            <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-300">
              {isEditingExisting
                ? t("scheduler.editTaskTitle")
                : t("scheduler.newTaskTitle")}
            </h3>
            {isEditingExisting && (
              <button
                type="button"
                onClick={() => {
                  setEditing(makeNewTask());
                  setIsEditingExisting(false);
                }}
                className="text-[11px] text-accent-cyan hover:underline"
              >
                + {t("scheduler.newTaskTitle")}
              </button>
            )}
          </div>

          <div>
            <label className="text-[11px] text-slate-400 block mb-1">
              {t("scheduler.taskName")}
            </label>
            <input
              className="studio-input"
              value={editing.name}
              onChange={(e) => setEditing({ ...editing, name: e.target.value })}
              placeholder={t("scheduler.taskNamePlaceholder")}
            />
          </div>

          <div>
            <label className="text-[11px] text-slate-400 block mb-1">
              {t("scheduler.triggerType")}
            </label>
            <div className="grid grid-cols-2 gap-1.5">
              {(
                [
                  ["daily", t("scheduler.trigDaily")],
                  ["interval", t("scheduler.trigInterval")],
                  ["once", t("scheduler.trigOnce")],
                  ["cron", t("scheduler.trigCron")],
                ] as [ScheduledTask["trigger_type"], string][]
              ).map(([kind, label]) => (
                <button
                  key={kind}
                  type="button"
                  onClick={() => setEditing({ ...editing, trigger_type: kind })}
                  className={`px-2.5 py-1.5 rounded-lg text-xs font-medium border transition-colors ${
                    editing.trigger_type === kind
                      ? "bg-accent/20 text-white border-accent"
                      : "bg-surface-900 text-slate-400 border-surface-700 hover:text-white"
                  }`}
                >
                  {label}
                </button>
              ))}
            </div>
          </div>

          {/* Dynamic Trigger Fields */}
          {editing.trigger_type === "daily" && (
            <div className="space-y-2.5 p-3 rounded-lg bg-surface-900/80 border border-surface-700">
              <div>
                <label className="text-[11px] text-slate-400 block mb-1">
                  {t("scheduler.runTime")} (HH:MM)
                </label>
                <input
                  type="time"
                  className="studio-input font-mono"
                  value={editing.time_hhmm}
                  onChange={(e) =>
                    setEditing({ ...editing, time_hhmm: e.target.value })
                  }
                />
              </div>
              <div>
                <label className="text-[11px] text-slate-400 block mb-1.5">
                  {t("scheduler.weekdays")}
                </label>
                <div className="flex flex-wrap gap-1.5">
                  {WEEKDAY_NUMS.map((d) => {
                    const active = editing.days_of_week.includes(d);
                    return (
                      <button
                        key={d}
                        type="button"
                        onClick={() => toggleWeekday(d)}
                        className={`px-2.5 py-1 rounded-md text-[11px] font-semibold border transition-colors ${
                          active
                            ? "bg-accent-cyan/20 text-accent-cyan border-accent-cyan/50"
                            : "bg-surface-850 text-slate-400 border-surface-700"
                        }`}
                      >
                        {t(`scheduler.day${d}`)}
                      </button>
                    );
                  })}
                </div>
              </div>
            </div>
          )}

          {editing.trigger_type === "interval" && (
            <div className="space-y-2 p-3 rounded-lg bg-surface-900/80 border border-surface-700">
              <label className="text-[11px] text-slate-400 block">
                {t("scheduler.everyMinutes")}
              </label>
              <div className="flex items-center gap-2">
                <input
                  type="number"
                  min={1}
                  max={1440}
                  className="studio-input font-mono w-28"
                  value={editing.interval_minutes}
                  onChange={(e) =>
                    setEditing({
                      ...editing,
                      interval_minutes: Math.max(1, parseInt(e.target.value, 10) || 1),
                    })
                  }
                />
                <div className="flex flex-wrap gap-1">
                  {[10, 30, 60, 120].map((m) => (
                    <button
                      key={m}
                      type="button"
                      onClick={() => setEditing({ ...editing, interval_minutes: m })}
                      className="px-2 py-1 rounded bg-surface-800 hover:bg-surface-700 text-[11px] font-mono text-slate-300"
                    >
                      {m}m
                    </button>
                  ))}
                </div>
              </div>
            </div>
          )}

          {editing.trigger_type === "once" && (
            <div className="grid grid-cols-2 gap-2.5 p-3 rounded-lg bg-surface-900/80 border border-surface-700">
              <div>
                <label className="text-[11px] text-slate-400 block mb-1">
                  {t("scheduler.runDate")}
                </label>
                <input
                  type="date"
                  className="studio-input font-mono text-xs"
                  value={editing.date_ymd}
                  onChange={(e) =>
                    setEditing({ ...editing, date_ymd: e.target.value })
                  }
                />
              </div>
              <div>
                <label className="text-[11px] text-slate-400 block mb-1">
                  {t("scheduler.runTime")}
                </label>
                <input
                  type="time"
                  className="studio-input font-mono text-xs"
                  value={editing.time_hhmm}
                  onChange={(e) =>
                    setEditing({ ...editing, time_hhmm: e.target.value })
                  }
                />
              </div>
            </div>
          )}

          {editing.trigger_type === "cron" && (
            <div className="space-y-1.5 p-3 rounded-lg bg-surface-900/80 border border-surface-700">
              <label className="text-[11px] text-slate-400 block">
                {t("scheduler.cronExprLabel")}
              </label>
              <input
                className="studio-input font-mono text-xs"
                value={editing.cron_expr}
                onChange={(e) =>
                  setEditing({ ...editing, cron_expr: e.target.value })
                }
                placeholder="0 1 * * *"
              />
              <div className="text-[10px] text-slate-500 font-mono">
                min(0-59) hour(0-23) dom(1-31) month(1-12) dow(0-6)
              </div>
              {cronPreview && (
                <div className="text-[11px] text-emerald-400">
                  {t("scheduler.nextRun")}: {cronPreview}
                </div>
              )}
              {cronError && (
                <div className="text-[11px] text-rose-400">{cronError}</div>
              )}
            </div>
          )}

          {/* Action Picker */}
          <div>
            <label className="text-[11px] text-slate-400 block mb-1">
              {t("scheduler.actionType")}
            </label>
            <select
              className="studio-select"
              value={editing.action_type}
              onChange={(e) =>
                setEditing({
                  ...editing,
                  action_type: e.target.value as ScheduledTask["action_type"],
                })
              }
            >
              <option value="scan_watch_folders">
                {t("scheduler.actScanWatch")}
              </option>
              <option value="run_json_list">
                {t("scheduler.actRunList")}
              </option>
              <option value="run_json_folder">
                {t("scheduler.actRunFolder")}
              </option>
              <option value="run_json_file">{t("scheduler.actRunFile")}</option>
              <option value="resume_queue">{t("scheduler.actResumeQueue")}</option>
              <option value="pause_queue">{t("scheduler.actPauseQueue")}</option>
            </select>
          </div>

          {/* Quick CAN_LAM status + upload right inside Scheduler */}
          {editing.action_type === "scan_watch_folders" && (
            <div className="p-2.5 rounded-lg bg-surface-900 border border-surface-700 flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2 text-xs text-slate-300">
                <FileJson className="w-4 h-4 text-accent-cyan shrink-0" />
                <span>
                  {t("scheduler.canLamReadyCount")}:{" "}
                  <strong className="text-accent-cyan font-mono">
                    {canLamCount}
                  </strong>{" "}
                  JSON
                </span>
              </div>
              <button
                type="button"
                onClick={uploadQuickToCanLam}
                className="studio-btn-cyan text-[11px] py-1 px-2.5"
              >
                <Upload className="w-3 h-3" />
                {t("scheduler.addToCanLamBtn")}
              </button>
            </div>
          )}

          {/* Pre-attached JSON list for run_json_list */}
          {editing.action_type === "run_json_list" && (
            <div className="p-2.5 rounded-lg bg-surface-900 border border-surface-700 space-y-2">
              <div className="flex items-center justify-between gap-2">
                <span className="text-[11px] font-medium text-slate-300">
                  {t("scheduler.attachedJsonsLabel")} (
                  {(editing.json_files || []).length})
                </span>
                <div className="flex items-center gap-1.5">
                  {(editing.json_files || []).length > 0 && (
                    <button
                      type="button"
                      onClick={() =>
                        setEditing((prev) => ({ ...prev, json_files: [] }))
                      }
                      className="text-[10px] text-rose-400 hover:underline"
                    >
                      {t("scheduler.clearListBtn")}
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={pickMultipleJsonsForTask}
                    className="studio-btn-cyan text-[11px] py-1 px-2.5"
                  >
                    <Upload className="w-3 h-3" />
                    {t("scheduler.pickMultiJsonsBtn")}
                  </button>
                </div>
              </div>
              {(editing.json_files || []).length === 0 ? (
                <div className="text-[11px] text-slate-500 py-2 text-center border border-dashed border-surface-700 rounded-lg">
                  {t("scheduler.attachedJsonsEmpty")}
                </div>
              ) : (
                <div className="max-h-32 overflow-y-auto space-y-1 pr-1">
                  {(editing.json_files || []).map((fp) => (
                    <div
                      key={fp}
                      className="flex items-center justify-between gap-2 px-2 py-1 rounded bg-surface-850 border border-surface-700/70 text-[11px]"
                    >
                      <span className="truncate font-mono text-slate-200" title={fp}>
                        {shortFileName(fp)}
                      </span>
                      <button
                        type="button"
                        onClick={() =>
                          setEditing((prev) => ({
                            ...prev,
                            json_files: (prev.json_files || []).filter(
                              (x) => x !== fp
                            ),
                          }))
                        }
                        className="text-slate-400 hover:text-rose-400 shrink-0"
                      >
                        <X className="w-3 h-3" />
                      </button>
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}

          {(editing.action_type === "run_json_folder" ||
            editing.action_type === "run_json_file") && (
            <div>
              <label className="text-[11px] text-slate-400 block mb-1">
                {editing.action_type === "run_json_folder"
                  ? t("scheduler.targetFolder")
                  : t("scheduler.targetFile")}
              </label>
              <div className="flex gap-2">
                <input
                  className="studio-input flex-1 text-xs font-mono"
                  value={editing.target_path}
                  onChange={(e) =>
                    setEditing({ ...editing, target_path: e.target.value })
                  }
                />
                <button
                  type="button"
                  onClick={pickTarget}
                  className="studio-btn-ghost"
                >
                  <FolderOpen className="w-3.5 h-3.5" />
                </button>
              </div>
            </div>
          )}

          {/* Pre-configured Style / Template / Channel & Run Mode (Applies to ALL JSON actions) */}
          {editing.action_type !== "resume_queue" &&
            editing.action_type !== "pause_queue" && (
              <div className="p-3 rounded-xl bg-surface-900/90 border border-surface-700 space-y-2.5">
                <div className="text-[11px] font-semibold text-accent-cyan flex items-center gap-1.5">
                  <Palette className="w-3.5 h-3.5" />
                  {t("scheduler.stylePreconfigHeader")}
                </div>

                <div className="space-y-2.5">
                  <div>
                    <label className="text-[11px] text-slate-400 block mb-1">
                      {t("scheduler.channelOverride")}
                    </label>
                    <select
                      className="studio-select text-xs"
                      value={editing.channel_override_id || ""}
                      onChange={(e) =>
                        setEditing({
                          ...editing,
                          channel_override_id: e.target.value,
                        })
                      }
                    >
                      <option value="">{t("scheduler.keepJsonStyle")}</option>
                      {Object.entries(config.channels)
                        .sort(([idA, a], [idB, b]) => {
                          const favDiff =
                            Number(Boolean(b.is_favorite)) -
                            Number(Boolean(a.is_favorite));
                          if (favDiff !== 0) return favDiff;
                          return idA.localeCompare(idB);
                        })
                        .map(([cid, ch]) => (
                          <option key={cid} value={cid}>
                            {ch.is_favorite ? "[*] " : ""}
                            {cid} ({ch.channel_name})
                          </option>
                        ))}
                    </select>
                  </div>

                  <div>
                    <div className="flex items-center justify-between gap-2 mb-1">
                      <label className="text-[11px] text-slate-400 truncate">
                        {t("scheduler.templateOverride")}
                      </label>
                      <button
                        type="button"
                        onClick={() => setShowTplModal(true)}
                        className="px-2 py-0.5 rounded text-[11px] text-accent-cyan bg-accent-cyan/10 hover:bg-accent-cyan/20 border border-accent-cyan/30 flex items-center gap-1 whitespace-nowrap shrink-0"
                        title={t("editor.editTemplate")}
                      >
                        <SlidersHorizontal className="w-3 h-3 shrink-0" />
                        {t("editor.editShort")}
                      </button>
                    </div>
                    <select
                      className="studio-select text-xs"
                      value={editing.template_override_id}
                      onChange={(e) =>
                        setEditing({
                          ...editing,
                          template_override_id: e.target.value,
                        })
                      }
                    >
                      <option value="">{t("scheduler.keepJsonTemplate")}</option>
                      {Object.values(config.templates).map((tpl) => (
                        <option key={tpl.id} value={tpl.id}>
                          {tpl.name} ({tpl.id})
                        </option>
                      ))}
                    </select>
                  </div>
                </div>

                <div className="flex items-center justify-between pt-1.5 border-t border-surface-800">
                  <span className="text-[11px] text-slate-400">
                    {t("scheduler.runModeLabel")}
                  </span>
                  <div className="flex rounded-lg overflow-hidden border border-surface-700 text-[11px]">
                    <button
                      type="button"
                      onClick={() =>
                        setEditing({ ...editing, sequential_mode: true })
                      }
                      className={`px-2.5 py-1 font-medium transition-colors ${
                        editing.sequential_mode
                          ? "bg-accent-cyan/20 text-accent-cyan"
                          : "bg-surface-900 text-slate-400 hover:text-white"
                      }`}
                    >
                      {t("batch.runModeSeq")}
                    </button>
                    <button
                      type="button"
                      onClick={() =>
                        setEditing({ ...editing, sequential_mode: false })
                      }
                      className={`px-2.5 py-1 font-medium transition-colors ${
                        !editing.sequential_mode
                          ? "bg-accent-cyan/20 text-accent-cyan"
                          : "bg-surface-900 text-slate-400 hover:text-white"
                      }`}
                    >
                      {t("batch.runModeFull")} ({config.hardware.max_workers}x)
                    </button>
                  </div>
                </div>
              </div>
            )}

          <button
            type="button"
            onClick={handleSaveTask}
            disabled={saving}
            className="studio-btn-primary w-full py-2"
          >
            {isEditingExisting ? (
              <Save className="w-3.5 h-3.5" />
            ) : (
              <Plus className="w-3.5 h-3.5" />
            )}
            {isEditingExisting
              ? t("scheduler.updateTaskBtn")
              : t("scheduler.addTaskBtn")}
          </button>
        </div>

        {/* Right: Configured Schedules List */}
        <div className="studio-card overflow-y-auto space-y-2.5">
          <div className="flex items-center justify-between pb-2 border-b border-surface-700">
            <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-300">
              {t("scheduler.listTitle")} ({schedules.length})
            </h3>
          </div>

          {schedules.length === 0 ? (
            <div className="h-64 flex flex-col items-center justify-center text-center text-slate-400 px-6">
              <CalendarClock className="w-10 h-10 text-surface-600 mb-2" />
              <div className="text-sm font-medium text-slate-300">
                {t("scheduler.emptyTitle")}
              </div>
              <p className="text-xs max-w-md mt-1">{t("scheduler.emptyDesc")}</p>
            </div>
          ) : (
            schedules.map((item) => {
              const nextTs = item.next_run_at
                ? new Date(item.next_run_at).getTime()
                : null;
              const countdownSec =
                nextTs && nextTs > nowMs ? (nextTs - nowMs) / 1000 : null;

              return (
                <div
                  key={item.id}
                  className={`p-3 rounded-xl border transition-colors space-y-2 ${
                    item.enabled
                      ? "bg-surface-900 border-surface-700"
                      : "bg-surface-900/40 border-surface-800 opacity-65"
                  }`}
                >
                  <div className="flex items-start justify-between gap-2">
                    <div className="min-w-0">
                      <div className="flex flex-wrap items-center gap-2">
                        <span
                          className={`px-2 py-0.5 rounded-full text-[10px] font-bold uppercase ${
                            item.enabled
                              ? "bg-emerald-500/20 text-emerald-300"
                              : "bg-slate-700/60 text-slate-400"
                          }`}
                        >
                          {item.enabled ? "ON" : "OFF"}
                        </span>
                        <span className="text-sm font-semibold text-white truncate">
                          {item.name}
                        </span>
                        <span className="px-1.5 py-0.5 rounded bg-surface-800 border border-surface-600 text-[10px] font-mono text-accent-cyan">
                          {describeTrigger(item)}
                        </span>
                      </div>

                      <div className="text-[11px] text-slate-400 mt-1 flex flex-wrap items-center gap-1.5">
                        <span>{t(`scheduler.actionShort.${item.action_type}`)}</span>
                        {item.action_type === "run_json_list" && (
                          <span className="px-1.5 py-0.5 rounded bg-surface-800 border border-surface-700 font-mono text-[10px] text-slate-200">
                            {(item.json_files || []).length} JSON
                          </span>
                        )}
                        {item.target_path && (
                          <span className="font-mono text-slate-500 truncate max-w-xs">
                            ({item.target_path})
                          </span>
                        )}
                        {item.action_type !== "resume_queue" &&
                          item.action_type !== "pause_queue" && (
                            <>
                              <span className="px-1.5 py-0.5 rounded bg-accent-cyan/10 border border-accent-cyan/30 text-[10px] text-accent-cyan">
                                {item.template_override_id
                                  ? config.templates[item.template_override_id]
                                      ?.name || item.template_override_id
                                  : t("scheduler.badgeFromJson")}
                              </span>
                              {item.channel_override_id && (
                                <span className="px-1.5 py-0.5 rounded bg-amber-500/15 border border-amber-500/30 text-[10px] text-amber-300">
                                  {item.channel_override_id}
                                </span>
                              )}
                              <span className="px-1.5 py-0.5 rounded bg-surface-800 text-[10px] text-slate-300">
                                {item.sequential_mode
                                  ? t("batch.runModeSeq")
                                  : `${t("batch.runModeFull")} ${config.hardware.max_workers}x`}
                              </span>
                            </>
                          )}
                      </div>
                    </div>

                    <div className="flex items-center gap-1 shrink-0">
                      <button
                        type="button"
                        onClick={() => handleToggleEnabled(item.id)}
                        className="studio-btn-ghost px-2 py-1"
                        title={t("scheduler.toggleTooltip")}
                      >
                        <Power
                          className={`w-3.5 h-3.5 ${
                            item.enabled ? "text-emerald-400" : "text-slate-500"
                          }`}
                        />
                      </button>
                      <button
                        type="button"
                        onClick={() => handleRunNow(item.id)}
                        className="studio-btn-cyan px-2 py-1 text-[11px]"
                        title={t("scheduler.runNow")}
                      >
                        <Play className="w-3 h-3 fill-current" />
                        {t("scheduler.runNow")}
                      </button>
                      <button
                        type="button"
                        onClick={() => {
                          setEditing(structuredClone(item));
                          setIsEditingExisting(true);
                        }}
                        className="studio-btn-ghost px-2 py-1 text-[11px]"
                      >
                        {t("scheduler.editBtn")}
                      </button>
                      <button
                        type="button"
                        onClick={() => handleDelete(item.id)}
                        className="studio-btn-ghost px-2 py-1"
                      >
                        <Trash2 className="w-3.5 h-3.5 text-slate-400 hover:text-rose-400" />
                      </button>
                    </div>
                  </div>

                  {/* Countdown & Last Run Footer */}
                  <div className="flex flex-wrap items-center justify-between gap-2 pt-1.5 border-t border-surface-800 text-[11px] font-mono">
                    <div className="flex items-center gap-2 text-cyan-300">
                      <Clock className="w-3 h-3" />
                      {countdownSec != null ? (
                        <span>
                          {t("scheduler.nextRun")}:{" "}
                          {new Date(nextTs as number).toLocaleTimeString([], {
                            hour: "2-digit",
                            minute: "2-digit",
                          })}{" "}
                          ({t("scheduler.inPrefix")} {formatEtaDuration(countdownSec)})
                        </span>
                      ) : (
                        <span className="text-slate-500">
                          {t("scheduler.noUpcoming")}
                        </span>
                      )}
                    </div>
                    <div className="flex items-center gap-2 text-slate-400">
                      <CheckCircle2 className="w-3 h-3 text-emerald-400" />
                      <span>
                        {t("scheduler.runs")}: {item.run_count}
                      </span>
                      {item.last_run_at && (
                        <span>
                          | {t("scheduler.lastRun")}:{" "}
                          {new Date(item.last_run_at).toLocaleTimeString()}
                        </span>
                      )}
                    </div>
                  </div>

                  {item.last_status && (
                    <div className="text-[10px] font-mono text-slate-400 bg-surface-950/70 rounded px-2 py-1 truncate">
                      {item.last_status}
                    </div>
                  )}
                </div>
              );
            })
          )}
        </div>
      </div>

      {/* Synced Visual Template Studio Dialog right inside Scheduler */}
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
                initialTemplateId={
                  editing.template_override_id ||
                  Object.keys(config.templates)[0] ||
                  "v1_classic"
                }
                onSelectTemplateId={(nextId) => {
                  setEditing((prev) => ({
                    ...prev,
                    template_override_id: nextId,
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

function describeTrigger(item: ScheduledTask): string {
  switch (item.trigger_type) {
    case "daily":
      return `DAILY ${item.time_hhmm}`;
    case "interval":
      return `EVERY ${item.interval_minutes}m`;
    case "once":
      return `ONCE ${item.date_ymd} ${item.time_hhmm}`;
    case "cron":
      return `CRON ${item.cron_expr}`;
    default:
      return item.trigger_type;
  }
}
