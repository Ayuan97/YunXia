<script lang="ts">
let activeImageResizeCancel: (() => void) | null = null;

if (typeof window !== 'undefined') {
  window.addEventListener(
    'keydown',
    (e: KeyboardEvent) => {
      if (!activeImageResizeCancel || e.key !== 'Escape') return;
      e.preventDefault();
      e.stopPropagation();
      e.stopImmediatePropagation();
      activeImageResizeCancel();
    },
    true
  );
}
</script>

<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { Editor, Extension, type JSONContent } from '@tiptap/core';
import StarterKit from '@tiptap/starter-kit';
import { Markdown } from '@tiptap/markdown';
import { Tokenizer } from 'marked';
import Image from '@tiptap/extension-image';
import { TaskItem, TaskList } from '@tiptap/extension-list';
import { TableKit } from '@tiptap/extension-table';
import { EditorState, Plugin, PluginKey, TextSelection } from '@tiptap/pm/state';
import { closeHistory } from '@tiptap/pm/history';
import { Decoration, DecorationSet, type NodeView } from '@tiptap/pm/view';
import type { Node as ProseMirrorNode } from '@tiptap/pm/model';
import { notesApi } from '../../api/notes';
import { formatError } from '../../utils/format';
import {
  formatNoteImageWidthTitle,
  isSafeDataImageUrl,
  NOTE_IMAGE_MIN_WIDTH,
  parseNoteImageHash,
  parseNoteImageWidth,
  readPastedImageAsDataUrl
} from '../../utils/noteMarkdown';
import { findDocTextMatches, type DocFindMatch } from '../../composables/useNoteFind';
import NoteImageLightbox from './NoteImageLightbox.vue';

export type RichFormatKind =
  | 'bold'
  | 'italic'
  | 'code'
  | 'heading'
  | 'bullet'
  | 'ordered'
  | 'checklist'
  | 'blockquote'
  | 'codeBlock';

const props = withDefaults(
  defineProps<{
    modelValue: string;
    docKey: string;
    bucket: string;
    readonly?: boolean;
    compact?: boolean;
    placeholder?: string;
    imageMap: Record<string, string>;
    failedImages: Set<string>;
  }>(),
  {
    readonly: false,
    compact: false,
    placeholder: '开始记录…'
  }
);

const emit = defineEmits<{
  'update:modelValue': [val: string];
  needImage: [hash: string];
  imageCached: [hash: string, dataUrl: string];
  pastingChange: [pasting: boolean];
  pasteError: [message: string];
  composingChange: [composing: boolean];
  editorFocus: [];
  editorBlur: [];
}>();

const hostRef = ref<HTMLElement | null>(null);
const isEmpty = ref(true);
const isPasting = ref(false);
const lightboxOpen = ref(false);
const lightboxSrc = ref('');
const lightboxAlt = ref('');

function openImageLightbox(src: string, alt: string) {
  if (!isSafeDataImageUrl(src)) return;
  lightboxSrc.value = src;
  lightboxAlt.value = alt || '截图';
  lightboxOpen.value = true;
}

let editor: Editor | null = null;
let suppressUpdate = false;
let lastSyncedMarkdown = props.modelValue;
let isUnmounted = false;
let composingState = false;

// Mounted image NodeViews keyed by hash so loading one image never rebuilds already-rendered images
const imageViewRefreshers = new Map<string, Set<() => void>>();
const renderedImageHashes = new Set<string>();
const renderedFailedHashes = new Set<string>();

function registerImageRefresher(hash: string, fn: () => void) {
  let set = imageViewRefreshers.get(hash);
  if (!set) {
    set = new Set();
    imageViewRefreshers.set(hash, set);
  }
  set.add(fn);
}

function unregisterImageRefresher(hash: string, fn: () => void) {
  const set = imageViewRefreshers.get(hash);
  if (!set) return;
  set.delete(fn);
  if (set.size === 0) {
    imageViewRefreshers.delete(hash);
  }
}

// Find state inside ProseMirror plugin
interface FindPluginState {
  query: string;
  activeIndex: number;
  matches: DocFindMatch[];
  decorations: DecorationSet;
}

const findPluginKey = new PluginKey<FindPluginState>('noteFindHighlight');

function buildFindState(doc: ProseMirrorNode, query: string, activeIndex: number): FindPluginState {
  const matches = query.trim() ? findDocTextMatches(doc, query) : [];
  if (matches.length === 0) {
    return { query, activeIndex: -1, matches: [], decorations: DecorationSet.empty };
  }
  const safeIdx = activeIndex >= 0 && activeIndex < matches.length ? activeIndex : 0;
  const decos = matches.map((m, idx) =>
    Decoration.inline(m.from, m.to, {
      class: idx === safeIdx ? 'rn-find-match rn-find-active' : 'rn-find-match'
    })
  );
  return {
    query,
    activeIndex: safeIdx,
    matches,
    decorations: DecorationSet.create(doc, decos)
  };
}

const NoteFindExtension = Extension.create({
  name: 'noteFindHighlight',
  addProseMirrorPlugins() {
    return [
      new Plugin<FindPluginState>({
        key: findPluginKey,
        state: {
          init: () => ({
            query: '',
            activeIndex: -1,
            matches: [],
            decorations: DecorationSet.empty
          }),
          apply(tr, prev) {
            const meta = tr.getMeta(findPluginKey) as
              | { query: string; activeIndex: number }
              | undefined;
            if (meta) {
              return buildFindState(tr.doc, meta.query, meta.activeIndex);
            }
            if (tr.docChanged && prev.query.trim()) {
              return buildFindState(tr.doc, prev.query, prev.activeIndex);
            }
            return prev;
          }
        },
        props: {
          decorations(state) {
            return findPluginKey.getState(state)?.decorations ?? DecorationSet.empty;
          }
        }
      })
    ];
  }
});

