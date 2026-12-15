<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import UiIcon from '../UiIcon.vue';
import NoteImageLightbox from './NoteImageLightbox.vue';
import { notesApi } from '../../api/notes';
import { formatDateTime, formatError } from '../../utils/format';
import { isSafeDataImageUrl, renderSafeNoteMarkdown } from '../../utils/noteMarkdown';
import type { Note } from '../../types/notes';

const props = defineProps<{
  open: boolean;
  bucket: string;
  noteId: string;
  currentRev: string;
  imageMap: Record<string, string>;
  failedImages: Set<string>;
}>();

const emit = defineEmits<{
  close: [];
  restore: [version: Note];
  needImage: [hash: string];
}>();

const versions = ref<Note[]>([]);
const selectedRev = ref('');
const loading = ref(false);
const errorMsg = ref('');
const lightboxOpen = ref(false);
const lightboxSrc = ref('');
const lightboxAlt = ref('');

let reqSeq = 0;

const selectedVersion = computed<Note | null>(
  () => versions.value.find((v) => v.rev === selectedRev.value) || versions.value[0] || null
);

const previewHtml = computed(() => {
  const v = selectedVersion.value;
  if (!v) return '';
  return renderSafeNoteMarkdown(v.body || '', {
    imageMap: props.imageMap,
    failedImages: props.failedImages,
    onNeedImage: (hash) => emit('needImage', hash)
  });
});

async function loadHistory() {
  if (!props.bucket || !props.noteId) return;
  const seq = ++reqSeq;
  loading.value = true;
  errorMsg.value = '';
  try {
    const list = await notesApi.history(props.bucket, props.noteId);
    if (seq !== reqSeq) return;
    const sorted = Array.isArray(list)
      ? [...list].sort((a, b) => (b.modified || '').localeCompare(a.modified || ''))
      : [];
    versions.value = sorted;
    selectedRev.value = sorted[0]?.rev || '';
  } catch (err) {
    if (seq !== reqSeq) return;
    errorMsg.value = formatError(err);
    versions.value = [];
  } finally {
    if (seq === reqSeq) loading.value = false;
  }
}

watch(
  () => [props.open, props.noteId] as const,
  ([isOpen]) => {
    if (isOpen) {
      void loadHistory();
    } else {
      lightboxOpen.value = false;
      versions.value = [];
      selectedRev.value = '';
    }
  },
  { immediate: true }
);

function onPreviewDblClick(e: MouseEvent) {
  const target = e.target as HTMLElement | null;
  const img = target?.closest('img.md-note-img') as HTMLImageElement | null;
  if (!img) return;
  const src = img.getAttribute('src') || '';
  if (!isSafeDataImageUrl(src)) return;
  e.preventDefault();
  lightboxSrc.value = src;
  lightboxAlt.value = img.alt || '截图';
  lightboxOpen.value = true;
}

function onKeyDown(e: KeyboardEvent) {
  if (!props.open) return;
  if (lightboxOpen.value || document.querySelector('dialog[data-note-image-lightbox][open]')) {
    return;
  }
  if (e.key === 'Escape') {
    e.preventDefault();
    e.stopPropagation();
    emit('close');
  }
}

onMounted(() => {
  window.addEventListener('keydown', onKeyDown, true);
});

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKeyDown, true);
});
</script>

<template>
  <Teleport to="body">
    <div v-if="open" class="modal-backdrop" @mousedown.self="emit('close')">
      <div class="history-dialog" role="dialog" aria-modal="true" aria-label="笔记历史版本">
        <header class="modal-header">
          <h3 class="modal-title">历史版本</h3>
          <button type="button" class="icon-btn" title="关闭 (Esc)" @click="emit('close')">
            <UiIcon name="close" :size="16" />
          </button>
        </header>

        <div class="history-body">
          <div v-if="loading" class="history-center">
            <span class="spinner" />
            <span>正在加载历史版本…</span>
          </div>

          <div v-else-if="errorMsg" class="history-center history-error">
            <UiIcon name="alert" :size="20" />
            <span>{{ errorMsg }}</span>
            <button type="button" class="btn btn-secondary btn-sm" @click="loadHistory">重试</button>
          </div>

          <div v-else-if="versions.length === 0" class="history-center">
            <span>暂无历史版本</span>
          </div>

          <div v-else class="history-split">
            <aside class="history-list" aria-label="版本列表">
              <button
                v-for="v in versions"
                :key="v.rev"
                type="button"
                class="history-item"
                :class="{ active: selectedVersion?.rev === v.rev }"
                @click="selectedRev = v.rev"
              >
                <div class="history-item-top">
                  <span class="history-time">{{ formatDateTime(v.modified) || '未知时间' }}</span>
                  <span v-if="v.rev === currentRev" class="history-badge badge-current">当前</span>
                  <span v-else-if="v.deleted" class="history-badge badge-deleted">已删除</span>
                </div>
                <div class="history-item-title">{{ v.title || '无标题笔记' }}</div>
                <div v-if="v.device" class="history-item-device">{{ v.device }}</div>
              </button>
            </aside>

            <section v-if="selectedVersion" class="history-preview">
              <div class="history-preview-head">
                <h4 class="history-preview-title">{{ selectedVersion.title || '无标题笔记' }}</h4>
                <div class="history-preview-meta">
                  <span>{{ formatDateTime(selectedVersion.modified) }}</span>
                  <span v-if="selectedVersion.device">· {{ selectedVersion.device }}</span>
                  <span v-if="selectedVersion.links.length > 0">
                    · {{ selectedVersion.links.length }} 个关联
                  </span>
                </div>
              </div>
              <div
                v-if="previewHtml"
                class="history-preview-content note-markdown"
                @dblclick="onPreviewDblClick"
                v-html="previewHtml"
              />
              <div v-else class="history-preview-content">
                <p class="md-empty">（空内容）</p>
              </div>
            </section>
          </div>
        </div>

        <footer class="modal-footer">
          <button type="button" class="btn btn-secondary btn-sm" @click="emit('close')">关闭</button>
          <button
            v-if="selectedVersion"
            type="button"
            class="btn btn-primary btn-sm"
            :disabled="selectedVersion.rev === currentRev && !selectedVersion.deleted"
            @click="emit('restore', selectedVersion)"
          >
            <UiIcon name="restore" :size="14" />
            <span>恢复此版本</span>
          </button>
        </footer>
      </div>
    </div>
    <NoteImageLightbox
      :open="lightboxOpen"
      :src="lightboxSrc"
      :alt="lightboxAlt"
      @close="lightboxOpen = false"
    />
  </Teleport>
