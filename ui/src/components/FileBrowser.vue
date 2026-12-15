<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue';
import EntryIcon from './EntryIcon.vue';
import UiIcon, { type UiIconName } from './UiIcon.vue';
import { formatBytes, formatDateTime, getExtension, parentOf } from '../utils/format';
import { getFileTypeName } from '../utils/fileTypes';
import type { ActiveSection, Entry, SortField, Tag, ViewMode } from '../types';

const props = defineProps<{
  section: ActiveSection;
  items: Entry[];
  total: number;
  startOffset?: number;
  loading: boolean;
  loadingMore: boolean;
  loadingPrev?: boolean;
  connected: boolean;
  searchQuery: string;
  currentPath?: string;
  projectRoot?: string;
  viewMode: ViewMode;
  sortField: SortField;
  sortDesc: boolean;
  selectedPaths: Set<string>;
  tagsMap: Map<string, Tag>;
}>();

const emit = defineEmits<{
  select: [paths: string[]];
  openEntry: [entry: Entry];
  contextMenuItem: [event: MouseEvent, entry: Entry];
  contextMenuBlank: [event: MouseEvent];
  toggleSort: [field: SortField];
  loadPrev: [];
  loadMore: [];
  dropMove: [sourcePaths: string[], targetFolderPath: string];
  openSettings: [];
  undeleteEntry: [entry: Entry];
}>();

const scrollRef = ref<HTMLElement | null>(null);
const sentinelRef = ref<HTMLElement | null>(null);
const lastAnchorPath = ref<string | null>(null);
const dragOverFolderPath = ref<string | null>(null);

let observer: IntersectionObserver | null = null;

interface ItemRect {
  path: string;
  left: number;
  top: number;
  right: number;
  bottom: number;
}

interface Gesture {
  pointerId: number;
  startClientX: number;
  startClientY: number;
  startX: number;
  startY: number;
  lastClientX: number;
  lastClientY: number;
  canMarquee: boolean;
  additive: boolean;
  base: Set<string>;
  handled: boolean;
  cRect: DOMRect;
  headerOffset: number;
  rects: ItemRect[];
}

const marquee = reactive({ active: false, left: 0, top: 0, width: 0, height: 0 });
const marqueeStyle = computed(() => ({
  left: `${marquee.left}px`,
  top: `${marquee.top}px`,
  width: `${marquee.width}px`,
  height: `${marquee.height}px`
}));

let gesture: Gesture | null = null;
let autoScrollRaf = 0;
let suppressClick = false;

const isTrash = computed(() => props.section === 'trash');
const isProject = computed(() => props.section === 'project');
const isSearching = computed(() => !isTrash.value && props.searchQuery.trim().length > 0);
const startOffsetVal = computed(() => props.startOffset ?? 0);
const hasPrev = computed(() => startOffsetVal.value > 0);
const hasMore = computed(() => startOffsetVal.value + props.items.length < props.total);
const canDrag = computed(() => props.section === 'all');

function setupObserver() {
  if (observer) {
    observer.disconnect();
    observer = null;
  }
  if (!sentinelRef.value || !scrollRef.value) return;
  observer = new IntersectionObserver(
    (entries) => {
      if (entries.some((e) => e.isIntersecting) && hasMore.value && !props.loading && !props.loadingMore) {
        emit('loadMore');
      }
    },
    {
      root: scrollRef.value,
      rootMargin: '160px'
    }
  );
  observer.observe(sentinelRef.value);
}

onMounted(() => {
  setupObserver();
});

watch(
  () => [sentinelRef.value, props.viewMode, props.section],
  () => {
    setupObserver();
  }
);

watch(
  () => props.selectedPaths.size,
  (size) => {
    if (size === 0) {
      lastAnchorPath.value = null;
    }
  }
);

watch(
  () => [props.section, props.viewMode],
  () => {
    if (gesture) finishGesture(false);
  }
);

watch(
  () => props.section,
  () => {
    lastAnchorPath.value = null;
  }
);

watch(
  () => props.items,
  () => {
    if (!gesture || !marquee.active || !scrollRef.value) return;
    gesture.cRect = scrollRef.value.getBoundingClientRect();
    gesture.rects = cacheItemRects(scrollRef.value, gesture.cRect);
    updateMarquee();
  },
  { flush: 'post' }
);

onBeforeUnmount(() => {
  if (gesture) finishGesture(false);
  if (observer) observer.disconnect();
});

function resolveTags(tagIds: string[]): Tag[] {
  if (!tagIds || tagIds.length === 0) return [];
  const res: Tag[] = [];
  for (const id of tagIds) {
    const t = props.tagsMap.get(id);
    if (t) res.push(t);
  }
  return res;
}

function selectItem(entry: Entry, ctrl: boolean, shift: boolean) {
  if (shift && lastAnchorPath.value) {
    const idxA = props.items.findIndex((i) => i.path === lastAnchorPath.value);
    const idxB = props.items.findIndex((i) => i.path === entry.path);
    if (idxA >= 0 && idxB >= 0) {
      const next = ctrl ? new Set(props.selectedPaths) : new Set<string>();
      for (let i = Math.min(idxA, idxB); i <= Math.max(idxA, idxB); i++) {
        next.add(props.items[i].path);
      }
      emit('select', Array.from(next));
      return;
    }
  }
  if (ctrl) {
    const next = new Set(props.selectedPaths);
    if (next.has(entry.path)) next.delete(entry.path);
    else next.add(entry.path);
    lastAnchorPath.value = entry.path;
    emit('select', Array.from(next));
    return;
  }
  lastAnchorPath.value = entry.path;
  emit('select', [entry.path]);
}

