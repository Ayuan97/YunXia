<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref } from 'vue';
import type { UnlistenFn } from '@tauri-apps/api/event';
import TopNavBar, { type PreviewBreadcrumbLocation } from './components/TopNavBar.vue';
import CommandBar from './components/CommandBar.vue';
import SidebarNav from './components/SidebarNav.vue';
import FileBrowser from './components/FileBrowser.vue';
import SyncView from './components/SyncView.vue';
import GitView from './components/GitView.vue';
import NotesView from './components/NotesView.vue';
import SettingsView from './components/SettingsView.vue';
import StatusBar from './components/StatusBar.vue';
import ContextMenu, { type ContextMenuItem } from './components/ContextMenu.vue';
import PreviewModal from './components/PreviewModal.vue';
import DecorateModal from './components/DecorateModal.vue';
import VersionsModal from './components/VersionsModal.vue';
import TagModal from './components/TagModal.vue';
import AddSyncModal, { type IncomingDropFolder } from './components/AddSyncModal.vue';
import Dialogs, { type ConfirmState, type PromptState } from './components/Dialogs.vue';
import UiIcon from './components/UiIcon.vue';
import { onBackendChanged, onBackendStatus, onFolderDrag, onFolderDrop, rpc } from './api/rpc';
import { notesApi } from './api/notes';
import type { NoteIntent, NoteLink } from './types/notes';
import {
  formatDateTime,
  formatError,
  formatTimeShort,
  isSameOrDescendant,
  normalizePath,
  parentOf,
  validateEntryName
} from './utils/format';
import { FOLDER_COLOR_PRESETS } from './types';
import type {
  ActiveSection,
  AppState,
  ClipboardState,
  ConnectParams,
  Entry,
  ErrorRecord,
  FolderDropPayload,
  GitRepo,
  ListScope,
  Mapping,
  NavLocation,
  SortField,
  SyncMode,
  Tag,
  ToastMessage,
  VersionItem,
  ViewMode
} from './types';

const PAGE_LIMIT = 200;
const MAX_LIST_LIMIT = 500;

function loadStoredViewMode(): ViewMode {
  try {
    const v = window.localStorage.getItem('yunxia:viewMode');
    return v === 'tiles' ? 'tiles' : 'list';
  } catch {
    return 'list';
  }
}

function loadStoredSidebar(): boolean {
  try {
    return window.localStorage.getItem('yunxia:sidebarCollapsed') === '1';
  } catch {
    return false;
  }
}

// Core backend state
const appState = reactive<AppState>({
  connected: false,
  config: {
    bucket: '',
    region: '',
    endpoint: '',
    keyId: ''
  },
  stores: [],
  tags: [],
  mappings: [],
  status: '',
  busy: false
});

const switchingStore = ref(false);

const liveStatus = ref('');

// Navigation & View state
const section = ref<ActiveSection>('all');
const currentPath = ref('');
const currentProjectRoot = ref('');
const activeTagId = ref('');
const searchQuery = ref('');
const sortField = ref<SortField>('name');
const sortDesc = ref(false);
const viewMode = ref<ViewMode>(loadStoredViewMode());
const sidebarCollapsed = ref<boolean>(loadStoredSidebar());
const mobileSidebarOpen = ref(false);

const history = ref<NavLocation[]>([{ section: 'all', path: '', tagId: '' }]);
const historyIndex = ref(0);

// File list state
const items = ref<Entry[]>([]);
const total = ref(0);
const listStartOffset = ref(0);
const loading = ref(false);
const loadingMore = ref(false);
const loadingPrev = ref(false);
const selectedPaths = ref<Set<string>>(new Set());
const clipboard = ref<ClipboardState | null>(null);
const topNavRef = ref<InstanceType<typeof TopNavBar> | null>(null);
const fileBrowserRef = ref<InstanceType<typeof FileBrowser> | null>(null);

// Overlays & modals
const previewEntry = ref<Entry | null>(null);
const decorateEntry = ref<Entry | null>(null);
const decorateSaving = ref(false);
const versionsEntry = ref<Entry | null>(null);
const tagModalVisible = ref(false);
const tagSaving = ref(false);
const addSyncOpen = ref(false);
const addSyncInitialLocal = ref('');
const addSyncInitialLocalName = ref('');
const addSyncInitialCloudPath = ref('');
const addSyncDropUpdate = ref<IncomingDropFolder | null>(null);
const pendingFolderDrop = ref<{
  dropId: number;
  nextIndex: number;
  total: number;
  cloudBase: string;
} | null>(null);
const externalFolderDragging = ref(false);
const confirmState = ref<ConfirmState | null>(null);
const promptState = ref<PromptState | null>(null);
const gitViewRef = ref<InstanceType<typeof GitView> | null>(null);
const gitModalOpen = ref(false);
const notesViewRef = ref<InstanceType<typeof NotesView> | null>(null);
const notesFocusMode = ref(false);
const notesModalOpen = ref(false);
const noteIntent = ref<NoteIntent | null>(null);
let noteIntentSeq = 0;
const gitMeta = reactive({
  count: 0,
  total: 0,
  accountCount: 0,
  loading: false
});

// Context menu
const ctxMenu = reactive<{
  visible: boolean;
  x: number;
  y: number;
  items: ContextMenuItem[];
  targetEntry: Entry | null;
}>({
  visible: false,
  x: 0,
  y: 0,
  items: [],
  targetEntry: null
});

// Error log & Toast notifications
const errors = ref<ErrorRecord[]>([]);
const toasts = ref<ToastMessage[]>([]);
let errorIdSeq = 1;
let toastIdSeq = 1;
let dropUpdateSeq = 0;
let listRequestSeq = 0;
let changedDebounceTimer: number | undefined;
let isUnmounted = false;
let unlistenChanged: UnlistenFn | null = null;
let unlistenStatus: UnlistenFn | null = null;
let unlistenFolderDrag: UnlistenFn | null = null;
let unlistenFolderDrop: UnlistenFn | null = null;

// Computed helpers
const tagsMap = computed(() => {
  const m = new Map<string, Tag>();
  for (const t of appState.tags) {
    m.set(t.id, t);
  }
  return m;
});

const activeTag = computed(() =>
  activeTagId.value ? tagsMap.value.get(activeTagId.value) || null : null
);

const selectedEntries = computed(() =>
  items.value.filter((item) => selectedPaths.value.has(item.path))
);

const canBack = computed(() => historyIndex.value > 0);
const canForward = computed(() => historyIndex.value < history.value.length - 1);
const canUp = computed(
  () => (section.value === 'all' && currentPath.value !== '') || section.value === 'project'
);

function projectDisplayName(root: string): string {
  const parts = root.split(/[\\/]+/).filter(Boolean);
  return parts.length > 0 ? parts[parts.length - 1] : root;
}

const projectName = computed(() => projectDisplayName(currentProjectRoot.value));

const isSearchActive = computed(
  () =>
    searchQuery.value.trim().length > 0 &&
    (section.value === 'all' ||
      section.value === 'recent' ||
      section.value === 'tag' ||
      section.value === 'project')
);

const previewBreadcrumbLocation = computed<PreviewBreadcrumbLocation | null>(() => {
  if (!isSearchActive.value || selectedEntries.value.length !== 1) return null;
  const entry = selectedEntries.value[0];
  if (entry.projectRoot || section.value === 'project') {
    const root = entry.projectRoot || currentProjectRoot.value;
    const rel = entry.projectPath ?? entry.path;
    return {
      kind: 'project',
      projectRoot: root,
      projectName: projectDisplayName(root),
      path: parentOf(rel)
    };
  }
  return {
    kind: 'all',
    path: parentOf(entry.path)
  };
});

const displayStatusText = computed(() => liveStatus.value || appState.status || '');
const lastError = computed(() => (errors.value.length > 0 ? errors.value[0] : null));

const previewableFiles = computed(() =>
  section.value === 'project'
    ? items.value.filter((i) => !i.folder)
    : items.value.filter((i) => !i.folder && (!i.localOnly || Boolean(i.projectRoot)))
);
const previewIndex = computed(() => {
  if (!previewEntry.value) return -1;
  return previewableFiles.value.findIndex((f) => f.path === previewEntry.value?.path);
});
const hasPrevPreview = computed(() => previewIndex.value > 0);
const hasNextPreview = computed(
  () => previewIndex.value >= 0 && previewIndex.value < previewableFiles.value.length - 1
);

const hasOtherModal = computed(
  () =>
    !!previewEntry.value ||
    !!decorateEntry.value ||
    !!versionsEntry.value ||
    tagModalVisible.value ||
    !!confirmState.value ||
    !!promptState.value ||
    gitModalOpen.value ||
    notesModalOpen.value
);

const hasOpenModal = computed(() => hasOtherModal.value || addSyncOpen.value);

function isFileListSection(s: ActiveSection): s is ListScope | 'trash' | 'project' {
  return s !== 'sync' && s !== 'settings' && s !== 'git' && s !== 'notes';
}

function notify(text: string, kind: ToastMessage['kind'] = 'info') {
  const id = toastIdSeq++;
  toasts.value.push({ id, kind, text });
  window.setTimeout(() => {
    toasts.value = toasts.value.filter((t) => t.id !== id);
  }, 3200);
}

function recordError(actionLabel: string, err: unknown, retry?: () => Promise<void>) {
  const message = formatError(err);
  errors.value.unshift({
    id: errorIdSeq++,
    time: formatTimeShort(),
    actionLabel,
    message,
    retry
  });
  if (errors.value.length > 30) {
    errors.value = errors.value.slice(0, 30);
  }
  notify(`${actionLabel}失败：${message}`, 'error');
}

function clearErrors() {
  errors.value = [];
}

// RPC state & list loaders
async function refreshState(): Promise<void> {
  try {
    const s = await rpc.state();
    appState.connected = Boolean(s.connected);
    appState.config = {
      bucket: s.config?.bucket || '',
      region: s.config?.region || '',
      endpoint: s.config?.endpoint || '',
      keyId: s.config?.keyId || ''
    };
    appState.stores = Array.isArray(s.stores) ? s.stores : [];
    appState.tags = Array.isArray(s.tags) ? s.tags : [];
    appState.mappings = Array.isArray(s.mappings) ? s.mappings : [];
    appState.status = s.status || '';
    appState.busy = Boolean(s.busy);
    if (!appState.busy || appState.status) {
      liveStatus.value = appState.status;
    }

    if (section.value === 'tag' && activeTagId.value && !tagsMap.value.has(activeTagId.value)) {
      void navigateTo({ section: 'all', path: '', tagId: '' }, false);
    } else if (section.value === 'notes' && activeTagId.value && !tagsMap.value.has(activeTagId.value)) {
      activeTagId.value = '';
    }
  } catch (err) {
    recordError('获取状态', err, refreshState);
  }
}