// Treat raw HTML in Markdown as plain text at the Marked tokenizer level (does not touch code blocks)
class PlainTextHtmlTokenizer extends Tokenizer {
  override html(_src: string): undefined {
    return undefined;
  }
  override tag(_src: string): undefined {
    return undefined;
  }
}

// Keep standalone image paragraphs wrapped in <paragraph> so inline NoteImage is never unwrapped to block
const InlineImageParagraph = Extension.create({
  name: 'inlineImageParagraph',
  priority: 1100,
  markdownTokenName: 'paragraph',
  parseMarkdown(token, helpers) {
    const tokens = token.tokens;
    if (Array.isArray(tokens) && tokens.length === 1 && tokens[0]?.type === 'image') {
      return helpers.createNode('paragraph', {}, helpers.parseInline(tokens));
    }
    return [];
  }
});

// Pending paste position tracking across transactions
interface PendingPasteSlot {
  pos: number;
}
const PASTE_INSERT_META = 'notePasteInsert';
const pendingPasteSlots = new Set<PendingPasteSlot>();
let activePasteTask: Promise<boolean> | null = null;
let pendingPasteCount = 0;

function hasClipboardImage(e: ClipboardEvent): boolean {
  const items = e.clipboardData?.items;
  if (!items || items.length === 0) return false;
  for (let i = 0; i < items.length; i += 1) {
    const item = items[i];
    if (item.kind === 'file' && item.type.startsWith('image/')) {
      return true;
    }
  }
  return false;
}

function handlePasteImage(e: ClipboardEvent): boolean {
  if (props.readonly || !editor || !hasClipboardImage(e)) return false;

  const { state: initialState } = editor;
  const imageType = initialState.schema.nodes.image;
  const $initialPos = initialState.doc.resolve(initialState.selection.from);
  if (
    !imageType ||
    !$initialPos.parent.canReplaceWith($initialPos.index(), $initialPos.index(), imageType)
  ) {
    e.preventDefault();
    emit('pasteError', '当前位置（如代码块内）不支持插入图片，请移至正文段落后粘贴');
    return true;
  }

  const readPromise = readPastedImageAsDataUrl(e);
  const startDocKey = props.docKey;
  const slot: PendingPasteSlot = {
    pos: initialState.selection.from
  };
  pendingPasteSlots.add(slot);

  const prevTask = activePasteTask;
  pendingPasteCount += 1;
  isPasting.value = true;
  emit('pastingChange', true);

  let currentTask!: Promise<boolean>;
  currentTask = (async (): Promise<boolean> => {
    try {
      const res = await readPromise;
      if (!res) {
        return prevTask ? await prevTask : true;
      }
      if ('error' in res) {
        if (!isUnmounted) emit('pasteError', res.error);
        return false;
      }
      if (!props.bucket) {
        if (!isUnmounted) emit('pasteError', '请先连接 OSS 存储桶后再粘贴图片');
        return false;
      }
      if (prevTask) {
        await prevTask;
      }
      if (isUnmounted || props.readonly || props.docKey !== startDocKey || !editor) {
        return false;
      }

      const hash = await notesApi.image(props.bucket, res.dataUrl);
      if (isUnmounted || props.readonly || props.docKey !== startDocKey || !editor) {
        return false;
      }

      emit('imageCached', hash, res.dataUrl);

      const { state } = editor;
      const insertPos = Math.max(0, Math.min(slot.pos, state.doc.content.size));
      const nodeType = state.schema.nodes.image;
      const $insertPos = state.doc.resolve(insertPos);
      if (
        !nodeType ||
        !$insertPos.parent.canReplaceWith($insertPos.index(), $insertPos.index(), nodeType)
      ) {
        if (!isUnmounted) {
          emit('pasteError', '当前位置（如代码块内）不支持插入图片，请移至正文段落后粘贴');
        }
        return false;
      }

      const imgNode = nodeType.create({
        src: `note-image:${hash}`,
        alt: '截图'
      });
      const shouldAdvanceCursor =
        editor.view.hasFocus() &&
        state.selection.empty &&
        state.selection.from === insertPos;

      const tr = state.tr.insert(insertPos, imgNode).setMeta(PASTE_INSERT_META, true);
      if (shouldAdvanceCursor) {
        const afterPos = Math.min(insertPos + imgNode.nodeSize, tr.doc.content.size);
        tr.setSelection(TextSelection.near(tr.doc.resolve(afterPos)));
        tr.scrollIntoView();
      }
      editor.view.dispatch(tr);
      return true;
    } catch (err) {
      if (!isUnmounted) {
        emit('pasteError', formatError(err));
      }
      return false;
    } finally {
      pendingPasteSlots.delete(slot);
      pendingPasteCount = Math.max(0, pendingPasteCount - 1);
      if (activePasteTask === currentTask) {
        activePasteTask = null;
      }
      if (!isUnmounted && pendingPasteCount === 0) {
        isPasting.value = false;
        emit('pastingChange', false);
      }
    }
  })();

  activePasteTask = currentTask;
  return true;
}