function cacheItemRects(container: HTMLElement, cRect: DOMRect): ItemRect[] {
  const sx = container.scrollLeft;
  const sy = container.scrollTop;
  const rects: ItemRect[] = [];
  for (const el of container.querySelectorAll<HTMLElement>('[data-entry-path]')) {
    const path = el.dataset.entryPath;
    if (!path) continue;
    const r = el.getBoundingClientRect();
    rects.push({
      path,
      left: r.left - cRect.left + sx,
      top: r.top - cRect.top + sy,
      right: r.right - cRect.left + sx,
      bottom: r.bottom - cRect.top + sy
    });
  }
  return rects;
}

function updateMarquee() {
  const g = gesture;
  const container = scrollRef.value;
  if (!g || !container || !marquee.active) return;

  const cx = Math.max(0, Math.min(container.clientWidth, g.lastClientX - g.cRect.left + container.scrollLeft));
  const cy = Math.max(0, Math.min(container.scrollHeight, g.lastClientY - g.cRect.top + container.scrollTop));
  const left = Math.min(g.startX, cx);
  const top = Math.min(g.startY, cy);
  const right = Math.max(g.startX, cx);
  const bottom = Math.max(g.startY, cy);

  marquee.left = left;
  marquee.top = top;
  marquee.width = right - left;
  marquee.height = bottom - top;

  const next = g.additive ? new Set(g.base) : new Set<string>();
  const isList = props.viewMode === 'list';
  let lastHit: string | null = null;
  for (const item of g.rects) {
    const hitY = item.bottom >= top && item.top <= bottom;
    if (hitY && (isList || (item.right >= left && item.left <= right))) {
      next.add(item.path);
      lastHit = item.path;
    }
  }
  if (lastHit) lastAnchorPath.value = lastHit;
  if (next.size !== props.selectedPaths.size || Array.from(next).some((p) => !props.selectedPaths.has(p))) {
    emit('select', Array.from(next));
  }
}

function autoScrollDelta(g: Gesture): number {
  const topBound = g.cRect.top + g.headerOffset + 36;
  const bottomBound = g.cRect.bottom - 36;
  if (g.lastClientY < topBound) return -Math.ceil(4 + Math.min(1.5, (topBound - g.lastClientY) / 36) * 14);
  if (g.lastClientY > bottomBound) return Math.ceil(4 + Math.min(1.5, (g.lastClientY - bottomBound) / 36) * 14);
  return 0;
}

function stepAutoScroll() {
  autoScrollRaf = 0;
  const container = scrollRef.value;
  if (!gesture || !container || !marquee.active) return;
  const delta = autoScrollDelta(gesture);
  if (!delta) return;
  const prev = container.scrollTop;
  container.scrollTop = prev + delta;
  if (container.scrollTop !== prev) {
    updateMarquee();
    autoScrollRaf = window.requestAnimationFrame(stepAutoScroll);
  }
}

function setWindowListeners(on: boolean) {
  if (on) {
    window.addEventListener('pointermove', onWindowPointerMove);
    window.addEventListener('pointerup', onWindowPointerUp);
    window.addEventListener('pointercancel', onWindowBlur);
    window.addEventListener('blur', onWindowBlur);
    document.addEventListener('visibilitychange', onVisibilityChange);
  } else {
    window.removeEventListener('pointermove', onWindowPointerMove);
    window.removeEventListener('pointerup', onWindowPointerUp);
    window.removeEventListener('pointercancel', onWindowBlur);
    window.removeEventListener('blur', onWindowBlur);
    document.removeEventListener('visibilitychange', onVisibilityChange);
  }
}

function finishGesture(fromEnd: boolean) {
  if (autoScrollRaf) {
    window.cancelAnimationFrame(autoScrollRaf);
    autoScrollRaf = 0;
  }
  setWindowListeners(false);
  const shouldSuppress = fromEnd && (marquee.active || Boolean(gesture?.handled));
  gesture = null;
  marquee.active = false;
  marquee.width = 0;
  marquee.height = 0;
  if (shouldSuppress) suppressClick = true;
}

function onWindowPointerMove(e: PointerEvent) {
  const g = gesture;
  const container = scrollRef.value;
  if (!g || !container || e.pointerId !== g.pointerId) return;
  if ((e.buttons & 1) === 0) {
    finishGesture(true);
    return;
  }
  g.lastClientX = e.clientX;
  g.lastClientY = e.clientY;
  if (!g.canMarquee) return;

  if (!marquee.active) {
    const dx = e.clientX - g.startClientX;
    const dy = e.clientY - g.startClientY;
    if (dx * dx + dy * dy < 25) return;
    g.cRect = container.getBoundingClientRect();
    g.rects = cacheItemRects(container, g.cRect);
    marquee.active = true;
  }
  updateMarquee();
  if (autoScrollDelta(g)) {
    if (!autoScrollRaf) autoScrollRaf = window.requestAnimationFrame(stepAutoScroll);
  } else if (autoScrollRaf) {
    window.cancelAnimationFrame(autoScrollRaf);
    autoScrollRaf = 0;
  }
}

function onWindowPointerUp(e: PointerEvent) {
  if (!gesture || e.pointerId !== gesture.pointerId) return;
  if (marquee.active) {
    gesture.lastClientX = e.clientX;
    gesture.lastClientY = e.clientY;
    updateMarquee();
  }
  finishGesture(true);
}

function onWindowBlur() {
  if (gesture) finishGesture(true);
}

function onVisibilityChange() {
  if (document.hidden && gesture) finishGesture(true);
}

function onCanvasScroll() {
  if (marquee.active) updateMarquee();
}

