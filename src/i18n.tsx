import React, { createContext, useContext, useState } from "react";
import enDict from "./locales/en.json";
import viDict from "./locales/vi.json";

export type LocaleCode = "vi" | "en";

type DictTree = Record<string, unknown>;

const dictionaries: Record<LocaleCode, DictTree> = {
  vi: viDict as DictTree,
  en: enDict as DictTree,
};

const STORAGE_KEY = "tiktok_studio_rs_locale";

interface I18nContextValue {
  locale: LocaleCode;
  setLocale: (lang: LocaleCode) => void;
  t: (path: string) => string;
}

const I18nContext = createContext<I18nContextValue>({
  locale: "vi",
  setLocale: () => {},
  t: (path: string) => path,
});

function resolvePath(tree: DictTree, path: string): string | null {
  const parts = path.split(".");
  let current: unknown = tree;
  for (const part of parts) {
    if (current && typeof current === "object" && part in current) {
      current = (current as DictTree)[part];
    } else {
      return null;
    }
  }
  return typeof current === "string" ? current : null;
}

export const I18nProvider: React.FC<{ children: React.ReactNode }> = ({
  children,
}) => {
  const [locale, setLocaleState] = useState<LocaleCode>(() => {
    try {
      const saved = window.localStorage.getItem(STORAGE_KEY);
      if (saved === "en" || saved === "vi") return saved;
    } catch {
      // Ignore storage read failure in restricted contexts
    }
    return "vi";
  });

  const setLocale = (lang: LocaleCode) => {
    setLocaleState(lang);
    try {
      window.localStorage.setItem(STORAGE_KEY, lang);
    } catch {
      // Ignore storage write failure
    }
  };

  const t = (path: string): string => {
    return (
      resolvePath(dictionaries[locale], path) ??
      resolvePath(dictionaries.vi, path) ??
      resolvePath(dictionaries.en, path) ??
      path
    );
  };

  return (
    <I18nContext.Provider value={{ locale, setLocale, t }}>
      {children}
    </I18nContext.Provider>
  );
};

export function useI18n(): I18nContextValue {
  return useContext(I18nContext);
}
