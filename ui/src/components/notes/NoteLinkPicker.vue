<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue';
import UiIcon from '../UiIcon.vue';
import { rpc } from '../../api/rpc';
import { notesApi } from '../../api/notes';
import { formatError, normalizePath, parentOf } from '../../utils/format';
import type { Entry } from '../../types';
import type { NoteLink, NoteProjectItem } from '../../types/notes';

const props = defineProps<{
  open: boolean;
  bucket: string;
  existingLinks: NoteLink[];
}>();

const emit = defineEmits<{
  toggleLink: [link: NoteLink];
  close: [];
}>();

const PAGE_SIZE = 80;

const tab = ref<'cloud' | 'project'>('cloud');
const query = ref('');
const browsePath = ref('');
const entries = ref<Entry[]>([]);
const projects = ref<NoteProjectItem[]>([]);
const loading = ref(false);
const loadingMore = ref(false);
const cloudOffset = ref(0);
const cloudTotal = ref(0);
const errorMsg = ref('');

let searchTimer: number | undefined;
let reqSeq = 0;

const hasMoreCloud = computed(
  () => tab.value === 'cloud' && cloudOffset.value < cloudTotal.value
);

const linkedSet = computed(() => {
  const s = new Set<string>();
  for (const l of props.existingLinks) {
    s.add(`${l.kind}:${l.path}`);
  }
  return s;
});

const filteredProjects = computed(() => {
  const q = query.value.trim().toLowerCase();
  if (!q) return projects.value;
  return projects.value.filter((p) => p.name.toLowerCase().includes(q));
});

function isLinked(kind: NoteLink['kind'], path: string): boolean {
  return linkedSet.value.has(`${kind}:${path}`);
}

async function loadCloudEntries(append = false) {
  if (!props.bucket) return;
  if (append && (loading.value || loadingMore.value || !hasMoreCloud.value)) return;
  const seq = ++reqSeq;
  const offset = append ? cloudOffset.value : 0;
  if (append) {
    loadingMore.value = true;
  } else {
    loading.value = true;
    loadingMore.value = false;
  }
  errorMsg.value = '';
  try {
    const q = query.value.trim();
    const res = await rpc.list({
      path: q ? '' : browsePath.value,
      scope: 'all',
      query: q,
      tagId: '',
      sort: 'modified',
      desc: true,
      offset,
      limit: PAGE_SIZE
    });
    if (seq !== reqSeq) return;
    const raw = Array.isArray(res?.items) ? res.items : [];
    const filtered = raw.filter((e) => !e.localOnly);
    const total = typeof res?.total === 'number' ? res.total : 0;
    if (append) {
      entries.value = [...entries.value, ...filtered];
      cloudOffset.value = offset + raw.length;
      cloudTotal.value = raw.length === 0 ? cloudOffset.value : total;
    } else {
      entries.value = filtered;
      cloudOffset.value = raw.length;
      cloudTotal.value = raw.length === 0 ? 0 : total;
    }
  } catch (err) {
    if (seq !== reqSeq) return;
    errorMsg.value = formatError(err);
    if (!append) {
      entries.value = [];
      cloudOffset.value = 0;
      cloudTotal.value = 0;
    }
  } finally {
    if (seq === reqSeq) {
      loading.value = false;
      loadingMore.value = false;
    }
  }
}

async function loadProjects() {
  if (!props.bucket) return;
  const seq = ++reqSeq;
  loading.value = true;
  errorMsg.value = '';
  try {
    const res = await notesApi.projects(props.bucket);
    if (seq !== reqSeq) return;
    projects.value = Array.isArray(res) ? res : [];
  } catch (err) {
    if (seq !== reqSeq) return;
    errorMsg.value = formatError(err);
    projects.value = [];
  } finally {
    if (seq === reqSeq) loading.value = false;
  }
}

function reloadCurrentTab() {
  if (tab.value === 'cloud') {
    void loadCloudEntries();
  } else {
    void loadProjects();
  }
}

watch(
  () => props.open,
  (isOpen) => {
    if (isOpen) {
      query.value = '';
      browsePath.value = '';
      errorMsg.value = '';
      reloadCurrentTab();
    }
  },
  { immediate: true }
);

watch(tab, () => {
  if (props.open) {
    reloadCurrentTab();
  }
});

function onQueryInput() {
  if (tab.value !== 'cloud') return;
  window.clearTimeout(searchTimer);
  searchTimer = window.setTimeout(() => {
    void loadCloudEntries();
  }, 220);
}