function onCanvasPointerDown(e: PointerEvent) {
  suppressClick = false;
  if (e.pointerType === 'touch' || e.button !== 0) return;
  const container = scrollRef.value;
  if (!container || props.items.length === 0) return;

  const cRect = container.getBoundingClientRect();
  if (e.clientX >= cRect.left + container.clientWidth || e.clientY >= cRect.top + container.clientHeight) return;

  const target = e.target instanceof Element ? e.target : null;
  if (
    !target ||
    target.closest('.list-header, .onboarding-wrap, .inline-banner, .search-hint-bar, .load-prev-area, .load-more-area, button, a, input, select, textarea')
  ) {
    return;
  }

  if (gesture) finishGesture(false);
  container.focus({ preventScroll: true });

  const itemPath = target.closest<HTMLElement>('[data-entry-path]')?.dataset.entryPath ?? null;
  const entry = itemPath ? props.items.find((i) => i.path === itemPath) ?? null : null;
  const onHandle = Boolean(target.closest('.entry-icon-wrap, .entry-name-text, .tile-name'));
  const ctrl = e.ctrlKey || e.metaKey;
  const shift = e.shiftKey;

  if (entry && !ctrl && !shift && (onHandle || props.selectedPaths.has(entry.path))) {
    return;
  }

  e.preventDefault();
  const base = ctrl ? new Set(props.selectedPaths) : new Set<string>();
  let handled = false;
  if (entry && (ctrl || shift)) {
    selectItem(entry, ctrl, shift);
    handled = true;
  }

  const headerOffset = props.viewMode === 'list' ? container.querySelector<HTMLElement>('.list-header')?.offsetHeight ?? 0 : 0;
  gesture = {
    pointerId: e.pointerId,
    startClientX: e.clientX,
    startClientY: e.clientY,
    startX: Math.max(0, Math.min(container.clientWidth, e.clientX - cRect.left + container.scrollLeft)),
    startY: Math.max(0, Math.min(container.scrollHeight, e.clientY - cRect.top + container.scrollTop)),
    lastClientX: e.clientX,
    lastClientY: e.clientY,
    canMarquee: !(entry && shift),
    additive: ctrl,
    base,
    handled,
    cRect,
    headerOffset,
    rects: []
  };
  setWindowListeners(true);
}

function onItemClick(e: MouseEvent, entry: Entry) {
  e.stopPropagation();
  if (suppressClick) {
    suppressClick = false;
    return;
  }
  scrollRef.value?.focus({ preventScroll: true });
  selectItem(entry, e.ctrlKey || e.metaKey, e.shiftKey);
}

