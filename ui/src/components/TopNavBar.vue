<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue';
import UiIcon from './UiIcon.vue';
import { splitBreadcrumbs } from '../utils/format';
import type { ActiveSection, OssStoreSummary, Tag } from '../types';

export type PreviewBreadcrumbLocation =
  | { kind: 'all'; path: string }
  | { kind: 'project'; projectRoot: string; projectName: string; path: string };

const props = defineProps<{
  section: ActiveSection;
  currentPath: string;
  projectRoot?: string;
  projectName?: string;
  previewLocation?: PreviewBreadcrumbLocation | null;
  activeTag: Tag | null;
  canBack: boolean;
  canForward: boolean;
  canUp: boolean;
  loading: boolean;
  searchQuery: string;
  sidebarCollapsed: boolean;
  stores: OssStoreSummary[];
  currentBucket: string;
  connected: boolean;
  switchingStore?: boolean;
}>();

const emit = defineEmits<{
  toggleSidebar: [];
  back: [];
  forward: [];
  up: [];
  refresh: [];
  navigateRoot: [];
  navigateGit: [];
  navigateProjectRoot: [];
  navigateProject: [projectRoot: string, path: string];
  navigatePath: [path: string];
  updateSearch: [query: string];
  dropToPath: [sourcePaths: string[], targetPath: string];
  selectStore: [bucket: string];
  openSettings: [];
}>();

const localSearch = ref(props.searchQuery);
const dragOverPath = ref<string | null>(null);
let debounceTimer: number | undefined;

watch(
  () => props.searchQuery,
  (val) => {
    window.clearTimeout(debounceTimer);
    if (val !== localSearch.value) {
      localSearch.value = val;
    }
  }
);

watch(
  () => [props.section, props.currentPath, props.projectRoot] as const,
  () => {
    window.clearTimeout(debounceTimer);
  }
);

const breadcrumbs = computed(() =>
  props.section === 'all' || props.section === 'project'
    ? splitBreadcrumbs(props.currentPath)
    : []
);

const previewBreadcrumbs = computed(() =>
  props.previewLocation ? splitBreadcrumbs(props.previewLocation.path) : []
);

const isSearchableSection = computed(
  () =>
    props.section === 'all' ||
    props.section === 'recent' ||
    props.section === 'tag' ||
    props.section === 'git' ||
    props.section === 'project' ||
    props.section === 'notes'
);

const searchPlaceholder = computed(() => {
  if (props.section === 'notes') return '搜索 笔记';
  if (props.section === 'git') return '搜索 项目';
  if (props.section === 'project') {
    if (breadcrumbs.value.length > 0) {
      return `搜索 ${breadcrumbs.value[breadcrumbs.value.length - 1].label}`;
    }
    return `搜索 ${props.projectName || '当前目录'}`;
  }
  if (props.section === 'recent') return '搜索 最近使用';
  if (props.section === 'tag' && props.activeTag) return `搜索 ${props.activeTag.name}`;
  if (props.section === 'all' && breadcrumbs.value.length > 0) {
    return `搜索 ${breadcrumbs.value[breadcrumbs.value.length - 1].label}`;
  }
  return '搜索 全部文件与本机项目';
});

function onSearchInput() {
  window.clearTimeout(debounceTimer);
  debounceTimer = window.setTimeout(() => {
    emit('updateSearch', localSearch.value.trim());
  }, 260);
}

function submitSearchNow() {
  window.clearTimeout(debounceTimer);
  emit('updateSearch', localSearch.value.trim());
}

function clearSearch() {
  window.clearTimeout(debounceTimer);
  localSearch.value = '';
  emit('updateSearch', '');
}

function cancelSearchDebounce(nextQuery?: string) {
  window.clearTimeout(debounceTimer);
  if (nextQuery !== undefined) {
    localSearch.value = nextQuery;
  }
}

defineExpose({ cancelSearchDebounce });

onBeforeUnmount(() => {
  window.clearTimeout(debounceTimer);
  removeMenuListeners();
});

const switcherRef = ref<HTMLElement | null>(null);
const triggerRef = ref<HTMLButtonElement | null>(null);
const menuOpen = ref(false);

