<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref } from 'vue';
import type { UnlistenFn } from '@tauri-apps/api/event';
import UiIcon from './components/UiIcon.vue';
import RichNoteEditor from './components/notes/RichNoteEditor.vue';
import { rpc } from './api/rpc';
import { notesApi, onQuickClose, onQuickFocus } from './api/notes';
import { useNoteSaver } from './composables/useNoteSaver';
import { countNoteChars, extractAutoTitle } from './utils/noteMarkdown';
import { formatError } from './utils/format';
import { createEmptyNote, type Note } from './types/notes';
import type { Tag } from './types';

const bucket = ref('');
const tags = ref<Tag[]>([]);
const stateLoading = ref(true);
const stateError = ref('');
const pastingImage = ref(false);
const closing = ref(false);
const composing = ref(false);
const tagMenuOpen = ref(false);

const richEditorRef = ref<InstanceType<typeof RichNoteEditor> | null>(null);
const tagMenuRef = ref<HTMLElement | null>(null);
const editorDocKey = ref('quick:1');

const draft = reactive<Note>(createEmptyNote());
const imageMap = reactive<Record<string, string>>({});
const failedImages = reactive(new Set<string>());

let isUnmounted = false;
let docKeySeq = 1;
let unlistenClose: UnlistenFn | null = null;
let unlistenFocus: UnlistenFn | null = null;

const hasContent = computed(() => Boolean(draft.title.trim() || draft.body.trim()));

const selectedTag = computed<Tag | null>(
  () => tags.value.find((t) => t.id === draft.tag) || null
);

const charCount = computed(() => countNoteChars(draft.title, draft.body));

const effectiveDraft = (): Note | null => {
  if (!bucket.value) return null;
  if (!draft.id && !hasContent.value) return null;
  const resolvedTitle = draft.title.trim() || extractAutoTitle(draft.body);
  return {
    ...draft,
    title: resolvedTitle,
    links: []
  };
};

const saver = useNoteSaver({
  delayMs: 400,
  getBucket: () => bucket.value,
  getDraft: effectiveDraft,
  onSaved(saved) {
    draft.id = saved.id;
    draft.rev = saved.rev;
    draft.modified = saved.modified;
    draft.device = saved.device;
    draft.pending = saved.pending;
    draft.conflict = saved.conflict;
  }
});

const statusLabel = computed(() => {
  if (stateLoading.value) return '正在读取存储桶…';
  if (!bucket.value) return '未连接 OSS 存储桶';
  if (pastingImage.value) return '正在保存截图…';
  if (saver.saveError.value) return '保存失败';
  if (saver.saving.value) return '保存中…';
  if (saver.dirty.value) return '待保存';
  if (draft.id) return '已存本机';
  return '输入即记录';
});

function focusBody() {
  void nextTick(() => {
    richEditorRef.value?.focus();
  });
}

function onBodyUpdate(nextBody: string) {
  draft.body = nextBody;
  onInputChange();
}

function onImageCached(hash: string, dataUrl: string) {
  imageMap[hash] = dataUrl;
  failedImages.delete(hash);
}

function onPasteError(msg: string) {
  saver.saveError.value = msg;
}

function onInputChange() {
  if (!bucket.value) return;
  if (!draft.id && !hasContent.value) {
    saver.reset();
    return;
  }
  saver.scheduleSave();
}

function selectTag(tagId: string) {
  draft.tag = draft.tag === tagId ? '' : tagId;
  tagMenuOpen.value = false;
  if (hasContent.value || draft.id) {
    onInputChange();
  }
  focusBody();
}

function togglePin() {
  draft.pinned = !draft.pinned;
  if (hasContent.value || draft.id) {
    onInputChange();
  }
  focusBody();
}

async function saveDraftBeforeAction(): Promise<boolean> {
  if (richEditorRef.value) {
    const pasteOk = await richEditorRef.value.waitForPendingPaste();
    if (!pasteOk) {
      return false;
    }
  }
  if (!bucket.value || (!hasContent.value && !draft.id)) {
    return true;
  }
  return draft.id ? saver.flush() : saver.saveNow();
}

async function handleFinishAndClose() {
  if (closing.value) return;
  closing.value = true;
  try {
    const ok = await saveDraftBeforeAction();
    if (!ok) return;
    await notesApi.finishQuick(bucket.value || '');
  } catch (err) {
    saver.saveError.value = formatError(err);
  } finally {
    if (!isUnmounted) {
      closing.value = false;
    }
  }
}