function onItemDblClick(e: MouseEvent, entry: Entry) {
  if (isTrash.value || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return;
  emit('openEntry', entry);
}

function onItemContextMenu(e: MouseEvent, entry: Entry) {
  e.preventDefault();
  e.stopPropagation();
  scrollRef.value?.focus({ preventScroll: true });
  if (!props.selectedPaths.has(entry.path)) {
    lastAnchorPath.value = entry.path;
    emit('select', [entry.path]);
  }
  emit('contextMenuItem', e, entry);
}

function onCanvasClick(e: MouseEvent) {
  if (suppressClick) {
    suppressClick = false;
    return;
  }
  if (e.ctrlKey || e.metaKey || e.shiftKey) return;
  if (props.selectedPaths.size > 0) emit('select', []);
}

function onCanvasContextMenu(e: MouseEvent) {
  e.preventDefault();
  emit('contextMenuBlank', e);
}

function onDragStart(e: DragEvent, entry: Entry) {
  if (
    !canDrag.value ||
    !e.dataTransfer ||
    entry.localOnly ||
    marquee.active ||
    gesture !== null ||
    e.ctrlKey ||
    e.metaKey ||
    e.shiftKey
  ) {
    e.preventDefault();
    return;
  }
  const draggedEntries = props.selectedPaths.has(entry.path)
    ? props.items.filter((i) => props.selectedPaths.has(i.path))
    : [entry];
  if (draggedEntries.some((i) => i.localOnly)) {
    e.preventDefault();
    return;
  }
  const paths = draggedEntries.map((i) => i.path);
  e.dataTransfer.setData('application/x-yunxia-paths', JSON.stringify(paths));
  e.dataTransfer.effectAllowed = 'move';
}

function onFolderDragOver(e: DragEvent, entry: Entry) {
  if (marquee.active || !canDrag.value || !entry.folder || entry.localOnly) return;
  if (!e.dataTransfer?.types.includes('application/x-yunxia-paths')) return;
  e.preventDefault();
  e.dataTransfer.dropEffect = 'move';
  dragOverFolderPath.value = entry.path;
}

function onFolderDragLeave(entry: Entry) {
  if (dragOverFolderPath.value === entry.path) {
    dragOverFolderPath.value = null;
  }
}

function onFolderDrop(e: DragEvent, entry: Entry) {
  dragOverFolderPath.value = null;
  if (marquee.active || !canDrag.value || !entry.folder || entry.localOnly) return;
  const raw = e.dataTransfer?.getData('application/x-yunxia-paths');
  if (!raw) return;
  e.preventDefault();
  e.stopPropagation();
  try {
    const paths = JSON.parse(raw) as string[];
    if (Array.isArray(paths) && paths.length > 0) {
      emit('dropMove', paths, entry.path);
    }
  } catch {
    // Ignore malformed payload
  }
}

interface SyncStatusDisplay {
  text: string;
  tone: string;
  icon?: UiIconName;
  spinning?: boolean;
}

function getSyncStatusDisplay(entry: Entry): SyncStatusDisplay | null {
  const text = (entry.syncStatus || '').trim();
  if (!text) return null;
  if (text.includes('失败') || text.includes('错误') || text.includes('冲突')) {
    return { text, tone: 'sync-tone-danger', icon: 'alert' };
  }
  if (
    text.includes('同步中') ||
    text.includes('上传中') ||
    text.includes('下载中') ||
    text.includes('正在')
  ) {
    return { text, tone: 'sync-tone-active', spinning: true };
  }
  if (text.includes('待上传')) {
    return { text, tone: 'sync-tone-upload', icon: 'upload' };
  }
  if (text.includes('待下载')) {
    return { text, tone: 'sync-tone-download', icon: 'download' };
  }
  if (text.includes('仅本机')) {
    return { text, tone: 'sync-tone-local', icon: 'desktop' };
  }
  if (text.includes('仅云端')) {
    return { text, tone: 'sync-tone-cloud', icon: 'cloud' };
  }
  return { text, tone: 'sync-tone-neutral', icon: 'sync' };
}

function getRawExtension(name: string): string {
  if (!getExtension(name)) return '';
  return name.slice(name.lastIndexOf('.') + 1);
}

function formatEntryType(entry: Entry): string {
  if (entry.folder) return '文件夹';
  const ext = getExtension(entry.name);
  const sysName = getFileTypeName(ext);
  if (sysName) return sysName;
  const rawExt = getRawExtension(entry.name);
  return rawExt ? `${rawExt} 文件` : '文件';
}

function formatEntryTypeTitle(entry: Entry): string {
  const label = formatEntryType(entry);
  if (entry.folder) return label;
  const rawExt = getRawExtension(entry.name);
  return rawExt ? `${label} (.${rawExt})` : label;
}

function projectDisplayName(root: string): string {
  const parts = root.split(/[\\/]+/).filter(Boolean);
  return parts.length > 0 ? parts[parts.length - 1] : root;
}

function effectiveProjectRootOf(entry: Entry): string {
  return entry.projectRoot || (isProject.value ? props.projectRoot || '' : '');
}

function entryLocationLabel(entry: Entry): string {
  const root = effectiveProjectRootOf(entry);
  if (root) {
    const projName = projectDisplayName(root);
    const rel = entry.projectPath ?? entry.path;
    const parent = parentOf(rel);
    return parent ? `项目 / ${projName} / ${parent.split('/').join(' / ')}` : `项目 / ${projName}`;
  }
  const parent = parentOf(entry.path);
  return parent ? `全部文件 / ${parent.split('/').join(' / ')}` : '全部文件';
}

function entryLocationTitle(entry: Entry): string {
  const label = entryLocationLabel(entry);
  const root = effectiveProjectRootOf(entry);
  if (root) {
    const cleanRoot = root.replace(/[\\/]+$/, '');
    const rel = entry.projectPath ?? entry.path;
    const parent = parentOf(rel);
    const localParent = parent ? `${cleanRoot}\\${parent.replace(/\//g, '\\')}` : cleanRoot;
    return `${label} (${localParent})`;
  }
  return label;
}

function entryFullPathTitle(entry: Entry): string {
  const root = effectiveProjectRootOf(entry);
  if (root) {
    const cleanRoot = root.replace(/[\\/]+$/, '');
    const rel = entry.projectPath ?? entry.path;
    return rel ? `${cleanRoot}\\${rel.replace(/\//g, '\\')}` : cleanRoot;
  }
  return entry.path;
}

function tileSubtitle(entry: Entry): string {
  if (isTrash.value) {
    const dir = parentOf(entry.path);
    const loc = dir ? `原路径: /${dir}` : '原路径: 根目录';
    return entry.folder ? loc : `${formatBytes(entry.size)} · ${loc}`;
  }
  if (isSearching.value) {
    return entryLocationLabel(entry);
  }
  if (entry.folder) {
    return '文件夹';
  }
  return `${formatBytes(entry.size)} · ${formatEntryType(entry)}`;
}

function findEntryElement(path: string): HTMLElement | null {
  const container = scrollRef.value;
  if (!container) return null;
  for (const el of container.querySelectorAll<HTMLElement>('[data-entry-path]')) {
    if (el.dataset.entryPath === path) return el;
  }
  return null;
}

function getScrollTop(): number {
  return scrollRef.value?.scrollTop ?? 0;
}

function setScrollTop(top: number) {
  if (scrollRef.value) {
    scrollRef.value.scrollTop = Math.max(0, top);
  }
}

function getScrollHeight(): number {
  return scrollRef.value?.scrollHeight ?? 0;
}

function getAnchorOffsetTop(path: string): number | undefined {
  const container = scrollRef.value;
  const el = findEntryElement(path);
  if (!container || !el) return undefined;
  return el.getBoundingClientRect().top - container.getBoundingClientRect().top;
}

function scrollToPath(
  path: string,
  opts?: { offsetTop?: number; block?: ScrollLogicalPosition }
): boolean {
  const container = scrollRef.value;
  const el = findEntryElement(path);
  if (!container || !el) return false;
  if (opts?.offsetTop !== undefined) {
    const delta = el.getBoundingClientRect().top - container.getBoundingClientRect().top - opts.offsetTop;
    container.scrollTop = Math.max(0, container.scrollTop + delta);
  } else {
    el.scrollIntoView({ block: opts?.block ?? 'center' });
  }
  return true;
}

defineExpose({
  getScrollTop,
  setScrollTop,
  getScrollHeight,
  getAnchorOffsetTop,
  scrollToPath
});

const emptyDescription = computed(() => {
  if (props.searchQuery) return `未找到与「${props.searchQuery}」匹配的文件或文件夹`;
  if (props.section === 'project') return '当前目录为空';
  if (props.section === 'trash') return '回收站为空';
  if (props.section === 'recent') return '暂无最近使用的文件，预览或下载文件后会出现在此处';
  if (props.section === 'tag') return '该标签下暂无文件或文件夹';
  return '当前目录为空，可点击上方「新建」或「上传」添加内容';
});
</script>

<template>
  <section
    ref="scrollRef"
    class="browser-canvas"
    :class="{ 'is-marquee': marquee.active }"
    tabindex="0"
    @pointerdown="onCanvasPointerDown"
    @scroll="onCanvasScroll"
    @click="onCanvasClick"
    @contextmenu="onCanvasContextMenu"
  >
    <!-- Unconnected Onboarding Banner (non-blocking: user can still switch views/empty dirs) -->
    <div v-if="!connected && !isProject && !isSearching && items.length === 0 && !loading" class="onboarding-wrap" @click.stop>
      <div class="onboarding-card">
        <div class="onboarding-icon">
          <UiIcon name="cloud" :size="28" />
        </div>
        <h2 class="onboarding-title">连接阿里云 OSS 开始使用云匣</h2>
        <p class="onboarding-desc">
          尚未配置云端仓库。云匣使用您的私有标准存储 Bucket（需启用版本控制），仅读写专属
          <code>files/</code> 与 <code>.yunxia/</code> 前缀，AccessKey Secret 不会保存在前端。
        </p>
        <div class="onboarding-actions">
          <button type="button" class="btn btn-primary" @click="emit('openSettings')">
            <UiIcon name="settings" :size="15" />
            <span>前往配置 OSS 连接</span>
          </button>
        </div>
        <p class="onboarding-foot">
          您仍可切换左侧「最近使用」「本机同步」「回收站」查看当前空目录状态。
        </p>
      </div>
    </div>

    <!-- Compact inline notice if unconnected but somehow viewing cached items -->
    <div v-else-if="!connected && !isProject && !isSearching && items.length > 0" class="inline-banner" @click.stop>
      <UiIcon name="cloudOff" :size="15" />
      <span>当前未连接 OSS 仓库，仅显示本地可用目录。</span>
      <button type="button" class="inline-banner-link" @click="emit('openSettings')">
        配置连接
      </button>
    </div>

    <!-- Search active indicator -->
    <div v-if="isSearching" class="search-hint-bar" @click.stop>
      <UiIcon name="search" :size="14" />
      <span v-if="isProject">正在显示当前项目目录中「{{ searchQuery }}」的递归搜索结果（共 {{ total }} 项）</span>
      <span v-else-if="section === 'all' && !currentPath">
        {{
          connected
            ? `正在显示「${searchQuery}」的全局搜索结果（含本机项目，共 ${total} 项）`
            : `未连接 OSS，正在显示本机项目中「${searchQuery}」的搜索结果（共 ${total} 项）`
        }}
      </span>
      <span v-else>正在显示「{{ searchQuery }}」的递归搜索结果（共 {{ total }} 项）</span>
    </div>

    <!-- Initial Loading Skeleton / Spinner -->
    <div v-if="loading && items.length === 0" class="center-state">
      <span class="spinner" />
      <span>正在加载...</span>
    </div>

    <!-- Empty Directory State (when connected, browsing local project, or searching) -->
    <div v-else-if="(connected || isProject || isSearching) && items.length === 0" class="center-state">
      <UiIcon :name="isTrash ? 'trash' : 'folder'" :size="36" class="empty-icon" />
      <p class="empty-text">{{ emptyDescription }}</p>
    </div>

    <!-- View Mode: Details List (matching 云匣-Windows-详细信息.png) -->
    <div v-else-if="viewMode === 'list' && items.length > 0" class="list-view">
      <div class="list-header" @click.stop>
        <button
          type="button"
          class="col-head col-name"
          @click="emit('toggleSort', 'name')"
        >
          <span>名称</span>
          <UiIcon
            v-if="sortField === 'name'"
            :name="sortDesc ? 'arrowDown' : 'arrowUp'"
            :size="13"
            class="sort-arrow"
          />
        </button>

        <div class="col-head col-tags">
          <span>{{ isTrash ? '原路径' : isSearching ? '所在位置' : '标签' }}</span>
        </div>

        <button
          type="button"
          class="col-head col-type"
          title="按扩展名排序"
          @click="emit('toggleSort', 'type')"
        >
          <span>类型</span>
          <UiIcon
            v-if="sortField === 'type'"
            :name="sortDesc ? 'arrowDown' : 'arrowUp'"
            :size="13"
            class="sort-arrow"
          />
        </button>

        <button
          type="button"
          class="col-head col-modified"
          @click="emit('toggleSort', 'modified')"
        >
          <span>修改日期</span>
          <UiIcon
            v-if="sortField === 'modified'"
            :name="sortDesc ? 'arrowDown' : 'arrowUp'"
            :size="13"
            class="sort-arrow"
          />
        </button>

        <button
          type="button"
          class="col-head col-size"
          @click="emit('toggleSort', 'size')"
        >
          <span>大小</span>
          <UiIcon
            v-if="sortField === 'size'"
            :name="sortDesc ? 'arrowDown' : 'arrowUp'"
            :size="13"
            class="sort-arrow"
          />
        </button>
      </div>

      <div v-if="hasPrev" class="load-prev-area">
        <button
          type="button"
          class="btn btn-secondary btn-sm"
          :disabled="loadingPrev"
          @click.stop="emit('loadPrev')"
        >
          <span v-if="loadingPrev" class="spinner" />
          <span>
            {{ loadingPrev ? '正在加载前面的项目...' : `加载前面的项目 (前面还有 ${startOffsetVal} 项)` }}
          </span>
        </button>
      </div>

      <div class="list-body">
        <div
          v-for="entry in items"
          :key="entry.path"
          class="list-row"
          :class="{
            selected: selectedPaths.has(entry.path),
            'drop-target': dragOverFolderPath === entry.path
          }"
          :data-entry-path="entry.path"
          :draggable="canDrag && !entry.localOnly"
          @click="onItemClick($event, entry)"
          @dblclick="onItemDblClick($event, entry)"
          @contextmenu="onItemContextMenu($event, entry)"
          @dragstart="onDragStart($event, entry)"
          @dragover="onFolderDragOver($event, entry)"
          @dragleave="onFolderDragLeave(entry)"
          @drop="onFolderDrop($event, entry)"
        >
          <div class="cell-name">
            <EntryIcon
              :name="entry.name"
              :folder="entry.folder"
              :color="entry.color"
              :icon="entry.icon"
              :size="22"
            />
            <span class="entry-name-text" :title="entryFullPathTitle(entry)">{{ entry.name }}</span>
            <span
              v-if="!isTrash && entry.gitBranch?.trim()"
              class="git-branch-pill"
              :title="`Git 分支：${entry.gitBranch.trim()}`"
            >
              <UiIcon name="gitBranch" :size="11" />
              <span class="git-branch-text">{{ entry.gitBranch.trim() }}</span>
            </span>
            <span
              v-if="!isTrash && getSyncStatusDisplay(entry)"
              class="sync-pill"
              :class="getSyncStatusDisplay(entry)!.tone"
              :title="getSyncStatusDisplay(entry)!.text"
            >
              <span v-if="getSyncStatusDisplay(entry)!.spinning" class="mini-spinner" />
              <UiIcon
                v-else-if="getSyncStatusDisplay(entry)!.icon"
                :name="getSyncStatusDisplay(entry)!.icon!"
                :size="11"
              />
              <span class="sync-pill-text">{{ getSyncStatusDisplay(entry)!.text }}</span>
            </span>
          </div>

          <div class="cell-tags">
            <template v-if="isTrash">
              <span class="trash-origin" :title="entry.path">
                /{{ parentOf(entry.path) }}
              </span>
            </template>
            <template v-else-if="isSearching">
              <span class="search-location" :title="entryLocationTitle(entry)">
                {{ entryLocationLabel(entry) }}
              </span>
            </template>
            <template v-else>
              <span
                v-for="tag in resolveTags(entry.tags).slice(0, 2)"
                :key="tag.id"
                class="list-tag-chip"
                :title="tag.name"
              >
                <span class="tag-dot" :style="{ backgroundColor: tag.color }" />
                <span class="list-tag-name">{{ tag.name }}</span>
              </span>
              <span
                v-if="resolveTags(entry.tags).length > 2"
                class="list-tag-more"
                :title="resolveTags(entry.tags).map((t: Tag) => t.name).join('、')"
              >
                +{{ resolveTags(entry.tags).length - 2 }}
              </span>
            </template>
          </div>

          <div class="cell-type" :title="formatEntryTypeTitle(entry)">
            {{ formatEntryType(entry) }}
          </div>

          <div class="cell-modified">
            {{ formatDateTime(entry.modified) }}
          </div>

          <div class="cell-size">
            <template v-if="isTrash">
              <button
                type="button"
                class="row-restore-btn"
                @click.stop="emit('undeleteEntry', entry)"
              >
                恢复
              </button>
            </template>
            <template v-else>
              {{ entry.folder ? '' : formatBytes(entry.size) }}
            </template>
          </div>
        </div>
      </div>
    </div>

    <!-- View Mode: Horizontal Tiles (matching 云匣-Windows-横向平铺.png) -->
    <div v-else-if="viewMode === 'tiles' && items.length > 0" class="tiles-wrap">
      <div v-if="hasPrev" class="load-prev-area">
        <button
          type="button"
          class="btn btn-secondary btn-sm"
          :disabled="loadingPrev"
          @click.stop="emit('loadPrev')"
        >
          <span v-if="loadingPrev" class="spinner" />
          <span>
            {{ loadingPrev ? '正在加载前面的项目...' : `加载前面的项目 (前面还有 ${startOffsetVal} 项)` }}
          </span>
        </button>
      </div>

      <div class="tiles-grid">
        <div
          v-for="entry in items"
          :key="entry.path"
          class="tile-card"
          :class="{
            selected: selectedPaths.has(entry.path),
            'drop-target': dragOverFolderPath === entry.path
          }"
          :data-entry-path="entry.path"
          :draggable="canDrag && !entry.localOnly"
          :title="entryFullPathTitle(entry)"
          @click="onItemClick($event, entry)"
          @dblclick="onItemDblClick($event, entry)"
          @contextmenu="onItemContextMenu($event, entry)"
          @dragstart="onDragStart($event, entry)"
          @dragover="onFolderDragOver($event, entry)"
          @dragleave="onFolderDragLeave(entry)"
          @drop="onFolderDrop($event, entry)"
        >
        <EntryIcon
          :name="entry.name"
          :folder="entry.folder"
          :color="entry.color"
          :icon="entry.icon"
          :size="36"
        />

        <div class="tile-meta">
          <div class="tile-title-row">
            <span class="tile-name">{{ entry.name }}</span>
            <span
              v-if="!isTrash && entry.gitBranch?.trim()"
              class="git-branch-pill tile-git-pill"
              :title="`Git 分支：${entry.gitBranch.trim()}`"
            >
              <UiIcon name="gitBranch" :size="10" />
              <span class="git-branch-text">{{ entry.gitBranch.trim() }}</span>
            </span>
            <span
              v-if="!isTrash && getSyncStatusDisplay(entry)"
              class="sync-pill tile-sync-pill"
              :class="getSyncStatusDisplay(entry)!.tone"
              :title="getSyncStatusDisplay(entry)!.text"
            >
              <span v-if="getSyncStatusDisplay(entry)!.spinning" class="mini-spinner" />
              <UiIcon
                v-else-if="getSyncStatusDisplay(entry)!.icon"
                :name="getSyncStatusDisplay(entry)!.icon!"
                :size="10"
              />
              <span class="sync-pill-text">{{ getSyncStatusDisplay(entry)!.text }}</span>
            </span>
            <span v-if="!isTrash && resolveTags(entry.tags).length > 0" class="tile-dots">
              <span
                v-for="tag in resolveTags(entry.tags).slice(0, 3)"
                :key="tag.id"
                class="tag-dot"
                :style="{ backgroundColor: tag.color }"
                :title="tag.name"
              />
            </span>
          </div>
          <div class="tile-sub" :title="isSearching ? entryLocationTitle(entry) : undefined">{{ tileSubtitle(entry) }}</div>
        </div>

        <button
          v-if="isTrash"
          type="button"
          class="tile-restore-btn"
          title="恢复项目"
          @click.stop="emit('undeleteEntry', entry)"
        >
          恢复
        </button>
        </div>
      </div>
    </div>

    <!-- Pagination / Load More Footer -->
    <div v-if="items.length > 0" ref="sentinelRef" class="load-more-area">
      <button
        v-if="hasMore"
        type="button"
        class="btn btn-secondary btn-sm"
        :disabled="loadingMore"
        @click.stop="emit('loadMore')"
      >
        <span v-if="loadingMore" class="spinner" />
        <span>
          {{
            loadingMore
              ? '正在加载更多...'
              : startOffsetVal > 0
                ? `加载更多 (已显示 ${startOffsetVal + 1}–${startOffsetVal + items.length} / ${total})`
                : `加载更多 (已显示 ${items.length} / ${total})`
          }}
        </span>
      </button>
    </div>
    <!-- Marquee Selection Box -->
    <div v-if="marquee.active" class="marquee-box" :style="marqueeStyle" aria-hidden="true" />
  </section>