async function fetchListPage(
  targetSection: ListScope | 'trash' | 'project',
  targetPath: string,
  targetProjectRoot: string,
  targetQuery: string,
  targetTagId: string,
  targetSort: SortField,
  targetDesc: boolean,
  offset: number,
  limit: number,
  reveal?: string
) {
  const safeLimit = Math.min(MAX_LIST_LIMIT, Math.max(1, limit));
  if (targetSection === 'project') {
    return rpc.git.projectList(
      targetProjectRoot,
      targetPath,
      targetQuery,
      targetSort,
      targetDesc,
      offset,
      safeLimit,
      reveal
    );
  }
  return targetSection === 'trash'
    ? rpc.trash(offset, safeLimit, targetSort, targetDesc)
    : rpc.list({
        path: targetSection === 'all' ? targetPath : '',
        scope: targetSection,
        query: targetQuery,
        tagId: targetSection === 'tag' ? targetTagId : '',
        sort: targetSort,
        desc: targetDesc,
        offset,
        limit: safeLimit,
        reveal
      });
}

async function loadList(
  options: {
    append?: boolean;
    prepend?: boolean;
    silent?: boolean;
    reveal?: string;
    selectAfterReveal?: string;
    restoreSelected?: string[];
    restoreScrollTop?: number;
    restoreAnchorOffsetTop?: number;
  } = {}
): Promise<void> {
  const {
    append = false,
    prepend = false,
    silent = false,
    reveal,
    selectAfterReveal,
    restoreSelected,
    restoreScrollTop,
    restoreAnchorOffsetTop
  } = options;
  const targetSection = section.value;
  if (!isFileListSection(targetSection)) {
    return;
  }

  if (prepend && (listStartOffset.value <= 0 || loadingPrev.value)) {
    return;
  }

  const targetPath = currentPath.value;
  const targetProjectRoot = currentProjectRoot.value;
  const targetQuery = searchQuery.value;
  const targetTagId = activeTagId.value;
  const targetSort = sortField.value;
  const targetDesc = sortDesc.value;
  const reqId = ++listRequestSeq;

  if (append) {
    loadingMore.value = true;
  } else if (prepend) {
    loadingPrev.value = true;
  } else if (!silent) {
    loading.value = true;
  }

  try {
    if (prepend) {
      const prevOffset = Math.max(0, listStartOffset.value - PAGE_LIMIT);
      const chunkLimit = listStartOffset.value - prevOffset;
      const beforeHeight = fileBrowserRef.value?.getScrollHeight() ?? 0;
      const beforeScrollTop = fileBrowserRef.value?.getScrollTop() ?? 0;
      const res = await fetchListPage(
        targetSection,
        targetPath,
        targetProjectRoot,
        targetQuery,
        targetTagId,
        targetSort,
        targetDesc,
        prevOffset,
        chunkLimit
      );
      if (reqId !== listRequestSeq) return;

      const incoming = Array.isArray(res.items) ? res.items : [];
      const incomingSeen = new Set(incoming.map((i) => i.path));
      const merged = [...incoming];
      for (const entry of items.value) {
        if (!incomingSeen.has(entry.path)) {
          merged.push(entry);
        }
      }
      listStartOffset.value = typeof res.offset === 'number' ? res.offset : prevOffset;
      items.value = merged;
      total.value = typeof res.total === 'number' ? res.total : listStartOffset.value + merged.length;
      await nextTick();
      const afterHeight = fileBrowserRef.value?.getScrollHeight() ?? 0;
      const delta = afterHeight - beforeHeight;
      if (delta > 0 && fileBrowserRef.value) {
        fileBrowserRef.value.setScrollTop(beforeScrollTop + delta);
      }
    } else if (silent && !append) {
      // Preserve start offset and loaded pages during background progress refresh without exceeding 500/call
      const startOffset = listStartOffset.value;
      const targetCount = Math.max(PAGE_LIMIT, items.value.length);
      const merged: Entry[] = [];
      const seen = new Set<string>();
      let fetchedCount = 0;
      let latestTotal = 0;

      while (fetchedCount < targetCount) {
        const chunkLimit = Math.min(MAX_LIST_LIMIT, targetCount - fetchedCount);
        const res = await fetchListPage(
          targetSection,
          targetPath,
          targetProjectRoot,
          targetQuery,
          targetTagId,
          targetSort,
          targetDesc,
          startOffset + fetchedCount,
          chunkLimit
        );
        if (reqId !== listRequestSeq) return;

        latestTotal = typeof res.total === 'number' ? res.total : startOffset + merged.length;
        const batch = Array.isArray(res.items) ? res.items : [];
        for (const entry of batch) {
          if (!seen.has(entry.path)) {
            seen.add(entry.path);
            merged.push(entry);
          }
        }
        fetchedCount += batch.length;
        if (batch.length < chunkLimit || startOffset + fetchedCount >= latestTotal) {
          break;
        }
      }

      items.value = merged;
      if (selectedPaths.value.size > 0) {
        const valid = new Set(merged.map((i) => i.path));
        const nextSel = new Set<string>();
        for (const p of selectedPaths.value) {
          if (valid.has(p)) nextSel.add(p);
        }
        selectedPaths.value = nextSel;
      }
      total.value = latestTotal;
    } else {
      const offset = append ? listStartOffset.value + items.value.length : 0;
      const res = await fetchListPage(
        targetSection,
        targetPath,
        targetProjectRoot,
        targetQuery,
        targetTagId,
        targetSort,
        targetDesc,
        offset,
        PAGE_LIMIT,
        append ? undefined : reveal
      );
      if (reqId !== listRequestSeq) return;

      const incoming = Array.isArray(res.items) ? res.items : [];
      if (append) {
        const seen = new Set(items.value.map((i) => i.path));
        const merged = [...items.value];
        for (const entry of incoming) {
          if (!seen.has(entry.path)) {
            seen.add(entry.path);
            merged.push(entry);
          }
        }
        items.value = merged;
      } else {
        listStartOffset.value = typeof res.offset === 'number' ? res.offset : 0;
        items.value = incoming;

        const valid = new Set(incoming.map((i) => i.path));
        if (selectAfterReveal) {
          if (valid.has(selectAfterReveal)) {
            selectedPaths.value = new Set([selectAfterReveal]);
            await nextTick();
            fileBrowserRef.value?.scrollToPath(selectAfterReveal, { block: 'center' });
          } else {
            selectedPaths.value = new Set();
            notify('原目标已移动或删除，未能定位', 'info');
          }
        } else if (restoreSelected && restoreSelected.length > 0) {
          const validSel = restoreSelected.filter((p) => valid.has(p));
          selectedPaths.value = new Set(validSel);
          await nextTick();
          if (validSel.length > 0) {
            fileBrowserRef.value?.scrollToPath(validSel[0], {
              offsetTop: restoreAnchorOffsetTop,
              block: 'center'
            });
          } else {
            if (restoreScrollTop !== undefined) {
              fileBrowserRef.value?.setScrollTop(restoreScrollTop);
            }
            notify('原选中项已不存在', 'info');
          }
        } else {
          if (selectedPaths.value.size > 0) {
            const nextSel = new Set<string>();
            for (const p of selectedPaths.value) {
              if (valid.has(p)) nextSel.add(p);
            }
            selectedPaths.value = nextSel;
          }
          if (restoreScrollTop !== undefined) {
            await nextTick();
            fileBrowserRef.value?.setScrollTop(restoreScrollTop);
          }
        }
      }
      total.value =
        typeof res.total === 'number' ? res.total : listStartOffset.value + items.value.length;
    }
  } catch (err) {
    if (reqId !== listRequestSeq) return;
    if (targetSection === 'project') {
      if (!append && !prepend) {
        items.value = [];
        total.value = 0;
        listStartOffset.value = 0;
        selectedPaths.value = new Set();
      }
      recordError('加载项目目录', err, () => loadList({ append: false, silent: false }));
    } else if (!appState.connected && !targetQuery) {
      // Unconnected first-launch: keep empty directory view cleanly without error spam
      items.value = [];
      total.value = 0;
      listStartOffset.value = 0;
    } else {
      recordError('加载列表', err, () => loadList({ append: false, silent: false }));
    }
  } finally {
    if (reqId === listRequestSeq) {
      loading.value = false;
      loadingMore.value = false;
      loadingPrev.value = false;
    }
  }
}

// Navigation
async function flushNotesIfLeaving(targetSection: ActiveSection): Promise<boolean> {
  if (section.value === 'notes' && targetSection !== 'notes') {
    const ok = await notesViewRef.value?.flush();
    if (ok === false) return false;
  }
  return true;
}

function snapshotCurrentLocation() {
  const current = history.value[historyIndex.value];
  if (!current || !isFileListSection(section.value)) return;
  const sel = Array.from(selectedPaths.value);
  current.query = searchQuery.value;
  current.selectedPaths = sel;
  current.scrollTop = fileBrowserRef.value?.getScrollTop() ?? 0;
  current.anchorOffsetTop =
    sel.length > 0 ? fileBrowserRef.value?.getAnchorOffsetTop(sel[0]) : undefined;
}

