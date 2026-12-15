<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue';
import type { UnlistenFn } from '@tauri-apps/api/event';
import UiIcon from './UiIcon.vue';
import NoteLinkPicker from './notes/NoteLinkPicker.vue';
import NoteHistoryModal from './notes/NoteHistoryModal.vue';
import NoteFindBar from './notes/NoteFindBar.vue';
import RichNoteEditor, { type RichFormatKind } from './notes/RichNoteEditor.vue';
import type { ConfirmState } from './Dialogs.vue';
import { notesApi, onNotesChanged } from '../api/notes';
import { useNoteSaver } from '../composables/useNoteSaver';
import {
  loadPersistedNoteResume,
  savePersistedNoteResume,
  type NotePosition
} from '../composables/useNoteResume';
import {
  countNoteChars,
  extractAutoTitle,
  extractExcerpt,
  extractSearchSnippet,
  formatNoteTime,
  splitHighlightSegments,
  stripMarkdownForSearch
} from '../utils/noteMarkdown';
import { formatDateTime, formatError } from '../utils/format';
import {
  createEmptyNote,
  noteKey,
  sanitizeNoteLinks,
  type Note,
  type NoteIntent,
  type NoteLink,
  type NoteProjectItem
} from '../types/notes';
import type { Tag } from '../types';

const props = defineProps<{
  connected: boolean;
  bucket: string;
  tags: Tag[];
  tagsMap: Map<string, Tag>;
  searchQuery: string;
  activeTagId: string;
  focusMode: boolean;
  intent: NoteIntent | null;
}>();

const emit = defineEmits<{
  'update:focusMode': [val: boolean];
  clearTagFilter: [];
  clearSearch: [];
  openSettings: [];
  openFile: [link: NoteLink];
  openFolder: [path: string];
  openProject: [localPath: string, name: string];
  notify: [text: string, kind?: 'info' | 'success' | 'error'];
  requestConfirm: [state: ConfirmState];
  modalOpenChange: [open: boolean];
}>();

// List & backend state
const notes = ref<Note[]>([]);
const listLoading = ref(false);
const syncError = ref('');
const shortcutRegistered = ref(true);
const showDeleted = ref(false);
const linkFilter = ref<NoteLink | null>(null);
const mobileEditorOpen = ref(false);

// Active draft state
const hasDraft = ref(false);
const selectedKey = ref('');
const editorDocKey = ref('');
const draft = reactive<Note>(createEmptyNote());
const composing = ref(false);
const pastingImage = ref(false);

// Popovers & modals
const formatMenuOpen = ref(false);
const tagPickerOpen = ref(false);
const linkPickerOpen = ref(false);
const historyOpen = ref(false);
const formatAnchorRef = ref<HTMLElement | null>(null);
const tagAnchorRef = ref<HTMLElement | null>(null);
const linkAnchorRef = ref<HTMLElement | null>(null);
const titleInputRef = ref<HTMLInputElement | null>(null);
const richEditorRef = ref<InstanceType<typeof RichNoteEditor> | null>(null);
const editorScrollRef = ref<HTMLElement | null>(null);
const notesWorkspaceRef = ref<HTMLElement | null>(null);
const notesListRef = ref<HTMLElement | null>(null);
const findBarRef = ref<InstanceType<typeof NoteFindBar> | null>(null);

// In-note find state
const findOpen = ref(false);
const findQuery = ref('');
const findActiveIndex = ref(-1);
const findMatchCount = ref(0);
const notePositions = new Map<string, NotePosition>();

// Image & project caches
const imageMap = reactive<Record<string, string>>({});
const loadingImages = new Set<string>();
const failedImages = reactive(new Set<string>());
const projectsCache = ref<NoteProjectItem[]>([]);
let projectsLoadedBucket = '';

let isUnmounted = false;
let listReqSeq = 0;
let docKeySeq = 0;
let changedTimer: number | undefined;
let unlistenNotesChanged: UnlistenFn | null = null;
let lastHandledIntentSeq = 0;
let suppressFilterSync = false;
let filterSyncSeq = 0;

function hasDraftContent(n: Note): boolean {
  return Boolean(n.title.trim() || n.body.trim() || n.links.length > 0);
}

function loadDraftFromNote(note: Note) {
  draft.id = note.id;
  draft.rev = note.rev;
  draft.title = note.title;
  draft.body = note.body;
  draft.tag = note.tag;
  draft.pinned = note.pinned;
  draft.links = sanitizeNoteLinks(note.links || []);
  draft.deleted = note.deleted;
  draft.modified = note.modified;
  draft.device = note.device;
  draft.pending = note.pending;
  draft.conflict = note.conflict;
  hasDraft.value = true;
  selectedKey.value = note.id ? noteKey(note) : '';
  docKeySeq += 1;
  editorDocKey.value = `${note.id || 'new'}:${docKeySeq}`;
}

function clearDraft() {
  closeFindBar(false);
  Object.assign(draft, createEmptyNote());
  hasDraft.value = false;
  selectedKey.value = '';
  saver.reset();
}

const saver = useNoteSaver({
  delayMs: 400,
  getBucket: () => (props.connected ? props.bucket : ''),
  getDraft: () => {
    if (!hasDraft.value) return null;
    if (!draft.id && !hasDraftContent(draft)) return null;
    const resolvedTitle = draft.title.trim() || extractAutoTitle(draft.body);
    return {
      ...draft,
      title: resolvedTitle,
      links: sanitizeNoteLinks(draft.links)
    };
  },
  onSaved(saved, stillDirty) {
    const prevKey = selectedKey.value;
    draft.id = saved.id;
    draft.rev = saved.rev;
    draft.modified = saved.modified;
    draft.device = saved.device;
    draft.pending = saved.pending;
    draft.conflict = saved.conflict;
    if (!stillDirty) {
      draft.deleted = saved.deleted;
    }

    const nextKey = noteKey(saved);
    selectedKey.value = nextKey;

    const listEntry: Note = stillDirty
      ? {
          ...saved,
          title: draft.title.trim() || extractAutoTitle(draft.body),
          body: draft.body,
          tag: draft.tag,
          pinned: draft.pinned,
          links: sanitizeNoteLinks(draft.links),
          deleted: draft.deleted
        }
      : saved;

    const idx = notes.value.findIndex((n) => noteKey(n) === prevKey || noteKey(n) === nextKey);
    if (idx >= 0) {
      const next = [...notes.value];
      next[idx] = listEntry;
      notes.value = next;
    } else {
      notes.value = [listEntry, ...notes.value];
    }
    rememberCurrentPosition();
  },
  onError(msg) {
    emit('notify', `笔记保存失败：${msg}`, 'error');
  }
});

// Derived lists
const activeNotes = computed(() => notes.value.filter((n) => !n.deleted));
const deletedNotes = computed(() => notes.value.filter((n) => n.deleted));
const conflictCount = computed(() => activeNotes.value.filter((n) => n.conflict).length);

const filteredNotes = computed(() => {
  const base = showDeleted.value ? deletedNotes.value : activeNotes.value;
  const q = props.searchQuery.trim().toLowerCase();
  const tagId = props.activeTagId;
  const lf = linkFilter.value;

  const list = base.filter((n) => {
    if (!showDeleted.value && tagId && n.tag !== tagId) return false;
    if (lf && !(n.links || []).some((l) => l.kind === lf.kind && l.path === lf.path)) {
      return false;
    }
    if (!q) return true;
    const tagObj = n.tag ? props.tagsMap.get(n.tag) : undefined;
    if (
      stripMarkdownForSearch(n.title).toLowerCase().includes(q) ||
      stripMarkdownForSearch(n.body).toLowerCase().includes(q) ||
      (n.device || '').toLowerCase().includes(q) ||
      (tagObj && tagObj.name.toLowerCase().includes(q)) ||
      (n.links || []).some(
        (l) => l.name.toLowerCase().includes(q) || l.path.toLowerCase().includes(q)
      )
    ) {
      return true;
    }
    return false;
  });

  return [...list].sort((a, b) => (b.modified || '').localeCompare(a.modified || ''));
});

const pinnedList = computed(() =>
  showDeleted.value ? [] : filteredNotes.value.filter((n) => n.pinned)
);
const regularList = computed(() =>
  showDeleted.value ? filteredNotes.value : filteredNotes.value.filter((n) => !n.pinned)
);

const firstVisibleNote = computed<Note | null>(
  () => pinnedList.value[0] || regularList.value[0] || null
);

const noteGroups = computed(() => {
  const toRow = (item: Note) => ({
    item,
    key: noteKey(item),
    excerpt: getNoteExcerpt(item)
  });
  const groups: Array<{
    id: string;
    label: string;
    pinned: boolean;
    rows: Array<{ item: Note; key: string; excerpt: string }>;
  }> = [];
  if (pinnedList.value.length > 0) {
    groups.push({
      id: 'pinned',
      label: '置顶',
      pinned: true,
      rows: pinnedList.value.map(toRow)
    });
  }
  if (regularList.value.length > 0) {
    groups.push({
      id: 'regular',
      label: pinnedList.value.length > 0 ? '全部笔记' : '',
      pinned: false,
      rows: regularList.value.map(toRow)
    });
  }
  return groups;
});