</template>

<style scoped>
.browser-canvas {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  overflow-x: hidden;
  background: var(--bg-app);
  outline: none;
  position: relative;
}

.browser-canvas.is-marquee {
  cursor: default;
  user-select: none;
}

.marquee-box {
  position: absolute;
  z-index: 9;
  pointer-events: none;
  background: rgba(0, 120, 212, 0.14);
  border: 1px solid rgba(0, 103, 192, 0.65);
  border-radius: 2px;
}

/* Onboarding empty card */
.onboarding-wrap {
  min-height: 100%;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 24px;
}

.onboarding-card {
  max-width: 460px;
  width: 100%;
  padding: 28px 28px 24px;
  border-radius: var(--radius-xl);
  border: 1px solid var(--border);
  background: var(--bg-chrome);
  text-align: center;
}

.onboarding-icon {
  width: 56px;
  height: 56px;
  margin: 0 auto 14px;
  border-radius: 14px;
  background: var(--accent-soft);
  color: var(--accent);
  display: flex;
  align-items: center;
  justify-content: center;
}

.onboarding-title {
  margin: 0 0 10px;
  font-size: 16px;
  font-weight: 600;
  color: var(--text-primary);
}

.onboarding-desc {
  margin: 0 0 18px;
  font-size: 13px;
  line-height: 1.6;
  color: var(--text-secondary);
}