function enterFolder(entry: Entry) {
  if (!entry.folder) return;
  query.value = '';
  browsePath.value = normalizePath(entry.path);
  void loadCloudEntries();
}

function goUpFolder() {
  browsePath.value = parentOf(browsePath.value);
  void loadCloudEntries();
}

function toggleCloudEntry(entry: Entry) {
  emit('toggleLink', {
    kind: entry.folder ? 'folder' : 'file',
    path: normalizePath(entry.path),
    name: entry.name
  });
}

function toggleProject(proj: NoteProjectItem) {
  // Strictly strip local path; only persist cloud project hash and display name
  emit('toggleLink', {
    kind: 'project',
    path: proj.path,
    name: proj.name
  });
}

onBeforeUnmount(() => {
  window.clearTimeout(searchTimer);
});
</script>

<template>
  <div v-if="open" class="link-picker" role="dialog" aria-label="关联云端文件或项目">
    <div class="picker-tabs">
      <button
        type="button"
        class="picker-tab"
        :class="{ active: tab === 'cloud' }"
        @click="tab = 'cloud'"
      >
        <UiIcon name="folder" :size="13" />
        <span>文件 / 文件夹</span>
      </button>
      <button
        type="button"
        class="picker-tab"
        :class="{ active: tab === 'project' }"
        @click="tab = 'project'"
      >
        <UiIcon name="gitBranch" :size="13" />
        <span>项目</span>
      </button>
      <button type="button" class="picker-close" title="关闭" @click="emit('close')">
        <UiIcon name="close" :size="13" />
      </button>
    </div>

    <div class="picker-search">
      <UiIcon name="search" :size="13" class="picker-search-icon" />
      <input
        v-model="query"
        type="text"
        class="picker-search-input"
        :placeholder="tab === 'cloud' ? '搜索当前桶文件或文件夹…' : '筛选项目…'"
        @input="onQueryInput"
      />
      <button
        v-if="query"
        type="button"
        class="picker-clear-btn"
        title="清除"
        @click="
          query = '';
          if (tab === 'cloud') loadCloudEntries();
        "
      >
        <UiIcon name="close" :size="11" />
      </button>
    </div>

    <div v-if="tab === 'cloud' && !query && browsePath" class="picker-path-bar">
      <button type="button" class="picker-up-btn" @click="goUpFolder">
        <UiIcon name="up" :size="12" />
        <span>上级</span>
      </button>
      <span class="picker-path-text" :title="browsePath">/{{ browsePath }}</span>
    </div>

    <div class="picker-list">
      <div v-if="loading" class="picker-empty">
        <span class="spinner" />
        <span>加载中…</span>
      </div>

      <div v-else-if="errorMsg" class="picker-empty picker-error">
        <span>{{ errorMsg }}</span>
      </div>

      <template v-else-if="tab === 'cloud'">
        <div v-if="entries.length === 0 && !hasMoreCloud" class="picker-empty">
          <span>{{ query ? '未找到匹配的云端文件或文件夹' : '当前目录为空' }}</span>
        </div>
        <div v-for="entry in entries" :key="entry.path" class="picker-row">
          <button
            type="button"
            class="picker-row-main"
            :class="{ linked: isLinked(entry.folder ? 'folder' : 'file', normalizePath(entry.path)) }"
            @click="toggleCloudEntry(entry)"
          >
            <UiIcon :name="entry.folder ? 'folder' : 'file'" :size="14" class="picker-row-icon" />
            <span class="picker-row-info">
              <span class="picker-row-name">{{ entry.name }}</span>
              <span class="picker-row-sub">/{{ normalizePath(entry.path) }}</span>
            </span>
            <UiIcon
              v-if="isLinked(entry.folder ? 'folder' : 'file', normalizePath(entry.path))"
              name="check"
              :size="14"
              class="picker-check"
            />
          </button>
          <button
            v-if="entry.folder"
            type="button"
            class="picker-enter-btn"
            title="进入文件夹"
            @click.stop="enterFolder(entry)"
          >
            <UiIcon name="chevronRight" :size="13" />
          </button>
        </div>
        <button
          v-if="hasMoreCloud"
          type="button"
          class="picker-load-more"
          :disabled="loadingMore"
          @click="loadCloudEntries(true)"
        >
          {{ loadingMore ? '加载中…' : '加载更多' }}
        </button>
      </template>

      <template v-else>
        <div v-if="filteredProjects.length === 0" class="picker-empty">
          <span>{{ query ? '未找到匹配的项目' : '暂无可关联的项目' }}</span>
        </div>
        <button
          v-for="proj in filteredProjects"
          :key="proj.path"
          type="button"
          class="picker-row-main picker-project-row"
          :class="{ linked: isLinked('project', proj.path) }"
          @click="toggleProject(proj)"
        >
          <UiIcon name="gitBranch" :size="14" class="picker-row-icon" />
          <span class="picker-row-info">
            <span class="picker-row-name">{{ proj.name }}</span>
            <span class="picker-row-sub">已关联本机项目</span>
          </span>
          <UiIcon
            v-if="isLinked('project', proj.path)"
            name="check"
            :size="14"
            class="picker-check"
          />
        </button>
      </template>
    </div>
  </div>
