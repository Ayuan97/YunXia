import MarkdownIt, { type MarkdownItOptions, type Token } from 'markdown-it';

export const NOTE_IMAGE_RE = /^note-image:([0-9a-f]{64})$/;
export const NOTE_IMAGE_MIN_WIDTH = 48;
export const NOTE_IMAGE_MAX_WIDTH = 8192;
const NOTE_IMAGE_WIDTH_TITLE_RE = /^width=(\d+)$/;
const ALLOWED_IMAGE_MIMES = new Set(['image/png', 'image/jpeg', 'image/gif', 'image/webp']);
const MAX_IMAGE_BYTES = 8 * 1024 * 1024;
export const DATA_IMAGE_PREFIX_RE = /^data:image\/(?:png|jpeg|jpg|gif|webp);base64,[A-Za-z0-9+/=]+$/i;

export function parseNoteImageHash(src: string | null | undefined): string | null {
  if (!src) return null;
  const match = NOTE_IMAGE_RE.exec(src.trim());
  return match ? match[1] : null;
}

export function parseNoteImageWidth(title: unknown): number | null {
  if (typeof title !== 'string') return null;
  const match = NOTE_IMAGE_WIDTH_TITLE_RE.exec(title.trim());
  if (!match) return null;
  const width = Number.parseInt(match[1], 10);
  if (!Number.isSafeInteger(width) || width < NOTE_IMAGE_MIN_WIDTH || width > NOTE_IMAGE_MAX_WIDTH) {
    return null;
  }
  return width;
}

export function formatNoteImageWidthTitle(width: number | null | undefined): string | null {
  if (typeof width !== 'number' || !Number.isFinite(width)) return null;
  const rounded = Math.round(width);
  if (rounded < NOTE_IMAGE_MIN_WIDTH || rounded > NOTE_IMAGE_MAX_WIDTH) return null;
  return `width=${rounded}`;
}

export function isSafeDataImageUrl(url: string | null | undefined): boolean {
  return Boolean(url && DATA_IMAGE_PREFIX_RE.test(url));
}

export interface MarkdownRenderEnv {
  [key: string | symbol]: unknown;
  imageMap: Record<string, string>;
  failedImages?: Set<string>;
  onNeedImage?: (hash: string) => void;
}

const md = new MarkdownIt({
  html: false,
  xhtmlOut: false,
  breaks: true,
  linkify: false,
  typographer: false
});

// Disable all link navigation: render links as inert styled spans
md.renderer.rules.link_open = (tokens: Token[], idx: number): string => {
  const href = String(tokens[idx].attrGet('href') ?? '');
  const safeTitle = md.utils.escapeHtml(href);
  return `<span class="md-link" title="${safeTitle}">`;
};

md.renderer.rules.link_close = (): string => '</span>';

// Allow ONLY note-image:<64-hex> local images; block all external images
md.renderer.rules.image = (
  tokens: Token[],
  idx: number,
  _options: MarkdownItOptions,
  env: unknown
): string => {
  const token = tokens[idx];
  const src = String(token.attrGet('src') ?? '');
  const alt = token.content || '';
  const escapedAlt = md.utils.escapeHtml(alt || '截图');
  const match = NOTE_IMAGE_RE.exec(src);

  if (!match) {
    return `<span class="md-img-blocked">[已拦截外部图片${alt ? `：${escapedAlt}` : ''}]</span>`;
  }

  const hash = match[1];
  const width = parseNoteImageWidth(token.attrGet('title'));
  const renderEnv = (env || {}) as Partial<MarkdownRenderEnv>;
  const dataUrl = renderEnv.imageMap?.[hash];

  if (dataUrl && DATA_IMAGE_PREFIX_RE.test(dataUrl)) {
    const styleAttr = width ? ` style="width:${width}px"` : '';
    const cls = width ? 'md-note-img md-note-img-sized' : 'md-note-img';
    return `<img class="${cls}" src="${dataUrl}" alt="${escapedAlt}"${styleAttr} />`;
  }

  if (renderEnv.failedImages?.has(hash)) {
    return `<span class="md-img-placeholder md-img-error">[图片加载失败]</span>`;
  }

  renderEnv.onNeedImage?.(hash);
  return `<span class="md-img-placeholder">[图片加载中…]</span>`;
};

