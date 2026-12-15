<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import EntryIcon from './EntryIcon.vue';
import UiIcon from './UiIcon.vue';
import { rpc } from '../api/rpc';
import { formatBytes, formatDateTime, formatError, pdfDataUrlToBlobUrl } from '../utils/format';
import type { Entry, PreviewResult } from '../types';

const props = defineProps<{
  entry: Entry | null;
  projectRoot?: string;
  hasPrev: boolean;
  hasNext: boolean;
}>();

const emit = defineEmits<{
  close: [];
  download: [entry: Entry];
  versions: [entry: Entry];
  prev: [];
  next: [];
}>();

const effectiveProjectRoot = computed(() => props.entry?.projectRoot || props.projectRoot || '');
const isProjectPreview = computed(() => Boolean(effectiveProjectRoot.value));
const loading = ref(false);
const errorMsg = ref('');
const result = ref<PreviewResult | null>(null);
const pdfBlobUrl = ref<string | null>(null);
const imgZoomFull = ref(false);
const textWrap = ref(true);
const copied = ref(false);

let reqSeq = 0;

function revokePdf() {
  if (pdfBlobUrl.value) {
    URL.revokeObjectURL(pdfBlobUrl.value);
    pdfBlobUrl.value = null;
  }
}

async function loadPreview(entry: Entry | null) {
  revokePdf();
  result.value = null;
  errorMsg.value = '';
  imgZoomFull.value = false;
  copied.value = false;

  if (!entry || entry.folder) return;

  const seq = ++reqSeq;
  loading.value = true;
  try {
    const root = entry.projectRoot || props.projectRoot || '';
    const res = root
      ? await rpc.git.projectPreview(root, entry.projectPath ?? entry.path)
      : await rpc.preview(entry.path);
    if (seq !== reqSeq) return;
    if (res.kind === 'pdf') {
      pdfBlobUrl.value = pdfDataUrlToBlobUrl(res.data);
    }
    result.value = res;
  } catch (err) {
    if (seq !== reqSeq) return;
    errorMsg.value = formatError(err);
  } finally {
    if (seq === reqSeq) {
      loading.value = false;
    }
  }
}

watch(
  () => [props.entry?.path, props.entry?.projectRoot, props.entry?.projectPath, props.projectRoot] as const,
  () => {
    loadPreview(props.entry);
  },
  { immediate: true }
);

function onKeyDown(e: KeyboardEvent) {
  if (!props.entry) return;
  if (e.key === 'Escape' || e.key === ' ') {
    e.preventDefault();
    e.stopPropagation();
    emit('close');
  } else if (e.key === 'ArrowLeft' && props.hasPrev) {
    e.preventDefault();
    emit('prev');
  } else if (e.key === 'ArrowRight' && props.hasNext) {
    e.preventDefault();
    emit('next');
  }
}

onMounted(() => {
  window.addEventListener('keydown', onKeyDown, true);
});

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKeyDown, true);
  revokePdf();
});

async function copyText() {
  if (result.value?.kind !== 'text') return;
  try {
    await navigator.clipboard.writeText(result.value.data);
    copied.value = true;
    window.setTimeout(() => {
      copied.value = false;
    }, 1800);
  } catch {
    // Clipboard unavailable
  }
}
</script>