function applyLocation(
  loc: NavLocation,
  options: { fromHistory?: boolean; revealKey?: string } = {}
) {
  const nextQuery = loc.query ?? '';
  const searchTransition =
    Boolean(searchQuery.value.trim()) || Boolean(nextQuery.trim());
  topNavRef.value?.cancelSearchDebounce(nextQuery);
  if (
    searchTransition ||
    section.value === 'project' ||
    loc.section === 'project' ||
    loc.section === 'notes'
  ) {
    ++listRequestSeq;
    loading.value = false;
    loadingMore.value = false;
    loadingPrev.value = false;
    items.value = [];
    total.value = 0;
    fileBrowserRef.value?.setScrollTop(0);
  }
  if (loc.section !== 'notes') {
    notesFocusMode.value = false;
    notesModalOpen.value = false;
    noteIntent.value = null;
  }
  listStartOffset.value = 0;
  section.value = loc.section;
  currentPath.value = normalizePath(loc.path);
  currentProjectRoot.value = loc.section === 'project' ? (loc.projectRoot ?? '') : '';
  activeTagId.value = loc.tagId;
  searchQuery.value = nextQuery;
  selectedPaths.value = new Set();
  previewEntry.value = null;
  mobileSidebarOpen.value = false;
  ctxMenu.visible = false;
  gitModalOpen.value = false;

  if (
    loc.section === 'git' ||
    loc.section === 'sync' ||
    loc.section === 'settings' ||
    loc.section === 'notes'
  ) {
    refreshState();
  } else if (options.revealKey) {
    loadList({
      append: false,
      silent: false,
      reveal: options.revealKey,
      selectAfterReveal: options.revealKey
    });
  } else if (options.fromHistory && loc.selectedPaths && loc.selectedPaths.length > 0) {
    loadList({
      append: false,
      silent: false,
      reveal: loc.selectedPaths[0],
      restoreSelected: loc.selectedPaths,
      restoreScrollTop: loc.scrollTop,
      restoreAnchorOffsetTop: loc.anchorOffsetTop
    });
  } else if (options.fromHistory && loc.scrollTop !== undefined) {
    loadList({ append: false, silent: false, restoreScrollTop: loc.scrollTop });
  } else {
    loadList({ append: false, silent: false });
  }
}

async function navigateTo(
  loc: NavLocation,
  pushHistory = true,
  options: { revealKey?: string } = {}
) {
  const normalized: NavLocation = {
    section: loc.section,
    path: loc.section === 'all' || loc.section === 'project' ? normalizePath(loc.path) : '',
    tagId: loc.section === 'tag' || loc.section === 'notes' ? loc.tagId : '',
    projectRoot: loc.section === 'project' ? (loc.projectRoot ?? '') : '',
    query: loc.query ?? ''
  };
  if (!(await flushNotesIfLeaving(normalized.section))) return;
  snapshotCurrentLocation();
  const current = history.value[historyIndex.value];
  const isSame =
    current &&
    current.section === normalized.section &&
    current.path === normalized.path &&
    current.tagId === normalized.tagId &&
    (current.projectRoot || '') === (normalized.projectRoot || '') &&
    (current.query || '') === (normalized.query || '');

  if (pushHistory && !isSame) {
    history.value = history.value.slice(0, historyIndex.value + 1);
    history.value.push(normalized);
    historyIndex.value = history.value.length - 1;
  }
  applyLocation(normalized, options);
}

async function goBack() {
  if (!canBack.value) return;
  const target = history.value[historyIndex.value - 1];
  if (!(await flushNotesIfLeaving(target.section))) return;
  snapshotCurrentLocation();
  historyIndex.value -= 1;
  applyLocation(history.value[historyIndex.value], { fromHistory: true });
}

async function goForward() {
  if (!canForward.value) return;
  const target = history.value[historyIndex.value + 1];
  if (!(await flushNotesIfLeaving(target.section))) return;
  snapshotCurrentLocation();
  historyIndex.value += 1;
  applyLocation(history.value[historyIndex.value], { fromHistory: true });
}

function goUp() {
  if (!canUp.value) return;
  if (section.value === 'notes') {
    return;
  }

  if (section.value === 'project') {
    if (currentPath.value !== '') {
      navigateTo({
        section: 'project',
        path: parentOf(currentPath.value),
        tagId: '',
        projectRoot: currentProjectRoot.value
      });
    } else {
      navigateTo({ section: 'git', path: '', tagId: '' });
    }
    return;
  }
  navigateTo({ section: 'all', path: parentOf(currentPath.value), tagId: '' });
}

function handleRefresh() {
  if (section.value === 'notes') {
    void notesViewRef.value?.refresh();
    return;
  }

  if (section.value === 'project') {
    loadList({ append: false, silent: false });
    return;
  }
  refreshState();
  if (section.value === 'git') {
    gitViewRef.value?.refresh(false);
  } else if (isFileListSection(section.value)) {
    loadList({ append: false, silent: false });
  }
}

function selectSidebarSection(next: ActiveSection) {
  void navigateTo({ section: next, path: '', tagId: '' });
}

function selectSidebarTag(tagId: string) {
  if (section.value === 'notes') {
    activeTagId.value = activeTagId.value === tagId ? '' : tagId;
    mobileSidebarOpen.value = false;
    return;
  }
  void navigateTo({ section: 'tag', path: '', tagId });
}

function toggleSidebar() {
  if (window.innerWidth <= 780) {
    mobileSidebarOpen.value = !mobileSidebarOpen.value;
  } else {
    sidebarCollapsed.value = !sidebarCollapsed.value;
    try {
      window.localStorage.setItem('yunxia:sidebarCollapsed', sidebarCollapsed.value ? '1' : '0');
    } catch {
      // Ignore storage error
    }
  }
}

function setViewMode(mode: ViewMode) {
  viewMode.value = mode;
  try {
    window.localStorage.setItem('yunxia:viewMode', mode);
  } catch {
    // Ignore storage error
  }
}

function handleSearchUpdate(query: string) {
  searchQuery.value = query;
  if (section.value === 'git' || section.value === 'notes') return;
  ++listRequestSeq;
  items.value = [];
  total.value = 0;
  listStartOffset.value = 0;
  loadingMore.value = false;
  loadingPrev.value = false;
  selectedPaths.value = new Set();
  fileBrowserRef.value?.setScrollTop(0);
  loadList({ append: false, silent: false });
}

function handleSortChange(field: SortField, desc: boolean) {
  sortField.value = field;
  sortDesc.value = desc;
  loadList({ append: false, silent: false });
}

function handleToggleSortColumn(field: SortField) {
  if (sortField.value === field) {
    sortDesc.value = !sortDesc.value;
  } else {
    sortField.value = field;
    sortDesc.value = field === 'modified' || field === 'size';
  }
  loadList({ append: false, silent: false });
}

function handleSelect(paths: string[]) {
  selectedPaths.value = new Set(paths);
}

async function openProject(root: string, displayName?: string) {
  if (!root) return;
  try {
    const trusted = await rpc.git.isTrusted(root);
    if (trusted) {
      navigateTo({ section: 'project', path: '', tagId: '', projectRoot: root });
      return;
    }
    const name = displayName || projectDisplayName(root);
    confirmState.value = {
      title: '确认信任项目',
      message: `确认信任本机项目「${name}」吗？`,
      detail: `目录路径：${root}\n信任前云匣不会在此目录执行任何 Git 命令；信任后将允许运行 Git 命令并浏览项目文件。请确保该项目来源可信。`,
      confirmText: '确认信任',
      onConfirm: async () => {
        try {
          const msg = await rpc.git.trust(root);
          notify(msg || `已信任项目「${name}」`, 'success');
          navigateTo({ section: 'project', path: '', tagId: '', projectRoot: root });
        } catch (err) {
          recordError(`信任「${name}」`, err);
        }
      }
    };
  } catch (err) {
    recordError('打开本机项目', err);
  }
}

async function openProjectInExplorer() {
  if (!currentProjectRoot.value) return;
  try {
    const msg = await rpc.git.open(currentProjectRoot.value);
    if (msg) notify(msg, 'info');
  } catch (err) {
    recordError('打开项目目录', err);
  }
}

function handleOpenCloudFolder(path: string) {
  const norm = normalizePath(path);
  const mapping = appState.mappings.find((m) => normalizePath(m.path) === norm);
  if (mapping?.gitRoot) {
    void openProject(mapping.gitRoot);
    return;
  }
  navigateTo({ section: 'all', path, tagId: '' });
}

function revealEntryLocation(entry: Entry) {
  if (entry.projectRoot || section.value === 'project') {
    const root = entry.projectRoot || currentProjectRoot.value;
    const rel = entry.projectPath ?? entry.path;
    void navigateTo(
      { section: 'project', path: parentOf(rel), tagId: '', projectRoot: root },
      true,
      { revealKey: rel }
    );
    return;
  }
  void navigateTo({ section: 'all', path: parentOf(entry.path), tagId: '' }, true, {
    revealKey: entry.path
  });
}

function handleOpenEntry(entry: Entry) {
  if (section.value === 'notes') {
    return;
  }

  if (entry.projectRoot) {
    if (entry.folder) {
      void navigateTo({
        section: 'project',
        path: entry.projectPath ?? '',
        tagId: '',
        projectRoot: entry.projectRoot
      });
    } else {
      previewEntry.value = entry;
    }
    return;
  }

  if (section.value === 'project') {
    if (entry.folder) {
      void navigateTo({
        section: 'project',
        path: entry.projectPath ?? entry.path,
        tagId: '',
        projectRoot: currentProjectRoot.value
      });
    } else {
      previewEntry.value = entry;
    }
    return;
  }
  if (entry.folder) {
    if (entry.gitRoot) {
      void openProject(entry.gitRoot, entry.name);
      return;
    }
    // Switching from tag or recent into a folder enters it in 'all' scope with history
    navigateTo({ section: 'all', path: entry.path, tagId: '' });
  } else if (entry.localOnly) {
    notify('该文件仅存在于本机，尚未同步到云端，暂不支持云端预览', 'info');
  } else {
    previewEntry.value = entry;
  }
}

// File & Folder Operations
function openMkdirPrompt() {
  if (section.value !== 'all' || !appState.connected) return;
  promptState.value = {
    title: '新建文件夹',
    label: '文件夹名称',
    initialValue: '',
    placeholder: '请输入新文件夹名称',
    confirmText: '创建',
    validate: validateEntryName,
    onSubmit: async (name) => {
      try {
        await rpc.mkdir(currentPath.value, name);
        notify(`已创建文件夹「${name}」`, 'success');
        await loadList({ append: false, silent: true });
      } catch (err) {
        recordError('新建文件夹', err);
      }
    }
  };
}

async function handleUpload() {
  if (section.value !== 'all' || !appState.connected) return;
  try {
    const ok = await rpc.upload(currentPath.value);
    if (ok) {
      notify('文件已上传', 'success');
      await loadList({ append: false, silent: true });
    }
  } catch (err) {
    recordError('上传文件', err, handleUpload);
  }
}

async function handleDownload(entry: Entry) {
  if (entry.folder) return;
  if (entry.localOnly) {
    notify('该文件仅存在于本机，无需从云端下载', 'info');
    return;
  }
  try {
    const ok = await rpc.download(entry.path);
    if (ok) {
      notify(`已保存「${entry.name}」到本机`, 'success');
    }
  } catch (err) {
    recordError(`下载「${entry.name}」`, err, () => handleDownload(entry));
  }
}

