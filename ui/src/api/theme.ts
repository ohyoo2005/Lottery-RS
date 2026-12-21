// 主题单写者：设置页保存后调用 applyTheme，ConfigProvider 订阅（设计文档 §16.2 / 红线 U3 的“同一管道”思路）。
import { useSyncExternalStore } from 'react';

export interface ThemeState {
  theme: string;
  primary: string;
}

const PRESETS: Record<string, string> = { festive: '#C8161D', business: '#1668DC', dark: '#D4A017' };

let state: ThemeState = { theme: 'festive', primary: PRESETS.festive as string };
const listeners = new Set<() => void>();

export function applyTheme(theme: string, customPrimary?: string): void {
  const primary = theme === 'custom' && customPrimary ? customPrimary : (PRESETS[theme] ?? PRESETS.festive as string);
  state = { theme, primary };
  listeners.forEach((l) => l());
}

export function useTheme(): ThemeState {
  return useSyncExternalStore(
    (cb) => {
      listeners.add(cb);
      return () => listeners.delete(cb);
    },
    () => state,
  );
}