.onboarding-desc code {
  font-family: var(--font-mono);
  font-size: 12px;
  padding: 1px 5px;
  border-radius: 4px;
  background: var(--bg-code);
  color: var(--text-primary);
}

.onboarding-actions {
  display: flex;
  justify-content: center;
  margin-bottom: 14px;
}

.onboarding-foot {
  margin: 0;
  font-size: 12px;
  color: var(--text-tertiary);
}

.inline-banner {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 8px 16px;
  background: var(--warning-bg);
  color: var(--warning);
  font-size: 12.5px;
  border-bottom: 1px solid var(--warning-border);
}

.inline-banner-link {
  color: var(--accent);
  font-weight: 600;
  margin-left: auto;
}

.inline-banner-link:hover {
  text-decoration: underline;
}

.search-hint-bar {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 7px 16px;
  background: var(--bg-subtle);
  color: var(--text-secondary);
  font-size: 12.5px;
  border-bottom: 1px solid var(--border);
}

.center-state {
  min-height: 280px;
  height: 100%;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  color: var(--text-secondary);
  padding: 24px;
}

.empty-icon {
  color: var(--text-tertiary);
}

.empty-text {
  margin: 0;
  font-size: 13.5px;
  color: var(--text-secondary);
  text-align: center;
}

/* List / Details View */
.list-view {
  --list-cols: minmax(180px, 1fr) 128px 136px 136px 84px;
  padding: 4px 12px 12px;
}