const triggerAriaLabel = computed(() => {
  if (props.stores.length === 0) {
    return '未连接 OSS，点击前往设置';
  }
  const bucket = props.currentBucket;
  if (props.switchingStore) {
    return bucket ? `正在切换 OSS，当前 ${bucket}` : '正在切换 OSS';
  }
  return bucket ? `切换 OSS 存储桶，当前 ${bucket}` : '切换 OSS 存储桶';
});

function formatStoreMeta(store: OssStoreSummary): string {
  return [store.region, `${store.mappings} 个映射`, store.busy ? '同步中' : '']
    .filter(Boolean)
    .join(' · ');
}

function onDocumentPointerDown(e: PointerEvent) {
  const target = e.target as Node | null;
  if (target && switcherRef.value?.contains(target)) return;
  closeMenu();
}

function onWindowBlur() {
  closeMenu();
}

function addMenuListeners() {
  document.addEventListener('pointerdown', onDocumentPointerDown);
  window.addEventListener('blur', onWindowBlur);
}

function removeMenuListeners() {
  document.removeEventListener('pointerdown', onDocumentPointerDown);
  window.removeEventListener('blur', onWindowBlur);
}

function closeMenu(restoreFocus = false) {
  if (!menuOpen.value) return;
  menuOpen.value = false;
  removeMenuListeners();
  if (restoreFocus) {
    triggerRef.value?.focus();
  }
}

function toggleMenu() {
  if (menuOpen.value) {
    closeMenu();
    return;
  }
  if (props.switchingStore || props.stores.length === 0) return;
  menuOpen.value = true;
  addMenuListeners();
}

function onSwitcherFocusOut(e: FocusEvent) {
  if (!menuOpen.value) return;
  const next = e.relatedTarget as Node | null;
  if (next && !switcherRef.value?.contains(next)) {
    closeMenu();
  }
}

function onSelectStore(bucket: string) {
  closeMenu();
  if (bucket && bucket !== props.currentBucket) {
    emit('selectStore', bucket);
  }
}

function onOpenSettings() {
  closeMenu();
  emit('openSettings');
}

watch(
  () => [props.switchingStore, props.stores.length] as const,
  ([switching, count]) => {
    if (switching || count === 0) {
      closeMenu();
    }
  }
);

function onCrumbDragOver(e: DragEvent, targetPath: string) {
  if (props.section !== 'all') return;
  if (!e.dataTransfer?.types.includes('application/x-yunxia-paths')) return;
  e.preventDefault();
  if (e.dataTransfer) e.dataTransfer.dropEffect = 'move';
  dragOverPath.value = targetPath;
}

function onCrumbDragLeave(targetPath: string) {
  if (dragOverPath.value === targetPath) {
    dragOverPath.value = null;
  }
}

function onCrumbDrop(e: DragEvent, targetPath: string) {
  dragOverPath.value = null;
  if (props.section !== 'all') return;
  const raw = e.dataTransfer?.getData('application/x-yunxia-paths');
  if (!raw) return;
  e.preventDefault();
  try {
    const paths = JSON.parse(raw) as string[];
    if (Array.isArray(paths) && paths.length > 0) {
      emit('dropToPath', paths, targetPath);
    }
  } catch {
    // Ignore malformed payload
  }
}
</script>