const siblingConflicts = computed(() => {
  if (!hasDraft.value || !draft.id || !draft.conflict) return [];
  return notes.value.filter(
    (n) => !n.deleted && n.id === draft.id && n.rev !== draft.rev
  );
});

const activeTagFilterObj = computed<Tag | null>(() =>
  props.activeTagId ? props.tagsMap.get(props.activeTagId) || null : null
);

const hasActiveFilters = computed(() =>
  Boolean(props.searchQuery.trim() || (!showDeleted.value && activeTagFilterObj.value) || linkFilter.value)
);

function getNoteExcerpt(item: Note): string {
  const q = props.searchQuery.trim();
  if (q) {
    return extractSearchSnippet(item.body, item.title, q);
  }
  return extractExcerpt(item.body, item.title);
}

function clearAllFilters() {
  linkFilter.value = null;
  if (props.activeTagId) {
    emit('clearTagFilter');
  }
  if (props.searchQuery) {
    emit('clearSearch');
  }
}

function captureCurrentPosition(): NotePosition | null {
  if (!hasDraft.value || !draft.id || draft.deleted) return null;
  const cursor = richEditorRef.value?.getCursorPos() ?? 0;
  const scrollTop = Math.max(0, Math.round(editorScrollRef.value?.scrollTop ?? 0));
  return {
    rev: draft.rev,
    cursor,
    scrollTop
  };
}

function rememberCurrentPosition() {
  const pos = captureCurrentPosition();
  if (!pos) return;
  notePositions.set(draft.id, pos);
  if (props.connected && props.bucket && !showDeleted.value) {
    savePersistedNoteResume(props.bucket, { id: draft.id, ...pos });
  }
}

function isExternalInputFocused(): boolean {
  const active = document.activeElement as HTMLElement | null;
  return Boolean(
    active &&
      (active.tagName === 'INPUT' || active.tagName === 'TEXTAREA' || active.isContentEditable) &&
      !notesWorkspaceRef.value?.contains(active)
  );
}

async function applyRestoredPosition(pos: NotePosition, shouldFocusEditor: boolean) {
  await nextTick();
  if (editorScrollRef.value) {
    editorScrollRef.value.scrollTop = pos.scrollTop;
  }
  if (shouldFocusEditor && !isExternalInputFocused()) {
    richEditorRef.value?.focus({ cursor: pos.cursor, preventScroll: true });
  } else {
    richEditorRef.value?.setCursorPos(pos.cursor);
  }
}

function scrollSelectedRowIntoView() {
  void nextTick(() => {
    const row = notesListRef.value?.querySelector('.note-row.selected') as HTMLElement | null;
    row?.scrollIntoView({ block: 'nearest' });
  });
}

function syncFindHighlight(scroll = true) {
  if (!findOpen.value || isReadOnly.value) {
    findMatchCount.value = 0;
    richEditorRef.value?.setFind('', -1);
    return;
  }
  const count = richEditorRef.value?.setFind(findQuery.value, findActiveIndex.value) ?? 0;
  findMatchCount.value = count;
  if (count === 0) {
    findActiveIndex.value = -1;
    return;
  }
  if (findActiveIndex.value < 0 || findActiveIndex.value >= count) {
    findActiveIndex.value = 0;
    richEditorRef.value?.setFind(findQuery.value, 0);
  }
  if (scroll) {
    void nextTick(() => richEditorRef.value?.scrollToActiveFind());
  }
}

async function openFindBar(presetQuery?: string) {
  if (!hasDraft.value || isReadOnly.value) return;
  if (presetQuery !== undefined) {
    findQuery.value = presetQuery;
  } else {
    const sel = richEditorRef.value?.getSelectedText() || '';
    if (sel) {
      findQuery.value = sel;
    } else if (props.searchQuery.trim()) {
      findQuery.value = props.searchQuery.trim();
    }
  }
  findOpen.value = true;
  findActiveIndex.value = 0;
  await nextTick();
  syncFindHighlight(true);
  findBarRef.value?.focusInput(true);
}

function closeFindBar(restoreFocus = true) {
  if (!findOpen.value) return;
  if (restoreFocus && !isReadOnly.value) {
    richEditorRef.value?.focusAtActiveFind();
  }
  richEditorRef.value?.setFind('', -1);
  findOpen.value = false;
  findActiveIndex.value = -1;
  findMatchCount.value = 0;
}

function stepFindMatch(delta: 1 | -1) {
  const total = findMatchCount.value;
  if (total === 0) {
    findActiveIndex.value = -1;
    return;
  }
  findActiveIndex.value =
    findActiveIndex.value < 0 ? 0 : (findActiveIndex.value + delta + total) % total;
  syncFindHighlight(true);
}

watch(findQuery, () => {
  if (!findOpen.value) return;
  findActiveIndex.value = 0;
  void nextTick(() => syncFindHighlight(true));
});

watch(
  () => draft.body,
  () => {
    if (!findOpen.value) return;
    void nextTick(() => syncFindHighlight(false));
  }
);

function resetEditorScroll() {
  void nextTick(() => {
    if (editorScrollRef.value) {
      editorScrollRef.value.scrollTop = 0;
    }
  });
}

const draftTagObj = computed<Tag | null>(() =>
  draft.tag ? props.tagsMap.get(draft.tag) || null : null
);

const wordCount = computed(() => (hasDraft.value ? countNoteChars(draft.title, draft.body) : 0));

const isReadOnly = computed(() => draft.deleted);

const saveStatusText = computed(() => {
  if (!props.connected || !props.bucket) return '未连接存储桶';
  if (pastingImage.value) return '正在保存截图…';
  if (saver.saveError.value) return '保存失败（内容已保留）';
  if (saver.saving.value) return '正在保存…';
  if (saver.dirty.value) return '未保存更改';
  if (!hasDraft.value) return `${activeNotes.value.length} 篇笔记`;
  if (draft.deleted) return '已删除（只读）';
  if (draft.conflict) return '存在冲突版本';
  if (draft.pending) return '已本地保存 · 待同步';
  if (draft.id) return '已保存并同步';
  return '新笔记';
});

const shortcutHintText = computed(() =>
  shortcutRegistered.value
    ? '全局随手记：Ctrl+Alt+N'
    : '随手记快捷键被占用，可从托盘图标打开'
);

watch(historyOpen, (open) => {
  emit('modalOpenChange', open);
});

// Image loader
function requestLoadImage(hash: string) {
  if (!props.bucket || !hash) return;
  if (imageMap[hash] || loadingImages.has(hash) || failedImages.has(hash)) return;
  loadingImages.add(hash);
  void notesApi
    .readImage(props.bucket, hash)
    .then((dataUrl) => {
      if (isUnmounted) return;
      if (typeof dataUrl === 'string' && dataUrl.startsWith('data:image/')) {
        imageMap[hash] = dataUrl;
      } else {
        failedImages.add(hash);
      }
    })
    .catch(() => {
      if (!isUnmounted) failedImages.add(hash);
    })
    .finally(() => {
      loadingImages.delete(hash);
    });
}