// Task list rule: transform "- [ ] ..." and "- [x] ..." into interactive checkboxes with source line index
md.core.ruler.after('inline', 'yunxia_task_lists', (state) => {
  const tokens = state.tokens;
  for (let i = 0; i < tokens.length; i += 1) {
    if (tokens[i].type !== 'list_item_open') continue;
    const itemOpen = tokens[i];
    // Find first inline token inside this list item (typically i + 2 after paragraph_open)
    if (
      i + 2 < tokens.length &&
      tokens[i + 1].type === 'paragraph_open' &&
      tokens[i + 2].type === 'inline'
    ) {
      const inlineToken = tokens[i + 2];
      const children = inlineToken.children;
      if (!children || children.length === 0) continue;
      const first = children[0];
      if (first.type !== 'text') continue;

      const taskMatch = /^\[([ xX])\]\s+/.exec(first.content);
      if (!taskMatch) continue;

      const checked = taskMatch[1].toLowerCase() === 'x';
      const line = itemOpen.map ? itemOpen.map[0] : -1;

      first.content = first.content.slice(taskMatch[0].length);
      itemOpen.attrJoin('class', checked ? 'md-task-item md-task-done' : 'md-task-item');

      const cbToken = new state.Token('yunxia_task_checkbox', 'input', 0);
      cbToken.meta = { checked, line };
      children.unshift(cbToken);
    }
  }
});

md.renderer.rules.yunxia_task_checkbox = (tokens: Token[], idx: number): string => {
  const meta = tokens[idx].meta as { checked?: boolean; line?: number } | undefined;
  const checkedAttr = meta?.checked ? ' checked' : '';
  const lineAttr = typeof meta?.line === 'number' && meta.line >= 0 ? ` data-task-line="${meta.line}"` : '';
  return `<input type="checkbox" class="md-task-checkbox"${checkedAttr}${lineAttr} aria-label="切换任务完成状态" />`;
};

export function renderSafeNoteMarkdown(source: string, env: MarkdownRenderEnv): string {
  if (!source) return '';
  return md.render(source, env);
}

