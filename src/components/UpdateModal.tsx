import React from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  CheckCircle2,
  Download,
  ExternalLink,
  RefreshCw,
  ShieldCheck,
  Sparkles,
  X,
} from "lucide-react";
import { useI18n } from "../i18n";
import type { UpdateCheckResult, UpdateProgressEvent } from "../types";

interface UpdateModalProps {
  info: UpdateCheckResult;
  installing: boolean;
  progress: UpdateProgressEvent | null;
  onInstall: () => void;
  onRecheck: () => void;
  onClose: () => void;
}

function fmtMb(bytes: number): string {
  if (!bytes || bytes <= 0) return "";
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export const UpdateModal: React.FC<UpdateModalProps> = ({
  info,
  installing,
  progress,
  onInstall,
  onRecheck,
  onClose,
}) => {
  const { t } = useI18n();

  const stageLabel = () => {
    if (!progress) return t("update.installing");
    if (progress.stage === "verifying") return t("update.stageVerifying");
    if (progress.stage === "applying") return t("update.stageApplying");
    return t("update.stageDownloading");
  };

  return (
    <div className="fixed inset-0 z-50 bg-black/70 backdrop-blur-sm flex items-center justify-center p-4">
      <div className="w-full max-w-lg rounded-2xl bg-surface-900 border border-surface-700 shadow-2xl overflow-hidden">
        {/* Header */}
        <div className="px-5 py-4 border-b border-surface-700/80 flex items-center justify-between">
          <div className="flex items-center gap-2.5">
            <div className="w-8 h-8 rounded-lg bg-gradient-to-br from-accent to-accent-cyan flex items-center justify-center text-surface-950">
              <Sparkles className="w-4 h-4" />
            </div>
            <div>
              <h3 className="text-sm font-bold text-white">
                {t("update.modalTitle")}
              </h3>
              <p className="text-[11px] font-mono text-slate-400">
                GitHub Releases Auto-Updater
              </p>
            </div>
          </div>
          {!installing && (
            <button
              type="button"
              onClick={onClose}
              className="p-1.5 rounded-lg text-slate-400 hover:text-white hover:bg-surface-800"
            >
              <X className="w-4 h-4" />
            </button>
          )}
        </div>

        {/* Body */}
        <div className="p-5 space-y-4">
          <div className="grid grid-cols-2 gap-3">
            <div className="p-3 rounded-xl bg-surface-950 border border-surface-700/80">
              <div className="text-[10px] uppercase tracking-wider text-slate-400">
                {t("update.currentVer")}
              </div>
              <div className="text-base font-bold font-mono text-slate-200 mt-0.5">
                v{info.current_version}
              </div>
            </div>
            <div
              className={`p-3 rounded-xl border ${
                info.has_update
                  ? "bg-emerald-500/10 border-emerald-500/40"
                  : "bg-surface-950 border-surface-700/80"
              }`}
            >
              <div className="text-[10px] uppercase tracking-wider text-slate-400">
                {t("update.latestVer")}
              </div>
              <div className="flex items-center justify-between mt-0.5">
                <span
                  className={`text-base font-bold font-mono ${
                    info.has_update ? "text-emerald-300" : "text-accent-cyan"
                  }`}
                >
                  v{info.latest_version}
                </span>
                {info.size_bytes > 0 && (
                  <span className="text-[10px] font-mono text-slate-400">
                    {fmtMb(info.size_bytes)}
                  </span>
                )}
              </div>
            </div>
          </div>

          {!info.has_update && (
            <div className="p-3 rounded-xl bg-emerald-500/10 border border-emerald-500/30 flex items-center gap-2 text-xs text-emerald-200">
              <CheckCircle2 className="w-4 h-4 text-emerald-400 shrink-0" />
              <span>{t("update.upToDate")}</span>
            </div>
          )}

          {/* Release Notes */}
          <div className="space-y-1.5">
            <div className="flex items-center justify-between text-[11px] text-slate-400">
              <span className="font-semibold uppercase tracking-wider">
                {t("update.releaseNotes")}
              </span>
              {info.pub_date && (
                <span className="font-mono text-[10px]">
                  {info.pub_date.slice(0, 10)}
                </span>
              )}
            </div>
            <div className="p-3 rounded-xl bg-surface-950 border border-surface-700/70 text-xs text-slate-200 whitespace-pre-wrap max-h-44 overflow-y-auto leading-relaxed">
              {info.release_notes.trim() || t("update.noNotes")}
            </div>
          </div>

          {info.sha256 && (
            <div className="flex items-center gap-1.5 text-[11px] text-emerald-300/90">
              <ShieldCheck className="w-3.5 h-3.5 shrink-0" />
              <span>{t("update.shaVerified")}</span>
              <span className="font-mono text-[10px] text-slate-500 truncate">
                ({info.sha256.slice(0, 14)}...)
              </span>
            </div>
          )}

          {/* Live Download Progress */}
          {installing && (
            <div className="space-y-1.5 pt-1">
              <div className="flex items-center justify-between text-xs">
                <span className="text-accent-cyan font-medium">{stageLabel()}</span>
                <span className="font-mono text-slate-300">
                  {progress ? `${progress.percent.toFixed(0)}%` : "..."}
                  {progress && progress.total_bytes > 0
                    ? ` (${fmtMb(progress.downloaded_bytes)} / ${fmtMb(progress.total_bytes)})`
                    : ""}
                </span>
              </div>
              <div className="h-2 w-full rounded-full bg-surface-950 overflow-hidden border border-surface-700">
                <div
                  className="h-full bg-gradient-to-r from-accent to-accent-cyan transition-all duration-150"
                  style={{ width: `${Math.max(4, progress?.percent ?? 8)}%` }}
                />
              </div>
            </div>
          )}
        </div>

        {/* Footer Actions */}
        <div className="px-5 py-3.5 bg-surface-950/70 border-t border-surface-700/80 flex flex-wrap items-center justify-between gap-2">
          <button
            type="button"
            onClick={() => openUrl(info.release_page_url).catch(() => {})}
            className="studio-btn-ghost text-xs"
          >
            <ExternalLink className="w-3.5 h-3.5" />
            {t("update.openGithub")}
          </button>

          <div className="flex items-center gap-2">
            {!installing && (
              <button
                type="button"
                onClick={onRecheck}
                className="studio-btn-ghost text-xs"
              >
                <RefreshCw className="w-3.5 h-3.5" />
                {t("update.btnCheck")}
              </button>
            )}
            {info.has_update ? (
              <button
                type="button"
                onClick={onInstall}
                disabled={installing}
                className="studio-btn-primary text-xs"
              >
                <Download className="w-3.5 h-3.5" />
                {installing ? t("update.installing") : t("update.installNow")}
              </button>
            ) : (
              <button
                type="button"
                onClick={onClose}
                className="studio-btn-cyan text-xs"
              >
                {t("update.close")}
              </button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
};