function openRenamePrompt(entry: Entry) {
  if (entry.localOnly) {
    notify('仅本机项目尚未同步到云端，暂不支持云端重命名', 'info');
    return;
  }
  promptState.value = {
    title: '重命名',
    label: '新名称',
    initialValue: entry.name,
    confirmText: '保存',
    validate: validateEntryName,
    onSubmit: async (newName) => {
      if (newName === entry.name) return;
      try {
        await rpc.rename(entry.path, newName);
        notify(`已重命名为「${newName}」`, 'success');
        await loadList({ append: false, silent: true });
      } catch (err) {
        recordError('重命名', err);
      }
    }
  };
}

function handleCut() {
  if (selectedEntries.value.length === 0) return;
  if (selectedEntries.value.some((e) => e.localOnly)) {
    notify('包含仅本机项目，暂不支持云端移动', 'info');
    return;
  }
  clipboard.value = {
    mode: 'move',
    entries: [...selectedEntries.value]
  };
  notify(`已剪切 ${selectedEntries.value.length} 个项目，切换到目标目录后粘贴`);
}

function handleCopy() {
  if (selectedEntries.value.length === 0) return;
  if (selectedEntries.value.some((e) => e.localOnly)) {
    notify('包含仅本机项目，暂不支持云端复制', 'info');
    return;
  }
  clipboard.value = {
    mode: 'copy',
    entries: [...selectedEntries.value]
  };
  notify(`已复制 ${selectedEntries.value.length} 个项目，切换到目标目录后粘贴`);
}

async function executeTransfer(
  mode: 'copy' | 'move',
  sourcePaths: string[],
  targetParent: string
) {
  const dest = normalizePath(targetParent);
  let successCount = 0;

  for (const rawPath of sourcePaths) {
    const src = normalizePath(rawPath);
    if (!src) continue;
    if (parentOf(src) === dest) {
      notify('目标目录与所在目录相同，请先切换到其他目录', 'info');
      continue;
    }
    if (isSameOrDescendant(dest, src)) {
      notify('不能将文件夹移动或复制到其自身或子目录中', 'error');
      continue;
    }
    try {
      if (mode === 'move') {
        await rpc.move(src, dest);
      } else {
        await rpc.copy(src, dest);
      }
      successCount += 1;
    } catch (err) {
      recordError(mode === 'move' ? '移动项目' : '复制项目', err);
    }
  }

  if (successCount > 0) {
    if (mode === 'move') {
      clipboard.value = null;
    }
    notify(`已${mode === 'move' ? '移动' : '复制'} ${successCount} 个项目`, 'success');
    await loadList({ append: false, silent: true });
  }
}

async function handlePaste() {
  if (section.value !== 'all' || !clipboard.value || clipboard.value.entries.length === 0) return;
  const mode = clipboard.value.mode;
  const paths = clipboard.value.entries.map((e) => e.path);
  await executeTransfer(mode, paths, currentPath.value);
}

async function handleDropMove(sourcePaths: string[], targetFolderPath: string) {
  if (section.value !== 'all') return;
  const entryMap = new Map(items.value.map((i) => [i.path, i]));
  if (sourcePaths.some((p) => entryMap.get(p)?.localOnly)) {
    notify('包含仅本机项目，暂不支持云端拖动移动', 'info');
    return;
  }
  if (entryMap.get(targetFolderPath)?.localOnly) {
    notify('目标目录仅存在于本机，暂不支持拖入云端文件', 'info');
    return;
  }
  await executeTransfer('move', sourcePaths, targetFolderPath);
}

function requestDeleteEntries(targets: Entry[]) {
  if (targets.length === 0) return;
  if (targets.some((t) => t.localOnly)) {
    notify('包含仅本机项目，暂不支持云端删除', 'info');
    return;
  }
  const hasFolder = targets.some((t) => t.folder);
  const title = targets.length === 1 ? `删除「${targets[0].name}」` : `删除选中的 ${targets.length} 个项目`;
  const message =
    targets.length === 1
      ? `确认删除「${targets[0].name}」吗？`
      : `确认删除选中的 ${targets.length} 个项目吗？`;
  const detail = hasFolder
    ? '包含文件夹，将递归删除其内部所有文件与子目录；若处于双向同步映射目录，删除也会同步传播。已删除文件可在回收站中恢复。'
    : '若文件位于双向同步映射目录，删除会同步传播；可在回收站中恢复已删除文件。';

  confirmState.value = {
    title,
    message,
    detail,
    confirmText: '确认删除',
    danger: true,
    onConfirm: async () => {
      let deleted = 0;
      for (const entry of targets) {
        try {
          await rpc.delete(entry.path);
          deleted += 1;
        } catch (err) {
          recordError(`删除「${entry.name}」`, err);
        }
      }
      if (deleted > 0) {
        selectedPaths.value = new Set();
        notify(`已删除 ${deleted} 个项目`, 'success');
        await loadList({ append: false, silent: true });
      }
    }
  };
}

function requestUndeleteEntries(targets: Entry[]) {
  if (targets.length === 0) return;
  const title = targets.length === 1 ? `恢复「${targets[0].name}」` : `恢复 ${targets.length} 个项目`;
  const message =
    targets.length === 1
      ? `确认将「${targets[0].name}」恢复到原路径 /${targets[0].path} 吗？`
      : `确认将选中的 ${targets.length} 个项目恢复到各自原路径吗？`;

  confirmState.value = {
    title,
    message,
    confirmText: '确认恢复',
    onConfirm: async () => {
      let restored = 0;
      for (const entry of targets) {
        try {
          await rpc.undelete(entry.path);
          restored += 1;
        } catch (err) {
          recordError(`恢复「${entry.name}」`, err);
        }
      }
      if (restored > 0) {
        selectedPaths.value = new Set();
        notify(`已恢复 ${restored} 个项目`, 'success');
        await loadList({ append: false, silent: true });
      }
    }
  };
}

// Decorate (color, icon, tags)
async function handleSaveDecorate(payload: {
  path: string;
  color: string;
  icon: string;
  tags: string[];
}) {
  if (decorateSaving.value) return;
  decorateSaving.value = true;
  try {
    await rpc.decorate(payload.path, payload.color, payload.icon, payload.tags);
    decorateEntry.value = null;
    notify('外观与标签已更新', 'success');
    await loadList({ append: false, silent: true });
  } catch (err) {
    recordError('保存外观与标签', err);
  } finally {
    decorateSaving.value = false;
  }
}

async function handleQuickDecorateColor(color: string) {
  const entry = ctxMenu.targetEntry;
  if (!entry || !entry.folder || entry.localOnly || decorateSaving.value) return;
  const currentColor = entry.color.toLowerCase();
  const isAlreadySelected =
    color === ''
      ? currentColor === '' || currentColor === '#4da3ff'
      : currentColor === color.toLowerCase();
  if (isAlreadySelected) return;
  await handleSaveDecorate({
    path: entry.path,
    color,
    icon: entry.icon,
    tags: [...entry.tags]
  });
}

async function handleQuickToggleTag(tagId: string) {
  const entry = ctxMenu.targetEntry;
  if (!entry || entry.localOnly || decorateSaving.value) return;
  const nextTags = entry.tags.includes(tagId)
    ? entry.tags.filter((id) => id !== tagId)
    : [...entry.tags, tagId];
  await handleSaveDecorate({
    path: entry.path,
    color: entry.folder ? entry.color : '',
    icon: entry.folder ? entry.icon : '',
    tags: nextTags
  });
}

// Tags
async function handleCreateTag(name: string, color: string) {
  tagSaving.value = true;
  try {
    await rpc.addTag(name, color);
    tagModalVisible.value = false;
    notify(`已创建标签「${name}」`, 'success');
    await refreshState();
  } catch (err) {
    recordError('新建标签', err);
  } finally {
    tagSaving.value = false;
  }
}

function requestRemoveTag(tag: Tag) {
  confirmState.value = {
    title: `删除标签「${tag.name}」`,
    message: `确认删除标签「${tag.name}」吗？`,
    detail: '删除标签不会删除其关联的文件或文件夹。',
    confirmText: '确认删除',
    danger: true,
    onConfirm: async () => {
      try {
        await rpc.removeTag(tag.id);
        notify(`已删除标签「${tag.name}」`, 'success');
        await refreshState();
        if (section.value === 'git') {
          await gitViewRef.value?.refresh(true);
        } else if (isFileListSection(section.value) && section.value !== 'project') {
          await loadList({ append: false, silent: true });
        }
      } catch (err) {
        recordError('删除标签', err);
      }
    }
  };
}

// Versions & Restore
function requestRestoreVersion(entry: Entry, version: VersionItem) {
  confirmState.value = {
    title: '恢复历史版本',
    message: `确认将「${entry.name}」恢复到 ${formatDateTime(version.modified)} 的版本吗？`,
    detail: `版本 ID：${version.id}\n恢复后该版本将成为文件的最新内容。`,
    confirmText: '确认恢复',
    onConfirm: async () => {
      try {
        await rpc.restore(entry.path, version.id);
        versionsEntry.value = null;
        notify(`已恢复「${entry.name}」到所选版本`, 'success');
        await loadList({ append: false, silent: true });
      } catch (err) {
        recordError('恢复历史版本', err);
      }
    }
  };
}

// Local Mapping & Sync
function openAddSyncModal(options?: { local?: string; localName?: string; cloudPath?: string }) {
  ctxMenu.visible = false;
  addSyncInitialLocal.value = options?.local || '';
  addSyncInitialLocalName.value = options?.localName || '';
  addSyncInitialCloudPath.value = options?.cloudPath || '';
  addSyncOpen.value = true;
}

function defaultDropCloudPath(cloudBase: string, local: string, name: string): string {
  if (!cloudBase) return '';
  const leaf =
    normalizePath(name || '') ||
    (/^[a-zA-Z]:[\\/]+$/.test(local.trim()) ? `${local.trim()[0].toUpperCase()}盘` : '');
  return leaf ? `${cloudBase}/${leaf}` : '';
}

async function uploadDroppedFiles(targetParent: string, dropId: number, fileCount: number) {
  try {
    const ok = await rpc.upload(targetParent, dropId);
    if (ok) {
      notify(`已上传 ${fileCount} 个文件`, 'success');
      if (isFileListSection(section.value) && section.value !== 'project') {
        await loadList({ append: false, silent: true });
      }
    }
  } catch (err) {
    recordError('上传拖入文件', err);
  }
}