// Fetch list
async function loadNotes(silent = false): Promise<void> {
  if (!props.connected || !props.bucket) {
    notes.value = [];
    syncError.value = '';
    clearDraft();
    return;
  }

  const seq = ++listReqSeq;
  if (!silent) listLoading.value = true;

  try {
    const res = await notesApi.list(props.bucket);
    if (isUnmounted || seq !== listReqSeq) return;

    const incoming = Array.isArray(res?.notes) ? res.notes : [];
    syncError.value = res?.error || '';
    shortcutRegistered.value = res?.shortcut !== false;

    const editingProtected = hasDraft.value && (saver.dirty.value || saver.saving.value);

    if (editingProtected) {
      // Never overwrite active draft; merge list while keeping draft visible
      const merged = [...incoming];
      if (draft.id) {
        const idx = merged.findIndex(
          (n) => n.id === draft.id && n.rev === draft.rev
        );
        const draftCopy: Note = {
          ...draft,
          title: draft.title.trim() || extractAutoTitle(draft.body),
          links: sanitizeNoteLinks(draft.links)
        };
        if (idx >= 0) {
          merged[idx] = draftCopy;
        } else {
          merged.unshift(draftCopy);
        }
      }
      notes.value = merged;
      return;
    }

    notes.value = incoming;

    if (hasDraft.value && draft.id) {
      const exact = incoming.find((n) => n.id === draft.id && n.rev === draft.rev);
      if (exact) {
        draft.pending = exact.pending;
        draft.conflict = exact.conflict;
      } else {
        const sameId = incoming.filter((n) => n.id === draft.id && n.deleted === draft.deleted);
        if (sameId.length > 0) {
          const newest = [...sameId].sort((a, b) =>
            (b.modified || '').localeCompare(a.modified || '')
          )[0];
          loadDraftFromNote(newest);
        } else if (!showDeleted.value) {
          const first = firstVisibleNote.value;
          if (first) loadDraftFromNote(first);
          else clearDraft();
        }
      }
    } else if (!hasDraft.value) {
      const canRestore =
        !showDeleted.value &&
        !props.activeTagId &&
        !props.searchQuery.trim() &&
        !linkFilter.value &&
        !(props.intent && props.intent.seq !== lastHandledIntentSeq);

      let restored = false;
      if (canRestore) {
        const persisted = loadPersistedNoteResume(props.bucket);
        if (persisted) {
          const target =
            filteredNotes.value.find((n) => n.id === persisted.id && n.rev === persisted.rev) ||
            filteredNotes.value.find((n) => n.id === persisted.id) ||
            null;
          if (target) {
            loadDraftFromNote(target);
            if (target.rev === persisted.rev) {
              notePositions.set(target.id, persisted);
              void applyRestoredPosition(persisted, true);
            } else {
              resetEditorScroll();
            }
            scrollSelectedRowIntoView();
            restored = true;
          }
        }
      }

      if (!restored) {
        const first = firstVisibleNote.value;
        if (first) {
          loadDraftFromNote(first);
        }
      }
    }
  } catch (err) {
    if (isUnmounted || seq !== listReqSeq) return;
    syncError.value = formatError(err);
  } finally {
    if (seq === listReqSeq) listLoading.value = false;
  }
}

async function flush(): Promise<boolean> {
  if (pastingImage.value) {
    emit('notify', '正在保存截图，请稍候', 'info');
    return false;
  }
  if (!hasDraft.value) return true;
  if (!draft.id && !hasDraftContent(draft)) {
    saver.reset();
    return true;
  }
  if (!saver.dirty.value && !saver.saving.value) {
    rememberCurrentPosition();
    return true;
  }
  return saver.flush();
}

async function refresh(): Promise<void> {
  await loadNotes(false);
}

defineExpose({ flush, refresh });

// Draft interactions
async function selectNote(note: Note) {
  const globalQ = props.searchQuery.trim();
  const bodyMatchesGlobal = Boolean(
    globalQ &&
      !note.deleted &&
      stripMarkdownForSearch(note.body).toLowerCase().includes(globalQ.toLowerCase())
  );

  if (hasDraft.value && selectedKey.value === noteKey(note)) {
    mobileEditorOpen.value = true;
    if (bodyMatchesGlobal) {
      await openFindBar(globalQ);
    }
    return;
  }

  closeFindBar(false);
  const ok = await flush();
  if (!ok) return;

  formatMenuOpen.value = false;
  tagPickerOpen.value = false;
  linkPickerOpen.value = false;
  saver.reset();
  loadDraftFromNote(note);
  mobileEditorOpen.value = true;
  if (note.deleted) {
    resetEditorScroll();
    return;
  }

  if (bodyMatchesGlobal) {
    resetEditorScroll();
    await openFindBar(globalQ);
    rememberCurrentPosition();
    return;
  }

  const mem = notePositions.get(note.id);
  if (mem && mem.rev === note.rev) {
    await applyRestoredPosition(mem, true);
  } else {
    await nextTick();
    if (editorScrollRef.value) {
      editorScrollRef.value.scrollTop = 0;
    }
    richEditorRef.value?.setCursorPos(0);
  }
  rememberCurrentPosition();
}

async function createNewNote(initialLinks: NoteLink[] = []) {
  if (!props.connected || !props.bucket) return;
  closeFindBar(false);
  const ok = await flush();
  if (!ok) return;

  showDeleted.value = false;
  if (initialLinks.length === 0) {
    if (linkFilter.value) {
      suppressFilterSync = true;
      linkFilter.value = null;
    }
    if (props.searchQuery) {
      suppressFilterSync = true;
      emit('clearSearch');
    }
  }
  formatMenuOpen.value = false;
  tagPickerOpen.value = false;
  linkPickerOpen.value = false;
  saver.reset();

  const fresh = createEmptyNote(initialLinks);
  if (props.activeTagId) {
    fresh.tag = props.activeTagId;
  }
  loadDraftFromNote(fresh);
  mobileEditorOpen.value = true;

  if (initialLinks.length > 0) {
    saver.scheduleSave();
  }

  await nextTick();
  if (editorScrollRef.value) {
    editorScrollRef.value.scrollTop = 0;
  }
  richEditorRef.value?.focus();
}

function onDraftEdit() {
  if (!hasDraft.value || isReadOnly.value) return;
  if (!draft.id && !hasDraftContent(draft)) {
    saver.reset();
    return;
  }
  saver.scheduleSave();
}

function selectDraftTag(tagId: string) {
  if (!hasDraft.value || isReadOnly.value) return;
  draft.tag = draft.tag === tagId ? '' : tagId;
  tagPickerOpen.value = false;
  onDraftEdit();
}

function toggleDraftPin() {
  if (!hasDraft.value || isReadOnly.value) return;
  draft.pinned = !draft.pinned;
  onDraftEdit();
}

function toggleDraftLink(link: NoteLink) {
  if (!hasDraft.value || isReadOnly.value) return;
  const idx = draft.links.findIndex((l) => l.kind === link.kind && l.path === link.path);
  if (idx >= 0) {
    draft.links = draft.links.filter((_, i) => i !== idx);
  } else {
    draft.links = sanitizeNoteLinks([...draft.links, link]);
  }
  onDraftEdit();
}

function removeDraftLink(link: NoteLink) {
  if (!hasDraft.value || isReadOnly.value) return;
  draft.links = draft.links.filter((l) => !(l.kind === link.kind && l.path === link.path));
  onDraftEdit();
}

async function openNoteLink(link: NoteLink) {
  if (link.kind === 'file') {
    emit('openFile', link);
    return;
  }
  if (link.kind === 'folder') {
    const ok = await flush();
    if (!ok) return;
    emit('openFolder', link.path);
    return;
  }
  // Project link: resolve local path via notesApi.projects()
  try {
    if (projectsLoadedBucket !== props.bucket || projectsCache.value.length === 0) {
      const list = await notesApi.projects(props.bucket);
      projectsCache.value = Array.isArray(list) ? list : [];
      projectsLoadedBucket = props.bucket;
    }
    const found = projectsCache.value.find((p) => p.path === link.path);
    if (!found || !found.local) {
      emit('notify', `项目「${link.name}」在本机未找到本地目录`, 'info');
      return;
    }
    const ok = await flush();
    if (!ok) return;
    emit('openProject', found.local, link.name);
  } catch (err) {
    emit('notify', `打开关联项目失败：${formatError(err)}`, 'error');
  }
}

async function handleDeleteCurrent() {
  if (!hasDraft.value || !draft.id) {
    clearDraft();
    return;
  }
  const ok = await flush();
  if (!ok) return;

  try {
    const saved = await notesApi.save(props.bucket, {
      ...draft,
      deleted: true,
      links: sanitizeNoteLinks(draft.links)
    });
    saver.reset();
    closeFindBar(false);
    notePositions.delete(draft.id);
    const prevKey = selectedKey.value;
    notes.value = notes.value.map((n) => (noteKey(n) === prevKey ? saved : n));
    emit('notify', '笔记已移至已删除', 'success');
    const next = firstVisibleNote.value;
    if (next) {
      loadDraftFromNote(next);
      resetEditorScroll();
    } else {
      clearDraft();
    }
  } catch (err) {
    emit('notify', `删除笔记失败：${formatError(err)}`, 'error');
  }
}

async function handleRestoreCurrent() {
  if (!hasDraft.value || !draft.id) return;
  try {
    const saved = await notesApi.save(props.bucket, {
      ...draft,
      deleted: false,
      links: sanitizeNoteLinks(draft.links)
    });
    saver.reset();
    closeFindBar(false);
    notePositions.delete(draft.id);
    const prevKey = selectedKey.value;
    notes.value = notes.value.map((n) => (noteKey(n) === prevKey ? saved : n));
    showDeleted.value = false;
    loadDraftFromNote(saved);
    emit('notify', '已恢复笔记', 'success');
  } catch (err) {
    emit('notify', `恢复笔记失败：${formatError(err)}`, 'error');
  }
}