<template>
  <header class="top-nav">
    <div class="nav-controls">
      <button
        type="button"
        class="icon-btn"
        :title="sidebarCollapsed ? '展开侧栏' : '收起侧栏'"
        @click="emit('toggleSidebar')"
      >
        <UiIcon name="sidebar" :size="16" />
      </button>
      <button
        type="button"
        class="icon-btn"
        title="后退 (Alt+←)"
        :disabled="!canBack"
        @click="emit('back')"
      >
        <UiIcon name="back" :size="16" />
      </button>
      <button
        type="button"
        class="icon-btn"
        title="前进 (Alt+→)"
        :disabled="!canForward"
        @click="emit('forward')"
      >
        <UiIcon name="forward" :size="16" />
      </button>
      <button
        type="button"
        class="icon-btn"
        title="返回上级目录 (Alt+↑)"
        :disabled="!canUp"
        @click="emit('up')"
      >
        <UiIcon name="up" :size="16" />
      </button>
      <button
        type="button"
        class="icon-btn"
        title="刷新"
        :disabled="loading"
        @click="emit('refresh')"
      >
        <UiIcon name="refresh" :size="15" :class="{ spinning: loading }" />
      </button>
    </div>

    <!-- Breadcrumb Address Bar -->
    <nav class="address-bar" aria-label="当前位置">
      <template v-if="previewLocation?.kind === 'all'">
        <button
          type="button"
          class="crumb-btn"
          :class="{ 'crumb-current': previewBreadcrumbs.length === 0 }"
          @click="emit('navigateRoot')"
        >
          <UiIcon name="folder" :size="15" class="crumb-icon" />
          <span>全部文件</span>
        </button>

        <template v-for="(crumb, index) in previewBreadcrumbs" :key="crumb.path">
          <UiIcon name="chevronRight" :size="13" class="crumb-sep" />
          <button
            type="button"
            class="crumb-btn"
            :class="{ 'crumb-current': index === previewBreadcrumbs.length - 1 }"
            :title="crumb.path"
            @click="emit('navigatePath', crumb.path)"
          >
            <span class="crumb-text">{{ crumb.label }}</span>
          </button>
        </template>
      </template>

      <template v-else-if="previewLocation?.kind === 'project'">
        <button type="button" class="crumb-btn" @click="emit('navigateGit')">
          <UiIcon name="gitBranch" :size="15" class="crumb-icon" />
          <span>项目</span>
        </button>

        <UiIcon name="chevronRight" :size="13" class="crumb-sep" />
        <button
          type="button"
          class="crumb-btn"
          :class="{ 'crumb-current': previewBreadcrumbs.length === 0 }"
          :title="previewLocation.projectRoot || previewLocation.projectName"
          @click="emit('navigateProject', previewLocation.projectRoot, '')"
        >
          <UiIcon name="folder" :size="15" class="crumb-icon" />
          <span class="crumb-text">{{ previewLocation.projectName || previewLocation.projectRoot || '本机项目' }}</span>
        </button>

        <template v-for="(crumb, index) in previewBreadcrumbs" :key="crumb.path">
          <UiIcon name="chevronRight" :size="13" class="crumb-sep" />
          <button
            type="button"
            class="crumb-btn"
            :class="{ 'crumb-current': index === previewBreadcrumbs.length - 1 }"
            :title="crumb.path"
            @click="emit('navigateProject', previewLocation.projectRoot, crumb.path)"
          >
            <span class="crumb-text">{{ crumb.label }}</span>
          </button>
        </template>
      </template>

      <template v-else-if="section === 'all'">
        <button
          type="button"
          class="crumb-btn"
          :class="{
            'crumb-current': breadcrumbs.length === 0,
            'crumb-drop-target': dragOverPath === ''
          }"
          @click="emit('navigateRoot')"
          @dragover="onCrumbDragOver($event, '')"
          @dragleave="onCrumbDragLeave('')"
          @drop="onCrumbDrop($event, '')"
        >
          <UiIcon name="folder" :size="15" class="crumb-icon" />
          <span>全部文件</span>
        </button>

        <template v-for="(crumb, index) in breadcrumbs" :key="crumb.path">
          <UiIcon name="chevronRight" :size="13" class="crumb-sep" />
          <button
            type="button"
            class="crumb-btn"
            :class="{
              'crumb-current': index === breadcrumbs.length - 1,
              'crumb-drop-target': dragOverPath === crumb.path
            }"
            :title="crumb.path"
            @click="emit('navigatePath', crumb.path)"
            @dragover="onCrumbDragOver($event, crumb.path)"
            @dragleave="onCrumbDragLeave(crumb.path)"
            @drop="onCrumbDrop($event, crumb.path)"
          >
            <span class="crumb-text">{{ crumb.label }}</span>
          </button>
        </template>
      </template>

      <template v-else-if="section === 'recent'">
        <span class="crumb-static">
          <UiIcon name="clock" :size="15" class="crumb-icon" />
          <span>最近使用</span>
        </span>
      </template>

      <template v-else-if="section === 'tag'">
        <span class="crumb-static">
          <UiIcon name="tag" :size="15" class="crumb-icon" />
          <span>标签</span>
        </span>
        <template v-if="activeTag">
          <UiIcon name="chevronRight" :size="13" class="crumb-sep" />
          <span class="crumb-static crumb-current">
            <span class="tag-dot" :style="{ backgroundColor: activeTag.color }" />
            <span>{{ activeTag.name }}</span>
          </span>
        </template>
      </template>

      <template v-else-if="section === 'sync'">
        <span class="crumb-static crumb-current">
          <UiIcon name="desktop" :size="15" class="crumb-icon" />
          <span>本机同步</span>
        </span>
      </template>

      <template v-else-if="section === 'git'">
        <span class="crumb-static crumb-current">
          <UiIcon name="gitBranch" :size="15" class="crumb-icon" />
          <span>项目</span>
        </span>
      </template>

      <template v-else-if="section === 'project'">
        <button type="button" class="crumb-btn" @click="emit('navigateGit')">
          <UiIcon name="gitBranch" :size="15" class="crumb-icon" />
          <span>项目</span>
        </button>

        <UiIcon name="chevronRight" :size="13" class="crumb-sep" />
        <button
          type="button"
          class="crumb-btn"
          :class="{ 'crumb-current': breadcrumbs.length === 0 }"
          :title="projectRoot || projectName"
          @click="emit('navigateProjectRoot')"
        >
          <UiIcon name="folder" :size="15" class="crumb-icon" />
          <span class="crumb-text">{{ projectName || projectRoot || '本机项目' }}</span>
        </button>

        <template v-for="(crumb, index) in breadcrumbs" :key="crumb.path">
          <UiIcon name="chevronRight" :size="13" class="crumb-sep" />
          <button
            type="button"
            class="crumb-btn"
            :class="{ 'crumb-current': index === breadcrumbs.length - 1 }"
            :title="crumb.path"
            @click="emit('navigatePath', crumb.path)"
          >
            <span class="crumb-text">{{ crumb.label }}</span>
          </button>
        </template>
      </template>

      <template v-else-if="section === 'notes'">
        <span class="crumb-static" :class="{ 'crumb-current': !activeTag }">
          <UiIcon name="note" :size="15" class="crumb-icon" />
          <span>笔记</span>
        </span>
        <template v-if="activeTag">
          <UiIcon name="chevronRight" :size="13" class="crumb-sep" />
          <span class="crumb-static crumb-current">
            <span class="tag-dot" :style="{ backgroundColor: activeTag.color }" />
            <span>{{ activeTag.name }}</span>
          </span>
        </template>
      </template>

      <template v-else-if="section === 'trash'">
        <span class="crumb-static crumb-current">
          <UiIcon name="trash" :size="15" class="crumb-icon" />
          <span>回收站</span>
        </span>
      </template>

      <template v-else-if="section === 'settings'">
        <span class="crumb-static crumb-current">
          <UiIcon name="settings" :size="15" class="crumb-icon" />
          <span>设置</span>
        </span>
      </template>
    </nav>

    <!-- Search Box -->
    <div class="search-box" :class="{ disabled: !isSearchableSection }">
      <UiIcon name="search" :size="15" class="search-icon" />
      <input
        v-model="localSearch"
        type="text"
        class="search-input"
        :placeholder="searchPlaceholder"
        :disabled="!isSearchableSection"
        :aria-label="section === 'git' ? '搜索项目' : section === 'notes' ? '搜索笔记' : '搜索文件'"
        @input="onSearchInput"
        @keydown.enter.prevent="submitSearchNow"
        @keydown.esc.prevent="clearSearch"
      />
      <button
        v-if="localSearch && isSearchableSection"
        type="button"
        class="search-clear"
        title="清除搜索"
        @click="clearSearch"
      >
        <UiIcon name="close" :size="13" />
      </button>
    </div>

    <!-- OSS Bucket Switcher -->
    <div
      v-if="stores.length > 0"
      ref="switcherRef"
      class="oss-switcher"
      @focusout="onSwitcherFocusOut"
      @keydown.stop
      @keydown.esc.prevent="closeMenu(true)"
    >
      <button
        ref="triggerRef"
        type="button"
        class="oss-trigger"
        :class="{ open: menuOpen }"
        :disabled="switchingStore"
        :aria-label="triggerAriaLabel"
        aria-haspopup="menu"
        :aria-expanded="menuOpen"
        @click="toggleMenu"
      >
        <UiIcon :name="connected ? 'cloud' : 'cloudOff'" :size="15" />
        <UiIcon name="chevronDown" :size="11" class="oss-caret" />
      </button>

      <div
        v-if="menuOpen"
        class="oss-menu"
        role="menu"
        aria-label="OSS 存储桶"
      >
        <div class="oss-menu-header">OSS 存储桶</div>
        <div class="oss-menu-list">
          <button
            v-for="store in stores"
            :key="store.bucket"
            type="button"
            class="oss-item"
            :class="{ active: store.bucket === currentBucket }"
            role="menuitemradio"
            :aria-checked="store.bucket === currentBucket"
            @click="onSelectStore(store.bucket)"
          >
            <span class="oss-item-main">
              <span class="oss-item-name">{{ store.bucket }}</span>
              <span class="oss-item-meta">{{ formatStoreMeta(store) }}</span>
            </span>
            <UiIcon
              v-if="store.bucket === currentBucket"
              name="check"
              :size="15"
              class="oss-item-check"
            />
          </button>
        </div>
        <div class="oss-menu-footer">
          <button
            type="button"
            class="oss-manage-btn"
            role="menuitem"
            @click="onOpenSettings"
          >
            <UiIcon name="settings" :size="14" />
            <span>管理存储桶</span>
          </button>
        </div>
      </div>
    </div>
    <button
      v-else
      type="button"
      class="oss-trigger oss-empty-btn"
      :aria-label="triggerAriaLabel"
      @click="emit('openSettings')"
    >
      <UiIcon name="cloudOff" :size="15" />
    </button>
  </header>