async function openNextDroppedFolder() {
  while (
    pendingFolderDrop.value &&
    pendingFolderDrop.value.nextIndex < pendingFolderDrop.value.total
  ) {
    const queue = pendingFolderDrop.value;
    const index = queue.nextIndex;
    queue.nextIndex += 1;
    if (queue.nextIndex >= queue.total) {
      pendingFolderDrop.value = null;
    }
    try {
      const picked = await rpc.dropFolder(queue.dropId, index);
      if (!picked || !picked.local) {
        recordError('读取拖入目录', new Error('未获取到有效的本机目录'));
        continue;
      }
      openAddSyncModal({
        local: picked.local,
        localName: picked.name || '',
        cloudPath: defaultDropCloudPath(queue.cloudBase, picked.local, picked.name || '')
      });
      return;
    } catch (err) {
      recordError('读取拖入目录', err);
    }
  }
  pendingFolderDrop.value = null;
}

function handleAddSyncClose() {
  addSyncOpen.value = false;
  pendingFolderDrop.value = null;
}

function handleCloseConfirm() {
  confirmState.value = null;
  if (!addSyncOpen.value && pendingFolderDrop.value) {
    void openNextDroppedFolder();
  }
}

async function handleExternalFolderDrop(payload: FolderDropPayload) {
  if ('error' in payload) {
    notify(payload.error || '拖入内容无效', 'error');
    return;
  }
  const { dropId, files, folders } = payload;
  if (files <= 0 && folders <= 0) return;

  if (section.value === 'notes') {
    return;
  }

  if (section.value === 'project') {
    notify('本机项目为只读浏览，不支持拖入上传或映射', 'info');
    return;
  }

  if (hasOtherModal.value) {
    notify('请先关闭当前弹窗后再拖入', 'info');
    return;
  }

  ctxMenu.visible = false;
  const isNormalCloudDir = section.value === 'all' && !searchQuery.value.trim();
  const lockedParent = isNormalCloudDir ? normalizePath(currentPath.value) : '';

  if (addSyncOpen.value) {
    if (files > 0) {
      notify('请先关闭同步设置弹窗后再拖入文件', 'info');
      return;
    }
    pendingFolderDrop.value =
      folders > 1
        ? { dropId, nextIndex: 1, total: folders, cloudBase: lockedParent }
        : null;
    try {
      const picked = await rpc.dropFolder(dropId, 0);
      if (!picked || !picked.local) {
        recordError('读取拖入目录', new Error('未获取到有效的本机目录'));
        return;
      }
      addSyncDropUpdate.value = {
        local: picked.local,
        name: picked.name || '',
        seq: ++dropUpdateSeq
      };
    } catch (err) {
      recordError('读取拖入目录', err);
    }
    return;
  }

  let waitConfirmForFolders = false;
  if (files > 0) {
    if (!appState.connected) {
      notify('尚未连接 OSS 仓库，请先前往设置配置连接', 'info');
    } else if (isNormalCloudDir) {
      void uploadDroppedFiles(lockedParent, dropId, files);
    } else {
      waitConfirmForFolders = folders > 0;
      const bucketLabel = appState.config.bucket ? `「${appState.config.bucket}」` : '当前桶';
      confirmState.value = {
        title: '上传到根目录',
        message: `确认将拖入的 ${files} 个文件上传到 ${bucketLabel} 的根目录吗？`,
        detail: '当前不在普通云端目录中，确认后将上传到当前桶根目录（/）。',
        confirmText: '确认上传',
        onConfirm: async () => {
          await uploadDroppedFiles('', dropId, files);
        }
      };
    }
  }

  if (folders > 0) {
    pendingFolderDrop.value = {
      dropId,
      nextIndex: 0,
      total: folders,
      cloudBase: lockedParent
    };
    if (!waitConfirmForFolders) {
      await openNextDroppedFolder();
    }
  }
}

async function handleSyncMapped(payload: { path: string; local: string; mode: SyncMode }) {
  addSyncOpen.value = false;
  notify(`已建立同步目录「/${payload.path}」`, 'success');
  await refreshState();
  if (pendingFolderDrop.value) {
    await nextTick();
    await openNextDroppedFolder();
    return;
  }
  handleOpenCloudFolder(payload.path);
}

function requestMapFolder(entry: Entry) {
  if (!entry.folder) return;
  if (entry.localOnly) {
    notify('仅本机目录尚未同步到云端，无法建立映射', 'info');
    return;
  }
  openAddSyncModal({ cloudPath: entry.path });
}

function requestUnmapPath(path: string, displayName?: string) {
  const label = displayName || `/${path || '根目录'}`;
  confirmState.value = {
    title: '取消本机映射',
    message: `确认取消「${label}」的本机同步映射吗？`,
    detail: '取消映射仅停止目录同步，会完整保留本机与云端的现有文件。',
    confirmText: '确认取消',
    onConfirm: async () => {
      try {
        await rpc.unmap(path);
        notify('已取消本机映射', 'success');
        await refreshState();
        if (isFileListSection(section.value) && section.value !== 'project') {
          await loadList({ append: false, silent: true });
        }
      } catch (err) {
        recordError('取消本机映射', err);
      }
    }
  };
}

function handleUnmapMapping(mapping: Mapping) {
  requestUnmapPath(mapping.path);
}

async function handleOpenLocal(path: string) {
  try {
    await rpc.openLocal(path);
  } catch (err) {
    recordError('打开本机目录', err, () => handleOpenLocal(path));
  }
}

async function handleSync() {
  try {
    await rpc.sync();
    notify('增量同步已完成', 'success');
    await refreshState();
    if (isFileListSection(section.value) && section.value !== 'project') {
      await loadList({ append: false, silent: true });
    }
  } catch (err) {
    recordError('增量同步', err, handleSync);
  }
}

async function handleRescan() {
  try {
    await rpc.rescan();
    notify('云端仓库重扫已完成', 'success');
    await refreshState();
    if (isFileListSection(section.value) && section.value !== 'project') {
      await loadList({ append: false, silent: true });
    }
  } catch (err) {
    recordError('重扫云端仓库', err, handleRescan);
  }
}

async function handleConnect(params: ConnectParams, done: (err?: string) => void) {
  try {
    await rpc.connect(params);
    done();
    window.location.reload();
  } catch (err) {
    const msg = formatError(err);
    recordError('连接 OSS', err);
    done(msg);
  }
}

async function handleSelectStore(bucket: string) {
  if (!bucket || bucket === appState.config.bucket || switchingStore.value) return;
  if (section.value === 'notes') {
    const ok = await notesViewRef.value?.flush();
    if (ok === false) return;
  }
  switchingStore.value = true;
  try {
    await rpc.selectStore(bucket);
    window.location.reload();
  } catch (err) {
    switchingStore.value = false;
    recordError(`切换 OSS 桶「${bucket}」`, err);
  }
}

async function handleRetryError(rec: ErrorRecord) {
  if (!rec.retry) return;
  errors.value = errors.value.filter((e) => e.id !== rec.id);
  await rec.retry();
}

// Preview stepping
function stepPreview(delta: number) {
  const nextIdx = previewIndex.value + delta;
  if (nextIdx >= 0 && nextIdx < previewableFiles.value.length) {
    const nextEntry = previewableFiles.value[nextIdx];
    previewEntry.value = nextEntry;
    selectedPaths.value = new Set([nextEntry.path]);
  }
}

function buildQuickTagsMenuItem(entry: Entry): ContextMenuItem | null {
  if (appState.tags.length === 0) return null;
  const selectedTagIds = new Set(entry.tags);
  return {
    id: 'quick-tags',
    kind: 'tags',
    label: '标签',
    tags: appState.tags.map((tag) => ({
      id: tag.id,
      name: tag.name,
      color: tag.color,
      selected: selectedTagIds.has(tag.id)
    })),
    disabled: decorateSaving.value
  };
}