function handleTitleKeyDown(e: KeyboardEvent) {
  if (composing.value || e.isComposing || e.keyCode === 229) return;
  if (e.key === 'Enter' && !e.shiftKey && !e.ctrlKey && !e.altKey && !e.metaKey) {
    e.preventDefault();
    focusBody();
  }
}

async function handleSaveAndNext() {
  if (closing.value || !bucket.value) return;
  closing.value = true;
  try {
    const ok = await saveDraftBeforeAction();
    if (!ok) return;
    if (hasContent.value || draft.id) {
      Object.assign(draft, createEmptyNote());
    }
    docKeySeq += 1;
    editorDocKey.value = `quick:${docKeySeq}`;
    saver.reset();
    tagMenuOpen.value = false;
    focusBody();
  } catch (err) {
    saver.saveError.value = formatError(err);
  } finally {
    if (!isUnmounted) {
      closing.value = false;
    }
  }
}

function onGlobalKeyDown(e: KeyboardEvent) {
  if (composing.value || e.isComposing || e.keyCode === 229) return;
  if (document.querySelector('dialog[data-note-image-lightbox][open]')) return;
  if (e.key === 'Escape') {
    if (tagMenuOpen.value) {
      e.preventDefault();
      tagMenuOpen.value = false;
      focusBody();
      return;
    }
    e.preventDefault();
    void handleFinishAndClose();
    return;
  }
  if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey) {
    if (e.key === 'Enter') {
      e.preventDefault();
      e.stopPropagation();
      void handleFinishAndClose();
      return;
    }
    if (e.key.toLowerCase() === 'n') {
      if (!bucket.value) return;
      e.preventDefault();
      void handleSaveAndNext();
    }
  }
}

function onGlobalMouseDown(e: MouseEvent) {
  if (tagMenuOpen.value && tagMenuRef.value && !tagMenuRef.value.contains(e.target as Node)) {
    tagMenuOpen.value = false;
  }
}

async function loadInitialState() {
  stateLoading.value = true;
  stateError.value = '';
  try {
    const s = await rpc.state();
    if (isUnmounted) return;
    bucket.value = s?.config?.bucket || '';
    tags.value = Array.isArray(s?.tags) ? s.tags : [];
    if (hasContent.value && bucket.value) {
      saver.scheduleSave();
    }
  } catch (err) {
    if (!isUnmounted) {
      stateError.value = formatError(err);
    }
  } finally {
    if (!isUnmounted) {
      stateLoading.value = false;
    }
  }
}

onMounted(async () => {
  isUnmounted = false;
  window.addEventListener('keydown', onGlobalKeyDown, true);
  window.addEventListener('mousedown', onGlobalMouseDown, true);
  focusBody();

  try {
    const fn = await onQuickClose(() => {
      if (!composing.value) {
        void handleFinishAndClose();
      }
    });
    if (isUnmounted) fn();
    else unlistenClose = fn;
  } catch {
    // Non-Tauri fallback
  }

  try {
    const fn = await onQuickFocus(() => {
      focusBody();
    });
    if (isUnmounted) fn();
    else unlistenFocus = fn;
  } catch {
    // Non-Tauri fallback
  }

  await loadInitialState();
  focusBody();
});

onBeforeUnmount(() => {
  isUnmounted = true;
  window.removeEventListener('keydown', onGlobalKeyDown, true);
  window.removeEventListener('mousedown', onGlobalMouseDown, true);
  if (unlistenClose) {
    unlistenClose();
    unlistenClose = null;
  }
  if (unlistenFocus) {
    unlistenFocus();
    unlistenFocus = null;
  }
});
</script>