// Custom safe NoteImage extension: only renders note-image:<64-hex> from local cache
const NoteImage = Image.extend({
  inline: true,
  group: 'inline',
  draggable: false,

  renderMarkdown(node: JSONContent) {
    const src = typeof node.attrs?.src === 'string' ? node.attrs.src.trim() : '';
    const alt =
      typeof node.attrs?.alt === 'string' && node.attrs.alt.trim()
        ? node.attrs.alt.trim().replace(/[\r\n\]]/g, '')
        : '截图';
    const hash = parseNoteImageHash(src);
    if (hash) {
      const width = parseNoteImageWidth(node.attrs?.title);
      const widthTitle = formatNoteImageWidthTitle(width);
      return widthTitle
        ? `![${alt}](note-image:${hash} "${widthTitle}")`
        : `![${alt}](note-image:${hash})`;
    }
    if (!src || /^data:/i.test(src)) {
      return '';
    }
    const rawAlt =
      typeof node.attrs?.alt === 'string' ? node.attrs.alt.replace(/[\r\n\]]/g, '') : '';
    return `![${rawAlt}](${src})`;
  },

  addNodeView() {
    return ({ node, view, getPos }): NodeView => {
      let currentNode = node;
      let registeredHash: string | null = null;
      let lastRenderedState = '';
      let imgEl: HTMLImageElement | null = null;
      let handleEl: HTMLSpanElement | null = null;
      let resetBtnEl: HTMLButtonElement | null = null;
      let sizeTipEl: HTMLSpanElement | null = null;
      let isResizing = false;
      let activePointerId: number | null = null;
      let startX = 0;
      let startY = 0;
      let startWidth = 0;
      let startHeight = 0;
      let maxDragWidth = NOTE_IMAGE_MIN_WIDTH;
      let dragWidth: number | null = null;
      let hasMoved = false;

      const dom = document.createElement('span');
      dom.className = 'rn-img-wrap';
      dom.contentEditable = 'false';

      const updateTinyState = () => {
        if (!imgEl) {
          dom.classList.remove('is-tiny-img');
          return;
        }
        const rect = imgEl.getBoundingClientRect();
        const isTiny = (rect.width > 0 && rect.width <= 84) || (rect.height > 0 && rect.height <= 48);
        dom.classList.toggle('is-tiny-img', isTiny);
      };

      const hideSizeTip = () => {
        if (sizeTipEl) {
          sizeTipEl.style.display = 'none';
        }
      };

      const updateSizeTip = () => {
        if (!imgEl || !handleEl || !sizeTipEl) return;
        const imgRect = imgEl.getBoundingClientRect();
        const displayW = Math.round(imgRect.width);
        const displayH = Math.round(imgRect.height);
        if (displayW <= 0 || displayH <= 0) return;

        sizeTipEl.textContent = `${displayW} × ${displayH} px`;
        sizeTipEl.style.display = 'block';

        const handleRect = handleEl.getBoundingClientRect();
        const tipRect = sizeTipEl.getBoundingClientRect();
        const margin = 8;
        const left = Math.max(
          margin,
          Math.min(window.innerWidth - tipRect.width - margin, handleRect.right - tipRect.width)
        );
        let top = handleRect.bottom + 6;
        if (top + tipRect.height > window.innerHeight - margin) {
          top = handleRect.top - tipRect.height - 6;
        }
        top = Math.max(margin, Math.min(window.innerHeight - tipRect.height - margin, top));
        sizeTipEl.style.left = `${Math.round(left)}px`;
        sizeTipEl.style.top = `${Math.round(top)}px`;
      };

      const applyWidthStyle = () => {
        if (!imgEl || isResizing) return;
        const width = parseNoteImageWidth(currentNode.attrs?.title);
        if (width !== null) {
          dom.classList.add('has-custom-width');
          imgEl.style.width = `${width}px`;
        } else {
          dom.classList.remove('has-custom-width');
          imgEl.style.width = '';
        }
        updateTinyState();
      };

      const commitImageWidth = (nextWidth: number | null) => {
        if (props.readonly) {
          applyWidthStyle();
          return;
        }
        const pos = typeof getPos === 'function' ? getPos() : undefined;
        if (typeof pos === 'number') {
          const liveNode = view.state.doc.nodeAt(pos);
          if (liveNode && liveNode.type.name === currentNode.type.name) {
            const nextTitle = formatNoteImageWidthTitle(nextWidth);
            const prevTitle =
              typeof liveNode.attrs?.title === 'string' ? liveNode.attrs.title : null;
            if (nextTitle !== prevTitle) {
              const tr = closeHistory(view.state.tr).setNodeMarkup(pos, undefined, {
                ...liveNode.attrs,
                title: nextTitle
              });
              view.dispatch(tr);
              view.dom.focus({ preventScroll: true });
              return;
            }
          }
        }
        applyWidthStyle();
      };

      const cancelResize = () => {
        if (!isResizing) return;
        isResizing = false;
        if (activeImageResizeCancel === cancelResize) {
          activeImageResizeCancel = null;
        }
        const pid = activePointerId;
        activePointerId = null;
        dragWidth = null;
        hasMoved = false;
        if (handleEl && pid !== null && handleEl.hasPointerCapture(pid)) {
          handleEl.releasePointerCapture(pid);
        }
        hideSizeTip();
        dom.classList.remove('is-resizing');
        applyWidthStyle();
      };

      const render = () => {
        const src = typeof currentNode.attrs?.src === 'string' ? currentNode.attrs.src : '';
        const alt = typeof currentNode.attrs?.alt === 'string' ? currentNode.attrs.alt : '截图';
        const hash = parseNoteImageHash(src);

        if (registeredHash !== hash) {
          if (registeredHash) unregisterImageRefresher(registeredHash, render);
          registeredHash = hash;
          if (registeredHash) registerImageRefresher(registeredHash, render);
        }

        if (!hash) {
          const stateKey = `blocked:${src}:${alt}`;
          if (stateKey === lastRenderedState) return;
          cancelResize();
          lastRenderedState = stateKey;
          imgEl = null;
          handleEl = null;
          resetBtnEl = null;
          sizeTipEl = null;
          dom.classList.remove('has-custom-width', 'is-tiny-img');
          dom.innerHTML = '';
          const blocked = document.createElement('span');
          blocked.className = 'rn-img-status rn-img-blocked';
          blocked.textContent = alt && alt !== '截图' ? `[已拦截外部图片：${alt}]` : '[已拦截外部图片]';
          dom.appendChild(blocked);
          return;
        }

        const dataUrl = props.imageMap[hash];
        if (isSafeDataImageUrl(dataUrl)) {
          const stateKey = `img:${hash}`;
          if (stateKey !== lastRenderedState || !imgEl) {
            cancelResize();
            lastRenderedState = stateKey;
            dom.innerHTML = '';

            const img = document.createElement('img');
            img.className = 'rn-img';
            img.src = dataUrl;
            img.alt = alt || '截图';
            img.draggable = false;
            img.addEventListener('load', () => {
              updateTinyState();
            });
            img.addEventListener('dblclick', (e) => {
              e.preventDefault();
              e.stopPropagation();
              const liveHash = parseNoteImageHash(
                typeof currentNode.attrs?.src === 'string' ? currentNode.attrs.src : ''
              );
              const liveUrl = liveHash ? props.imageMap[liveHash] : '';
              const liveAlt =
                typeof currentNode.attrs?.alt === 'string' ? currentNode.attrs.alt : '截图';
              openImageLightbox(liveUrl, liveAlt);
            });

            const handle = document.createElement('span');
            handle.className = 'rn-img-resize-handle';
            handle.setAttribute('aria-hidden', 'true');
            handle.title = '拖动缩放图片';
            handle.addEventListener('mousedown', (e) => {
              e.preventDefault();
              e.stopPropagation();
            });
            handle.addEventListener('dblclick', (e) => {
              e.preventDefault();
              e.stopPropagation();
            });
            handle.addEventListener('pointerdown', (e) => {
              if (props.readonly || e.button !== 0 || !imgEl) return;
              e.preventDefault();
              e.stopPropagation();
              const rect = imgEl.getBoundingClientRect();
              const blockEl = dom.closest('p, li, td, th, blockquote') as HTMLElement | null;
              const containerWidth =
                blockEl?.clientWidth || view.dom.clientWidth || hostRef.value?.clientWidth || rect.width;
              startX = e.clientX;
              startY = e.clientY;
              startWidth =
                rect.width > 0
                  ? rect.width
                  : parseNoteImageWidth(currentNode.attrs?.title) ?? (imgEl.naturalWidth || 160);
              startHeight =
                rect.height > 0 ? rect.height : imgEl.naturalHeight || startWidth;
              maxDragWidth = Math.max(NOTE_IMAGE_MIN_WIDTH, Math.floor(containerWidth));
              activePointerId = e.pointerId;
              dragWidth = null;
              hasMoved = false;
              isResizing = true;
              activeImageResizeCancel = cancelResize;
              dom.classList.add('is-resizing');
              handle.setPointerCapture(e.pointerId);
              updateSizeTip();
            });
            handle.addEventListener('pointermove', (e) => {
              if (!isResizing || activePointerId !== e.pointerId || !imgEl) return;
              if (props.readonly) {
                cancelResize();
                return;
              }
              const dx = e.clientX - startX;
              const dy = e.clientY - startY;
              if (!hasMoved && Math.abs(dx) < 2 && Math.abs(dy) < 2) return;
              hasMoved = true;
              e.preventDefault();
              const diagSq = startWidth * startWidth + startHeight * startHeight;
              const delta =
                diagSq > 0 ? (dx * startWidth * startWidth + dy * startWidth * startHeight) / diagSq : dx;
              const nextWidth = Math.round(
                Math.max(NOTE_IMAGE_MIN_WIDTH, Math.min(maxDragWidth, startWidth + delta))
              );
              dragWidth = nextWidth;
              dom.classList.add('has-custom-width');
              imgEl.style.width = `${nextWidth}px`;
              updateTinyState();
              updateSizeTip();
            });
            handle.addEventListener('pointerup', (e) => {
              if (!isResizing || activePointerId !== e.pointerId) return;
              const finalWidth = dragWidth;
              const moved = hasMoved;
              const initialWidth = Math.round(startWidth);
              isResizing = false;
              if (activeImageResizeCancel === cancelResize) {
                activeImageResizeCancel = null;
              }
              activePointerId = null;
              dragWidth = null;
              hasMoved = false;
              if (handle.hasPointerCapture(e.pointerId)) {
                handle.releasePointerCapture(e.pointerId);
              }
              hideSizeTip();
              dom.classList.remove('is-resizing');

              if (props.readonly || !moved || finalWidth === null || finalWidth === initialWidth) {
                applyWidthStyle();
                return;
              }

              commitImageWidth(finalWidth);
            });
            handle.addEventListener('pointercancel', (e) => {
              if (!isResizing || activePointerId !== e.pointerId) return;
              cancelResize();
            });
            handle.addEventListener('lostpointercapture', () => {
              cancelResize();
            });

            const resetBtn = document.createElement('button');
            resetBtn.type = 'button';
            resetBtn.className = 'rn-img-reset-btn';
            resetBtn.title = '恢复默认大小';
            resetBtn.setAttribute('aria-label', '恢复默认大小');
            resetBtn.innerHTML =
              '<svg viewBox="0 0 16 16" width="10" height="10" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3.5 6.5H7.5V2.5"/><path d="M4 6.2A4.5 4.5 0 1 1 3.7 10.5"/></svg>';
            resetBtn.addEventListener('mousedown', (e) => {
              e.preventDefault();
              e.stopPropagation();
            });
            resetBtn.addEventListener('dblclick', (e) => {
              e.preventDefault();
              e.stopPropagation();
            });
            resetBtn.addEventListener('click', (e) => {
              e.preventDefault();
              e.stopPropagation();
              commitImageWidth(null);
            });

            const sizeTip = document.createElement('span');
            sizeTip.className = 'rn-img-size-tip';
            sizeTip.setAttribute('aria-hidden', 'true');
            sizeTip.style.display = 'none';

            imgEl = img;
            handleEl = handle;
            resetBtnEl = resetBtn;
            sizeTipEl = sizeTip;
            dom.appendChild(img);
            dom.appendChild(resetBtn);
            dom.appendChild(handle);
            dom.appendChild(sizeTip);
          } else {
            const nextAlt = alt || '截图';
            if (imgEl.alt !== nextAlt) imgEl.alt = nextAlt;
          }
          applyWidthStyle();
          return;
        }

        const isFailed = props.failedImages.has(hash);
        const stateKey = isFailed ? `err:${hash}` : `loading:${hash}`;
        if (stateKey === lastRenderedState) return;
        cancelResize();
        lastRenderedState = stateKey;
        imgEl = null;
        handleEl = null;
        resetBtnEl = null;
        sizeTipEl = null;
        dom.classList.remove('has-custom-width', 'is-tiny-img');
        dom.innerHTML = '';
        const status = document.createElement('span');
        if (isFailed) {
          status.className = 'rn-img-status rn-img-error';
          status.textContent = '[图片加载失败]';
        } else {
          status.className = 'rn-img-status';
          status.textContent = '[图片加载中…]';
          emit('needImage', hash);
        }
        dom.appendChild(status);
      };

      render();

      return {
        dom,
        update(updatedNode) {
          if (updatedNode.type.name !== currentNode.type.name) return false;
          currentNode = updatedNode;
          render();
          return true;
        },
        stopEvent(event) {
          if (isResizing) return true;
          const target = event.target as HTMLElement | null;
          if (!target) return false;
          return Boolean(
            (handleEl && (target === handleEl || handleEl.contains(target))) ||
              (resetBtnEl && (target === resetBtnEl || resetBtnEl.contains(target)))
          );
        },
        ignoreMutation() {
          return true;
        },
        destroy() {
          cancelResize();
          if (registeredHash) {
            unregisterImageRefresher(registeredHash, render);
            registeredHash = null;
          }
        }
      };
    };
  }
});