// Context menu builders
function openItemContextMenu(e: MouseEvent, entry: Entry) {
  ctxMenu.targetEntry = entry;
  ctxMenu.x = e.clientX;
  ctxMenu.y = e.clientY;

  if (section.value === 'notes') {
    return;
  }

  const revealItems: ContextMenuItem[] = isSearchActive.value
    ? [{ id: 'revealLocation', label: '打开文件所在位置', icon: 'folderOpen', shortcut: 'Ctrl+Enter' }]
    : [];

  if (section.value === 'project' || (entry.projectRoot && selectedEntries.value.length <= 1)) {
    if (selectedEntries.value.length > 1) return;
    ctxMenu.items = [
      entry.folder
        ? { id: 'open', label: '打开', icon: 'folderOpen' }
        : { id: 'preview', label: '预览', icon: 'eye', shortcut: '空格' },
      ...revealItems
    ];
    ctxMenu.visible = true;
    return;
  }

  if (section.value === 'trash') {
    const count = selectedEntries.value.length;
    ctxMenu.items = [
      {
        id: 'undelete',
        label: count > 1 ? `恢复选中的 ${count} 项` : '恢复到原路径',
        icon: 'restore'
      }
    ];
    ctxMenu.visible = true;
    return;
  }

  if (selectedEntries.value.length > 1) {
    const count = selectedEntries.value.length;
    const hasLocalOnly = selectedEntries.value.some((i) => i.localOnly);
    if (hasLocalOnly) {
      ctxMenu.items = [
        {
          id: 'localOnlyHint',
          label: '所选包含仅本机项目，暂不支持云端操作',
          icon: 'desktop',
          disabled: true
        }
      ];
      ctxMenu.visible = true;
      return;
    }
    ctxMenu.items = [
      { id: 'cut', label: `剪切所选 (${count} 项)`, icon: 'cut', shortcut: 'Ctrl+X' },
      { id: 'copy', label: `复制所选 (${count} 项)`, icon: 'copy', shortcut: 'Ctrl+C' },
      { id: 'div-multi', divider: true },
      {
        id: 'delete',
        label: `删除所选 (${count} 项)...`,
        icon: 'delete',
        shortcut: 'Del',
        danger: true
      }
    ];
    ctxMenu.visible = true;
    return;
  }

  if (entry.localOnly) {
    if (entry.folder) {
      const menu: ContextMenuItem[] = [{ id: 'open', label: '打开', icon: 'folderOpen' }, ...revealItems];
      if (entry.mapped) {
        menu.push({ id: 'openLocal', label: '打开本机目录', icon: 'folderOpen' });
      }
      if (!entry.gitRoot) {
        menu.push(
          { id: 'div-lo', divider: true },
          {
            id: 'localOnlyHint',
            label: '仅本机目录，同步后可云端操作',
            icon: 'desktop',
            disabled: true
          }
        );
      }
      ctxMenu.items = menu;
    } else {
      ctxMenu.items = [
        ...revealItems,
        ...(revealItems.length > 0 ? [{ id: 'div-lo-file', divider: true }] : []),
        {
          id: 'localOnlyHint',
          label: '仅本机文件，尚未同步到云端',
          icon: 'desktop',
          disabled: true
        }
      ];
    }
    ctxMenu.visible = true;
    return;
  }

  if (entry.folder) {
    const currentColor = entry.color.toLowerCase();
    const quickTagsItem = buildQuickTagsMenuItem(entry);
    const menu: ContextMenuItem[] = [
      { id: 'open', label: '打开', icon: 'folderOpen' },
      ...revealItems,
      { id: 'div-f0', divider: true },
      {
        id: 'quick-colors',
        kind: 'colors',
        label: '颜色',
        colors: FOLDER_COLOR_PRESETS.filter((preset) => preset.value.toLowerCase() !== '#4da3ff').map(
          (preset) => ({
            value: preset.value,
            label: preset.label,
            active:
              preset.value === ''
                ? currentColor === '' || currentColor === '#4da3ff'
                : currentColor === preset.value.toLowerCase()
          })
        ),
        disabled: decorateSaving.value
      }
    ];

    if (quickTagsItem) {
      menu.push(quickTagsItem);
    }

    menu.push(
      { id: 'decorate', label: '外观与标签...', icon: 'palette' },
      { id: 'div-f1', divider: true },
      { id: 'cut', label: '剪切', icon: 'cut', shortcut: 'Ctrl+X' },
      { id: 'copy', label: '复制', icon: 'copy', shortcut: 'Ctrl+C' },
      { id: 'rename', label: '重命名', icon: 'rename', shortcut: 'F2' },
      { id: 'div-f2', divider: true }
    );

    if (entry.mapped) {
      menu.push(
        { id: 'openLocal', label: '打开本机目录', icon: 'folderOpen' },
        { id: 'unmap', label: '取消本机映射', icon: 'unlink' }
      );
    } else {
      menu.push({ id: 'map', label: '添加到本机映射...', icon: 'link' });
    }

    menu.push(
      { id: 'div-f-notes', divider: true },
      {
        id: 'submenu-notes',
        label: '关联笔记',
        icon: 'note',
        children: [
          { id: 'note-new', label: '新建关联笔记', icon: 'plus' },
          { id: 'note-view', label: '查看关联笔记', icon: 'search' }
        ]
      },
      { id: 'div-f3', divider: true },
      { id: 'delete', label: '删除...', icon: 'delete', shortcut: 'Del', danger: true }
    );
    ctxMenu.items = menu;
  } else {
    const quickTagsItem = buildQuickTagsMenuItem(entry);
    const menu: ContextMenuItem[] = [
      { id: 'preview', label: '预览', icon: 'eye', shortcut: '空格' },
      ...revealItems,
      { id: 'download', label: '下载到本机', icon: 'download' },
      { id: 'div-1', divider: true }
    ];

    if (quickTagsItem) {
      menu.push(quickTagsItem);
    }

    menu.push(
      { id: 'decorate', label: '管理标签...', icon: 'tag' },
      { id: 'div-tags', divider: true },
      { id: 'cut', label: '剪切', icon: 'cut', shortcut: 'Ctrl+X' },
      { id: 'copy', label: '复制', icon: 'copy', shortcut: 'Ctrl+C' },
      { id: 'rename', label: '重命名', icon: 'rename', shortcut: 'F2' },
      { id: 'versions', label: '历史版本...', icon: 'history' },
      { id: 'div-file-notes', divider: true },
      {
        id: 'submenu-notes',
        label: '关联笔记',
        icon: 'note',
        children: [
          { id: 'note-new', label: '新建关联笔记', icon: 'plus' },
          { id: 'note-view', label: '查看关联笔记', icon: 'search' }
        ]
      },
      { id: 'div-2', divider: true },
      { id: 'delete', label: '删除...', icon: 'delete', shortcut: 'Del', danger: true }
    );
    ctxMenu.items = menu;
  }

  ctxMenu.visible = true;
}

function openBlankContextMenu(e: MouseEvent) {
  if (section.value !== 'all' && section.value !== 'recent' && section.value !== 'tag' && section.value !== 'trash') {
    return;
  }
  ctxMenu.targetEntry = null;
  ctxMenu.x = e.clientX;
  ctxMenu.y = e.clientY;

  const menu: ContextMenuItem[] = [];
  if (section.value === 'all') {
    menu.push(
      { id: 'mkdir', label: '新建文件夹...', icon: 'plus', disabled: !appState.connected },
      { id: 'upload', label: '上传文件...', icon: 'upload', disabled: !appState.connected },
      {
        id: 'paste',
        label: clipboard.value
          ? `粘贴 (${clipboard.value.entries.length} 项)`
          : '粘贴',
        icon: 'paste',
        shortcut: 'Ctrl+V',
        disabled: !clipboard.value || clipboard.value.entries.length === 0
      },
      { id: 'div-b1', divider: true }
    );
  }
  menu.push(
    { id: 'refresh', label: '刷新', icon: 'refresh', shortcut: 'F5' },
    { id: 'sync', label: '立即增量同步', icon: 'sync', disabled: !appState.connected || appState.busy }
  );

  ctxMenu.items = menu;
  ctxMenu.visible = true;
}

function handleContextAction(id: string) {
  const entry = ctxMenu.targetEntry;
  switch (id) {
    case 'open':
      if (entry) handleOpenEntry(entry);
      break;
    case 'revealLocation':
      if (entry) revealEntryLocation(entry);
      break;
    case 'preview':
      if (entry && !entry.folder) {
        if (section.value !== 'project' && entry.localOnly && !entry.projectRoot) {
          notify('仅本机文件暂不支持云端预览', 'info');
        } else {
          previewEntry.value = entry;
        }
      }
      break;
    case 'download':
      if (entry && !entry.folder) handleDownload(entry);
      break;
    case 'cut':
      handleCut();
      break;
    case 'copy':
      handleCopy();
      break;
    case 'paste':
      handlePaste();
      break;
    case 'rename':
      if (entry) openRenamePrompt(entry);
      break;
    case 'decorate':
      if (entry && !entry.localOnly) decorateEntry.value = entry;
      break;
    case 'versions':
      if (entry && !entry.folder && !entry.localOnly) versionsEntry.value = entry;
      break;
    case 'map':
      if (entry && entry.folder) requestMapFolder(entry);
      break;
    case 'unmap':
      if (entry && entry.folder) requestUnmapPath(entry.path, entry.name);
      break;
    case 'openLocal':
      if (entry && entry.folder) handleOpenLocal(entry.path);
      break;
    case 'delete':
      requestDeleteEntries(selectedEntries.value.length > 0 ? selectedEntries.value : entry ? [entry] : []);
      break;
    case 'undelete':
      requestUndeleteEntries(selectedEntries.value.length > 0 ? selectedEntries.value : entry ? [entry] : []);
      break;
    case 'mkdir':
      openMkdirPrompt();
      break;
    case 'upload':
      handleUpload();
      break;
    case 'refresh':
      handleRefresh();
      break;
    case 'sync':
      handleSync();
      break;
    case 'note-new':
      if (entry && !entry.localOnly) {
        openNotesWithLink('create', {
          kind: entry.folder ? 'folder' : 'file',
          path: normalizePath(entry.path),
          name: entry.name
        });
      }
      break;
    case 'note-view':
      if (entry && !entry.localOnly) {
        openNotesWithLink('filter', {
          kind: entry.folder ? 'folder' : 'file',
          path: normalizePath(entry.path),
          name: entry.name
        });
      }
      break;
  }
}

function openNotesWithLink(action: 'create' | 'filter', link: NoteLink) {
  if (!appState.connected || !appState.config.bucket) {
    notify('请先连接 OSS 存储桶后再使用笔记功能', 'info');
    return;
  }
  noteIntent.value = {
    seq: ++noteIntentSeq,
    action,
    link: { kind: link.kind, path: link.path, name: link.name }
  };
  void navigateTo({ section: 'notes', path: '', tagId: '' });
}

function normalizeLocalPath(p: string): string {
  return p.replace(/\\/g, '/').replace(/\/+$/, '').toLowerCase();
}

async function handleProjectNoteAction(action: 'create' | 'filter', repo: GitRepo) {
  if (!appState.connected || !appState.config.bucket) {
    notify('请先连接 OSS 存储桶后再使用笔记功能', 'info');
    return;
  }
  try {
    const list = await notesApi.projects(appState.config.bucket);
    const targetNorm = normalizeLocalPath(repo.path);
    const matched = (Array.isArray(list) ? list : []).find(
      (p) => p.local && normalizeLocalPath(p.local) === targetNorm
    );
    if (!matched || !matched.path) {
      notify('未找到该项目的云端关联标识，请确认项目已添加', 'info');
      return;
    }
    // Strictly pass cloud hash path only; never pass local path
    openNotesWithLink(action, {
      kind: 'project',
      path: matched.path,
      name: matched.name || repo.name
    });
  } catch (err) {
    recordError('读取关联项目', err);
  }
}

async function handleOpenNoteFile(link: NoteLink) {
  const targetPath = normalizePath(link.path);
  if (link.kind !== 'file' || !targetPath) return;
  try {
    const matched = await notesApi.entry(appState.config.bucket, targetPath);
    if (!matched || matched.folder || matched.localOnly) {
      notify(`未找到关联文件「${link.name || targetPath}」，可能已移动或删除，建议重新关联`, 'info');
      return;
    }
    previewEntry.value = matched;
  } catch (err) {
    recordError(`打开关联文件「${link.name || targetPath}」`, err);
  }
}

async function handleOpenNoteFolder(path: string) {
  const targetPath = normalizePath(path);
  if (!targetPath) {
    notify('关联目录路径无效，建议重新关联', 'info');
    return;
  }
  try {
    const matched = await notesApi.entry(appState.config.bucket, targetPath);
    if (!matched || !matched.folder) {
      notify(`未找到关联文件夹「/${targetPath}」，可能已移动或删除，建议重新关联`, 'info');
      return;
    }
    handleOpenCloudFolder(targetPath);
  } catch (err) {
    recordError(`打开关联文件夹「/${targetPath}」`, err);
  }
}

// Global keyboard shortcuts
function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || target.isContentEditable;
}