function requestResolveConflict() {
  if (!hasDraft.value || !draft.id || !draft.conflict) return;
  emit('requestConfirm', {
    title: '解决笔记冲突',
    message: `确认保留当前版本并覆盖「${draft.title || '无标题笔记'}」的其余冲突副本吗？`,
    detail: `当前版本来自 ${draft.device || '当前设备'}（${formatDateTime(draft.modified)}）。其余冲突副本将被归档到历史版本。`,
    confirmText: '保留此版本',
    onConfirm: async () => {
      const ok = await flush();
      if (!ok) return;
      try {
        const resolved = await notesApi.resolve(props.bucket, {
          ...draft,
          title: draft.title.trim() || extractAutoTitle(draft.body),
          links: sanitizeNoteLinks(draft.links)
        });
        saver.reset();
        notes.value = [
          resolved,
          ...notes.value.filter((n) => n.id !== resolved.id)
        ];
        loadDraftFromNote(resolved);
        emit('notify', '冲突已解决，已保留当前版本', 'success');
      } catch (err) {
        emit('notify', `解决冲突失败：${formatError(err)}`, 'error');
      }
    }
  });
}

async function handleRestoreHistoryVersion(version: Note) {
  if (!hasDraft.value || !draft.id) return;
  const ok = await flush();
  if (!ok) return;

  try {
    const restored = await notesApi.restore(props.bucket, {
      ...draft,
      title: version.title,
      body: version.body,
      tag: version.tag,
      pinned: version.pinned,
      links: sanitizeNoteLinks(version.links || []),
      deleted: false
    });
    historyOpen.value = false;
    saver.reset();
    closeFindBar(false);
    notePositions.delete(draft.id);
    const prevKey = selectedKey.value;
    notes.value = notes.value.map((n) => (noteKey(n) === prevKey ? restored : n));
    showDeleted.value = false;
    loadDraftFromNote(restored);
    emit('notify', '已从历史版本恢复并另存为新版本', 'success');
  } catch (err) {
    emit('notify', `恢复历史版本失败：${formatError(err)}`, 'error');
  }
}

// Editor helpers: body updates, formatting, image cache, title enter
function onBodyUpdate(nextBody: string) {
  if (!hasDraft.value || isReadOnly.value) return;
  draft.body = nextBody;
  onDraftEdit();
}

function onImageCached(hash: string, dataUrl: string) {
  imageMap[hash] = dataUrl;
  failedImages.delete(hash);
}

function onPasteError(msg: string) {
  emit('notify', `粘贴图片失败：${msg}`, 'error');
}

function applyFormat(kind: RichFormatKind) {
  formatMenuOpen.value = false;
  if (!hasDraft.value || isReadOnly.value) return;
  richEditorRef.value?.applyFormat(kind);
}

function handleTitleKeyDown(e: KeyboardEvent) {
  if (composing.value || e.isComposing || e.keyCode === 229) return;
  if (e.key === 'Enter' && !e.shiftKey && !e.ctrlKey && !e.altKey && !e.metaKey) {
    if (isReadOnly.value) return;
    e.preventDefault();
    richEditorRef.value?.focus();
  }
}

async function toggleDeletedView() {
  closeFindBar(false);
  const ok = await flush();
  if (!ok) return;
  showDeleted.value = !showDeleted.value;
  saver.reset();
  const first = firstVisibleNote.value;
  if (first) {
    loadDraftFromNote(first);
    resetEditorScroll();
  } else {
    clearDraft();
  }
}

function clearLinkFilter() {
  linkFilter.value = null;
}

async function syncSelectionToFilter() {
  if (
    hasDraft.value &&
    selectedKey.value &&
    filteredNotes.value.some((n) => noteKey(n) === selectedKey.value)
  ) {
    return;
  }
  const seq = ++filterSyncSeq;
  const ok = await flush();
  if (!ok || isUnmounted || seq !== filterSyncSeq) return;

  if (
    hasDraft.value &&
    selectedKey.value &&
    filteredNotes.value.some((n) => noteKey(n) === selectedKey.value)
  ) {
    return;
  }

  const first = firstVisibleNote.value;
  if (first) {
    closeFindBar(false);
    saver.reset();
    loadDraftFromNote(first);
    resetEditorScroll();
  } else {
    clearDraft();
  }
}

watch(
  () => [props.searchQuery, props.activeTagId, linkFilter.value] as const,
  () => {
    if (suppressFilterSync) {
      suppressFilterSync = false;
      return;
    }
    void syncSelectionToFilter();
  }
);

// Intent handling from File / Git context menus
async function applyIntent(intent: NoteIntent | null) {
  if (!intent || intent.seq === lastHandledIntentSeq) return;
  lastHandledIntentSeq = intent.seq;

  if (intent.action === 'create') {
    linkFilter.value = null;
    await createNewNote([intent.link]);
  } else if (intent.action === 'filter') {
    showDeleted.value = false;
    linkFilter.value = intent.link;
    const ok = await flush();
    if (!ok) return;
    await nextTick();
    const first = firstVisibleNote.value;
    if (first) {
      closeFindBar(false);
      saver.reset();
      loadDraftFromNote(first);
      resetEditorScroll();
    } else {
      clearDraft();
    }
  }
}

watch(
  () => props.intent,
  (next) => {
    if (next) void applyIntent(next);
  }
);

watch(
  () => [props.connected, props.bucket] as const,
  async () => {
    notePositions.clear();
    closeFindBar(false);
    projectsLoadedBucket = '';
    projectsCache.value = [];
    await loadNotes(false);
  }
);

// Global listeners for popovers, shortcuts & Esc focus exit
function onDocMouseDown(e: MouseEvent) {
  const target = e.target as Node | null;
  if (formatMenuOpen.value && formatAnchorRef.value && !formatAnchorRef.value.contains(target)) {
    formatMenuOpen.value = false;
  }
  if (tagPickerOpen.value && tagAnchorRef.value && !tagAnchorRef.value.contains(target)) {
    tagPickerOpen.value = false;
  }
  if (linkPickerOpen.value && linkAnchorRef.value && !linkAnchorRef.value.contains(target)) {
    linkPickerOpen.value = false;
  }
}

function onDocKeyDown(e: KeyboardEvent) {
  if (composing.value || e.isComposing || e.keyCode === 229) return;
  if (document.querySelector('dialog[data-note-image-lightbox][open]')) return;
  if (e.key === 'Escape') {
    if (formatMenuOpen.value) {
      e.preventDefault();
      formatMenuOpen.value = false;
      return;
    }
    if (tagPickerOpen.value) {
      e.preventDefault();
      tagPickerOpen.value = false;
      return;
    }
    if (linkPickerOpen.value) {
      e.preventDefault();
      linkPickerOpen.value = false;
      return;
    }
    if (findOpen.value) {
      e.preventDefault();
      closeFindBar(true);
      return;
    }
    if (props.focusMode && !historyOpen.value) {
      e.preventDefault();
      emit('update:focusMode', false);
    }
    return;
  }

  // Do not hijack shortcuts when a modal/dialog is open
  if (historyOpen.value || document.querySelector('[role="dialog"], .modal-backdrop, .dialog-backdrop')) {
    return;
  }

  // Do not hijack shortcuts when focus is in an input outside NotesView (e.g. TopNavBar search)
  const target = e.target as HTMLElement | null;
  if (
    target &&
    (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.isContentEditable) &&
    !notesWorkspaceRef.value?.contains(target)
  ) {
    return;
  }

  if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey) {
    const k = e.key.toLowerCase();
    if (k === 'n') {
      if (!props.connected || !props.bucket) return;
      e.preventDefault();
      void createNewNote([]);
      return;
    }
    if (k === 's') {
      if (!hasDraft.value || isReadOnly.value) return;
      e.preventDefault();
      void flush();
      return;
    }
    if (k === 'f') {
      if (!hasDraft.value || isReadOnly.value) return;
      e.preventDefault();
      void openFindBar();
    }
  }
}

function onBeforeUnload() {
  void flush();
}

onMounted(async () => {
  isUnmounted = false;
  window.addEventListener('mousedown', onDocMouseDown, true);
  window.addEventListener('keydown', onDocKeyDown);
  window.addEventListener('beforeunload', onBeforeUnload);

  try {
    const fn = await onNotesChanged((changedBucket) => {
      if (changedBucket && props.bucket && changedBucket !== props.bucket) return;
      window.clearTimeout(changedTimer);
      changedTimer = window.setTimeout(() => {
        if (!isUnmounted) void loadNotes(true);
      }, 150);
    });
    if (isUnmounted) fn();
    else unlistenNotesChanged = fn;
  } catch {
    // Non-Tauri fallback
  }

  await loadNotes(false);
  if (props.intent) {
    await applyIntent(props.intent);
  }
});

onBeforeUnmount(() => {
  rememberCurrentPosition();
  isUnmounted = true;
  window.removeEventListener('mousedown', onDocMouseDown, true);
  window.removeEventListener('keydown', onDocKeyDown);
  window.removeEventListener('beforeunload', onBeforeUnload);
  window.clearTimeout(changedTimer);
  if (unlistenNotesChanged) {
    unlistenNotesChanged();
    unlistenNotesChanged = null;
  }
  emit('modalOpenChange', false);
});
</script>