function refreshChangedImageViews() {
  for (const [hash, set] of imageViewRefreshers) {
    const hasData = isSafeDataImageUrl(props.imageMap[hash]);
    const hasFailed = props.failedImages.has(hash);
    const wasLoaded = renderedImageHashes.has(hash);
    const wasFailed = renderedFailedHashes.has(hash);
    if (hasData !== wasLoaded || hasFailed !== wasFailed) {
      if (hasData) renderedImageHashes.add(hash);
      else renderedImageHashes.delete(hash);
      if (hasFailed) renderedFailedHashes.add(hash);
      else renderedFailedHashes.delete(hash);
      for (const fn of set) {
        fn();
      }
    }
  }
}

watch(
  () => [Object.keys(props.imageMap).length, props.failedImages.size] as const,
  () => {
    refreshChangedImageViews();
  }
);

function serializeMarkdown(ed: Editor): string {
  const md = ed.getMarkdown();
  return md === '\n' ? '' : md;
}

function loadDocumentResetHistory(markdown: string) {
  if (!editor) return;
  suppressUpdate = true;
  try {
    editor.commands.setContent(markdown || '', {
      emitUpdate: false,
      contentType: 'markdown'
    });
    const freshState = EditorState.create({
      doc: editor.state.doc,
      plugins: editor.state.plugins
    });
    editor.view.updateState(freshState);
    lastSyncedMarkdown = markdown;
    isEmpty.value = editor.isEmpty;
  } finally {
    suppressUpdate = false;
  }
}