function onGlobalKeyDown(e: KeyboardEvent) {
  if (hasOpenModal.value || isEditableTarget(e.target)) return;

  const isFileSec = section.value === 'all' || section.value === 'recent' || section.value === 'tag';
  const isProjectSec = section.value === 'project';

  if ((e.altKey && e.key === 'ArrowLeft') || e.key === 'BrowserBack') {
    e.preventDefault();
    goBack();
    return;
  }
  if ((e.altKey && e.key === 'ArrowRight') || e.key === 'BrowserForward') {
    e.preventDefault();
    goForward();
    return;
  }
  if (e.altKey && e.key === 'ArrowUp') {
    e.preventDefault();
    goUp();
    return;
  }
  if (e.key === 'F5') {
    e.preventDefault();
    handleRefresh();
    return;
  }

  if (!isFileSec && !isProjectSec) return;

  if (
    (e.ctrlKey || e.metaKey) &&
    e.key === 'Enter' &&
    isSearchActive.value &&
    selectedEntries.value.length === 1 &&
    !(e.target instanceof HTMLElement && e.target.closest('button, a'))
  ) {
    e.preventDefault();
    revealEntryLocation(selectedEntries.value[0]);
    return;
  }

  if (
    e.key === 'Enter' &&
    !e.ctrlKey &&
    !e.metaKey &&
    selectedEntries.value.length === 1 &&
    !(e.target instanceof HTMLElement && e.target.closest('button, a'))
  ) {
    e.preventDefault();
    handleOpenEntry(selectedEntries.value[0]);
    return;
  }

  if (e.key === ' ' && selectedEntries.value.length === 1 && !selectedEntries.value[0].folder) {
    e.preventDefault();
    if (!isProjectSec && selectedEntries.value[0].localOnly && !selectedEntries.value[0].projectRoot) {
      notify('仅本机文件暂不支持云端预览', 'info');
    } else {
      previewEntry.value = selectedEntries.value[0];
    }
    return;
  }

  if (isProjectSec) {
    if ((e.ctrlKey || e.metaKey) && !e.shiftKey && e.key.toLowerCase() === 'a' && items.value.length > 0) {
      e.preventDefault();
      selectedPaths.value = new Set(items.value.map((i) => i.path));
    }
    return;
  }

  if (e.key === 'F2' && selectedEntries.value.length === 1) {
    e.preventDefault();
    openRenamePrompt(selectedEntries.value[0]);
    return;
  }

  if (e.key === 'Delete' && selectedEntries.value.length > 0) {
    e.preventDefault();
    requestDeleteEntries(selectedEntries.value);
    return;
  }

  if ((e.ctrlKey || e.metaKey) && !e.shiftKey) {
    const k = e.key.toLowerCase();
    if (k === 'c' && selectedEntries.value.length > 0) {
      e.preventDefault();
      handleCopy();
    } else if (k === 'x' && selectedEntries.value.length > 0) {
      e.preventDefault();
      handleCut();
    } else if (k === 'v' && section.value === 'all' && clipboard.value) {
      e.preventDefault();
      handlePaste();
    } else if (k === 'a' && items.value.length > 0) {
      e.preventDefault();
      selectedPaths.value = new Set(items.value.map((i) => i.path));
    }
  }
}

function onGlobalMouseDown(e: MouseEvent) {
  if (e.button !== 3 && e.button !== 4) return;
  e.preventDefault();
}

function onGlobalMouseUp(e: MouseEvent) {
  if (e.button !== 3 && e.button !== 4) return;
  e.preventDefault();
  if (hasOpenModal.value) return;
  if (e.button === 3) {
    goBack();
  } else {
    goForward();
  }
}

function scheduleChangedRefresh() {
  window.clearTimeout(changedDebounceTimer);
  changedDebounceTimer = window.setTimeout(async () => {
    if (isUnmounted) return;
    if (loadingMore.value) {
      scheduleChangedRefresh();
      return;
    }
    await refreshState();
    if (isUnmounted) return;
    if (isFileListSection(section.value) && section.value !== 'project') {
      await loadList({ append: false, silent: true });
    }
  }, 160);
}

// Lifecycle & Tauri event bindings
onMounted(async () => {
  isUnmounted = false;
  window.addEventListener('keydown', onGlobalKeyDown);
  window.addEventListener('mousedown', onGlobalMouseDown, true);
  window.addEventListener('mouseup', onGlobalMouseUp, true);

  try {
    const fn = await onBackendChanged(() => {
      scheduleChangedRefresh();
    });
    if (isUnmounted) {
      fn();
    } else {
      unlistenChanged = fn;
    }
  } catch {
    // Non-Tauri environment fallback guard
  }

  try {
    const fn = await onBackendStatus((message) => {
      liveStatus.value = message;
    });
    if (isUnmounted) {
      fn();
    } else {
      unlistenStatus = fn;
    }
  } catch {
    // Non-Tauri environment fallback guard
  }

  try {
    const fn = await onFolderDrag((dragging) => {
      externalFolderDragging.value =
        section.value === 'project' || section.value === 'notes' ? false : dragging;
    });
    if (isUnmounted) {
      fn();
    } else {
      unlistenFolderDrag = fn;
    }
  } catch {
    // Non-Tauri environment fallback guard
  }

  try {
    const fn = await onFolderDrop((payload) => {
      externalFolderDragging.value = false;
      handleExternalFolderDrop(payload);
    });
    if (isUnmounted) {
      fn();
    } else {
      unlistenFolderDrop = fn;
    }
  } catch {
    // Non-Tauri environment fallback guard
  }

  if (isUnmounted) return;
  await refreshState();
  if (isUnmounted) return;
  await loadList({ append: false, silent: false });
});

onBeforeUnmount(() => {
  isUnmounted = true;
  window.removeEventListener('keydown', onGlobalKeyDown);
  window.removeEventListener('mousedown', onGlobalMouseDown, true);
  window.removeEventListener('mouseup', onGlobalMouseUp, true);
  window.clearTimeout(changedDebounceTimer);
  if (unlistenChanged) {
    unlistenChanged();
    unlistenChanged = null;
  }
  if (unlistenStatus) {
    unlistenStatus();
    unlistenStatus = null;
  }
  if (unlistenFolderDrag) {
    unlistenFolderDrag();
    unlistenFolderDrag = null;
  }
  if (unlistenFolderDrop) {
    unlistenFolderDrop();
    unlistenFolderDrop = null;
  }
});
</script>