</template>

<style scoped>
.top-nav {
  position: relative;
  z-index: 30;
  display: flex;
  align-items: center;
  gap: 8px;
  height: 46px;
  padding: 0 12px;
  background: var(--bg-chrome);
  border-bottom: 1px solid var(--border);
  flex-shrink: 0;
}

.nav-controls {
  display: flex;
  align-items: center;
  gap: 2px;
  flex-shrink: 0;
}

.spinning {
  animation: spin 0.8s linear infinite;
}

.address-bar {
  flex: 1;
  min-width: 180px;
  height: 32px;
  display: flex;
  align-items: center;
  gap: 2px;
  padding: 0 10px;
  background: var(--bg-input);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  overflow-x: auto;
  scrollbar-width: none;
}

.address-bar::-webkit-scrollbar {
  display: none;
}

.crumb-btn,
.crumb-static {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 24px;
  padding: 0 6px;
  border-radius: var(--radius-sm);
  font-size: 13px;
  color: var(--text-secondary);
  white-space: nowrap;
  flex-shrink: 0;
}

.crumb-btn:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.crumb-current {
  color: var(--text-primary);
  font-weight: 600;
}

.crumb-drop-target {
  background: var(--bg-selected);
  color: var(--accent);
  outline: 1px dashed var(--accent);
}