</template>

<style scoped>
.history-dialog {
  width: min(760px, 92vw);
  height: min(560px, 84vh);
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-xl);
  box-shadow: var(--shadow-modal);
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.history-body {
  flex: 1;
  min-height: 0;
  display: flex;
  overflow: hidden;
}

.history-center {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  color: var(--text-secondary);
  padding: 20px;
}

.history-error {
  color: var(--danger);
}

.history-split {
  flex: 1;
  min-height: 0;
  display: flex;
  overflow: hidden;
}

.history-list {
  width: 230px;
  flex-shrink: 0;
  border-right: 1px solid var(--border);
  background: var(--bg-sidebar);
  overflow-y: auto;
  padding: 6px;
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.history-item {
  width: 100%;
  text-align: left;
  padding: 8px 9px;
  border-radius: var(--radius-md);
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.history-item:hover {
  background: var(--bg-hover);
}

.history-item.active {
  background: var(--bg-selected);
}

.history-item-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
}

.history-time {
  font-size: 11.5px;
  color: var(--text-secondary);
}

.history-badge {
  font-size: 10px;
  padding: 0 5px;
  height: 16px;
  line-height: 16px;
  border-radius: 999px;
  font-weight: 500;
}

.badge-current {
  background: var(--accent-soft);
  color: var(--accent);
}

.badge-deleted {
  background: var(--danger-bg);
  color: var(--danger);
}

.history-item-title {
  font-size: 12.5px;
  font-weight: 500;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.history-item-device {
  font-size: 11px;
  color: var(--text-tertiary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.history-preview {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--bg-app);
  user-select: text;
}

.history-preview-head {
  padding: 12px 16px 10px;
  border-bottom: 1px solid var(--border);
  flex-shrink: 0;
}

.history-preview-title {
  margin: 0 0 4px;
  font-size: 16px;
  font-weight: 600;
  color: var(--text-primary);
}

.history-preview-meta {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 11.5px;
  color: var(--text-tertiary);
}

.history-preview-content {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 14px 16px;
  font-size: 13.5px;
  line-height: 1.65;
  color: var(--text-primary);
}

.history-preview-content :deep(.md-empty) {
  color: var(--text-tertiary);
}

.history-preview-content :deep(p) {
  margin: 0 0 8px;
}

.history-preview-content :deep(pre) {
  background: var(--bg-code);
  padding: 10px 12px;
  border-radius: var(--radius-md);
  overflow-x: auto;
  font-family: var(--font-mono);
  font-size: 12.5px;
}

.history-preview-content :deep(code) {
  background: var(--bg-code);
  padding: 1px 4px;
  border-radius: 3px;
  font-family: var(--font-mono);
  font-size: 12.5px;
}

.history-preview-content :deep(pre code) {
  background: transparent;
  padding: 0;
}

.history-preview-content :deep(blockquote) {
  margin: 6px 0;
  padding: 4px 12px;
  border-left: 3px solid var(--accent);
  color: var(--text-secondary);
  background: var(--bg-subtle);
}

.history-preview-content :deep(.md-note-img) {
  max-width: 100%;
  height: auto;
  border-radius: var(--radius-md);
  border: 1px solid var(--border);
  cursor: zoom-in;
}

.history-preview-content :deep(.md-task-item) {
  list-style: none;
  margin-left: -18px;
}

.history-preview-content :deep(.md-task-checkbox) {
  margin-right: 6px;
  pointer-events: none;
}

.history-preview-content :deep(.md-task-done) {
  color: var(--text-tertiary);
  text-decoration: line-through;
}

@media (max-width: 600px) {
  .history-split {
    flex-direction: column;
  }
  .history-list {
    width: 100%;
    max-height: 160px;
    border-right: none;
    border-bottom: 1px solid var(--border);
  }
}
</style>