onMounted(() => {
  isUnmounted = false;
  if (!hostRef.value) return;

  editor = new Editor({
    element: hostRef.value,
    editable: !props.readonly,
    content: props.modelValue || '',
    contentType: 'markdown',
    extensions: [
      StarterKit.configure({
        underline: false,
        link: {
          openOnClick: false,
          autolink: false
        }
      }),
      TaskList,
      TaskItem.configure({ nested: true }),
      TableKit.configure({
        table: { resizable: false }
      }),
      NoteImage.configure({
        inline: true,
        allowBase64: false
      }),
      InlineImageParagraph,
      Markdown.configure({
        markedOptions: {
          gfm: true,
          breaks: true,
          tokenizer: new PlainTextHtmlTokenizer()
        }
      }),
      NoteFindExtension
    ],
    editorProps: {
      attributes: {
        class: 'rn-prosemirror',
        'aria-label': '笔记正文'
      },
      handlePaste(view, event) {
        if (props.readonly) return true;
        if (handlePasteImage(event)) {
          return true;
        }
        const html = event.clipboardData?.getData('text/html');
        if (html) {
          event.preventDefault();
          const plain = event.clipboardData?.getData('text/plain') || '';
          if (plain) {
            view.dispatch(view.state.tr.insertText(plain));
          }
          return true;
        }
        return false;
      },
      handleDrop(_view, event, _slice, moved) {
        if (props.readonly) {
          event.preventDefault();
          return true;
        }
        if (!moved) {
          event.preventDefault();
          return true;
        }
        return false;
      },
      handleDoubleClickOn(_view, _pos, node, _nodePos, event) {
        if (node.type.name !== 'image') return false;
        const target = event.target as HTMLElement | null;
        if (target?.closest('.rn-img-resize-handle')) return true;
        const src = typeof node.attrs?.src === 'string' ? node.attrs.src : '';
        const hash = parseNoteImageHash(src);
        if (!hash) return false;
        const dataUrl = props.imageMap[hash];
        if (!isSafeDataImageUrl(dataUrl)) return false;
        event.preventDefault();
        openImageLightbox(
          dataUrl,
          typeof node.attrs?.alt === 'string' ? node.attrs.alt : '截图'
        );
        return true;
      },
      handleDOMEvents: {
        compositionstart() {
          composingState = true;
          emit('composingChange', true);
          return false;
        },
        compositionend() {
          composingState = false;
          emit('composingChange', false);
          return false;
        },
        click(_view, event) {
          const target = event.target as HTMLElement | null;
          if (target?.closest('a')) {
            event.preventDefault();
            return true;
          }
          return false;
        }
      }
    },
    onTransaction({ transaction }) {
      if (transaction.docChanged && pendingPasteSlots.size > 0) {
        const assoc = transaction.getMeta(PASTE_INSERT_META) ? 1 : -1;
        for (const slot of pendingPasteSlots) {
          slot.pos = transaction.mapping.map(slot.pos, assoc);
        }
      }
    },
    onUpdate({ editor: ed }) {
      isEmpty.value = ed.isEmpty;
      if (suppressUpdate) return;
      const nextMd = serializeMarkdown(ed);
      lastSyncedMarkdown = nextMd;
      emit('update:modelValue', nextMd);
    },
    onFocus() {
      emit('editorFocus');
    },
    onBlur() {
      emit('editorBlur');
    }
  });

  isEmpty.value = editor.isEmpty;
  lastSyncedMarkdown = props.modelValue;
});