.crumb-icon {
  color: var(--text-secondary);
}

.crumb-sep {
  color: var(--text-tertiary);
  flex-shrink: 0;
}

.crumb-text {
  max-width: 180px;
  overflow: hidden;
  text-overflow: ellipsis;
}

.search-box {
  position: relative;
  width: 240px;
  max-width: 32vw;
  min-width: 150px;
  height: 32px;
  display: flex;
  align-items: center;
  background: var(--bg-input);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  padding: 0 8px 0 10px;
  gap: 6px;
  flex-shrink: 0;
  transition: border-color 0.12s ease, box-shadow 0.12s ease;
}

.search-box:focus-within {
  border-color: var(--accent);
  box-shadow: 0 0 0 2px var(--focus-ring);
}

.search-box.disabled {
  background: var(--bg-subtle);
  opacity: 0.6;
}

.search-icon {
  color: var(--text-secondary);
  flex-shrink: 0;
}

.search-input {
  flex: 1;
  min-width: 0;
  border: none;
  background: transparent;
  font-size: 13px;
  color: var(--text-primary);
}

.search-input::placeholder {
  color: var(--text-tertiary);
}

.search-clear {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 20px;
  height: 20px;
  border-radius: 50%;
  color: var(--text-secondary);
}

.search-clear:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.oss-switcher {
  position: relative;
  flex-shrink: 0;
}