export function extractImageHashes(markdown: string): string[] {
  const hashes = new Set<string>();
  const re = /!\[[^\]]*\]\(note-image:([0-9a-f]{64})(?:\s+(?:"[^"]*"|'[^']*'))?\)/g;
  let m: RegExpExecArray | null = re.exec(markdown);
  while (m) {
    hashes.add(m[1]);
    m = re.exec(markdown);
  }
  return Array.from(hashes);
}

function sanitizeNoteImagesForPlainText(text: string): string {
  return text
    .replace(/!\[[^\]]*\]\(note-image:[0-9a-f]{16,64}(?:\s+(?:"[^"]*"|'[^']*'))?\)/gi, '[图片]')
    .replace(/note-image:[0-9a-f]{16,64}/gi, '[图片]');
}

function stripInlineMarkdown(text: string): string {
  return text
    .replace(/\[([^\]]+)\]\([^)]*\)/g, '$1')
    .replace(/\*\*([^*]+)\*\*/g, '$1')
    .replace(/__([^_]+)__/g, '$1')
    .replace(/\*([^*]+)\*/g, '$1')
    .replace(/_([^_]+)_/g, '$1')
    .replace(/~~([^~]+)~~/g, '$1')
    .replace(/`([^`]+)`/g, '$1');
}

export function stripMarkdownForSearch(text: string): string {
  if (!text) return '';
  return stripInlineMarkdown(sanitizeNoteImagesForPlainText(text));
}

function cleanLineForPreview(raw: string): string {
  return stripInlineMarkdown(sanitizeNoteImagesForPlainText(raw.trim()))
    .replace(/^#{1,6}\s+/, '')
    .replace(/^>\s+/, '')
    .replace(/^[-*+]\s+\[[xX]\]\s+/, '✓ ')
    .replace(/^[-*+]\s+\[\s\]\s+/, '☐ ')
    .replace(/^[-*+]\s+/, '')
    .replace(/^\d+\.\s+/, '')
    .trim();
}

function normalizeForTitleCompare(text: string): string {
  return text
    .replace(/^[✓☐]\s+/, '')
    .replace(/…$/, '')
    .trim()
    .toLowerCase();
}

export function extractAutoTitle(body: string): string {
  const lines = body.split(/\r?\n/);
  for (const raw of lines) {
    const cleaned = stripInlineMarkdown(sanitizeNoteImagesForPlainText(raw.trim()))
      .replace(/^#{1,6}\s+/, '')
      .replace(/^>\s+/, '')
      .replace(/^[-*+]\s+\[[ xX]\]\s+/, '')
      .replace(/^[-*+]\s+/, '')
      .replace(/^\d+\.\s+/, '')
      .trim();
    if (cleaned) {
      return cleaned.length > 60 ? `${cleaned.slice(0, 60)}…` : cleaned;
    }
  }
  return '';
}

export function extractExcerpt(body: string, title = ''): string {
  const lines = body.split(/\r?\n/);
  const parts: string[] = [];
  const normTitle = normalizeForTitleCompare(title);
  let checkedFirstLine = false;

  for (const raw of lines) {
    const line = cleanLineForPreview(raw);
    if (!line) continue;
    if (!checkedFirstLine) {
      checkedFirstLine = true;
      if (normTitle && normalizeForTitleCompare(line) === normTitle) {
        continue;
      }
    }
    parts.push(line);
    if (parts.join(' ').length >= 80) break;
  }
  const text = parts.join(' ');
  return text.length > 90 ? `${text.slice(0, 90)}…` : text;
}

export interface TextHighlightSegment {
  text: string;
  match: boolean;
}

export function splitHighlightSegments(text: string, query: string): TextHighlightSegment[] {
  if (!text) return [];
  const q = query.trim();
  if (!q) return [{ text, match: false }];

  const lowerText = text.toLowerCase();
  const lowerQ = q.toLowerCase();
  const qLen = lowerQ.length;
  const out: TextHighlightSegment[] = [];
  let cursor = 0;

  while (cursor < text.length) {
    const idx = lowerText.indexOf(lowerQ, cursor);
    if (idx < 0) {
      out.push({ text: text.slice(cursor), match: false });
      break;
    }
    if (idx > cursor) {
      out.push({ text: text.slice(cursor, idx), match: false });
    }
    out.push({ text: text.slice(idx, idx + qLen), match: true });
    cursor = idx + qLen;
  }
  return out;
}

export function extractSearchSnippet(body: string, title: string, query: string): string {
  const q = query.trim();
  if (!q) return extractExcerpt(body, title);

  const lines = body.split(/\r?\n/);
  const cleanedLines: string[] = [];
  const normTitle = normalizeForTitleCompare(title);
  let checkedFirstLine = false;

  for (const raw of lines) {
    const line = cleanLineForPreview(raw);
    if (!line) continue;
    if (!checkedFirstLine) {
      checkedFirstLine = true;
      if (normTitle && normalizeForTitleCompare(line) === normTitle) {
        continue;
      }
    }
    cleanedLines.push(line);
  }

  const fullText = cleanedLines.join(' ');
  if (!fullText) return '';

  const lowerFull = fullText.toLowerCase();
  const lowerQ = q.toLowerCase();
  const matchIdx = lowerFull.indexOf(lowerQ);
  if (matchIdx < 0) {
    return fullText.length > 90 ? `${fullText.slice(0, 90)}…` : fullText;
  }

  const beforeContext = 24;
  const afterContext = 64;
  const start = Math.max(0, matchIdx - beforeContext);
  const end = Math.min(fullText.length, matchIdx + q.length + afterContext);
  const prefix = start > 0 ? '…' : '';
  const suffix = end < fullText.length ? '…' : '';
  return `${prefix}${fullText.slice(start, end)}${suffix}`;
}

export function countNoteChars(title: string, body: string): number {
  const cleanBody = body.replace(
    /!\[[^\]]*\]\(note-image:[0-9a-f]{64}(?:\s+(?:"[^"]*"|'[^']*'))?\)/g,
    ''
  );
  const combined = `${title}${cleanBody}`.replace(/\s+/g, '');
  return combined.length;
}

export function formatNoteTime(iso: string): string {
  if (!iso) return '';
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return iso;

  const now = new Date();
  const startOfToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  const startOfDate = new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
  const diffDays = Math.round((startOfToday - startOfDate) / 86_400_000);

  const hh = String(date.getHours()).padStart(2, '0');
  const mm = String(date.getMinutes()).padStart(2, '0');

  if (diffDays === 0) return `今天 ${hh}:${mm}`;
  if (diffDays === 1) return `昨天 ${hh}:${mm}`;
  if (date.getFullYear() === now.getFullYear()) {
    return `${date.getMonth() + 1}月${date.getDate()}日`;
  }
  const m = String(date.getMonth() + 1).padStart(2, '0');
  const d = String(date.getDate()).padStart(2, '0');
  return `${date.getFullYear()}/${m}/${d}`;
}

export type PastedImageResult = { dataUrl: string } | { error: string } | null;

export function readPastedImageAsDataUrl(e: ClipboardEvent): Promise<PastedImageResult> {
  const items = e.clipboardData?.items;
  if (!items || items.length === 0) return Promise.resolve(null);

  let imageFile: File | null = null;
  for (let i = 0; i < items.length; i += 1) {
    const item = items[i];
    if (item.kind === 'file' && item.type.startsWith('image/')) {
      const file = item.getAsFile();
      if (file) {
        imageFile = file;
        break;
      }
    }
  }

  if (!imageFile) return Promise.resolve(null);

  e.preventDefault();

  if (!ALLOWED_IMAGE_MIMES.has(imageFile.type.toLowerCase())) {
    return Promise.resolve({ error: '仅支持 PNG、JPG、GIF、WebP 格式图片' });
  }
  if (imageFile.size > MAX_IMAGE_BYTES) {
    return Promise.resolve({ error: '图片大小不能超过 8 MB' });
  }

  return new Promise<PastedImageResult>((resolve) => {
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === 'string' && reader.result.startsWith('data:image/')) {
        resolve({ dataUrl: reader.result });
      } else {
        resolve({ error: '读取剪贴板图片失败' });
      }
    };
    reader.onerror = () => resolve({ error: '读取剪贴板图片失败' });
    reader.readAsDataURL(imageFile);
  });
}
