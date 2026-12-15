import { readonly, ref, watch } from 'vue';
import { getCurrentWindow } from '@tauri-apps/api/window';

export type ThemeMode = 'auto' | 'system' | 'light' | 'dark';
type ResolvedTheme = 'light' | 'dark';

const STORAGE_KEY = 'yunxia:theme';
const media = window.matchMedia('(prefers-color-scheme: dark)');
const modeRef = ref<ThemeMode>('auto');

let lastApplied: ResolvedTheme | null = null;
let lastWindowTheme: ResolvedTheme | null | undefined = undefined;

function resolve(mode: ThemeMode): ResolvedTheme {
  if (mode === 'light' || mode === 'dark') return mode;
  if (mode === 'system') return media.matches ? 'dark' : 'light';
  const hour = new Date().getHours();
  return hour >= 7 && hour < 19 ? 'light' : 'dark';
}

function apply(mode: ThemeMode): void {
  const resolved = resolve(mode);
  if (resolved !== lastApplied) {
    lastApplied = resolved;
    const root = document.documentElement;
    root.dataset.theme = resolved;
    root.style.colorScheme = resolved;
  }

  const target: ResolvedTheme | null = mode === 'system' ? null : resolved;
  if (target !== lastWindowTheme) {
    lastWindowTheme = target;
    try {
      void getCurrentWindow().setTheme(target).catch(() => {});
    } catch {
      // Non-Tauri fallback
    }
  }
}

export function initTheme(): void {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (raw === 'auto' || raw === 'system' || raw === 'light' || raw === 'dark') {
      modeRef.value = raw;
    }
  } catch {
    // Ignore storage errors
  }

  watch(
    modeRef,
    (mode, _, onCleanup) => {
      const check = () => apply(mode);
      apply(mode);
      if (mode === 'auto') {
        const timer = window.setInterval(check, 60_000);
        document.addEventListener('visibilitychange', check);
        window.addEventListener('focus', check);
        window.addEventListener('pageshow', check);
        onCleanup(() => {
          window.clearInterval(timer);
          document.removeEventListener('visibilitychange', check);
          window.removeEventListener('focus', check);
          window.removeEventListener('pageshow', check);
        });
      } else if (mode === 'system') {
        media.addEventListener('change', check);
        onCleanup(() => media.removeEventListener('change', check));
      }
    },
    { immediate: true }
  );
}

export function setThemeMode(mode: ThemeMode): void {
  if (modeRef.value === mode) return;
  modeRef.value = mode;
  try {
    window.localStorage.setItem(STORAGE_KEY, mode);
  } catch {
    // Ignore storage errors
  }
}

export const themeMode = readonly(modeRef);