.list-header {
  position: sticky;
  top: 0;
  z-index: 10;
  display: grid;
  grid-template-columns: var(--list-cols);
  align-items: center;
  height: 34px;
  padding: 0 10px;
  background: var(--bg-app);
  border-bottom: 1px solid var(--border);
  font-size: 12.5px;
  color: var(--text-secondary);
}

.col-head {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 28px;
  padding: 0 6px;
  border-radius: var(--radius-sm);
  color: var(--text-secondary);
  text-align: left;
  position: relative;
}

.col-head:not(:first-child)::before {
  content: '';
  position: absolute;
  left: -4px;
  top: 6px;
  bottom: 6px;
  width: 1px;
  background: var(--border);
}

button.col-head:hover:not(:disabled) {
  background: var(--bg-subtle);
  color: var(--text-primary);
}

.col-size {
  justify-content: flex-end;
}

.sort-arrow {
  color: var(--text-primary);
}

.list-body {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding-top: 4px;
}

.list-row {
  display: grid;
  grid-template-columns: var(--list-cols);
  align-items: center;
  height: 32px;
  padding: 0 10px;
  border-radius: var(--radius-md);
  border: 1px solid transparent;
  cursor: default;
  transition: background-color 0.08s ease;
}

.list-row:hover {
  background: var(--bg-subtle);
}

