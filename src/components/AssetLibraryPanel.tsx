import React, { useEffect, useMemo, useState } from "react";
import {
  Check,
  Copy,
  Film,
  FolderOpen,
  FolderPlus,
  Image as ImageIcon,
  Music,
  RefreshCw,
  Search,
  Sparkles,
  Type,
} from "lucide-react";
import { api } from "../api";
import { useI18n } from "../i18n";
import type { AppConfig, AssetItem } from "../types";

interface AssetLibraryPanelProps {
  config: AppConfig;
  onApplyAssetToJob: (asset: AssetItem) => void;
  onNotify: (msg: string, isError?: boolean) => void;
}

const CATEGORIES = [
  { id: "all", labelKey: "assets.catAll" },
  { id: "bg_video", labelKey: "assets.catBgVideo" },
  { id: "bg_image", labelKey: "assets.catBgImage" },
  { id: "hook", labelKey: "assets.catHook" },
  { id: "outro", labelKey: "assets.catOutro" },
  { id: "retention", labelKey: "assets.catRetention" },
  { id: "bgm", labelKey: "assets.catBgm" },
  { id: "font", labelKey: "assets.catFont" },
];

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export const AssetLibraryPanel: React.FC<AssetLibraryPanelProps> = ({
  config,
  onApplyAssetToJob,
  onNotify,
}) => {
  const { t } = useI18n();
  const [assets, setAssets] = useState<AssetItem[]>([]);
  const [category, setCategory] = useState<string>("all");
  const [query, setQuery] = useState("");
  const [loading, setLoading] = useState(false);
  const [thumbs, setThumbs] = useState<Record<string, string>>({});
  const [copiedId, setCopiedId] = useState<string | null>(null);

  const scan = async () => {
    setLoading(true);
    try {
      const list = await api.scanAssetLibrary();
      setAssets(list);
    } catch (err) {
      onNotify(String(err), true);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    scan();
  }, [config.employee_info.asset_dir, config.root_map]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return assets.filter((item) => {
      if (category !== "all" && item.category !== category) return false;
      if (!q) return true;
      return (
        item.name.toLowerCase().includes(q) ||
        (item.bg_code || "").toLowerCase().includes(q) ||
        item.path.toLowerCase().includes(q)
      );
    });
  }, [assets, category, query]);

  // Lazily fetch cached JPEG thumbnails for visible visual assets
  useEffect(() => {
    let cancelled = false;
    const visual = filtered
      .filter(
        (a) =>
          (a.category === "bg_video" ||
            a.category === "bg_image" ||
            a.category === "hook" ||
            a.category === "outro" ||
            a.category === "retention") &&
          !thumbs[a.id]
      )
      .slice(0, 24);

    const loadSeq = async () => {
      for (const item of visual) {
        if (cancelled) break;
        try {
          const dataUrl = await api.getAssetThumbnail(item.path);
          if (!cancelled) {
            setThumbs((prev) => ({ ...prev, [item.id]: dataUrl }));
          }
        } catch {
          // Ignore thumbnail errors for unsupported codecs
        }
      }
    };
    if (visual.length > 0) loadSeq();
    return () => {
      cancelled = true;
    };
  }, [filtered]);

  const handleInitFolders = async () => {
    const targetDir =
      config.employee_info.asset_dir.trim() ||
      Object.values(config.root_map)[0] ||
      "";
    if (!targetDir) {
      onNotify(t("assets.needAssetDir"), true);
      return;
    }
    try {
      await api.initAssetFolders(targetDir);
      onNotify(`${t("assets.initFoldersDone")}: ${targetDir}`);
      await scan();
    } catch (err) {
      onNotify(String(err), true);
    }
  };

  const handleCopy = async (item: AssetItem) => {
    const val = item.bg_code || item.path;
    await navigator.clipboard.writeText(val);
    setCopiedId(item.id);
    onNotify(`${t("assets.copied")}: ${val}`);
    setTimeout(() => setCopiedId((cur) => (cur === item.id ? null : cur)), 1500);
  };

  const categoryIcon = (cat: string) => {
    if (cat === "bgm") return <Music className="w-7 h-7 text-amber-400" />;
    if (cat === "font") return <Type className="w-7 h-7 text-purple-400" />;
    if (cat === "bg_image") return <ImageIcon className="w-7 h-7 text-sky-400" />;
    return <Film className="w-7 h-7 text-accent-cyan" />;
  };

  return (
    <div className="h-full flex flex-col gap-3 overflow-hidden">
      {/* Header Toolbar */}
      <div className="studio-card flex flex-wrap items-center justify-between gap-2 shrink-0">
        <div className="flex items-center gap-2">
          <Sparkles className="w-4 h-4 text-accent-cyan" />
          <h2 className="text-sm font-bold text-white">{t("assets.title")}</h2>
          <span className="px-2 py-0.5 rounded-full text-[10px] font-mono bg-surface-900 border border-surface-700 text-slate-300">
            {assets.length}
          </span>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <div className="relative">
            <Search className="w-3.5 h-3.5 text-slate-400 absolute left-2.5 top-1/2 -translate-y-1/2" />
            <input
              className="studio-input pl-8 py-1 text-xs w-56"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={t("assets.searchPlaceholder")}
            />
          </div>
          <button
            type="button"
            onClick={handleInitFolders}
            className="studio-btn-ghost"
          >
            <FolderPlus className="w-3.5 h-3.5 text-emerald-400" />
            {t("assets.initFolders")}
          </button>
          <button
            type="button"
            onClick={scan}
            disabled={loading}
            className="studio-btn-cyan"
          >
            <RefreshCw className={`w-3.5 h-3.5 ${loading ? "animate-spin" : ""}`} />
            {t("assets.rescan")}
          </button>
        </div>
      </div>

      {/* Category Filter Pills */}
      <div className="flex flex-wrap gap-1.5 shrink-0">
        {CATEGORIES.map((cat) => {
          const count =
            cat.id === "all"
              ? assets.length
              : assets.filter((a) => a.category === cat.id).length;
          return (
            <button
              key={cat.id}
              type="button"
              onClick={() => setCategory(cat.id)}
              className={`px-3 py-1 rounded-lg text-xs font-medium border transition-colors ${
                category === cat.id
                  ? "bg-accent-cyan/15 text-accent-cyan border-accent-cyan/40"
                  : "bg-surface-900 text-slate-400 border-surface-700 hover:text-white"
              }`}
            >
              {t(cat.labelKey)} ({count})
            </button>
          );
        })}
      </div>

      {/* Visual Grid */}
      <div className="flex-1 overflow-y-auto pr-1 pb-6">
        {filtered.length === 0 ? (
          <div className="studio-card h-64 flex flex-col items-center justify-center text-center text-slate-400">
            <Film className="w-10 h-10 text-surface-600 mb-2" />
            <div className="text-sm font-medium text-slate-300">
              {t("assets.emptyTitle")}
            </div>
            <p className="text-xs mt-1 max-w-md">{t("assets.emptyDesc")}</p>
          </div>
        ) : (
          <div className="grid grid-cols-2 md:grid-cols-3 lg:grid-cols-4 xl:grid-cols-5 gap-3">
            {filtered.map((item) => (
              <div
                key={item.id}
                className="rounded-xl bg-surface-900 border border-surface-700/80 overflow-hidden flex flex-col hover:border-accent-cyan/50 transition-colors"
              >
                <div className="keep-dark h-32 bg-black/90 relative flex items-center justify-center overflow-hidden">
                  {thumbs[item.id] ? (
                    <img
                      src={thumbs[item.id]}
                      alt={item.name}
                      className="w-full h-full object-cover"
                    />
                  ) : (
                    categoryIcon(item.category)
                  )}
                  <span className="absolute top-1.5 left-1.5 px-1.5 py-0.5 rounded bg-black/75 text-[9px] font-mono uppercase text-slate-200">
                    {item.category}
                  </span>
                  {item.bg_code && (
                    <span className="absolute top-1.5 right-1.5 px-1.5 py-0.5 rounded bg-accent/90 text-[10px] font-mono font-bold text-white">
                      {item.bg_code}
                    </span>
                  )}
                  <span className="absolute bottom-1 right-1.5 px-1.5 py-0.5 rounded bg-black/70 text-[9px] font-mono text-slate-300">
                    {formatBytes(item.size_bytes)}
                  </span>
                </div>

                <div className="p-2.5 flex-1 flex flex-col justify-between gap-2">
                  <div>
                    <div
                      className="text-xs font-semibold text-white truncate"
                      title={item.name}
                    >
                      {item.name}
                    </div>
                    <div
                      className="text-[10px] font-mono text-slate-500 truncate"
                      title={item.path}
                    >
                      {item.path}
                    </div>
                  </div>

                  <div className="flex items-center gap-1">
                    {item.category !== "font" && item.category !== "bgm" && (
                      <button
                        type="button"
                        onClick={() => onApplyAssetToJob(item)}
                        className="studio-btn-cyan flex-1 py-1 px-2 text-[10px]"
                      >
                        {t("assets.useInJob")}
                      </button>
                    )}
                    <button
                      type="button"
                      onClick={() => handleCopy(item)}
                      className="studio-btn-ghost py-1 px-2 text-[10px]"
                      title={t("assets.copyRef")}
                    >
                      {copiedId === item.id ? (
                        <Check className="w-3 h-3 text-emerald-400" />
                      ) : (
                        <Copy className="w-3 h-3" />
                      )}
                    </button>
                    <button
                      type="button"
                      onClick={() => api.openInExplorer(item.path)}
                      className="studio-btn-ghost py-1 px-2 text-[10px]"
                      title={t("settings.openFolder")}
                    >
                      <FolderOpen className="w-3 h-3" />
                    </button>
                  </div>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
};