</template>

<style scoped>
.link-picker {
  position: absolute;
  top: calc(100% + 4px);
  right: 0;
  width: 310px;
  max-width: min(310px, calc(100vw - 24px));
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-popover);
  z-index: 60;
  overflow: hidden;
  display: flex;
  flex-direction: column;
}

.picker-tabs {
  display: flex;
  align-items: center;
  gap: 2px;
  padding: 6px 6px 0;
  border-bottom: 1px solid var(--border);
  background: var(--bg-chrome);
}

.picker-tab {
  height: 28px;
  padding: 0 9px;
  display: inline-flex;
  align-items: center;
  gap: 5px;
  font-size: 12px;
  color: var(--text-secondary);
  border-bottom: 2px solid transparent;
  border-radius: var(--radius-sm) var(--radius-sm) 0 0;
}

.picker-tab:hover {
  color: var(--text-primary);
}

.picker-tab.active {
  color: var(--accent);
  border-bottom-color: var(--accent);
  font-weight: 500;
}

.picker-close {
  margin-left: auto;
  width: 24px;
  height: 24px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
}

.picker-close:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.picker-search {
  display: flex;
  align-items: center;
  gap: 6px;
  margin: 8px 8px 6px;
  padding: 0 8px;
  height: 28px;
  background: var(--bg-input);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
}

.picker-search:focus-within {
  border-color: var(--accent);
}

.picker-search-icon {
  color: var(--text-tertiary);
  flex-shrink: 0;
}

.picker-search-input {
  flex: 1;
  min-width: 0;
  border: none;
  background: transparent;
  font-size: 12px;
  color: var(--text-primary);
}

.picker-search-input::placeholder {
  color: var(--text-tertiary);
}

.picker-clear-btn {
  width: 18px;
  height: 18px;
  border-radius: 50%;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-tertiary);
}

.picker-clear-btn:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.picker-path-bar {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 0 8px 6px;
  font-size: 11.5px;
  color: var(--text-secondary);
}

.picker-up-btn {
  height: 20px;
  padding: 0 6px;
  border-radius: var(--radius-sm);
  background: var(--bg-subtle);
  display: inline-flex;
  align-items: center;
  gap: 3px;
  font-size: 11px;
  color: var(--text-primary);
  flex-shrink: 0;
}

.picker-up-btn:hover {
  background: var(--bg-hover);
}

.picker-path-text {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.picker-list {
  max-height: 250px;
  overflow-y: auto;
  padding: 0 6px 6px;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.picker-row {
  display: flex;
  align-items: center;
  gap: 2px;
}

.picker-row-main {
  flex: 1;
  min-width: 0;
  padding: 5px 7px;
  border-radius: var(--radius-sm);
  display: flex;
  align-items: center;
  gap: 8px;
  text-align: left;
}

.picker-row-main:hover {
  background: var(--bg-hover);
}

.picker-row-main.linked {
  background: var(--bg-selected);
}

.picker-project-row {
  width: 100%;
}

.picker-row-icon {
  color: var(--accent);
  flex-shrink: 0;
}

.picker-row-info {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
}

.picker-row-name {
  font-size: 12.5px;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.picker-row-sub {
  font-size: 11px;
  color: var(--text-tertiary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.picker-check {
  color: var(--accent);
  flex-shrink: 0;
}

.picker-enter-btn {
  width: 24px;
  height: 28px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
  flex-shrink: 0;
}

.picker-enter-btn:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.picker-empty {
  padding: 20px 10px;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 8px;
  font-size: 12px;
  color: var(--text-tertiary);
}

.picker-error {
  color: var(--danger);
}

.picker-load-more {
  margin-top: 4px;
  height: 28px;
  width: 100%;
  border-radius: var(--radius-sm);
  background: var(--bg-subtle);
  color: var(--text-secondary);
  font-size: 12px;
}

.picker-load-more:hover:not(:disabled) {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.picker-load-more:disabled {
  opacity: 0.6;
  cursor: default;
}
</style>