.list-row.selected {
  background: var(--bg-selected);
  border-color: var(--border-selected);
}

.list-row.selected:hover {
  background: var(--bg-selected-hover);
}

.list-row.drop-target {
  background: var(--bg-selected);
  border-color: var(--accent);
  border-style: dashed;
}

.cell-name {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
  padding-right: 10px;
}

.entry-name-text {
  font-size: 13.5px;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  min-width: 0;
}

.sync-pill {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  height: 18px;
  padding: 0 5px;
  border-radius: 4px;
  font-size: 11px;
  font-weight: 500;
  line-height: 1;
  white-space: nowrap;
  flex-shrink: 0;
  max-width: 108px;
}

.git-branch-pill {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  height: 18px;
  padding: 0 6px;
  border-radius: 4px;
  background: var(--git-bg);
  border: 1px solid var(--git-border);
  color: var(--git-text);
  font-family: var(--font-mono);
  font-size: 11px;
  font-weight: 500;
  line-height: 1;
  white-space: nowrap;
  flex-shrink: 0;
  max-width: 132px;
}

.tile-git-pill {
  height: 17px;
  padding: 0 5px;
  font-size: 10.5px;
  max-width: 96px;
}

.git-branch-text {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.tile-sync-pill {
  height: 17px;
  padding: 0 4px;
  font-size: 10.5px;
  max-width: 88px;
}

.sync-pill-text {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.mini-spinner {
  width: 10px;
  height: 10px;
  border: 1.5px solid rgba(0, 103, 192, 0.25);
  border-top-color: currentColor;
  border-radius: 50%;
  animation: spin 0.7s linear infinite;
  flex-shrink: 0;
}

.sync-tone-active {
  background: var(--accent-soft);
  color: var(--accent);
}

.sync-tone-upload {
  background: var(--accent-soft);
  color: var(--accent);
}

.sync-tone-download {
  background: var(--info-bg);
  color: var(--info);
}

.sync-tone-local {
  background: var(--warning-bg);
  color: var(--warning);
}

.sync-tone-cloud {
  background: var(--bg-subtle);
  color: var(--text-secondary);
}

.sync-tone-danger {
  background: var(--danger-bg);
  color: var(--danger);
}

.sync-tone-neutral {
  background: var(--bg-subtle);
  color: var(--text-secondary);
}

.cell-tags {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  padding: 0 6px;
  overflow: hidden;
}

.list-tag-chip {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
  font-size: 12.5px;
  color: var(--text-primary);
}

.list-tag-name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.list-tag-more {
  font-size: 11.5px;
  color: var(--text-secondary);
  flex-shrink: 0;
}

.trash-origin,
.search-location {
  font-size: 12px;
  color: var(--text-secondary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  min-width: 0;
}

.load-prev-area {
  display: flex;
  justify-content: center;
  padding: 10px 16px 6px;
}

.cell-type {
  padding: 0 6px;
  font-size: 12.5px;
  color: var(--text-secondary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  min-width: 0;
}

.cell-modified {
  padding: 0 6px;
  font-size: 12.5px;
  color: var(--text-secondary);
  white-space: nowrap;
  font-variant-numeric: tabular-nums;
}

.cell-size {
  padding: 0 6px;
  text-align: right;
  font-size: 12.5px;
  color: var(--text-secondary);
  white-space: nowrap;
  font-variant-numeric: tabular-nums;
}

.row-restore-btn,
.tile-restore-btn {
  padding: 3px 10px;
  border-radius: var(--radius-sm);
  font-size: 12px;
  font-weight: 500;
  color: var(--accent);
  background: var(--accent-soft);
}

.row-restore-btn:hover,
.tile-restore-btn:hover {
  background: var(--bg-selected-hover);
}

/* Horizontal Tiles View */
.tiles-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(224px, 1fr));
  gap: 10px 14px;
  padding: 14px 16px;
}

.tile-card {
  display: flex;
  align-items: center;
  gap: 12px;
  height: 66px;
  padding: 8px 12px;
  border-radius: var(--radius-lg);
  border: 1px solid transparent;
  cursor: default;
  transition: background-color 0.1s ease, border-color 0.1s ease;
  min-width: 0;
}

.tile-card:hover {
  background: var(--bg-subtle);
}

.tile-card.selected {
  background: var(--bg-selected);
  border-color: var(--border-selected);
}

.tile-card.selected:hover {
  background: var(--bg-selected-hover);
}

.tile-card.drop-target {
  background: var(--bg-selected);
  border-color: var(--accent);
  border-style: dashed;
}

.tile-meta {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.tile-title-row {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}

.tile-name {
  font-size: 13.5px;
  font-weight: 500;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.tile-dots {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  flex-shrink: 0;
}

.tile-sub {
  font-size: 12px;
  color: var(--text-secondary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.load-more-area {
  display: flex;
  justify-content: center;
  padding: 8px 16px 18px;
  min-height: 20px;
}

@media (max-width: 1040px) {
  .list-view {
    --list-cols: minmax(160px, 1fr) 96px 116px 128px 76px;
  }
}

@media (max-width: 780px) {
  .list-view {
    --list-cols: minmax(150px, 1fr) 104px 100px 76px;
  }

  .col-tags,
  .cell-tags {
    display: none;
  }
}
</style>
