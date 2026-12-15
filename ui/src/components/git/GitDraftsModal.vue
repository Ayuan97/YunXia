<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import UiIcon from '../UiIcon.vue';
import { rpc } from '../../api/rpc';
import { formatDateTime, formatError } from '../../utils/format';
import type { GitDraftItem, GitRepo } from '../../types';

const props = defineProps<{
  repo: GitRepo | null;
}>();

const emit = defineEmits<{
  close: [];
  restored: [message: string];
}>();

const drafts = ref<GitDraftItem[]>([]);
const selectedId = ref('');
const diffText = ref('');
const diffLoaded = ref(false);
const loadingList = ref(false);
const loadingDiff = ref(false);
const restoring = ref(false);
const confirmRestoreOpen = ref(false);
const errorText = ref('');
let diffReqSeq = 0;

const selectedDraft = computed(
  () => drafts.value.find((d) => d.id === selectedId.value) || null
);

const diffLines = computed(() => {
  if (!diffText.value) return [];
  return diffText.value.split(/\r?\n/);
});

function sourceLabel(source: string): string {
  if (source === 'auto') return '自动草稿分支';
  if (source === 'oss' || source === 'OSS') return 'OSS 草稿';
  return source || 'OSS 草稿';
}

function sourceTone(source: string): string {
  return source === 'auto' ? 'src-branch' : 'src-oss';
}

function diffLineClass(line: string): string {
  if (line.startsWith('+++') || line.startsWith('---') || line.startsWith('diff ')) return 'diff-meta';
  if (line.startsWith('@@')) return 'diff-hunk';
  if (line.startsWith('+')) return 'diff-add';
  if (line.startsWith('-')) return 'diff-del';
  return '';
}

async function loadDrafts() {
  if (!props.repo) return;
  diffReqSeq += 1;
  loadingList.value = true;
  errorText.value = '';
  diffText.value = '';
  diffLoaded.value = false;
  selectedId.value = '';
  confirmRestoreOpen.value = false;
  try {
    const res = await rpc.git.drafts(props.repo.path);
    drafts.value = Array.isArray(res) ? res : [];
    if (drafts.value.length > 0) {
      selectDraft(drafts.value[0]);
    }
  } catch (err) {
    errorText.value = formatError(err);
  } finally {
    loadingList.value = false;
  }
}

async function selectDraft(item: GitDraftItem) {
  if (!props.repo) return;
  const reqId = ++diffReqSeq;
  selectedId.value = item.id;
  confirmRestoreOpen.value = false;
  diffLoaded.value = false;
  diffText.value = '';
  loadingDiff.value = true;
  errorText.value = '';
  try {
    const text = await rpc.git.diff(props.repo.path, item.id);
    if (reqId !== diffReqSeq) return;
    diffText.value = typeof text === 'string' ? text : '';
    diffLoaded.value = true;
  } catch (err) {
    if (reqId !== diffReqSeq) return;
    diffText.value = '';
    diffLoaded.value = false;
    errorText.value = formatError(err);
  } finally {
    if (reqId === diffReqSeq) {
      loadingDiff.value = false;
    }
  }
}

async function executeRestore() {
  if (!props.repo || !selectedDraft.value || restoring.value) return;
  restoring.value = true;
  errorText.value = '';
  try {
    const msg = await rpc.git.restore(props.repo.path, selectedDraft.value.id);
    confirmRestoreOpen.value = false;
    emit('restored', msg || '已恢复所选草稿');
  } catch (err) {
    errorText.value = formatError(err);
  } finally {
    restoring.value = false;
  }
}

watch(
  () => props.repo,
  (r) => {
    diffReqSeq += 1;
    if (!r) return;
    drafts.value = [];
    selectedId.value = '';
    diffText.value = '';
    diffLoaded.value = false;
    confirmRestoreOpen.value = false;
    errorText.value = '';
    loadDrafts();
  }
);

function onKeyDown(e: KeyboardEvent) {
  if (!props.repo) return;
  if (e.key === 'Escape' && !restoring.value) {
    e.stopPropagation();
    if (confirmRestoreOpen.value) {
      confirmRestoreOpen.value = false;
    } else {
      emit('close');
    }
  }
}

onMounted(() => window.addEventListener('keydown', onKeyDown, true));
onBeforeUnmount(() => window.removeEventListener('keydown', onKeyDown, true));
</script>