<template>
  <div class="app-shell">
    <!-- Row 1: Navigation, Breadcrumb & Search -->
    <TopNavBar
      ref="topNavRef"
      :section="section"
      :current-path="currentPath"
      :project-root="currentProjectRoot"
      :project-name="projectName"
      :preview-location="previewBreadcrumbLocation"
      :active-tag="activeTag"
      :can-back="canBack"
      :can-forward="canForward"
      :can-up="canUp"
      :loading="section === 'git' ? gitMeta.loading : loading"
      :search-query="searchQuery"
      :sidebar-collapsed="sidebarCollapsed"
      :stores="appState.stores"
      :current-bucket="appState.config.bucket"
      :connected="appState.connected"
      :switching-store="switchingStore"
      @toggle-sidebar="toggleSidebar"
      @back="goBack"
      @forward="goForward"
      @up="goUp"
      @refresh="handleRefresh"
      @navigate-root="navigateTo({ section: 'all', path: '', tagId: '' })"
      @navigate-git="navigateTo({ section: 'git', path: '', tagId: '' })"
      @navigate-project-root="
        navigateTo({ section: 'project', path: '', tagId: '', projectRoot: currentProjectRoot })
      "
      @navigate-project="
        (root: string, p: string) =>
          navigateTo({ section: 'project', path: p, tagId: '', projectRoot: root })
      "
      @navigate-path="
        (p: string) =>
          section === 'project' && !previewBreadcrumbLocation
            ? navigateTo({ section: 'project', path: p, tagId: '', projectRoot: currentProjectRoot })
            : navigateTo({ section: 'all', path: p, tagId: '' })
      "
      @update-search="handleSearchUpdate"
      @drop-to-path="handleDropMove"
      @select-store="handleSelectStore"
      @open-settings="navigateTo({ section: 'settings', path: '', tagId: '' })"
    />

    <!-- Row 2: Command Toolbar -->
    <CommandBar
      :section="section"
      :connected="appState.connected"
      :busy="appState.busy"
      :selected-entries="selectedEntries"
      :clipboard="clipboard"
      :sort-field="sortField"
      :sort-desc="sortDesc"
      :view-mode="viewMode"
      @mkdir="openMkdirPrompt"
      @upload="handleUpload"
      @download="handleDownload"
      @cut="handleCut"
      @copy="handleCopy"
      @paste="handlePaste"
      @rename="openRenamePrompt"
      @delete="requestDeleteEntries(selectedEntries)"
      @preview="
        (e: Entry) => {
          if (!e.localOnly || e.projectRoot) previewEntry = e;
        }
      "
      @decorate="
        (e: Entry) => {
          if (!e.localOnly) decorateEntry = e;
        }
      "
      @versions="
        (e: Entry) => {
          if (!e.localOnly) versionsEntry = e;
        }
      "
      @map="requestMapFolder"
      @unmap="(e: Entry) => requestUnmapPath(e.path, e.name)"
      @open-local="(e: Entry) => handleOpenLocal(e.path)"
      @open-project-explorer="openProjectInExplorer"
      @undelete="requestUndeleteEntries(selectedEntries)"
      @add-sync="openAddSyncModal()"
      @sync="handleSync"
      @rescan="handleRescan"
      @change-sort="handleSortChange"
      @change-view="setViewMode"
    />

    <!-- Main Body: Sidebar + Active Workspace -->
    <div class="workspace-body">
      <SidebarNav
        :section="section"
        :active-tag-id="activeTagId"
        :tags="appState.tags"
        :mappings="appState.mappings"
        :git-repo-count="gitMeta.total"
        :connected="appState.connected"
        :has-errors="errors.length > 0"
        :collapsed="sidebarCollapsed || (section === 'notes' && notesFocusMode)"
        :mobile-open="mobileSidebarOpen"
        @select-section="selectSidebarSection"
        @select-tag="selectSidebarTag"
        @add-tag="tagModalVisible = true"
        @remove-tag="requestRemoveTag"
        @close-mobile="mobileSidebarOpen = false"
      />

      <main class="workspace-main">
        <SyncView
          v-if="section === 'sync'"
          :mappings="appState.mappings"
          :connected="appState.connected"
          :current-bucket="appState.config.bucket"
          :busy="appState.busy"
          :status-text="displayStatusText"
          :last-error="lastError"
          @add-sync="openAddSyncModal()"
          @open-cloud-folder="handleOpenCloudFolder"
          @open-local="handleOpenLocal"
          @unmap="handleUnmapMapping"
          @sync="handleSync"
          @rescan="handleRescan"
          @go-all-files="navigateTo({ section: 'all', path: '', tagId: '' })"
          @open-settings="navigateTo({ section: 'settings', path: '', tagId: '' })"
          @retry-last-error="lastError && handleRetryError(lastError)"
        />

        <GitView
          v-else-if="section === 'git'"
          ref="gitViewRef"
          :tags="appState.tags"
          :tags-map="tagsMap"
          :search-query="searchQuery"
          @notify="notify"
          @record-error="recordError"
          @request-confirm="(state: ConfirmState) => (confirmState = state)"
          @open-add-tag="tagModalVisible = true"
          @open-project="openProject"
          @new-note-for-project="(repo: GitRepo) => handleProjectNoteAction('create', repo)"
          @view-notes-for-project="(repo: GitRepo) => handleProjectNoteAction('filter', repo)"
          @update-meta="
            (meta) => {
              gitMeta.count = meta.count;
              gitMeta.total = meta.total;
              gitMeta.accountCount = meta.accountCount;
              gitMeta.loading = meta.loading;
            }
          "
          @modal-open-change="(open: boolean) => (gitModalOpen = open)"
        />

        <NotesView
          v-else-if="section === 'notes'"
          ref="notesViewRef"
          :connected="appState.connected"
          :bucket="appState.config.bucket"
          :tags="appState.tags"
          :tags-map="tagsMap"
          :search-query="searchQuery"
          :active-tag-id="activeTagId"
          :focus-mode="notesFocusMode"
          :intent="noteIntent"
          @update:focus-mode="(val: boolean) => (notesFocusMode = val)"
          @clear-tag-filter="activeTagId = ''"
          @clear-search="searchQuery = ''"
          @open-settings="navigateTo({ section: 'settings', path: '', tagId: '' })"
          @open-file="handleOpenNoteFile"
          @open-folder="handleOpenNoteFolder"
          @open-project="openProject"
          @notify="notify"
          @request-confirm="(state: ConfirmState) => (confirmState = state)"
          @modal-open-change="(open: boolean) => (notesModalOpen = open)"
        />

        <SettingsView
          v-else-if="section === 'settings'"
          :connected="appState.connected"
          :config="appState.config"
          :stores="appState.stores"
          :switching-store="switchingStore"
          :busy="appState.busy"
          :status-text="displayStatusText"
          :tags="appState.tags"
          :errors="errors"
          @connect="handleConnect"
          @select-store="handleSelectStore"
          @sync="handleSync"
          @rescan="handleRescan"
          @add-tag="tagModalVisible = true"
          @remove-tag="requestRemoveTag"
          @retry-error="handleRetryError"
          @clear-errors="clearErrors"
          @notify="notify"
          @record-error="recordError"
          @request-confirm="(state: ConfirmState) => (confirmState = state)"
        />

        <FileBrowser
          v-else
          ref="fileBrowserRef"
          :section="section"
          :items="items"
          :total="total"
          :start-offset="listStartOffset"
          :loading="loading"
          :loading-more="loadingMore"
          :loading-prev="loadingPrev"
          :connected="appState.connected"
          :search-query="searchQuery"
          :current-path="currentPath"
          :project-root="currentProjectRoot"
          :view-mode="viewMode"
          :sort-field="sortField"
          :sort-desc="sortDesc"
          :selected-paths="selectedPaths"
          :tags-map="tagsMap"
          @select="handleSelect"
          @open-entry="handleOpenEntry"
          @context-menu-item="openItemContextMenu"
          @context-menu-blank="openBlankContextMenu"
          @toggle-sort="handleToggleSortColumn"
          @load-prev="loadList({ prepend: true, silent: false })"
          @load-more="loadList({ append: true, silent: false })"
          @drop-move="handleDropMove"
          @open-settings="navigateTo({ section: 'settings', path: '', tagId: '' })"
          @undelete-entry="(entry: Entry) => requestUndeleteEntries([entry])"
        />

        <!-- Bottom Status Bar -->
        <StatusBar
          v-if="section !== 'notes'"
          :section="section"
          :loaded-count="items.length"
          :total-count="total"
          :selected-entries="selectedEntries"
          :connected="appState.connected"
          :busy="appState.busy"
          :status-text="displayStatusText"
          :last-error="lastError"
          :view-mode="viewMode"
          :current-bucket="appState.config.bucket"
          :project-root="currentProjectRoot"
          :git-count="gitMeta.count"
          :git-total="gitMeta.total"
          :git-account-count="gitMeta.accountCount"
          @download="handleDownload"
          @open-local="(e: Entry) => handleOpenLocal(e.path)"
          @open-settings="navigateTo({ section: 'settings', path: '', tagId: '' })"
          @change-view="setViewMode"
        />
      </main>
    </div>

    <!-- Context Menu -->
    <ContextMenu
      :visible="ctxMenu.visible"
      :x="ctxMenu.x"
      :y="ctxMenu.y"
      :items="ctxMenu.items"
      @select="handleContextAction"
      @select-color="handleQuickDecorateColor"
      @toggle-tag="handleQuickToggleTag"
      @close="ctxMenu.visible = false"
    />

    <!-- Quick Preview Modal -->
    <PreviewModal
      :entry="previewEntry"
      :project-root="section === 'project' ? currentProjectRoot : ''"
      :has-prev="hasPrevPreview"
      :has-next="hasNextPreview"
      @close="previewEntry = null"
      @download="handleDownload"
      @versions="
        (e: Entry) => {
          previewEntry = null;
          versionsEntry = e;
        }
      "
      @prev="stepPreview(-1)"
      @next="stepPreview(1)"
    />

    <!-- Decorate Folder / File Tags Modal -->
    <DecorateModal
      :entry="decorateEntry"
      :tags="appState.tags"
      :submitting="decorateSaving"
      @close="decorateEntry = null"
      @save="handleSaveDecorate"
      @open-add-tag="tagModalVisible = true"
    />

    <!-- Version History Modal -->
    <VersionsModal
      :entry="versionsEntry"
      @close="versionsEntry = null"
      @request-restore="requestRestoreVersion"
    />

    <!-- Add Tag Modal -->
    <TagModal
      :visible="tagModalVisible"
      :submitting="tagSaving"
      @close="tagModalVisible = false"
      @submit="handleCreateTag"
    />

    <!-- Add Sync Directory Modal -->
    <AddSyncModal
      :visible="addSyncOpen"
      :connected="appState.connected"
      :current-bucket="appState.config.bucket"
      :stores="appState.stores"
      :initial-local="addSyncInitialLocal"
      :initial-local-name="addSyncInitialLocalName"
      :initial-cloud-path="addSyncInitialCloudPath"
      :drop-update="addSyncDropUpdate"
      @close="handleAddSyncClose"
      @mapped="handleSyncMapped"
      @select-store="handleSelectStore"
      @open-settings="navigateTo({ section: 'settings', path: '', tagId: '' })"
    />

    <!-- Confirm & Prompt Dialogs -->
    <Dialogs
      :confirm-state="confirmState"
      :prompt-state="promptState"
      @close-confirm="handleCloseConfirm"
      @close-prompt="promptState = null"
    />

    <!-- External Folder Drag-Drop Overlay -->
    <div v-if="externalFolderDragging" class="folder-drop-overlay" aria-live="polite">
      <div class="folder-drop-frame">
        <div class="folder-drop-card">
          <div class="folder-drop-icon">
            <UiIcon name="folderOpen" :size="28" />
          </div>
          <div class="folder-drop-title">拖入文件、文件夹或盘符</div>
          <div class="folder-drop-sub">
            文件将上传到当前云端目录（非目录页将确认传至根目录）；文件夹或盘符将打开同步设置
          </div>
        </div>
      </div>
    </div>

    <!-- Toast Notifications -->
    <div v-if="toasts.length > 0" class="toast-stack" aria-live="polite">
      <div v-for="t in toasts" :key="t.id" class="toast-item" :class="`toast-${t.kind}`">
        <UiIcon
          :name="t.kind === 'error' ? 'alert' : t.kind === 'success' ? 'check' : 'cloud'"
          :size="15"
        />
        <span>{{ t.text }}</span>
      </div>
    </div>
  </div>
</template>

<style scoped>
.app-shell {
  width: 100%;
  height: 100%;
  min-width: 320px;
  display: flex;
  flex-direction: column;
  background: var(--bg-app);
  overflow: hidden;
}

.workspace-body {
  flex: 1;
  min-height: 0;
  display: flex;
  overflow: hidden;
}

.workspace-main {
  flex: 1;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.toast-stack {
  position: fixed;
  right: 16px;
  bottom: 46px;
  z-index: 1400;
  display: flex;
  flex-direction: column;
  gap: 8px;
  pointer-events: none;
  max-width: min(380px, calc(100vw - 32px));
}

.toast-item {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  padding: 9px 14px;
  border-radius: var(--radius-lg);
  background: var(--toast-bg);
  color: #ffffff;
  font-size: 12.5px;
  box-shadow: var(--shadow-popover);
  pointer-events: auto;
}

.toast-success {
  background: var(--toast-success-bg);
}

.toast-error {
  background: var(--toast-error-bg);
}

.folder-drop-overlay {
  position: fixed;
  inset: 0;
  z-index: 1500;
  padding: 14px;
  background: var(--bg-drop-overlay);
  backdrop-filter: blur(2px);
  display: flex;
  pointer-events: none;
}

.folder-drop-frame {
  flex: 1;
  border: 2px dashed var(--accent);
  border-radius: var(--radius-xl);
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 20px;
}

.folder-drop-card {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  padding: 22px 28px;
  border-radius: var(--radius-xl);
  background: var(--bg-elevated);
  border: 1px solid var(--border-selected);
  box-shadow: var(--shadow-modal);
  text-align: center;
  max-width: min(380px, 100%);
}

.folder-drop-icon {
  width: 52px;
  height: 52px;
  border-radius: 12px;
  background: var(--accent-soft);
  color: var(--accent);
  display: flex;
  align-items: center;
  justify-content: center;
}

.folder-drop-title {
  font-size: 15px;
  font-weight: 600;
  color: var(--text-primary);
}

.folder-drop-sub {
  font-size: 12.5px;
  color: var(--text-secondary);
  line-height: 1.45;
}
</style>