watch(
  () => props.readonly,
  (ro) => {
    editor?.setEditable(!ro, false);
  }
);

watch(
  () => props.docKey,
  () => {
    pendingPasteSlots.clear();
    loadDocumentResetHistory(props.modelValue);
  }
);

watch(
  () => props.modelValue,
  (next) => {
    if (!editor) return;
    if (next === lastSyncedMarkdown) return;
    loadDocumentResetHistory(next);
  }
);

onBeforeUnmount(() => {
  isUnmounted = true;
  pendingPasteSlots.clear();
  imageViewRefreshers.clear();
  renderedImageHashes.clear();
  renderedFailedHashes.clear();
  editor?.destroy();
  editor = null;
});

function applyFormat(kind: RichFormatKind) {
  if (!editor || props.readonly) return;
  const chain = editor.chain().focus();
  switch (kind) {
    case 'bold':
      chain.toggleBold().run();
      break;
    case 'italic':
      chain.toggleItalic().run();
      break;
    case 'code':
      chain.toggleCode().run();
      break;
    case 'heading':
      chain.toggleHeading({ level: 2 }).run();
      break;
    case 'bullet':
      chain.toggleBulletList().run();
      break;
    case 'ordered':
      chain.toggleOrderedList().run();
      break;
    case 'checklist':
      chain.toggleTaskList().run();
      break;
    case 'blockquote':
      chain.toggleBlockquote().run();
      break;
    case 'codeBlock':
      chain.toggleCodeBlock().run();
      break;
  }
}

function focus(options?: { cursor?: number; preventScroll?: boolean }) {
  if (!editor) return;
  if (typeof options?.cursor === 'number') {
    const maxPos = editor.state.doc.content.size;
    const clamped = Math.max(0, Math.min(options.cursor, maxPos));
    const tr = editor.state.tr.setSelection(TextSelection.near(editor.state.doc.resolve(clamped)));
    editor.view.dispatch(tr);
  }
  editor.view.dom.focus({ preventScroll: options?.preventScroll ?? false });
}

function getCursorPos(): number {
  return editor ? editor.state.selection.from : 0;
}

function setCursorPos(pos: number) {
  if (!editor) return;
  const maxPos = editor.state.doc.content.size;
  const clamped = Math.max(0, Math.min(pos, maxPos));
  const tr = editor.state.tr.setSelection(TextSelection.near(editor.state.doc.resolve(clamped)));
  editor.view.dispatch(tr);
}

function getSelectedText(): string {
  if (!editor) return '';
  const { from, to } = editor.state.selection;
  if (from === to) return '';
  return editor.state.doc.textBetween(from, to, ' ');
}

function setFind(query: string, activeIndex: number): number {
  if (!editor) return 0;
  const tr = editor.state.tr.setMeta(findPluginKey, { query, activeIndex });
  editor.view.dispatch(tr);
  return findPluginKey.getState(editor.state)?.matches.length ?? 0;
}

function scrollToActiveFind() {
  if (!hostRef.value) return;
  const activeEl = hostRef.value.querySelector('.rn-find-active') as HTMLElement | null;
  activeEl?.scrollIntoView({ block: 'center', behavior: 'instant' });
}

function focusAtActiveFind() {
  if (!editor) return;
  const state = findPluginKey.getState(editor.state);
  const match = state && state.activeIndex >= 0 ? state.matches[state.activeIndex] : null;
  if (match) {
    focus({ cursor: match.from, preventScroll: true });
  } else {
    focus({ preventScroll: true });
  }
}

async function waitForPendingPaste(): Promise<boolean> {
  if (!activePasteTask) return true;
  return activePasteTask;
}

function isComposing(): boolean {
  return composingState;
}