.oss-trigger {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 2px;
  height: 30px;
  padding: 0 6px;
  border-radius: var(--radius-md);
  color: var(--text-secondary);
  flex-shrink: 0;
  transition: background-color 0.12s ease, color 0.12s ease, box-shadow 0.12s ease;
}

.oss-trigger:hover:not(:disabled) {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.oss-trigger.open {
  background: var(--bg-selected);
  color: var(--accent);
}

.oss-trigger:focus-visible {
  outline: none;
  background: var(--bg-hover);
  color: var(--text-primary);
  box-shadow: 0 0 0 2px var(--focus-ring);
}

.oss-caret {
  opacity: 0.75;
  transition: transform 0.12s ease;
}

.oss-trigger.open .oss-caret {
  transform: rotate(180deg);
}

.oss-empty-btn {
  width: 30px;
  padding: 0;
}

.oss-menu {
  position: absolute;
  top: calc(100% + 6px);
  right: 0;
  z-index: 60;
  width: 312px;
  max-width: calc(100vw - 24px);
  max-height: min(360px, calc(100vh - 70px));
  display: flex;
  flex-direction: column;
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-popover);
  overflow: hidden;
}

.oss-menu-header {
  flex-shrink: 0;
  padding: 8px 12px 6px;
  font-size: 11.5px;
  font-weight: 600;
  color: var(--text-secondary);
}

.oss-menu-list {
  flex: 1 1 auto;
  min-height: 0;
  overflow-y: auto;
  padding: 0 4px 4px;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.oss-item {
  width: 100%;
  flex-shrink: 0;
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 8px;
  padding: 7px 8px;
  border-radius: var(--radius-md);
  text-align: left;
  transition: background-color 0.1s ease;
}

.oss-item:hover {
  background: var(--bg-hover);
}

.oss-item.active {
  background: var(--bg-selected);
}

.oss-item.active:hover {
  background: var(--bg-selected-hover);
}

.oss-item:focus-visible,
.oss-manage-btn:focus-visible {
  outline: none;
  box-shadow: inset 0 0 0 2px var(--focus-ring);
}

.oss-item-main {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.oss-item-name {
  font-size: 13px;
  font-weight: 500;
  line-height: 1.35;
  color: var(--text-primary);
  overflow-wrap: anywhere;
  word-break: break-word;
}

.oss-item.active .oss-item-name {
  font-weight: 600;
  color: var(--accent);
}

.oss-item-meta {
  font-size: 11.5px;
  line-height: 1.35;
  color: var(--text-secondary);
}

.oss-item-check {
  color: var(--accent);
  margin-top: 2px;
  flex-shrink: 0;
}

.oss-menu-footer {
  flex-shrink: 0;
  border-top: 1px solid var(--border);
  padding: 4px;
}

.oss-manage-btn {
  width: 100%;
  display: flex;
  align-items: center;
  gap: 8px;
  height: 32px;
  padding: 0 8px;
  border-radius: var(--radius-md);
  font-size: 12.5px;
  color: var(--text-secondary);
  transition: background-color 0.1s ease, color 0.1s ease;
}

.oss-manage-btn:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

@media (max-width: 720px) {
  .search-box {
    width: 150px;
    min-width: 120px;
  }
}
</style>