<template>
  <section
    ref="notesWorkspaceRef"
    class="notes-workspace"
    :class="{ 'focus-mode': focusMode, 'mobile-editor': mobileEditorOpen }"
  >
    <!-- Unconnected State -->
    <div v-if="!connected || !bucket" class="notes-unconnected">
      <UiIcon name="cloudOff" :size="36" class="unconnected-icon" />
      <h2 class="unconnected-title">尚未连接 OSS 存储桶</h2>
      <p class="unconnected-sub">连接存储桶后即可使用云端同步笔记、随手记与文件关联功能。</p>
      <button type="button" class="btn btn-primary btn-sm" @click="emit('openSettings')">
        <UiIcon name="settings" :size="14" />
        <span>前往设置连接</span>
      </button>
    </div>

    <!-- Main 2-Pane Notes Layout (List + Editor) -->
    <template v-else>
      <div class="notes-body">
        <!-- Middle Pane: Notes List -->
        <aside class="notes-pane" aria-label="笔记列表">
          <div class="notes-header">
            <div class="notes-header-title">
              <h2>{{ showDeleted ? '已删除' : '笔记' }}</h2>
              <span class="notes-count">{{ filteredNotes.length }}</span>
            </div>

            <div class="notes-header-actions">
              <button
                type="button"
                class="hdr-icon-btn"
                :class="{ active: showDeleted }"
                :title="showDeleted ? '返回笔记列表' : `查看已删除笔记 (${deletedNotes.length})`"
                @click="toggleDeletedView"
              >
                <UiIcon name="trash" :size="14" />
                <span v-if="deletedNotes.length > 0 && !showDeleted" class="mini-badge">
                  {{ deletedNotes.length }}
                </span>
              </button>

              <button
                type="button"
                class="btn btn-primary btn-sm new-note-btn"
                title="新建笔记 (Ctrl+N)"
                @click="createNewNote([])"
              >
                <UiIcon name="plus" :size="13" />
                <span>新建</span>
              </button>
            </div>
          </div>

          <!-- Active Filter Chips -->
          <div v-if="(activeTagFilterObj && !showDeleted) || linkFilter" class="filter-bar">
            <button
              v-if="activeTagFilterObj && !showDeleted"
              type="button"
              class="filter-chip"
              title="点击清除标签筛选"
              @click="emit('clearTagFilter')"
            >
              <span class="tag-dot" :style="{ backgroundColor: activeTagFilterObj.color }" />
              <span class="filter-chip-text">{{ activeTagFilterObj.name }}</span>
              <UiIcon name="close" :size="11" />
            </button>

            <button
              v-if="linkFilter"
              type="button"
              class="filter-chip"
              :title="`当前筛选关联：${linkFilter.name}（点击返回全部）`"
              @click="clearLinkFilter"
            >
              <UiIcon
                :name="linkFilter.kind === 'project' ? 'gitBranch' : linkFilter.kind === 'folder' ? 'folder' : 'file'"
                :size="11"
              />
              <span class="filter-chip-text">{{ linkFilter.name }}</span>
              <UiIcon name="close" :size="11" />
            </button>
          </div>

          <!-- Sync Error Banner -->
          <div v-if="syncError" class="sync-error-bar" role="alert">
            <UiIcon name="alert" :size="13" />
            <span class="sync-error-text" :title="syncError">{{ syncError }}</span>
            <button type="button" class="sync-retry-btn" @click="loadNotes(false)">重试</button>
          </div>

          <!-- Notes List -->
          <div ref="notesListRef" class="notes-list">
            <div v-if="listLoading && notes.length === 0" class="empty-list">
              <span class="spinner" />
              <span>正在加载笔记…</span>
            </div>

            <div v-else-if="filteredNotes.length === 0" class="empty-list">
              <span>
                {{
                  showDeleted
                    ? '暂无已删除笔记'
                    : linkFilter
                      ? `暂无与「${linkFilter.name}」关联的笔记`
                      : searchQuery || activeTagFilterObj
                        ? '没有匹配的笔记'
                        : '还没有笔记，点击上方“新建”开始记录'
                }}
              </span>
              <button
                v-if="hasActiveFilters"
                type="button"
                class="btn btn-secondary btn-sm"
                @click="clearAllFilters"
              >
                清除筛选
              </button>
              <button
                v-else-if="!showDeleted"
                type="button"
                class="btn btn-secondary btn-sm"
                @click="createNewNote([])"
              >
                <UiIcon name="plus" :size="13" />
                <span>新建第一篇笔记</span>
              </button>
            </div>

            <template v-else>
              <template v-for="group in noteGroups" :key="group.id">
                <div v-if="group.label" class="list-group-label">
                  <UiIcon v-if="group.pinned" name="pin" :size="11" />
                  <span>{{ group.label }}</span>
                </div>
                <button
                  v-for="row in group.rows"
                  :key="row.key"
                  v-memo="[
                    row.item,
                    selectedKey === row.key,
                    searchQuery,
                    row.item.tag ? tagsMap.get(row.item.tag) : null
                  ]"
                  type="button"
                  class="note-row"
                  :class="{ selected: selectedKey === row.key }"
                  @click="selectNote(row.item)"
                >
                  <div class="note-row-top">
                    <span class="note-row-title">
                      <template
                        v-for="(seg, idx) in splitHighlightSegments(row.item.title || '无标题笔记', searchQuery)"
                        :key="idx"
                      >
                        <mark v-if="seg.match" class="search-hl">{{ seg.text }}</mark>
                        <template v-else>{{ seg.text }}</template>
                      </template>
                    </span>
                    <div class="note-row-meta">
                      <span
                        v-if="row.item.tag && tagsMap.get(row.item.tag)"
                        class="tag-dot"
                        :style="{ backgroundColor: tagsMap.get(row.item.tag)?.color }"
                      />
                      <span v-if="row.item.conflict" class="row-badge badge-conflict">冲突</span>
                      <span v-else-if="row.item.pending" class="row-dot-pending" title="待同步" />
                      <span class="note-row-time">{{ formatNoteTime(row.item.modified) }}</span>
                    </div>
                  </div>
                  <div v-if="row.excerpt" class="note-row-excerpt">
                    <template
                      v-for="(seg, idx) in splitHighlightSegments(row.excerpt, searchQuery)"
                      :key="idx"
                    >
                      <mark v-if="seg.match" class="search-hl">{{ seg.text }}</mark>
                      <template v-else>{{ seg.text }}</template>
                    </template>
                  </div>
                  <div v-else-if="!row.item.body.trim()" class="note-row-excerpt note-row-excerpt-muted">
                    （无正文）
                  </div>
                  <div v-if="row.item.conflict && row.item.device" class="note-row-device">
                    来源设备：{{ row.item.device }}
                  </div>
                </button>
              </template>
            </template>
          </div>
        </aside>

        <!-- Right Pane: Editor & Preview -->
        <section class="editor-pane" aria-label="笔记编辑区">
          <div v-if="!hasDraft" class="editor-empty">
            <UiIcon name="note" :size="32" class="editor-empty-icon" />
            <p class="editor-empty-text">
              {{ hasActiveFilters ? '当前筛选下没有匹配的笔记' : '选择一篇笔记查看，或新建笔记开始记录' }}
            </p>
            <div class="editor-empty-actions">
              <button
                v-if="hasActiveFilters"
                type="button"
                class="btn btn-secondary btn-sm"
                @click="clearAllFilters"
              >
                清除筛选
              </button>
              <button
                type="button"
                class="btn btn-primary btn-sm"
                title="新建笔记 (Ctrl+N)"
                @click="createNewNote([])"
              >
                <UiIcon name="plus" :size="14" />
                <span>新建笔记</span>
              </button>
            </div>
          </div>

          <template v-else>
            <!-- Editor Toolbar -->
            <div class="editor-toolbar">
              <div class="toolbar-left">
                <button
                  type="button"
                  class="tool-btn mobile-back-btn"
                  title="返回笔记列表"
                  @click="
                    mobileEditorOpen = false;
                    emit('update:focusMode', false);
                  "
                >
                  <UiIcon name="back" :size="14" />
                  <span>列表</span>
                </button>

                <!-- Format Menu -->
                <div v-if="!isReadOnly" ref="formatAnchorRef" class="popover-anchor">
                  <button
                    type="button"
                    class="tool-btn"
                    :class="{ active: formatMenuOpen }"
                    title="文本格式与列表"
                    @mousedown.prevent
                    @click="
                      formatMenuOpen = !formatMenuOpen;
                      tagPickerOpen = false;
                      linkPickerOpen = false;
                    "
                  >
                    <UiIcon name="listChecks" :size="14" />
                    <span class="btn-label">格式</span>
                    <UiIcon name="chevronDown" :size="11" />
                  </button>
                  <div v-if="formatMenuOpen" class="mini-popover format-popover" role="menu">
                    <button
                      type="button"
                      class="mini-popover-item"
                      title="加粗 (Ctrl+B)"
                      @mousedown.prevent
                      @click="applyFormat('bold')"
                    >
                      <span class="fmt-glyph fmt-bold">B</span>
                      <span class="mini-popover-label">加粗</span>
                      <span class="fmt-kbd">Ctrl+B</span>
                    </button>
                    <button
                      type="button"
                      class="mini-popover-item"
                      title="斜体 (Ctrl+I)"
                      @mousedown.prevent
                      @click="applyFormat('italic')"
                    >
                      <span class="fmt-glyph fmt-italic">I</span>
                      <span class="mini-popover-label">斜体</span>
                      <span class="fmt-kbd">Ctrl+I</span>
                    </button>
                    <button
                      type="button"
                      class="mini-popover-item"
                      title="行内代码"
                      @mousedown.prevent
                      @click="applyFormat('code')"
                    >
                      <span class="fmt-glyph fmt-code">&lt;/&gt;</span>
                      <span class="mini-popover-label">行内代码</span>
                      <span class="fmt-kbd">` `</span>
                    </button>
                    <div class="mini-popover-sep" />
                    <button
                      type="button"
                      class="mini-popover-item"
                      title="二级标题"
                      @mousedown.prevent
                      @click="applyFormat('heading')"
                    >
                      <span class="fmt-glyph">H</span>
                      <span class="mini-popover-label">标题</span>
                      <span class="fmt-kbd">##</span>
                    </button>
                    <button
                      type="button"
                      class="mini-popover-item"
                      title="无序列表"
                      @mousedown.prevent
                      @click="applyFormat('bullet')"
                    >
                      <span class="fmt-glyph">•</span>
                      <span class="mini-popover-label">无序列表</span>
                      <span class="fmt-kbd">-</span>
                    </button>
                    <button
                      type="button"
                      class="mini-popover-item"
                      title="有序列表"
                      @mousedown.prevent
                      @click="applyFormat('ordered')"
                    >
                      <span class="fmt-glyph">1.</span>
                      <span class="mini-popover-label">有序列表</span>
                      <span class="fmt-kbd">1.</span>
                    </button>
                    <button
                      type="button"
                      class="mini-popover-item"
                      title="待办清单"
                      @mousedown.prevent
                      @click="applyFormat('checklist')"
                    >
                      <span class="fmt-glyph">☑</span>
                      <span class="mini-popover-label">待办清单</span>
                      <span class="fmt-kbd">[ ]</span>
                    </button>
                    <div class="mini-popover-sep" />
                    <button
                      type="button"
                      class="mini-popover-item"
                      title="引用"
                      @mousedown.prevent
                      @click="applyFormat('blockquote')"
                    >
                      <span class="fmt-glyph">“</span>
                      <span class="mini-popover-label">引用</span>
                      <span class="fmt-kbd">&gt;</span>
                    </button>
                    <button
                      type="button"
                      class="mini-popover-item"
                      title="代码块"
                      @mousedown.prevent
                      @click="applyFormat('codeBlock')"
                    >
                      <span class="fmt-glyph fmt-code">{ }</span>
                      <span class="mini-popover-label">代码块</span>
                      <span class="fmt-kbd">```</span>
                    </button>
                  </div>
                </div>

                <!-- Tag Picker -->
                <div v-if="!isReadOnly" ref="tagAnchorRef" class="popover-anchor">
                  <button
                    type="button"
                    class="tool-btn"
                    :class="{ active: Boolean(draftTagObj) }"
                    title="设置颜色标签"
                    @click="
                      tagPickerOpen = !tagPickerOpen;
                      formatMenuOpen = false;
                      linkPickerOpen = false;
                    "
                  >
                    <span
                      v-if="draftTagObj"
                      class="tag-dot"
                      :style="{ backgroundColor: draftTagObj.color }"
                    />
                    <UiIcon v-else name="tag" :size="14" />
                    <span class="btn-label">{{ draftTagObj ? draftTagObj.name : '标签' }}</span>
                  </button>
                  <div v-if="tagPickerOpen" class="mini-popover" role="menu">
                    <div v-if="tags.length === 0" class="mini-popover-empty">暂无标签，请在侧栏新建</div>
                    <button
                      v-for="t in tags"
                      :key="t.id"
                      type="button"
                      class="mini-popover-item"
                      :class="{ selected: draft.tag === t.id }"
                      @click="selectDraftTag(t.id)"
                    >
                      <span class="tag-dot" :style="{ backgroundColor: t.color }" />
                      <span class="mini-popover-label">{{ t.name }}</span>
                      <UiIcon v-if="draft.tag === t.id" name="check" :size="13" class="check-accent" />
                    </button>
                    <button
                      v-if="draft.tag"
                      type="button"
                      class="mini-popover-item mini-popover-clear"
                      @click="selectDraftTag(draft.tag)"
                    >
                      <span>清除标签</span>
                    </button>
                  </div>
                </div>
              </div>

              <div class="toolbar-right">
                <!-- Pin -->
                <button
                  v-if="!isReadOnly"
                  type="button"
                  class="tool-btn tool-icon-only"
                  :class="{ active: draft.pinned }"
                  :title="draft.pinned ? '取消置顶' : '置顶笔记'"
                  @click="toggleDraftPin"
                >
                  <UiIcon name="pin" :size="14" />
                </button>

                <!-- Link Picker -->
                <div v-if="!isReadOnly" ref="linkAnchorRef" class="popover-anchor">
                  <button
                    type="button"
                    class="tool-btn"
                    :class="{ active: linkPickerOpen || draft.links.length > 0, 'tool-icon-only': draft.links.length === 0 }"
                    title="关联当前桶文件、文件夹或项目"
                    @click="
                      linkPickerOpen = !linkPickerOpen;
                      formatMenuOpen = false;
                      tagPickerOpen = false;
                    "
                  >
                    <UiIcon name="link" :size="14" />
                    <span v-if="draft.links.length > 0" class="tool-count">{{ draft.links.length }}</span>
                  </button>
                  <NoteLinkPicker
                    :open="linkPickerOpen"
                    :bucket="bucket"
                    :existing-links="draft.links"
                    @toggle-link="toggleDraftLink"
                    @close="linkPickerOpen = false"
                  />
                </div>

                <!-- History -->
                <button
                  v-if="draft.id"
                  type="button"
                  class="tool-btn tool-icon-only"
                  title="查看并恢复历史版本"
                  @click="historyOpen = true"
                >
                  <UiIcon name="history" :size="14" />
                </button>

                <!-- Focus Mode -->
                <button
                  type="button"
                  class="tool-btn tool-icon-only"
                  :class="{ active: focusMode }"
                  :title="focusMode ? '退出专注模式 (Esc)' : '专注模式（收起两侧栏）'"
                  @click="emit('update:focusMode', !focusMode)"
                >
                  <UiIcon name="focus" :size="14" />
                </button>

                <!-- Delete / Restore -->
                <button
                  v-if="draft.deleted"
                  type="button"
                  class="tool-btn tool-accent"
                  title="恢复此笔记"
                  @click="handleRestoreCurrent"
                >
                  <UiIcon name="restore" :size="14" />
                  <span class="btn-label">恢复</span>
                </button>
                <button
                  v-else
                  type="button"
                  class="tool-btn tool-icon-only tool-danger"
                  title="删除此笔记"
                  @click="handleDeleteCurrent"
                >
                  <UiIcon name="delete" :size="14" />
                </button>
              </div>
            </div>

            <!-- In-Note Find Bar -->
            <NoteFindBar
              v-if="findOpen && !isReadOnly"
              ref="findBarRef"
              v-model="findQuery"
              :match-count="findMatchCount"
              :active-index="findActiveIndex"
              @next="stepFindMatch(1)"
              @prev="stepFindMatch(-1)"
              @close="closeFindBar(true)"
            />

            <!-- Deleted Banner -->
            <div v-if="draft.deleted" class="notice-banner banner-muted">
              <div class="notice-main">
                <UiIcon name="trash" :size="14" />
                <span>此笔记已删除，当前为只读预览。</span>
              </div>
              <button type="button" class="btn btn-primary btn-sm" @click="handleRestoreCurrent">
                恢复笔记
              </button>
            </div>

            <!-- Conflict Banner -->
            <div v-if="draft.conflict && !draft.deleted" class="notice-banner banner-warn">
              <div class="notice-main">
                <UiIcon name="alert" :size="15" />
                <span>
                  存在多端冲突版本（当前：{{ draft.device || '本机' }} · {{ formatDateTime(draft.modified) }}）
                </span>
              </div>
              <div class="notice-actions">
                <button
                  v-for="other in siblingConflicts"
                  :key="noteKey(other)"
                  type="button"
                  class="btn btn-secondary btn-sm"
                  @click="selectNote(other)"
                >
                  切换：{{ other.device || other.rev.slice(0, 6) }}
                </button>
                <button
                  type="button"
                  class="btn btn-primary btn-sm"
                  @click="requestResolveConflict"
                >
                  保留此版本
                </button>
              </div>
            </div>

            <!-- Save Error Banner -->
            <div v-if="saver.saveError.value" class="notice-banner banner-danger" role="alert">
              <div class="notice-main">
                <UiIcon name="alert" :size="14" />
                <span>保存失败（内容已保留）：{{ saver.saveError.value }}</span>
              </div>
              <button type="button" class="btn btn-secondary btn-sm" @click="saver.saveNow()">
                重试保存
              </button>
            </div>

            <!-- Scrollable Content -->
            <div ref="editorScrollRef" class="editor-scroll">
              <div class="editor-inner">
                <input
                  ref="titleInputRef"
                  v-model="draft.title"
                  type="text"
                  class="title-input"
                  placeholder="标题（可选，留空取首行）"
                  aria-label="笔记标题"
                  :readonly="isReadOnly"
                  @input="onDraftEdit"
                  @keydown="handleTitleKeyDown"
                  @compositionstart="composing = true"
                  @compositionend="composing = false"
                />

                <div v-if="draft.id && (draft.modified || draft.device)" class="editor-meta">
                  <span v-if="draft.modified">更新于 {{ formatDateTime(draft.modified) }}</span>
                  <span v-if="draft.device">· {{ draft.device }}</span>
                </div>

                <!-- WYSIWYG Rich Note Editor -->
                <RichNoteEditor
                  ref="richEditorRef"
                  :model-value="draft.body"
                  :doc-key="editorDocKey"
                  :bucket="bucket"
                  :readonly="isReadOnly"
                  :image-map="imageMap"
                  :failed-images="failedImages"
                  :placeholder="isReadOnly ? '（暂无正文）' : '开始记录…（支持粘贴截图）'"
                  @update:model-value="onBodyUpdate"
                  @need-image="requestLoadImage"
                  @image-cached="onImageCached"
                  @pasting-change="pastingImage = $event"
                  @paste-error="onPasteError"
                  @composing-change="composing = $event"
                  @editor-blur="rememberCurrentPosition"
                />

                <!-- Linked References -->
                <div v-if="draft.links.length > 0" class="linked-section">
                  <div class="linked-head">关联内容</div>
                  <div class="linked-list">
                    <div
                      v-for="link in draft.links"
                      :key="`${link.kind}:${link.path}`"
                      class="linked-row"
                    >
                      <button
                        type="button"
                        class="linked-main"
                        :title="link.kind === 'project' ? `打开项目 ${link.name}` : `打开 /${link.path}`"
                        @click="openNoteLink(link)"
                      >
                        <UiIcon
                          :name="
                            link.kind === 'project'
                              ? 'gitBranch'
                              : link.kind === 'folder'
                                ? 'folder'
                                : 'file'
                          "
                          :size="15"
                          class="linked-icon"
                        />
                        <span class="linked-info">
                          <span class="linked-name">{{ link.name }}</span>
                          <span class="linked-sub">
                            {{
                              link.kind === 'project'
                                ? '关联项目'
                                : link.kind === 'folder'
                                  ? `文件夹 · /${link.path}`
                                  : `文件 · /${link.path}`
                            }}
                          </span>
                        </span>
                      </button>
                      <button
                        v-if="!isReadOnly"
                        type="button"
                        class="linked-remove"
                        title="解除关联"
                        @click="removeDraftLink(link)"
                      >
                        <UiIcon name="close" :size="12" />
                      </button>
                    </div>
                  </div>
                </div>
              </div>
            </div>
          </template>
        </section>
      </div>

      <!-- Compact Notes Status Bar -->
      <footer class="notes-statusbar">
        <div class="ns-left">
          <span class="ns-status" :class="{ 'ns-err': Boolean(saver.saveError.value || syncError) }">
            {{ saveStatusText }}
          </span>
          <button
            v-if="saver.saveError.value"
            type="button"
            class="ns-retry-btn"
            @click="saver.saveNow()"
          >
            重试保存
          </button>
          <button
            v-else-if="syncError"
            type="button"
            class="ns-retry-btn"
            @click="loadNotes(false)"
          >
            重试同步
          </button>
          <span v-if="conflictCount > 0" class="ns-conflict">
            · {{ conflictCount }} 份冲突待处理
          </span>
        </div>
        <div class="ns-right">
          <span
            v-if="!shortcutRegistered"
            class="ns-shortcut ns-warn"
            :title="shortcutHintText"
          >
            随手记热键被占用
          </span>
          <span v-else class="ns-shortcut" :title="shortcutHintText">随手记 Ctrl+Alt+N</span>
          <span class="ns-sep">·</span>
          <span>{{ wordCount }} 字</span>
        </div>
      </footer>
    </template>

    <!-- History Modal -->
    <NoteHistoryModal
      :open="historyOpen"
      :bucket="bucket"
      :note-id="draft.id"
      :current-rev="draft.rev"
      :image-map="imageMap"
      :failed-images="failedImages"
      @close="historyOpen = false"
      @restore="handleRestoreHistoryVersion"
      @need-image="requestLoadImage"
    />
  </section>
</template>

<style scoped>
.notes-workspace {
  flex: 1;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  background: var(--bg-app);
  overflow: hidden;
}

.notes-unconnected {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  padding: 24px;
  text-align: center;
}

.unconnected-icon {
  color: var(--text-tertiary);
}

.unconnected-title {
  margin: 0;
  font-size: 16px;
  font-weight: 600;
  color: var(--text-primary);
}

.unconnected-sub {
  margin: 0 0 4px;
  font-size: 13px;
  color: var(--text-secondary);
  max-width: 340px;
}

.notes-body {
  flex: 1;
  min-height: 0;
  display: flex;
  overflow: hidden;
}

/* Middle Notes List */
.notes-pane {
  width: 276px;
  flex-shrink: 0;
  background: var(--bg-app);
  border-right: 1px solid var(--border);
  display: flex;
  flex-direction: column;
  min-height: 0;
}

.notes-workspace.focus-mode .notes-pane {
  display: none;
}

.notes-header {
  height: 42px;
  flex-shrink: 0;
  padding: 0 10px 0 12px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  border-bottom: 1px solid var(--border);
}

.notes-header-title {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}

.notes-header h2 {
  margin: 0;
  font-size: 13.5px;
  font-weight: 600;
  color: var(--text-primary);
}

.notes-count {
  font-size: 11px;
  color: var(--text-tertiary);
  background: var(--bg-pill);
  padding: 0 6px;
  height: 18px;
  line-height: 18px;
  border-radius: 999px;
}

.notes-header-actions {
  display: flex;
  align-items: center;
  gap: 4px;
}

.hdr-icon-btn {
  position: relative;
  width: 28px;
  height: 26px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
}

.hdr-icon-btn:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.hdr-icon-btn.active {
  background: var(--bg-selected);
  color: var(--accent);
}

.mini-badge {
  position: absolute;
  top: 1px;
  right: 1px;
  min-width: 13px;
  height: 13px;
  padding: 0 3px;
  border-radius: 999px;
  background: var(--text-secondary);
  color: var(--bg-app);
  font-size: 9px;
  line-height: 13px;
  text-align: center;
}

.new-note-btn {
  height: 26px;
  padding: 0 9px;
  font-size: 12px;
}

.filter-bar {
  display: flex;
  flex-wrap: wrap;
  gap: 5px;
  padding: 6px 10px;
  border-bottom: 1px solid var(--border);
  background: var(--bg-chrome);
}

.filter-chip {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 22px;
  padding: 0 7px;
  border-radius: 999px;
  background: var(--bg-selected);
  color: var(--accent);
  font-size: 11.5px;
  max-width: 100%;
}

.filter-chip:hover {
  opacity: 0.85;
}

.filter-chip-text {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  max-width: 150px;
}

.sync-error-bar {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 6px 10px;
  background: var(--danger-bg);
  border-bottom: 1px solid var(--danger-border);
  color: var(--danger);
  font-size: 11.5px;
}

.sync-error-text {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.sync-retry-btn {
  padding: 1px 6px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--danger-border);
  background: var(--bg-surface);
  color: var(--danger);
  font-size: 11px;
  flex-shrink: 0;
}

.notes-list {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 6px;
}

.list-group-label {
  font-size: 11px;
  font-weight: 600;
  color: var(--text-tertiary);
  padding: 6px 8px 4px;
  display: flex;
  align-items: center;
  gap: 5px;
}

.note-row {
  width: 100%;
  text-align: left;
  padding: 8px 10px;
  border-radius: var(--radius-md);
  display: flex;
  flex-direction: column;
  gap: 3px;
  margin-bottom: 2px;
}

.note-row:hover {
  background: var(--bg-hover);
}

.note-row.selected {
  background: var(--bg-selected);
}

.note-row-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
}

.note-row-title {
  font-size: 13px;
  font-weight: 600;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  flex: 1;
}

.note-row-meta {
  display: flex;
  align-items: center;
  gap: 5px;
  flex-shrink: 0;
}

.note-row-time {
  font-size: 11px;
  color: var(--text-tertiary);
  white-space: nowrap;
}

.note-row-excerpt {
  font-size: 12px;
  color: var(--text-secondary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.note-row-excerpt-muted {
  color: var(--text-tertiary);
}

.search-hl {
  background: var(--accent-soft);
  color: var(--accent);
  border-radius: 2px;
  padding: 0 1px;
  font-weight: 500;
}

.note-row-device {
  font-size: 11px;
  color: var(--warning);
}

.row-badge {
  font-size: 10px;
  padding: 0 5px;
  height: 15px;
  line-height: 15px;
  border-radius: 999px;
  font-weight: 500;
}

.badge-conflict {
  background: var(--warning-bg);
  color: var(--warning);
  border: 1px solid var(--warning-border);
}

.row-dot-pending {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--accent);
}

.empty-list {
  padding: 32px 14px;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
  text-align: center;
  color: var(--text-tertiary);
  font-size: 12.5px;
}

/* Right Editor Pane */
.editor-pane {
  flex: 1;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  background: var(--bg-app);
}

.editor-empty {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  color: var(--text-secondary);
}

.editor-empty-icon {
  color: var(--text-tertiary);
}

.editor-empty-text {
  margin: 0;
  font-size: 13px;
}

.editor-empty-actions {
  display: flex;
  align-items: center;
  gap: 8px;
}

.editor-toolbar {
  height: 42px;
  flex-shrink: 0;
  padding: 0 12px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  border-bottom: 1px solid var(--border);
  background: var(--bg-app);
}

.toolbar-left,
.toolbar-right {
  display: flex;
  align-items: center;
  gap: 4px;
}

.mobile-back-btn {
  display: none;
}

.tool-btn {
  height: 28px;
  padding: 0 8px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  gap: 5px;
  font-size: 12px;
  color: var(--text-secondary);
}

.tool-icon-only {
  width: 28px;
  padding: 0;
  justify-content: center;
}

.tool-count {
  font-size: 11px;
  font-weight: 600;
  line-height: 1;
}

.tool-btn:hover:not(:disabled) {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.tool-btn.active {
  background: var(--bg-selected);
  color: var(--accent);
}

.tool-accent {
  color: var(--accent);
}

.tool-danger:hover:not(:disabled) {
  background: var(--danger-bg);
  color: var(--danger);
}

.popover-anchor {
  position: relative;
}

.mini-popover {
  position: absolute;
  top: calc(100% + 4px);
  left: 0;
  min-width: 156px;
  max-height: 220px;
  overflow-y: auto;
  padding: 4px;
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  box-shadow: var(--shadow-popover);
  z-index: 60;
}

.mini-popover-empty {
  padding: 10px 8px;
  font-size: 12px;
  color: var(--text-tertiary);
  text-align: center;
}

.mini-popover-item {
  width: 100%;
  height: 28px;
  padding: 0 8px;
  border-radius: var(--radius-sm);
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 12.5px;
  color: var(--text-primary);
  text-align: left;
}

.mini-popover-item:hover {
  background: var(--bg-hover);
}

.mini-popover-item.selected {
  background: var(--bg-selected);
  color: var(--accent);
}

.mini-popover-label {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.check-accent {
  color: var(--accent);
  flex-shrink: 0;
}

.mini-popover-clear {
  margin-top: 2px;
  border-top: 1px solid var(--border);
  color: var(--text-secondary);
  justify-content: center;
}

.format-popover {
  min-width: 176px;
}

.mini-popover-sep {
  height: 1px;
  background: var(--border);
  margin: 3px 4px;
}

.fmt-glyph {
  width: 18px;
  text-align: center;
  font-size: 12px;
  color: var(--text-secondary);
  flex-shrink: 0;
}

.fmt-bold {
  font-weight: 700;
}

.fmt-italic {
  font-style: italic;
  font-family: Georgia, serif;
}

.fmt-code {
  font-family: var(--font-mono);
  font-size: 10.5px;
}

.fmt-kbd {
  font-size: 10.5px;
  color: var(--text-tertiary);
  font-family: var(--font-mono);
  flex-shrink: 0;
}

/* Banners */
.notice-banner {
  flex-shrink: 0;
  padding: 7px 14px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 8px;
  font-size: 12px;
  border-bottom: 1px solid var(--border);
}

.notice-main {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}

.notice-actions {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
}

.banner-muted {
  background: var(--bg-subtle);
  color: var(--text-secondary);
}

.banner-warn {
  background: var(--warning-bg);
  border-bottom-color: var(--warning-border);
  color: var(--warning);
}

.banner-danger {
  background: var(--danger-bg);
  border-bottom-color: var(--danger-border);
  color: var(--danger);
}

/* Editor Scroll Content */
.editor-scroll {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 16px 24px 32px;
  user-select: text;
}

.notes-workspace.focus-mode .editor-scroll {
  padding-top: 24px;
}

.editor-inner {
  width: 100%;
  max-width: 740px;
  min-width: 0;
  margin: 0 auto;
  display: flex;
  flex-direction: column;
  gap: 10px;
  min-height: 100%;
}

.title-input {
  width: 100%;
  border: none;
  background: transparent;
  font-size: 21px;
  font-weight: 600;
  line-height: 1.35;
  color: var(--text-primary);
  padding: 2px 0;
  outline: none;
}

.title-input::placeholder {
  color: var(--text-tertiary);
}

.editor-meta {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
  font-size: 12px;
  color: var(--text-tertiary);
  padding-bottom: 10px;
  border-bottom: 1px solid var(--border);
}

/* Linked References */
.linked-section {
  margin-top: 10px;
  padding-top: 12px;
  border-top: 1px solid var(--border);
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.linked-head {
  font-size: 12px;
  font-weight: 600;
  color: var(--text-secondary);
}

.linked-list {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.linked-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 7px 10px;
  background: var(--bg-chrome);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
}

.linked-main {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 9px;
  text-align: left;
}

.linked-main:hover .linked-name {
  color: var(--accent);
}

.linked-icon {
  color: var(--accent);
  flex-shrink: 0;
}

.linked-info {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
}

.linked-name {
  font-size: 12.5px;
  font-weight: 500;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.linked-sub {
  font-size: 11px;
  color: var(--text-tertiary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.linked-remove {
  width: 24px;
  height: 24px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-tertiary);
  flex-shrink: 0;
}

.linked-remove:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

/* Compact Notes Status Bar */
.notes-statusbar {
  height: 28px;
  flex-shrink: 0;
  padding: 0 12px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  background: var(--bg-chrome);
  border-top: 1px solid var(--border);
  font-size: 11.5px;
  color: var(--text-secondary);
}

.ns-left,
.ns-right {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}

.ns-status {
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.ns-err {
  color: var(--danger);
}

.ns-warn {
  color: var(--warning);
}

.ns-retry-btn {
  padding: 0 6px;
  height: 18px;
  line-height: 16px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--danger-border);
  background: var(--bg-surface);
  color: var(--danger);
  font-size: 11px;
  flex-shrink: 0;
}

.ns-retry-btn:hover {
  background: var(--danger-bg);
}

.ns-conflict {
  color: var(--warning);
  white-space: nowrap;
}

.ns-shortcut {
  color: var(--text-tertiary);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  max-width: 260px;
}

.ns-sep {
  color: var(--text-tertiary);
}

@media (max-width: 1120px) {
  .notes-workspace:not(.focus-mode) .btn-label {
    display: none;
  }
  .notes-workspace:not(.focus-mode) .tool-btn {
    padding: 0 6px;
  }
}

@media (max-width: 960px) {
  .notes-pane {
    width: 235px;
  }
  .editor-toolbar {
    padding: 0 8px;
    gap: 4px;
  }
  .toolbar-left,
  .toolbar-right {
    gap: 2px;
  }
  .mode-btn {
    padding: 0 6px;
  }
  .editor-scroll {
    padding: 18px 20px 28px;
  }
}

@media (max-width: 720px) {
  .notes-pane {
    width: 100%;
    border-right: none;
  }
  .editor-pane {
    display: none;
    width: 100%;
  }
  .notes-workspace.mobile-editor .notes-pane {
    display: none;
  }
  .notes-workspace.mobile-editor .editor-pane {
    display: flex;
  }
  .notes-workspace.mobile-editor .mobile-back-btn {
    display: inline-flex;
  }
  .btn-label {
    display: none;
  }
  .ns-shortcut {
    display: none;
  }
}
</style>