defineExpose({
  applyFormat,
  focus,
  getCursorPos,
  setCursorPos,
  getSelectedText,
  setFind,
  scrollToActiveFind,
  focusAtActiveFind,
  waitForPendingPaste,
  isComposing
});
</script>

<template>
  <div
    class="rich-note-editor"
    :class="{
      'is-compact': compact,
      'is-readonly': readonly,
      'is-empty': isEmpty
    }"
    :data-placeholder="placeholder"
  >
    <div v-if="isPasting" class="rn-paste-hint" aria-live="polite">正在保存截图…</div>
    <div ref="hostRef" class="rn-host" />
    <NoteImageLightbox
      :open="lightboxOpen"
      :src="lightboxSrc"
      :alt="lightboxAlt"
      @close="lightboxOpen = false"
    />
  </div>
</template>

<style scoped>
.rich-note-editor {
  position: relative;
  flex: 1 0 auto;
  display: flex;
  flex-direction: column;
  min-width: 0;
  min-height: 260px;
  font-size: 14px;
  line-height: 1.75;
  color: var(--text-primary);
  word-break: break-word;
}

.rich-note-editor.is-compact {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  font-size: 13px;
  line-height: 1.6;
  padding: 4px 0;
}

.rich-note-editor.is-empty::before {
  content: attr(data-placeholder);
  position: absolute;
  top: 0;
  left: 0;
  color: var(--text-tertiary);
  pointer-events: none;
  user-select: none;
}

.rich-note-editor.is-compact.is-empty::before {
  top: 4px;
}

.rn-host {
  flex: 1 0 auto;
  display: flex;
  flex-direction: column;
  min-width: 0;
}

.rn-host :deep(.rn-prosemirror) {
  flex: 1 0 auto;
  outline: none;
  min-height: 100%;
  white-space: pre-wrap;
  user-select: text;
}

.rn-paste-hint {
  align-self: flex-start;
  margin-bottom: 6px;
  padding: 2px 8px;
  border-radius: var(--radius-sm);
  background: var(--bg-subtle);
  color: var(--text-secondary);
  font-size: 11.5px;
  line-height: 1.5;
}

.rn-host :deep(p) {
  margin: 0 0 8px;
}

.is-compact .rn-host :deep(p) {
  margin: 0 0 5px;
}

.rn-host :deep(p:last-child) {
  margin-bottom: 0;
}

.rn-host :deep(h1),
.rn-host :deep(h2),
.rn-host :deep(h3),
.rn-host :deep(h4) {
  margin: 12px 0 6px;
  font-weight: 600;
  line-height: 1.35;
  color: var(--text-primary);
}

.rn-host :deep(h1) { font-size: 20px; }
.rn-host :deep(h2) { font-size: 17px; }
.rn-host :deep(h3) { font-size: 15px; }

.is-compact .rn-host :deep(h1) { font-size: 16px; }
.is-compact .rn-host :deep(h2) { font-size: 14.5px; }
.is-compact .rn-host :deep(h3) { font-size: 13.5px; }

.rn-host :deep(ul),
.rn-host :deep(ol) {
  margin: 0 0 8px;
  padding-left: 22px;
}

.rn-host :deep(li) {
  margin: 2px 0;
}

.rn-host :deep(li > p) {
  margin: 0;
}

.rn-host :deep(ul[data-type='taskList']) {
  list-style: none;
  padding-left: 2px;
}

.rn-host :deep(ul[data-type='taskList'] li) {
  display: flex;
  align-items: flex-start;
  gap: 7px;
  margin: 3px 0;
}

.rn-host :deep(ul[data-type='taskList'] li > label) {
  flex-shrink: 0;
  display: inline-flex;
  align-items: center;
  margin-top: 4px;
  user-select: none;
}

.is-compact .rn-host :deep(ul[data-type='taskList'] li > label) {
  margin-top: 3px;
}

.rn-host :deep(ul[data-type='taskList'] li > label input[type='checkbox']) {
  width: 14px;
  height: 14px;
  margin: 0;
  accent-color: var(--accent);
  cursor: pointer;
}

.is-readonly .rn-host :deep(ul[data-type='taskList'] li > label input[type='checkbox']) {
  pointer-events: none;
}

.rn-host :deep(ul[data-type='taskList'] li > div) {
  flex: 1;
  min-width: 0;
}

.rn-host :deep(ul[data-type='taskList'] li[data-checked='true'] > div) {
  color: var(--text-tertiary);
  text-decoration: line-through;
}

.rn-host :deep(blockquote) {
  margin: 6px 0 10px;
  padding: 5px 12px;
  border-left: 3px solid var(--accent);
  background: var(--bg-subtle);
  color: var(--text-secondary);
  border-radius: 0 var(--radius-sm) var(--radius-sm) 0;
}

.rn-host :deep(code) {
  background: var(--bg-code);
  padding: 1px 5px;
  border-radius: 3px;
  font-family: var(--font-mono);
  font-size: 12.5px;
}

.rn-host :deep(pre) {
  margin: 6px 0 10px;
  padding: 10px 12px;
  background: var(--bg-code);
  border-radius: var(--radius-md);
  overflow-x: auto;
}

.rn-host :deep(pre code) {
  background: transparent;
  padding: 0;
  font-size: 12.5px;
}

.rn-host :deep(hr) {
  border: none;
  border-top: 1px solid var(--border);
  margin: 12px 0;
}

.rn-host :deep(a) {
  color: var(--accent);
  text-decoration: underline;
  text-decoration-style: dotted;
  cursor: default;
}

.rn-host :deep(table) {
  width: 100%;
  border-collapse: collapse;
  margin: 8px 0 12px;
  font-size: 13px;
  table-layout: auto;
}