<template>
  <div class="quick-shell">
    <header class="quick-header">
      <div class="quick-brand">
        <UiIcon name="note" :size="15" class="quick-brand-icon" />
        <span class="quick-title-label">随手记</span>
        <span v-if="bucket" class="bucket-pill" :title="`当前存储桶：${bucket}`">
          <UiIcon name="cloud" :size="12" />
          <span class="bucket-name">{{ bucket }}</span>
        </span>
        <span v-else-if="!stateLoading" class="bucket-pill bucket-warn">未连接桶</span>
      </div>

      <div v-if="bucket" class="quick-tools">
        <div v-if="tags.length > 0" ref="tagMenuRef" class="tag-anchor">
          <button
            type="button"
            class="tool-btn"
            :class="{ active: Boolean(selectedTag) }"
            title="选择标签"
            @click="tagMenuOpen = !tagMenuOpen"
          >
            <span
              v-if="selectedTag"
              class="tag-dot"
              :style="{ backgroundColor: selectedTag.color }"
            />
            <UiIcon v-else name="tag" :size="13" />
            <span class="tool-label">{{ selectedTag ? selectedTag.name : '标签' }}</span>
          </button>
          <div v-if="tagMenuOpen" class="tag-popover" role="menu">
            <button
              v-for="t in tags"
              :key="t.id"
              type="button"
              class="tag-option"
              :class="{ selected: draft.tag === t.id }"
              @click="selectTag(t.id)"
            >
              <span class="tag-dot" :style="{ backgroundColor: t.color }" />
              <span class="tag-option-name">{{ t.name }}</span>
              <UiIcon v-if="draft.tag === t.id" name="check" :size="12" class="tag-check" />
            </button>
            <button
              v-if="draft.tag"
              type="button"
              class="tag-option tag-clear"
              @click="selectTag(draft.tag)"
            >
              <span>清除标签</span>
            </button>
          </div>
        </div>

        <button
          type="button"
          class="tool-btn"
          :class="{ active: draft.pinned }"
          :title="draft.pinned ? '取消置顶' : '置顶笔记'"
          @click="togglePin"
        >
          <UiIcon name="pin" :size="13" />
        </button>
      </div>
    </header>

    <div v-if="stateError || saver.saveError.value" class="quick-error" role="alert">
      <UiIcon name="alert" :size="14" />
      <span class="quick-error-text">{{ saver.saveError.value || stateError }}</span>
      <button
        v-if="saver.saveError.value && bucket"
        type="button"
        class="quick-retry-btn"
        @click="saver.saveNow()"
      >
        重试
      </button>
    </div>

    <div v-if="!stateLoading && !bucket" class="quick-no-bucket">
      <UiIcon name="cloud" :size="20" class="quick-no-bucket-icon" />
      <p class="quick-no-bucket-title">尚未连接 OSS 存储桶</p>
      <p class="quick-no-bucket-desc">请先在主窗口配置并连接存储桶后，重新打开随手记。</p>
    </div>

    <div v-else class="quick-editor">
      <input
        v-model="draft.title"
        type="text"
        class="quick-title-input"
        placeholder="标题（可选，留空取首行）"
        aria-label="笔记标题"
        :disabled="stateLoading || !bucket"
        @input="onInputChange"
        @keydown="handleTitleKeyDown"
        @compositionstart="composing = true"
        @compositionend="composing = false"
      />
      <RichNoteEditor
        ref="richEditorRef"
        :model-value="draft.body"
        :doc-key="editorDocKey"
        :bucket="bucket"
        :readonly="stateLoading || !bucket"
        :compact="true"
        :image-map="imageMap"
        :failed-images="failedImages"
        placeholder="直接记录想法、待办或粘贴截图…"
        @update:model-value="onBodyUpdate"
        @image-cached="onImageCached"
        @pasting-change="pastingImage = $event"
        @paste-error="onPasteError"
        @composing-change="composing = $event"
      />
    </div>

    <footer class="quick-footer">
      <div class="quick-status">
        <span class="status-text" :class="{ 'status-err': Boolean(saver.saveError.value) }">
          {{ statusLabel }}
        </span>
        <template v-if="bucket">
          <span class="status-sep">·</span>
          <span class="status-count">{{ charCount }} 字</span>
        </template>
      </div>

      <div class="quick-actions">
        <button
          v-if="bucket"
          type="button"
          class="btn btn-secondary btn-sm quick-next-btn"
          :disabled="closing || stateLoading"
          title="保存并新建下一条 (Ctrl+N)"
          @click="handleSaveAndNext"
        >
          再记一条
        </button>
        <button
          type="button"
          class="btn btn-primary btn-sm quick-done-btn"
          :disabled="closing"
          :title="bucket ? '保存并收起 (Ctrl+Enter / Esc)' : '关闭 (Esc)'"
          @click="handleFinishAndClose"
        >
          {{ !bucket ? '关闭' : closing ? '保存中…' : '保存' }}
        </button>
      </div>
    </footer>
  </div>
</template>

<style scoped>
.quick-shell {
  width: 100%;
  height: 100%;
  display: flex;
  flex-direction: column;
  background: var(--bg-app);
  color: var(--text-primary);
  overflow: hidden;
}