<template>
  <Teleport to="body">
    <div v-if="entry" class="modal-backdrop preview-backdrop" @mousedown.self="emit('close')">
      <div class="preview-dialog" role="dialog" aria-modal="true" :aria-label="`预览 ${entry.name}`">
        <!-- Header -->
        <header class="preview-header">
          <div class="preview-title-wrap">
            <EntryIcon :name="entry.name" :folder="false" :size="24" />
            <div class="preview-meta">
              <h3 class="preview-name" :title="entry.path">{{ entry.name }}</h3>
              <span class="preview-sub">
                {{ formatBytes(entry.size) }} · {{ formatDateTime(entry.modified) }}
              </span>
            </div>
          </div>

          <div class="preview-actions">
            <div v-if="hasPrev || hasNext" class="nav-pair">
              <button
                type="button"
                class="icon-btn"
                title="上一个文件 (←)"
                :disabled="!hasPrev"
                @click="emit('prev')"
              >
                <UiIcon name="back" :size="15" />
              </button>
              <button
                type="button"
                class="icon-btn"
                title="下一个文件 (→)"
                :disabled="!hasNext"
                @click="emit('next')"
              >
                <UiIcon name="forward" :size="15" />
              </button>
            </div>

            <button
              v-if="result?.kind === 'image'"
              type="button"
              class="btn btn-secondary btn-sm"
              @click="imgZoomFull = !imgZoomFull"
            >
              {{ imgZoomFull ? '适应窗口' : '原始尺寸' }}
            </button>

            <template v-if="result?.kind === 'text'">
              <button
                type="button"
                class="btn btn-secondary btn-sm"
                @click="textWrap = !textWrap"
              >
                {{ textWrap ? '不换行' : '自动换行' }}
              </button>
              <button type="button" class="btn btn-secondary btn-sm" @click="copyText">
                {{ copied ? '已复制' : '复制文本' }}
              </button>
            </template>

            <button
              v-if="!isProjectPreview"
              type="button"
              class="btn btn-secondary btn-sm"
              @click="emit('versions', entry)"
            >
              <UiIcon name="history" :size="14" />
              <span>历史版本</span>
            </button>

            <button
              v-if="!isProjectPreview"
              type="button"
              class="btn btn-primary btn-sm"
              @click="emit('download', entry)"
            >
              <UiIcon name="download" :size="14" />
              <span>下载</span>
            </button>

            <button type="button" class="icon-btn" title="关闭 (Esc / 空格)" @click="emit('close')">
              <UiIcon name="close" :size="16" />
            </button>
          </div>
        </header>

        <!-- Body -->
        <div class="preview-body">
          <div v-if="loading" class="preview-center">
            <span class="spinner" />
            <span>正在加载预览...</span>
          </div>

          <div v-else-if="errorMsg" class="preview-center">
            <UiIcon name="alert" :size="30" class="err-icon" />
            <p class="err-text">{{ errorMsg }}</p>
            <button
              v-if="!isProjectPreview"
              type="button"
              class="btn btn-primary btn-sm"
              @click="emit('download', entry)"
            >
              <UiIcon name="download" :size="14" />
              <span>下载到本机查看</span>
            </button>
          </div>

          <!-- Image Preview -->
          <div
            v-else-if="result?.kind === 'image'"
            class="image-stage"
            :class="{ 'zoom-full': imgZoomFull }"
          >
            <img :src="result.data" :alt="entry.name" class="preview-img" />
          </div>

          <!-- Plain Text Preview (strictly mustache interpolation, NO v-html) -->
          <div v-else-if="result?.kind === 'text'" class="text-stage">
            <pre class="preview-pre" :class="{ wrap: textWrap }">{{ result.data }}</pre>
          </div>

          <!-- PDF Preview via Blob URL iframe -->
          <div v-else-if="result?.kind === 'pdf' && pdfBlobUrl" class="pdf-stage">
            <iframe :src="pdfBlobUrl" :title="entry.name" class="pdf-frame" />
          </div>
        </div>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.preview-backdrop {
  z-index: 1100;
  padding: 20px;
}

.preview-dialog {
  width: min(1040px, 94vw);
  height: min(780px, 90vh);
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-xl);
  box-shadow: var(--shadow-modal);
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.preview-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 10px 14px;
  border-bottom: 1px solid var(--border);
  background: var(--bg-chrome);
  flex-shrink: 0;
}

.preview-title-wrap {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
}

.preview-meta {
  min-width: 0;
  display: flex;
  flex-direction: column;
}

.preview-name {
  margin: 0;
  font-size: 14px;
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.preview-sub {
  font-size: 12px;
  color: var(--text-secondary);
}

.preview-actions {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
}

.nav-pair {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  margin-right: 4px;
}

.preview-body {
  flex: 1;
  min-height: 0;
  background: var(--bg-subtle);
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.preview-center {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 12px;
  padding: 24px;
  color: var(--text-secondary);
}

.err-icon {
  color: var(--danger);
}

.err-text {
  margin: 0;
  max-width: 440px;
  text-align: center;
  color: var(--text-primary);
}

.image-stage {
  flex: 1;
  min-height: 0;
  overflow: auto;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 20px;
}

.image-stage.zoom-full {
  align-items: flex-start;
  justify-content: flex-start;
}

.preview-img {
  max-width: 100%;
  max-height: 100%;
  object-fit: contain;
  border-radius: 4px;
  box-shadow: 0 2px 12px rgba(15, 23, 42, 0.12);
  background: #ffffff;
}

.image-stage.zoom-full .preview-img {
  max-width: none;
  max-height: none;
}

.text-stage {
  flex: 1;
  min-height: 0;
  overflow: auto;
  background: var(--bg-app);
  padding: 18px 22px;
  user-select: text;
}

.preview-pre {
  margin: 0;
  font-family: var(--font-mono);
  font-size: 13px;
  line-height: 1.6;
  color: var(--text-primary);
  white-space: pre;
}

.preview-pre.wrap {
  white-space: pre-wrap;
  word-break: break-word;
}

.pdf-stage {
  flex: 1;
  min-height: 0;
  display: flex;
}

.pdf-frame {
  width: 100%;
  height: 100%;
  border: none;
  background: #ffffff;
}
</style>