.rn-host :deep(th),
.rn-host :deep(td) {
  border: 1px solid var(--border);
  padding: 5px 9px;
  text-align: left;
  vertical-align: top;
}

.rn-host :deep(th) {
  background: var(--bg-subtle);
  font-weight: 600;
}

.rn-host :deep(.rn-img-wrap) {
  position: relative;
  display: inline-block;
  max-width: 100%;
  vertical-align: middle;
  margin: 4px 2px;
  line-height: 0;
}

.rn-host :deep(.rn-img) {
  display: block;
  max-width: 100%;
  max-height: 440px;
  height: auto;
  object-fit: contain;
  border-radius: var(--radius-md);
  border: 1px solid var(--border);
  cursor: zoom-in;
}

.is-compact .rn-host :deep(.rn-img) {
  max-height: 180px;
}

.rn-host :deep(.rn-img-wrap.has-custom-width .rn-img) {
  max-height: none;
}

.rn-host :deep(.rn-img-resize-handle) {
  position: absolute;
  right: 3px;
  bottom: 3px;
  width: 14px;
  height: 14px;
  border-radius: 3px;
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  box-shadow: 0 1px 3px rgba(0, 0, 0, 0.2);
  cursor: nwse-resize;
  opacity: 0;
  pointer-events: none;
  touch-action: none;
  transition: opacity 0.12s ease, border-color 0.12s ease;
}

.rn-host :deep(.rn-img-resize-handle::after) {
  content: '';
  position: absolute;
  right: 3px;
  bottom: 3px;
  width: 6px;
  height: 6px;
  border-right: 2px solid var(--text-secondary);
  border-bottom: 2px solid var(--text-secondary);
  border-radius: 0 0 1px 0;
}

.rn-host :deep(.rn-img-wrap:hover .rn-img-resize-handle),
.rn-host :deep(.ProseMirror-selectednode .rn-img-resize-handle),
.rn-host :deep(.rn-img-wrap.is-resizing .rn-img-resize-handle) {
  opacity: 0.92;
  pointer-events: auto;
}

.rn-host :deep(.rn-img-resize-handle:hover),
.rn-host :deep(.rn-img-wrap.is-resizing .rn-img-resize-handle) {
  opacity: 1;
  border-color: var(--accent);
}

.rn-host :deep(.rn-img-wrap.is-resizing .rn-img) {
  outline: 2px solid var(--accent);
  outline-offset: 1px;
}

.is-readonly .rn-host :deep(.rn-img-resize-handle) {
  display: none;
}

.rn-host :deep(.rn-img-reset-btn) {
  position: absolute;
  right: 20px;
  bottom: 3px;
  width: 14px;
  height: 14px;
  padding: 0;
  border-radius: 3px;
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  color: var(--text-secondary);
  box-shadow: 0 1px 3px rgba(0, 0, 0, 0.2);
  display: none;
  align-items: center;
  justify-content: center;
  cursor: pointer;
  opacity: 0;
  pointer-events: none;
  transition: opacity 0.12s ease, border-color 0.12s ease, color 0.12s ease;
}

.rich-note-editor:not(.is-readonly) .rn-host :deep(.rn-img-wrap.has-custom-width:not(.is-resizing) .rn-img-reset-btn) {
  display: inline-flex;
}

.rn-host :deep(.rn-img-wrap.has-custom-width:hover .rn-img-reset-btn),
.rn-host :deep(.ProseMirror-selectednode .rn-img-wrap.has-custom-width .rn-img-reset-btn),
.rn-host :deep(.ProseMirror-selectednode.rn-img-wrap.has-custom-width .rn-img-reset-btn),
.rn-host :deep(.rn-img-reset-btn:focus-visible) {
  opacity: 0.92;
  pointer-events: auto;
}

.rn-host :deep(.rn-img-reset-btn:hover),
.rn-host :deep(.rn-img-reset-btn:focus-visible) {
  opacity: 1;
  border-color: var(--accent);
  color: var(--text-primary);
}

.rn-host :deep(.rn-img-reset-btn:focus-visible) {
  outline: 2px solid var(--accent);
  outline-offset: 1px;
}

.rn-host :deep(.rn-img-wrap.is-tiny-img .rn-img-resize-handle) {
  right: -5px;
  bottom: -5px;
}

.rn-host :deep(.rn-img-wrap.is-tiny-img .rn-img-reset-btn) {
  right: 12px;
  bottom: -5px;
}

.rn-host :deep(.rn-img-size-tip) {
  position: fixed;
  z-index: 9999;
  padding: 2px 6px;
  border-radius: var(--radius-sm);
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  color: var(--text-primary);
  font-size: 11px;
  line-height: 1.4;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  pointer-events: none;
  box-shadow: 0 2px 6px rgba(0, 0, 0, 0.22);
}

.rn-host :deep(.ProseMirror-selectednode .rn-img) {
  outline: 2px solid var(--accent);
  outline-offset: 1px;
}

.rn-host :deep(.rn-img-status) {
  display: inline-block;
  padding: 3px 8px;
  border-radius: var(--radius-sm);
  background: var(--bg-subtle);
  color: var(--text-secondary);
  font-size: 12px;
  line-height: 1.5;
}

.rn-host :deep(.rn-img-error) {
  background: var(--danger-bg);
  color: var(--danger);
}

.rn-host :deep(.rn-find-match) {
  background: color-mix(in srgb, var(--accent) 20%, transparent);
  border-radius: 2px;
}

.rn-host :deep(.rn-find-active) {
  background: color-mix(in srgb, var(--accent) 36%, transparent);
  outline: 1px solid color-mix(in srgb, var(--accent) 65%, transparent);
}
</style>