<template>
  <Teleport to="body">
    <div v-if="repo" class="modal-backdrop" @mousedown.self="!restoring && emit('close')">
      <div class="modal-card drafts-card" role="dialog" aria-modal="true">
        <div class="modal-header">
          <h3 class="modal-title">草稿与差异恢复 · {{ repo.name }}</h3>
          <div class="header-actions">
            <button
              type="button"
              class="icon-btn"
              title="刷新草稿列表"
              :disabled="loadingList || restoring"
              @click="loadDrafts"
            >
              <UiIcon name="refresh" :size="14" :class="{ spinning: loadingList }" />
            </button>
            <button type="button" class="icon-btn" :disabled="restoring" @click="emit('close')">
              <UiIcon name="close" :size="15" />
            </button>
          </div>
        </div>

        <div class="modal-body drafts-body">
          <div v-if="errorText" class="inline-err">
            <UiIcon name="alert" :size="14" />
            <span>{{ errorText }}</span>
          </div>

          <div class="base-note">
            <UiIcon name="gitBranch" :size="12" />
            <span>恢复草稿要求当前分支基础版本与草稿一致，请先预览差异再确认恢复。</span>
          </div>

          <div v-if="loadingList" class="center-box">
            <span class="spinner" />
            <span>正在加载 OSS 草稿与自动分支草稿...</span>
          </div>

          <div v-else-if="drafts.length === 0" class="center-box">
            <UiIcon name="archive" :size="28" class="empty-ico" />
            <span>暂无可恢复的 OSS 草稿或自动草稿分支</span>
          </div>

          <div v-else class="drafts-split">
            <!-- Left: Draft list -->
            <div class="draft-list">
              <button
                v-for="item in drafts"
                :key="item.id"
                type="button"
                class="draft-item"
                :class="{ active: item.id === selectedId }"
                @click="selectDraft(item)"
              >
                <div class="draft-top">
                  <span class="src-pill" :class="sourceTone(item.source)">
                    {{ sourceLabel(item.source) }}
                  </span>
                  <span class="draft-time">{{ formatDateTime(item.time) }}</span>
                </div>
                <div class="draft-branch" :title="item.branch">
                  <UiIcon name="gitBranch" :size="11" />
                  <span>{{ item.branch || '未知分支' }}</span>
                </div>
                <div class="draft-device" :title="item.device">
                  <UiIcon name="desktop" :size="11" />
                  <span>{{ item.device || '未知设备' }}</span>
                </div>
              </button>
            </div>

            <!-- Right: Diff preview -->
            <div class="diff-pane">
              <div class="diff-head">
                <span class="diff-title">差异预览</span>
                <span v-if="selectedDraft" class="diff-meta-text">
                  {{ sourceLabel(selectedDraft.source) }} · {{ selectedDraft.device }}
                </span>
              </div>

              <div v-if="loadingDiff" class="diff-center">
                <span class="spinner" />
                <span>正在加载差异...</span>
              </div>
              <div v-else-if="!selectedDraft" class="diff-center">
                <span>请先在左侧选择一条草稿</span>
              </div>
              <div v-else-if="!diffText.trim()" class="diff-center">
                <span>该草稿与当前工作区无差异或内容为空</span>
              </div>
              <pre v-else class="diff-content"><code
                v-for="(line, idx) in diffLines"
                :key="idx"
                class="diff-line"
                :class="diffLineClass(line)"
              >{{ line }}
</code></pre>
            </div>
          </div>

          <!-- Inline explicit restore confirmation bar -->
          <div v-if="confirmRestoreOpen && selectedDraft" class="restore-confirm-bar">
            <div class="restore-confirm-text">
              <strong>确认恢复所选草稿到当前工作区？</strong>
              <span>
                来源：{{ sourceLabel(selectedDraft.source) }}（{{ selectedDraft.branch }} · {{ selectedDraft.device }}）。
                请先确认已预览差异，避免覆盖未保存改动。
              </span>
            </div>
            <div class="restore-confirm-actions">
              <button
                type="button"
                class="btn btn-secondary btn-sm"
                :disabled="restoring"
                @click="confirmRestoreOpen = false"
              >
                取消
              </button>
              <button
                type="button"
                class="btn btn-primary btn-sm"
                :disabled="restoring"
                @click="executeRestore"
              >
                <span v-if="restoring" class="spinner spinner-light" />
                <span>确认恢复</span>
              </button>
            </div>
          </div>
        </div>

        <div class="modal-footer">
          <button type="button" class="btn btn-secondary" :disabled="restoring" @click="emit('close')">
            关闭
          </button>
          <button
            type="button"
            class="btn btn-primary"
            :disabled="!selectedDraft || loadingDiff || !diffLoaded || restoring || confirmRestoreOpen"
            @click="confirmRestoreOpen = true"
          >
            <UiIcon name="restore" :size="14" />
            <span>恢复所选草稿</span>
          </button>
        </div>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.drafts-card {
  max-width: 820px;
}