.quick-header {
  height: 38px;
  flex-shrink: 0;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 0 10px;
  background: var(--bg-chrome);
  border-bottom: 1px solid var(--border);
}

.quick-brand {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}

.quick-brand-icon {
  color: var(--accent);
}

.quick-title-label {
  font-size: 12.5px;
  font-weight: 600;
  white-space: nowrap;
}

.bucket-pill {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  height: 20px;
  padding: 0 7px;
  border-radius: 999px;
  background: var(--bg-pill);
  color: var(--text-secondary);
  font-size: 11px;
  max-width: 150px;
  min-width: 0;
}

.bucket-name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.bucket-warn {
  background: var(--warning-bg);
  color: var(--warning);
}

.quick-tools {
  display: flex;
  align-items: center;
  gap: 3px;
  flex-shrink: 0;
}

.tag-anchor {
  position: relative;
}

.tool-btn {
  height: 24px;
  padding: 0 7px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: 11.5px;
  color: var(--text-secondary);
}

.tool-btn:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.tool-btn.active {
  background: var(--bg-selected);
  color: var(--accent);
}

.tool-label {
  max-width: 68px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.tag-popover {
  position: absolute;
  top: calc(100% + 4px);
  right: 0;
  min-width: 140px;
  max-height: 180px;
  overflow-y: auto;
  padding: 4px;
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  box-shadow: var(--shadow-popover);
  z-index: 40;
}

.tag-option {
  width: 100%;
  height: 26px;
  padding: 0 8px;
  border-radius: var(--radius-sm);
  display: flex;
  align-items: center;
  gap: 7px;
  font-size: 12px;
  color: var(--text-primary);
  text-align: left;
}

.tag-option:hover {
  background: var(--bg-hover);
}

.tag-option.selected {
  background: var(--bg-selected);
  color: var(--accent);
}

.tag-option-name {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.tag-check {
  color: var(--accent);
  flex-shrink: 0;
}

.tag-clear {
  margin-top: 2px;
  border-top: 1px solid var(--border);
  border-radius: 0 0 var(--radius-sm) var(--radius-sm);
  color: var(--text-secondary);
  justify-content: center;
}

.quick-error {
  flex-shrink: 0;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 5px 10px;
  background: var(--danger-bg);
  border-bottom: 1px solid var(--danger-border);
  color: var(--danger);
  font-size: 11.5px;
}

.quick-error-text {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.quick-retry-btn {
  padding: 1px 6px;
  border-radius: var(--radius-sm);
  background: var(--bg-surface);
  border: 1px solid var(--danger-border);
  color: var(--danger);
  font-size: 11px;
  flex-shrink: 0;
}

.quick-no-bucket {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 6px;
  padding: 16px 20px;
  text-align: center;
}

.quick-no-bucket-icon {
  color: var(--warning);
}

.quick-no-bucket-title {
  margin: 0;
  font-size: 13px;
  font-weight: 600;
  color: var(--text-primary);
}

.quick-no-bucket-desc {
  margin: 0;
  font-size: 12px;
  line-height: 1.5;
  color: var(--text-secondary);
}

.quick-editor {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  padding: 8px 12px 6px;
  gap: 4px;
  user-select: text;
}

.quick-title-input {
  width: 100%;
  border: none;
  background: transparent;
  font-size: 14px;
  font-weight: 600;
  color: var(--text-primary);
  padding: 2px 0 4px;
  border-bottom: 1px solid var(--border);
  outline: none;
}

.quick-title-input::placeholder {
  color: var(--text-tertiary);
  font-weight: 400;
}

.quick-footer {
  height: 36px;
  flex-shrink: 0;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 0 10px;
  background: var(--bg-chrome);
  border-top: 1px solid var(--border);
  font-size: 11.5px;
  color: var(--text-secondary);
}

.quick-status {
  display: flex;
  align-items: center;
  gap: 5px;
  min-width: 0;
}

.status-text {
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.status-err {
  color: var(--danger);
}

.status-sep {
  color: var(--text-tertiary);
}

.status-count {
  white-space: nowrap;
  color: var(--text-tertiary);
}

.quick-actions {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
}

.quick-next-btn,
.quick-done-btn {
  height: 24px;
  padding: 0 9px;
  font-size: 11.5px;
  white-space: nowrap;
}

@media (max-width: 380px) {
  .status-sep,
  .status-count {
    display: none;
  }
  .bucket-pill {
    max-width: 100px;
  }
}
</style>
