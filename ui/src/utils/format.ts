export function normalizePath(path: string): string {
  return path.replace(/\\/g, '/').replace(/^\/+|\/+$/g, '');
}

export function parentOf(path: string): string {
  const clean = normalizePath(path);
  const idx = clean.lastIndexOf('/');
  return idx < 0 ? '' : clean.slice(0, idx);
}

export function baseName(path: string): string {
  const clean = normalizePath(path);
  if (!clean) return '';
  const idx = clean.lastIndexOf('/');
  return idx < 0 ? clean : clean.slice(idx + 1);
}

export interface BreadcrumbItem {
  label: string;
  path: string;
}

export function splitBreadcrumbs(path: string): BreadcrumbItem[] {
  const clean = normalizePath(path);
  if (!clean) return [];
  const parts = clean.split('/');
  const result: BreadcrumbItem[] = [];
  let acc = '';
  for (const part of parts) {
    acc = acc ? `${acc}/${part}` : part;
    result.push({ label: part, path: acc });
  }
  return result;
}

export function isSameOrDescendant(candidateParent: string, sourcePath: string): boolean {
  const p = normalizePath(candidateParent);
  const s = normalizePath(sourcePath);
  if (!s) return true;
  return p === s || p.startsWith(`${s}/`);
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) return '0 B';
  if (bytes < 1024) return `${Math.round(bytes)} B`;
  const units = ['KB', 'MB', 'GB', 'TB'];
  let val = bytes / 1024;
  let idx = 0;
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024;
    idx++;
  }
  const digits = val >= 100 ? 0 : val >= 10 ? 1 : 1;
  return `${Number(val.toFixed(digits))} ${units[idx]}`;
}

export function formatDateTime(iso: string): string {
  if (!iso) return '';
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return iso;
  const y = date.getFullYear();
  const m = String(date.getMonth() + 1).padStart(2, '0');
  const d = String(date.getDate()).padStart(2, '0');
  const hh = String(date.getHours()).padStart(2, '0');
  const mm = String(date.getMinutes()).padStart(2, '0');
  return `${y}/${m}/${d} ${hh}:${mm}`;
}

export function formatTimeShort(date: Date = new Date()): string {
  const hh = String(date.getHours()).padStart(2, '0');
  const mm = String(date.getMinutes()).padStart(2, '0');
  const ss = String(date.getSeconds()).padStart(2, '0');
  return `${hh}:${mm}:${ss}`;
}

export function formatError(err: unknown): string {
  if (typeof err === 'string') return err.trim() || '操作失败';
  if (err instanceof Error) return err.message.trim() || '操作失败';
  if (err && typeof err === 'object' && 'message' in err) {
    const msg = (err as { message?: unknown }).message;
    if (typeof msg === 'string' && msg.trim()) return msg.trim();
  }
  return '操作失败，请稍后重试';
}

export function validateEntryName(name: string): string | null {
  const trimmed = name.trim();
  if (!trimmed) return '名称不能为空';
  if (trimmed === '.' || trimmed === '..') return '名称不能为 . 或 ..';
  if (/[\\/]/.test(trimmed)) return '名称不能包含 / 或 \\';
  if (trimmed.length > 200) return '名称长度不能超过 200 个字符';
  return null;
}

export function validateCloudSyncPath(raw: string): { path: string; error: string | null } {
  const normalized = normalizePath(raw.trim());
  if (!normalized) {
    return { path: '', error: '请填写云端目标目录路径（不能直接映射到云端根目录）' };
  }
  const parts = normalized.split('/');
  for (const part of parts) {
    if (!part || part === '.' || part === '..') {
      return { path: '', error: '云端路径格式无效，不能包含空层级、. 或 ..' };
    }
    if (part.length > 200) {
      return { path: '', error: '单级目录名称长度不能超过 200 个字符' };
    }
  }
  return { path: normalized, error: null };
}

export function syncModeLabel(mode?: string): string {
  if (mode === 'upload') return '仅上传';
  if (mode === 'download') return '仅下载';
  return '双向同步';
}

export function getExtension(name: string): string {
  const dot = name.lastIndexOf('.');
  if (dot <= 0 || dot === name.length - 1) return '';
  return name.slice(dot + 1).toLowerCase();
}

export function adjustHexColor(hex: string, amount: number): string {
  const clean = hex.replace('#', '').trim();
  const full =
    clean.length === 3
      ? clean
          .split('')
          .map((c) => c + c)
          .join('')
      : clean;
  if (!/^[0-9a-fA-F]{6}$/.test(full)) {
    return '#3B8CE6';
  }
  const num = parseInt(full, 16);
  const r = Math.min(255, Math.max(0, ((num >> 16) & 0xff) + amount));
  const g = Math.min(255, Math.max(0, ((num >> 8) & 0xff) + amount));
  const b = Math.min(255, Math.max(0, (num & 0xff) + amount));
  return `#${((1 << 24) | (r << 16) | (g << 8) | b).toString(16).slice(1)}`;
}

export function pdfDataUrlToBlobUrl(dataUrl: string): string {
  const commaIdx = dataUrl.indexOf(',');
  const base64 = commaIdx >= 0 ? dataUrl.slice(commaIdx + 1) : dataUrl;
  const binary = atob(base64);
  const len = binary.length;
  const bytes = new Uint8Array(len);
  for (let i = 0; i < len; i++) {
    bytes[i] = binary.charCodeAt(i);
  }
  const blob = new Blob([bytes], { type: 'application/pdf' });
  return URL.createObjectURL(blob);
}