.header-actions {
  display: flex;
  align-items: center;
  gap: 2px;
}

.spinning {
  animation: spin 0.8s linear infinite;
}

.drafts-body {
  display: flex;
  flex-direction: column;
  gap: 10px;
  min-height: 300px;
}

.inline-err {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 8px 10px;
  border-radius: var(--radius-md);
  background: var(--danger-bg);
  color: var(--danger);
  font-size: 12.5px;
}

.base-note {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 6px 10px;
  border-radius: var(--radius-md);
  background: var(--bg-subtle);
  color: var(--text-secondary);
  font-size: 12px;
}

.center-box {
  flex: 1;
  min-height: 220px;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
  color: var(--text-secondary);
  font-size: 12.5px;
}

.empty-ico {
  color: var(--text-tertiary);
}

.drafts-split {
  display: grid;
  grid-template-columns: 240px 1fr;
  gap: 10px;
  min-height: 300px;
  max-height: 440px;
}

.draft-list {
  display: flex;
  flex-direction: column;
  gap: 4px;
  overflow-y: auto;
  padding-right: 2px;
}

.draft-item {
  width: 100%;
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 8px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-surface);
  text-align: left;
  transition: background-color 0.1s ease, border-color 0.1s ease;
}

.draft-item:hover {
  background: var(--bg-subtle);
}

.draft-item.active {
  background: var(--bg-selected);
  border-color: var(--accent);
}

.draft-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
}

.src-pill {
  font-size: 10.5px;
  font-weight: 600;
  padding: 1px 6px;
  border-radius: 4px;
}

.src-oss {
  background: var(--accent-soft);
  color: var(--accent);
}

.src-branch {
  background: var(--git-bg);
  color: var(--git-text);
}

.draft-time {
  font-size: 11px;
  color: var(--text-tertiary);
  font-variant-numeric: tabular-nums;
}

.draft-branch,
.draft-device {
  display: flex;
  align-items: center;
  gap: 5px;
  font-size: 11.5px;
  color: var(--text-secondary);
  min-width: 0;
}

.draft-branch span {
  font-family: var(--font-mono);
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.draft-device span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.diff-pane {
  display: flex;
  flex-direction: column;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
  min-width: 0;
  overflow: hidden;
}

.diff-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 6px 10px;
  border-bottom: 1px solid var(--border);
  background: var(--bg-chrome);
}

.diff-title {
  font-size: 12px;
  font-weight: 600;
  color: var(--text-primary);
}

.diff-meta-text {
  font-size: 11.5px;
  color: var(--text-secondary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.diff-center {
  flex: 1;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding: 20px;
  color: var(--text-secondary);
  font-size: 12.5px;
}

.diff-content {
  margin: 0;
  padding: 8px 10px;
  flex: 1;
  overflow: auto;
  font-family: var(--font-mono);
  font-size: 11.5px;
  line-height: 1.5;
  white-space: pre;
  user-select: text;
}

.diff-line {
  display: block;
}

.diff-meta {
  color: var(--text-secondary);
  font-weight: 600;
}

.diff-hunk {
  color: var(--accent);
  background: var(--accent-soft);
}

.diff-add {
  color: var(--success);
  background: var(--success-bg);
}

.diff-del {
  color: var(--danger);
  background: var(--danger-bg);
}

.restore-confirm-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
  padding: 10px 12px;
  border-radius: var(--radius-md);
  background: var(--warning-bg);
  border: 1px solid var(--warning-border);
}

.restore-confirm-text {
  display: flex;
  flex-direction: column;
  gap: 2px;
  font-size: 12px;
  color: var(--warning);
}

.restore-confirm-actions {
  display: flex;
  align-items: center;
  gap: 6px;
}

@media (max-width: 680px) {
  .drafts-split {
    grid-template-columns: 1fr;
    max-height: none;
  }

  .draft-list {
    max-height: 160px;
  }

  .diff-pane {
    min-height: 200px;
    max-height: 260px;
  }
}
</style>
