import { reactive } from 'vue';
import { rpc } from '../api/rpc';

export interface FileTypeInfo {
  icon: string;
  name: string;
}

const cache = reactive<Record<string, FileTypeInfo>>({});
const requested = new Set<string>();
const pending = new Set<string>();
let flushScheduled = false;

function normalizeExt(ext: string): string {
  return ext.trim().toLowerCase().replace(/^\.+/, '');
}

function flushPending(): void {
  flushScheduled = false;
  if (pending.size === 0) return;
  const extensions = Array.from(pending);
  pending.clear();

  rpc
    .fileTypes(extensions)
    .then((result) => {
      const map = result && typeof result === 'object' ? result : {};
      for (const ext of extensions) {
        const entry = map[ext];
        cache[ext] = {
          icon: typeof entry?.icon === 'string' ? entry.icon : '',
          name: typeof entry?.name === 'string' ? entry.name.trim() : ''
        };
      }
    })
    .catch(() => {
      for (const ext of extensions) {
        if (!(ext in cache)) {
          cache[ext] = { icon: '', name: '' };
        }
      }
    });
}

export function requestFileType(ext: string): void {
  const key = normalizeExt(ext);
  if (requested.has(key)) return;
  requested.add(key);
  pending.add(key);
  if (!flushScheduled) {
    flushScheduled = true;
    queueMicrotask(flushPending);
  }
}

export function getFileType(ext: string): FileTypeInfo | undefined {
  return cache[normalizeExt(ext)];
}

export function getFileTypeIcon(ext: string): string {
  return getFileType(ext)?.icon ?? '';
}

export function getFileTypeName(ext: string): string {
  return getFileType(ext)?.name ?? '';
}
