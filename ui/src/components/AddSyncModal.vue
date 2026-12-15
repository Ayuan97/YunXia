<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import UiIcon from './UiIcon.vue';
import { rpc } from '../api/rpc';
import {
  formatError,
  normalizePath,
  parentOf,
  splitBreadcrumbs,
  validateCloudSyncPath
} from '../utils/format';
import type { CloudFolderItem, DriveFolderItem, OssStoreSummary, SyncMode } from '../types';

function isWindowsDriveRoot(local: string): boolean {
  return /^[a-zA-Z]:[\\/]+$/.test(local.trim());
}

function defaultCloudNameForLocal(local: string, name: string): string {
  const normalizedName = normalizePath(name || '');
  if (normalizedName) return normalizedName;
  const trimmed = local.trim();
  if (/^[a-zA-Z]:[\\/]+$/.test(trimmed)) {
    return `${trimmed[0].toUpperCase()}盘`;
  }
  return '';
}

export interface IncomingDropFolder {
  local: string;
  name: string;
  seq: number;
}

const props = withDefaults(
  defineProps<{
    visible: boolean;
    connected: boolean;
    currentBucket?: string;
    stores?: OssStoreSummary[];
    initialLocal?: string;
    initialLocalName?: string;
    initialCloudPath?: string;
    dropUpdate?: IncomingDropFolder | null;
  }>(),
  {
    currentBucket: '',
    stores: () => [],
    initialLocal: '',
    initialLocalName: '',
    initialCloudPath: '',
    dropUpdate: null
  }
);

const emit = defineEmits<{
  close: [];
  mapped: [payload: { path: string; local: string; mode: SyncMode }];
  openSettings: [];
  selectStore: [bucket: string];
}>();

function onSwitchBucket(e: Event) {
  const next = (e.target as HTMLSelectElement).value;
  if (next && next !== props.currentBucket) {
    emit('selectStore', next);
  }
}

const localPath = ref('');
const cloudPath = ref('');
const cloudPathTouched = ref(false);
const mode = ref<SyncMode>('both');

const pickingLocal = ref(false);
const submitting = ref(false);
const localError = ref('');
const cloudError = ref('');
const submitError = ref('');

// Windows drive top-level folder selection state
const driveFolders = ref<DriveFolderItem[]>([]);
const selectedDriveFolders = ref<Set<string>>(new Set());
const driveFilter = ref('');
const driveLoading = ref(false);
const driveError = ref('');
const driveSelectionError = ref('');
let driveSeq = 0;

// Inline cloud folder browser state
const browserOpen = ref(false);
const browsePath = ref('');
const browseItems = ref<CloudFolderItem[]>([]);
const browseTotal = ref(0);
const browseLoading = ref(false);
const browseLoadingMore = ref(false);
const browseError = ref('');
let browseSeq = 0;

const modeOptions: ReadonlyArray<{
  value: SyncMode;
  title: string;
  desc: string;
  icon: 'sync' | 'upload' | 'download';
}> = [
  {
    value: 'both',
    title: '双向同步',
    desc: '合并本机与云端内容，新增、修改与删除均双向传播',
    icon: 'sync'
  },
  {
    value: 'upload',
    title: '仅上传',
    desc: '仅同步本机新增与修改到云端，本机删除保留云端文件',
    icon: 'upload'
  },
  {
    value: 'download',
    title: '仅下载',
    desc: '仅同步云端新增与修改到本机，云端删除保留本机文件',
    icon: 'download'
  }
];

const browseBreadcrumbs = computed(() => splitBreadcrumbs(browsePath.value));
const browseHasMore = computed(() => browseItems.value.length < browseTotal.value);

const isDriveMode = computed(() => isWindowsDriveRoot(localPath.value));

const selectableDriveFolders = computed(() =>
  driveFolders.value.filter((item) => !item.reason)
);
const selectableDriveCount = computed(() => selectableDriveFolders.value.length);
const disabledDriveCount = computed(
  () => driveFolders.value.length - selectableDriveCount.value
);

const orderedSelectedFolders = computed(() =>
  selectableDriveFolders.value
    .filter((item) => selectedDriveFolders.value.has(item.name))
    .map((item) => item.name)
);
const selectedDriveCount = computed(() => orderedSelectedFolders.value.length);

const trimmedDriveFilter = computed(() => driveFilter.value.trim().toLowerCase());
const filteredDriveFolders = computed(() => {
  const q = trimmedDriveFilter.value;
  if (!q) return driveFolders.value;
  return driveFolders.value.filter(
    (item) => item.name.toLowerCase().includes(q) || item.reason.toLowerCase().includes(q)
  );
});

const visibleSelectableFolders = computed(() =>
  filteredDriveFolders.value.filter((item) => !item.reason)
);
const allVisibleSelectableChecked = computed(
  () =>
    visibleSelectableFolders.value.length > 0 &&
    visibleSelectableFolders.value.every((item) => selectedDriveFolders.value.has(item.name))
);

const hiddenSelectedCount = computed(() => {
  if (!trimmedDriveFilter.value || selectedDriveCount.value === 0) return 0;
  const visibleNames = new Set(filteredDriveFolders.value.map((item) => item.name));
  return orderedSelectedFolders.value.filter((name) => !visibleNames.has(name)).length;
});

const normalizedCloudPreview = computed(() => {
  const res = validateCloudSyncPath(cloudPath.value);
  return res.error ? '' : res.path;
});

const cloudExampleIsSelected = computed(() => orderedSelectedFolders.value.length > 0);
const cloudSubfolderExample = computed(() => {
  if (!isDriveMode.value || !normalizedCloudPreview.value) return '';
  const sample =
    orderedSelectedFolders.value[0] || selectableDriveFolders.value[0]?.name || '<一级文件夹>';
  return `/${normalizedCloudPreview.value}/${sample}`;
});

const canSubmit = computed(() => {
  if (
    !props.connected ||
    submitting.value ||
    pickingLocal.value ||
    !localPath.value ||
    !cloudPath.value.trim()
  ) {
    return false;
  }
  if (isDriveMode.value) {
    return (
      !driveLoading.value &&
      !driveError.value &&
      selectableDriveCount.value > 0 &&
      selectedDriveCount.value > 0
    );
  }
  return true;
});

const submitButtonLabel = computed(() => {
  if (submitting.value) return '正在建立...';
  if (isDriveMode.value && selectedDriveCount.value > 0) {
    return `开始同步 (${selectedDriveCount.value} 个目录)`;
  }
  return '开始同步';
});

function resetDriveState() {
  driveSeq += 1;
  driveFolders.value = [];
  selectedDriveFolders.value = new Set();
  driveFilter.value = '';
  driveLoading.value = false;
  driveError.value = '';
  driveSelectionError.value = '';
}

async function loadDriveFolders(targetLocal: string) {
  if (!isWindowsDriveRoot(targetLocal)) {
    resetDriveState();
    return;
  }
  const seq = ++driveSeq;
  driveFolders.value = [];
  selectedDriveFolders.value = new Set();
  driveFilter.value = '';
  driveError.value = '';
  driveSelectionError.value = '';
  driveLoading.value = true;

  try {
    const res = await rpc.driveFolders(targetLocal);
    if (seq !== driveSeq) return;
    const seen = new Set<string>();
    const list: DriveFolderItem[] = [];
    if (Array.isArray(res)) {
      for (const item of res) {
        if (!item || typeof item.name !== 'string' || !item.name || seen.has(item.name)) {
          continue;
        }
        seen.add(item.name);
        list.push({
          name: item.name,
          reason: typeof item.reason === 'string' ? item.reason.trim() : ''
        });
      }
    }
    driveFolders.value = list;
  } catch (err) {
    if (seq !== driveSeq) return;
    driveError.value = formatError(err);
  } finally {
    if (seq === driveSeq) {
      driveLoading.value = false;
    }
  }
}

function applyLocalSelection(nextLocal: string, nextName: string) {
  localPath.value = nextLocal;
  localError.value = '';
  submitError.value = '';

  if (!cloudPathTouched.value || !cloudPath.value.trim()) {
    cloudPath.value = defaultCloudNameForLocal(nextLocal, nextName);
    cloudError.value = '';
  }

  if (isWindowsDriveRoot(nextLocal)) {
    void loadDriveFolders(nextLocal);
  } else {
    resetDriveState();
  }
}

function isDriveFolderSelected(name: string): boolean {
  return selectedDriveFolders.value.has(name);
}

function toggleDriveFolder(name: string) {
  if (submitting.value || driveLoading.value) return;
  const target = driveFolders.value.find((item) => item.name === name);
  if (!target || target.reason) return;
  const next = new Set(selectedDriveFolders.value);
  if (next.has(name)) {
    next.delete(name);
  } else {
    next.add(name);
  }
  selectedDriveFolders.value = next;
  driveSelectionError.value = '';
  submitError.value = '';
}

function selectAllAvailableDriveFolders() {
  if (submitting.value || driveLoading.value || visibleSelectableFolders.value.length === 0) return;
  const next = new Set(selectedDriveFolders.value);
  for (const item of visibleSelectableFolders.value) {
    next.add(item.name);
  }
  selectedDriveFolders.value = next;
  driveSelectionError.value = '';
  submitError.value = '';
}

function clearDriveSelection() {
  if (submitting.value || driveLoading.value || selectedDriveCount.value === 0) return;
  selectedDriveFolders.value = new Set();
  driveSelectionError.value = '';
  submitError.value = '';
}

function resetFormOnOpen() {
  browseSeq += 1;
  pickingLocal.value = false;
  submitting.value = false;
  localError.value = '';
  cloudError.value = '';
  submitError.value = '';
  mode.value = 'both';
  browserOpen.value = false;
  browsePath.value = '';
  browseItems.value = [];
  browseTotal.value = 0;
  browseLoading.value = false;
  browseLoadingMore.value = false;
  browseError.value = '';
  resetDriveState();

  const initLocal = props.initialLocal || '';
  const initName = props.initialLocalName || '';
  const initCloud = normalizePath(props.initialCloudPath || '');

  localPath.value = initLocal;

  if (initCloud) {
    cloudPath.value = initCloud;
    cloudPathTouched.value = true;
  } else if (initLocal || initName) {
    cloudPath.value = defaultCloudNameForLocal(initLocal, initName);
    cloudPathTouched.value = false;
  } else {
    cloudPath.value = '';
    cloudPathTouched.value = false;
  }

  if (isWindowsDriveRoot(initLocal)) {
    void loadDriveFolders(initLocal);
  }
}

watch(
  () => props.visible,
  (isVisible) => {
    if (isVisible) {
      resetFormOnOpen();
    } else {
      browseSeq += 1;
      resetDriveState();
    }
  },
  { immediate: true }
);

watch(
  () => props.dropUpdate?.seq,
  () => {
    const incoming = props.dropUpdate;
    if (!props.visible || !incoming || submitting.value) return;
    applyLocalSelection(incoming.local, incoming.name || '');
  }
);

watch(
  () => props.connected,
  (ok) => {
    if (!ok) {
      browserOpen.value = false;
    }
  }
);

function onKeyDown(e: KeyboardEvent) {
  if (!props.visible) return;
  if (e.key === 'Escape' && !submitting.value) {
    e.preventDefault();
    e.stopPropagation();
    emit('close');
  }
}

onMounted(() => {
  window.addEventListener('keydown', onKeyDown, true);
});

onBeforeUnmount(() => {
  browseSeq += 1;
  driveSeq += 1;
  window.removeEventListener('keydown', onKeyDown, true);
});

function handleClose() {
  if (submitting.value) return;
  emit('close');
}

async function handlePickLocal() {
  if (submitting.value || pickingLocal.value) return;
  pickingLocal.value = true;
  localError.value = '';
  submitError.value = '';
  try {
    const picked = await rpc.pickLocal();
    if (!props.visible || !picked || !picked.local) {
      return;
    }
    applyLocalSelection(picked.local, picked.name || '');
  } catch (err) {
    if (!props.visible) return;
    localError.value = formatError(err);
  } finally {
    pickingLocal.value = false;
  }
}

function handleCloudInput() {
  cloudPathTouched.value = true;
  cloudError.value = '';
  submitError.value = '';
}

async function loadCloudFolders(targetPath: string, append: boolean) {
  if (!props.connected) return;
  const cleanTarget = normalizePath(targetPath);
  const seq = ++browseSeq;
  const offset = append ? browseItems.value.length : 0;

  browseError.value = '';
  if (append) {
    browseLoadingMore.value = true;
  } else {
    browsePath.value = cleanTarget;
    browseItems.value = [];
    browseTotal.value = 0;
    browseLoading.value = true;
  }

  try {
    const res = await rpc.folders(cleanTarget, offset);
    if (seq !== browseSeq) return;
    const incoming = Array.isArray(res.items) ? res.items : [];
    if (append) {
      const seen = new Set(browseItems.value.map((i) => i.path));
      const merged = [...browseItems.value];
      for (const folder of incoming) {
        if (!seen.has(folder.path)) {
          seen.add(folder.path);
          merged.push(folder);
        }
      }
      browseItems.value = merged;
    } else {
      browseItems.value = incoming;
    }
    browseTotal.value = typeof res.total === 'number' ? res.total : browseItems.value.length;
  } catch (err) {
    if (seq !== browseSeq) return;
    browseError.value = formatError(err);
  } finally {
    if (seq === browseSeq) {
      browseLoading.value = false;
      browseLoadingMore.value = false;
    }
  }
}

function toggleCloudBrowser() {
  if (!props.connected || submitting.value) return;
  if (browserOpen.value) {
    browserOpen.value = false;
    browseSeq += 1;
    return;
  }
  browserOpen.value = true;
  loadCloudFolders('', false);
}

function navigateBrowseUp() {
  if (!browsePath.value || browseLoading.value || submitting.value) return;
  loadCloudFolders(parentOf(browsePath.value), false);
}

function selectCloudFolder(path: string) {
  const clean = normalizePath(path);
  if (!clean) return;
  browseSeq += 1;
  cloudPath.value = clean;
  cloudPathTouched.value = true;
  cloudError.value = '';
  submitError.value = '';
  browserOpen.value = false;
}

async function handleSubmit() {
  if (submitting.value || pickingLocal.value) return;
  localError.value = '';
  cloudError.value = '';
  driveSelectionError.value = '';
  submitError.value = '';

  if (!props.connected) {
    submitError.value = '尚未连接 OSS 仓库，请先前往设置配置连接';
    return;
  }

  if (!localPath.value) {
    localError.value = '请先点击“浏览”选择本机文件夹或盘符，或直接从资源管理器拖入';
    return;
  }

  if (isDriveMode.value) {
    if (driveLoading.value) {
      driveSelectionError.value = '正在读取盘符的一级文件夹，请稍候';
      return;
    }
    if (driveError.value) {
      driveSelectionError.value = '读取盘符目录失败，请先重试';
      return;
    }
    if (driveFolders.value.length === 0) {
      driveSelectionError.value = '该盘符下没有一级文件夹，无法建立同步';
      return;
    }
    if (selectableDriveCount.value === 0) {
      driveSelectionError.value = '当前盘符下没有可勾选的一级文件夹';
      return;
    }
    if (orderedSelectedFolders.value.length === 0) {
      driveSelectionError.value = '请至少勾选一个要同步的一级文件夹';
      return;
    }
  }

  const check = validateCloudSyncPath(cloudPath.value);
  if (check.error) {
    cloudError.value = check.error;
    return;
  }

  submitting.value = true;
  try {
    if (isDriveMode.value) {
      await rpc.map({
        local: localPath.value,
        path: check.path,
        mode: mode.value,
        folders: orderedSelectedFolders.value
      });
    } else {
      await rpc.map({
        local: localPath.value,
        path: check.path,
        mode: mode.value
      });
    }
    emit('mapped', {
      path: check.path,
      local: localPath.value,
      mode: mode.value
    });
  } catch (err) {
    submitError.value = formatError(err);
  } finally {
    submitting.value = false;
  }
}
</script>

<template>
  <Teleport to="body">
    <div
      v-if="visible"
      class="modal-backdrop add-sync-backdrop"
      @mousedown.self="handleClose"
    >
      <form
        class="modal-card add-sync-card"
        role="dialog"
        aria-modal="true"
        aria-label="添加同步目录"
        @submit.prevent="handleSubmit"
      >
        <div class="modal-header">
          <div class="header-title-wrap">
            <UiIcon name="desktop" :size="17" class="header-icon" />
            <h3 class="modal-title">添加同步目录</h3>
          </div>
          <button
            type="button"
            class="icon-btn"
            title="关闭"
            :disabled="submitting"
            @click="handleClose"
          >
            <UiIcon name="close" :size="15" />
          </button>
        </div>

        <div class="modal-body">
          <!-- Target OSS Bucket Banner -->
          <div v-if="connected && currentBucket" class="target-bucket-bar">
            <div class="target-bucket-left">
              <UiIcon name="cloud" :size="15" class="target-bucket-ico" />
              <div class="target-bucket-meta">
                <span class="target-bucket-line">
                  目标 OSS 桶：<strong>{{ currentBucket }}</strong>
                </span>
                <span class="target-bucket-hint">
                  同一本机目录不可跨桶重复映射；如需映射到其他桶，请先切换目标桶。
                </span>
              </div>
            </div>
            <select
              v-if="stores.length > 1"
              class="target-bucket-select"
              :value="currentBucket"
              :disabled="submitting"
              aria-label="切换目标 OSS 桶"
              @change="onSwitchBucket"
            >
              <option v-for="s in stores" :key="s.bucket" :value="s.bucket">
                {{ s.bucket }}
              </option>
            </select>
          </div>

          <!-- Unconnected Warning -->
          <div v-if="!connected" class="inline-warn-banner">
            <UiIcon name="cloudOff" :size="16" class="banner-ico" />
            <div class="banner-text">
              尚未连接阿里云 OSS 仓库，请先配置连接后再建立同步目录。
            </div>
            <button
              type="button"
              class="btn btn-secondary btn-sm"
              :disabled="submitting"
              @click="
                emit('close');
                emit('openSettings');
              "
            >
              前往配置
            </button>
          </div>

          <!-- Step 1: Local Directory (Native Pick / Drop only, read-only display) -->
          <div class="field-group">
            <div class="label-row">
              <label class="field-label">本机目录</label>
              <span v-if="isDriveMode" class="drive-mode-badge">盘符模式</span>
            </div>
            <div class="local-picker-row">
              <div
                class="local-path-box"
                :class="{ empty: !localPath, 'has-error': Boolean(localError) }"
                :title="localPath || '请选择或从资源管理器拖入本机文件夹或盘符'"
              >
                <UiIcon
                  :name="isDriveMode ? 'desktop' : localPath ? 'folderOpen' : 'folder'"
                  :size="15"
                  class="path-box-icon"
                />
                <span class="local-path-val">
                  {{ localPath || '点击“浏览”选择文件夹或盘符，或直接从资源管理器拖入' }}
                </span>
              </div>
              <button
                type="button"
                class="btn btn-secondary"
                :disabled="submitting || pickingLocal"
                @click="handlePickLocal"
              >
                <span v-if="pickingLocal" class="spinner" />
                <span>浏览...</span>
              </button>
            </div>
            <span v-if="localError" class="field-error">{{ localError }}</span>
            <span v-else-if="isDriveMode" class="field-hint">
              已识别为盘符，请在下方勾选需要同步的一级文件夹；切换目录或再次拖入将重置勾选。
            </span>
            <span v-else class="field-hint">
              支持通过原生选择或窗口拖入本机文件夹或盘符（如 E:\），确保路径有效。
            </span>
          </div>

          <!-- Step 1.5: Windows Drive Top-Level Folder Selector -->
          <div v-if="isDriveMode" class="field-group">
            <div class="label-row">
              <label class="field-label">一级文件夹范围</label>
              <span v-if="!driveLoading && !driveError" class="drive-count-summary">
                已选 <strong>{{ selectedDriveCount }}</strong> / 可选 {{ selectableDriveCount }}
                <span v-if="disabledDriveCount > 0" class="drive-disabled-count">
                  （{{ disabledDriveCount }} 项不可选）
                </span>
              </span>
            </div>

            <div
              class="drive-panel"
              :class="{ 'has-error': Boolean(driveError || driveSelectionError) }"
            >
              <div
                v-if="!driveLoading && !driveError && driveFolders.length > 0"
                class="drive-toolbar"
              >
                <div class="drive-search-wrap">
                  <UiIcon name="search" :size="13" class="drive-search-ico" />
                  <input
                    v-model="driveFilter"
                    type="text"
                    class="drive-search-input"
                    placeholder="筛选一级文件夹..."
                    aria-label="筛选一级文件夹"
                    :disabled="submitting"
                    @keydown.enter.prevent
                  />
                  <button
                    v-if="driveFilter"
                    type="button"
                    class="drive-search-clear"
                    title="清除筛选"
                    :disabled="submitting"
                    @click="driveFilter = ''"
                  >
                    <UiIcon name="close" :size="11" />
                  </button>
                </div>

                <div class="drive-toolbar-actions">
                  <button
                    type="button"
                    class="drive-tool-btn"
                    :disabled="
                      submitting ||
                      visibleSelectableFolders.length === 0 ||
                      allVisibleSelectableChecked
                    "
                    @click="selectAllAvailableDriveFolders"
                  >
                    {{ trimmedDriveFilter ? '全选匹配' : '全选可用' }}
                  </button>
                  <button
                    type="button"
                    class="drive-tool-btn"
                    :disabled="submitting || selectedDriveCount === 0"
                    @click="clearDriveSelection"
                  >
                    取消全选
                  </button>
                </div>
              </div>

              <div v-if="hiddenSelectedCount > 0" class="drive-sub-tip">
                另有 {{ hiddenSelectedCount }} 个已勾选文件夹未在当前筛选结果中显示
              </div>

              <div
                v-else-if="!driveLoading && !driveError && driveFolders.length > 0 && selectableDriveCount === 0"
                class="drive-sub-tip drive-sub-tip-warn"
              >
                当前盘符下没有可勾选的一级文件夹，请查看下方不可选原因。
              </div>

              <div class="drive-list" role="group" aria-label="盘符一级文件夹列表">
                <div v-if="driveLoading" class="drive-state">
                  <span class="spinner" />
                  <span>正在读取盘符一级文件夹...</span>
                </div>

                <div v-else-if="driveError" class="drive-state drive-state-error">
                  <UiIcon name="alert" :size="14" />
                  <span>{{ driveError }}</span>
                  <button
                    type="button"
                    class="btn btn-secondary btn-sm"
                    :disabled="submitting"
                    @click="loadDriveFolders(localPath)"
                  >
                    重试
                  </button>
                </div>

                <div v-else-if="driveFolders.length === 0" class="drive-state">
                  <span>该盘符下暂无一级文件夹，无法通过盘符模式建立同步</span>
                </div>

                <div v-else-if="filteredDriveFolders.length === 0" class="drive-state">
                  <span>未找到匹配“{{ driveFilter.trim() }}”的文件夹</span>
                  <button
                    type="button"
                    class="drive-tool-btn"
                    :disabled="submitting"
                    @click="driveFilter = ''"
                  >
                    清除筛选
                  </button>
                </div>

                <template v-else>
                  <label
                    v-for="item in filteredDriveFolders"
                    :key="item.name"
                    class="drive-row"
                    :class="{
                      checked: isDriveFolderSelected(item.name),
                      unavailable: Boolean(item.reason),
                      locked: submitting
                    }"
                  >
                    <input
                      type="checkbox"
                      class="drive-checkbox"
                      :checked="isDriveFolderSelected(item.name)"
                      :disabled="Boolean(item.reason) || submitting"
                      @change="toggleDriveFolder(item.name)"
                    />
                    <UiIcon name="folder" :size="14" class="drive-folder-ico" />
                    <span class="drive-folder-name" :title="item.name">{{ item.name }}</span>
                    <span v-if="item.reason" class="drive-reason-tag" :title="item.reason">
                      {{ item.reason }}
                    </span>
                  </label>
                </template>
              </div>

              <div class="drive-scope-bar">
                仅勾选的文件夹含其子目录；盘根文件与以后新增的一级文件夹不加入。
              </div>
            </div>

            <span v-if="driveSelectionError" class="field-error">{{ driveSelectionError }}</span>
          </div>

          <!-- Step 2: Cloud Target Path + Inline Cloud Folder Browser -->
          <div class="field-group">
            <div class="label-row">
              <label class="field-label" for="sync-cloud-path">
                {{ isDriveMode ? '云端父目录路径' : '云端目录路径' }}
              </label>
              <span
                v-if="normalizedCloudPreview"
                class="path-preview"
                :title="`/${normalizedCloudPreview}`"
              >
                /{{ normalizedCloudPreview }}
              </span>
            </div>
            <div class="cloud-input-row">
              <div class="cloud-input-wrap" :class="{ 'has-error': Boolean(cloudError) }">
                <span class="cloud-prefix">/</span>
                <input
                  id="sync-cloud-path"
                  v-model="cloudPath"
                  type="text"
                  class="cloud-input"
                  :placeholder="isDriveMode ? '例如 E盘 或 备份/E盘' : '例如 工作文档 或 项目/2026'"
                  :disabled="submitting"
                  @input="handleCloudInput"
                />
              </div>
              <button
                type="button"
                class="btn btn-secondary"
                :class="{ 'btn-browse-active': browserOpen }"
                :disabled="!connected || submitting"
                :title="connected ? '浏览已有云端文件夹' : '请先连接 OSS'"
                @click="toggleCloudBrowser"
              >
                <UiIcon name="cloud" :size="14" />
                <span>{{ browserOpen ? '收起云端' : '浏览云端' }}</span>
              </button>
            </div>
            <div
              v-if="isDriveMode && cloudSubfolderExample"
              class="cloud-example-row"
              :title="cloudSubfolderExample"
            >
              <span class="cloud-example-label">
                {{ cloudExampleIsSelected ? '首个云端子目录' : '云端子目录示例' }}
              </span>
              <code class="cloud-example-path">{{ cloudSubfolderExample }}</code>
              <span v-if="selectedDriveCount > 1" class="cloud-example-more">
                等共 {{ selectedDriveCount }} 个映射
              </span>
              <span v-else-if="!cloudExampleIsSelected" class="cloud-example-muted">
                勾选后生效
              </span>
            </div>
            <span v-if="cloudError" class="field-error">{{ cloudError }}</span>
            <span v-else-if="isDriveMode" class="field-hint">
              将作为已选文件夹的云端父目录，可手动编辑或浏览选择；不存在的目录会自动创建，不能直接使用云端根目录。
            </span>
            <span v-else class="field-hint">
              可手动输入路径或浏览已有目录；不存在的云端文件夹将自动创建，不能映射到云端根目录。
            </span>

            <!-- Inline Cloud Folder Browser -->
            <div v-if="browserOpen" class="cloud-browser">
              <div class="browser-bar">
                <button
                  type="button"
                  class="icon-btn browser-up-btn"
                  title="返回上级目录"
                  :disabled="!browsePath || browseLoading || submitting"
                  @click="navigateBrowseUp"
                >
                  <UiIcon name="up" :size="14" />
                </button>

                <div class="browser-crumbs">
                  <button
                    type="button"
                    class="browser-crumb"
                    :class="{ current: browsePath === '' }"
                    :disabled="browseLoading || submitting"
                    @click="loadCloudFolders('', false)"
                  >
                    云端根目录
                  </button>
                  <template v-for="(crumb, idx) in browseBreadcrumbs" :key="crumb.path">
                    <UiIcon name="chevronRight" :size="12" class="browser-crumb-sep" />
                    <button
                      type="button"
                      class="browser-crumb"
                      :class="{ current: idx === browseBreadcrumbs.length - 1 }"
                      :disabled="browseLoading || submitting"
                      :title="crumb.path"
                      @click="loadCloudFolders(crumb.path, false)"
                    >
                      {{ crumb.label }}
                    </button>
                  </template>
                </div>

                <button
                  type="button"
                  class="btn btn-primary btn-sm browser-pick-cur"
                  :disabled="!browsePath || submitting"
                  :title="browsePath ? `选择当前文件夹 /${browsePath}` : '不能选择云端根目录，请先进入子目录'"
                  @click="selectCloudFolder(browsePath)"
                >
                  选择当前
                </button>
              </div>

              <div v-if="!browsePath" class="browser-root-tip">
                不能选择云端根目录，请进入子目录后点击“选择当前”，或直接点右侧“选择”。
              </div>

              <div class="browser-list">
                <div v-if="browseLoading && browseItems.length === 0" class="browser-state">
                  <span class="spinner" />
                  <span>正在加载云端目录...</span>
                </div>

                <div v-else-if="browseError" class="browser-state browser-state-error">
                  <span>{{ browseError }}</span>
                  <button
                    type="button"
                    class="btn btn-secondary btn-sm"
                    @click="loadCloudFolders(browsePath, false)"
                  >
                    重试
                  </button>
                </div>

                <div v-else-if="browseItems.length === 0" class="browser-state">
                  <span>当前目录下暂无子文件夹</span>
                </div>

                <template v-else>
                  <div
                    v-for="item in browseItems"
                    :key="item.path"
                    class="browser-row"
                    :class="{ active: normalizedCloudPreview === normalizePath(item.path) }"
                    :title="`进入 /${item.path}`"
                    @click="!submitting && loadCloudFolders(item.path, false)"
                  >
                    <UiIcon name="folder" :size="15" class="browser-folder-ico" />
                    <span class="browser-row-name">{{ item.name }}</span>
                    <button
                      type="button"
                      class="browser-row-pick"
                      :disabled="submitting"
                      @click.stop="selectCloudFolder(item.path)"
                    >
                      选择
                    </button>
                    <UiIcon name="chevronRight" :size="13" class="browser-row-arrow" />
                  </div>

                  <div v-if="browseHasMore" class="browser-more">
                    <button
                      type="button"
                      class="btn btn-secondary btn-sm"
                      :disabled="browseLoadingMore || submitting"
                      @click="loadCloudFolders(browsePath, true)"
                    >
                      <span v-if="browseLoadingMore" class="spinner" />
                      <span>
                        {{
                          browseLoadingMore
                            ? '加载中...'
                            : `加载更多 (${browseItems.length} / ${browseTotal})`
                        }}
                      </span>
                    </button>
                  </div>
                </template>
              </div>
            </div>
          </div>

          <!-- Step 3: Sync Mode Selection -->
          <div class="field-group">
            <label class="field-label">同步模式</label>
            <div class="mode-list" role="radiogroup" aria-label="同步模式">
              <button
                v-for="opt in modeOptions"
                :key="opt.value"
                type="button"
                role="radio"
                class="mode-option"
                :class="{ active: mode === opt.value }"
                :aria-checked="mode === opt.value"
                :disabled="submitting"
                @click="mode = opt.value"
              >
                <span class="mode-radio">
                  <span v-if="mode === opt.value" class="mode-radio-dot" />
                </span>
                <UiIcon :name="opt.icon" :size="15" class="mode-ico" />
                <span class="mode-content">
                  <span class="mode-title">{{ opt.title }}</span>
                  <span class="mode-desc">{{ opt.desc }}</span>
                </span>
              </button>
            </div>
          </div>

          <!-- Behavior Notice -->
          <div class="sync-rule-note" :class="{ 'note-warn': mode === 'both' }">
            <UiIcon :name="mode === 'both' ? 'alert' : 'cloud'" :size="14" class="note-ico" />
            <div class="note-lines">
              <div v-if="isDriveMode">
                将为已勾选的每个一级文件夹<strong>分别建立独立映射</strong>（各含其全部子目录），可在「本机同步」中<strong>各自取消</strong>；盘根文件与以后新增的一级文件夹不加入。若云端已存在同名目录则会合并内容。
              </div>
              <div v-else>
                同步将包含所选目录下的<strong>全部子目录</strong>；若云端已存在同名目录则会合并内容。
              </div>
              <div v-if="mode === 'both'">
                双向同步会合并双方文件，并将本机或云端的<strong>删除操作互相传播</strong>。
              </div>
              <div v-else>
                单向同步仅同步新增与修改，来源端删除文件时将<strong>保留目标端已有文件</strong>。
              </div>
            </div>
          </div>

          <!-- Submit Error -->
          <div v-if="submitError" class="submit-error-box">
            <UiIcon name="alert" :size="15" />
            <span>{{ submitError }}</span>
          </div>
        </div>

        <div class="modal-footer">
          <button
            type="button"
            class="btn btn-secondary"
            :disabled="submitting"
            @click="handleClose"
          >
            取消
          </button>
          <button
            type="submit"
            class="btn btn-primary"
            :disabled="!canSubmit"
          >
            <span v-if="submitting" class="spinner spinner-light" />
            <span>{{ submitButtonLabel }}</span>
          </button>
        </div>
      </form>
    </div>
  </Teleport>
</template>

<style scoped>
.add-sync-backdrop {
  z-index: 1250;
}

.add-sync-card {
  max-width: 540px;
}

.header-title-wrap {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.header-icon {
  color: var(--accent);
}

.target-bucket-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 9px 12px;
  margin-bottom: 14px;
  border-radius: var(--radius-md);
  background: var(--accent-soft);
  border: 1px solid var(--border-selected);
  flex-wrap: wrap;
}

.target-bucket-left {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  min-width: 0;
  flex: 1;
}

.target-bucket-ico {
  color: var(--accent);
  margin-top: 2px;
  flex-shrink: 0;
}

.target-bucket-meta {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.target-bucket-line {
  font-size: 12.5px;
  color: var(--text-primary);
}

.target-bucket-hint {
  font-size: 11.5px;
  color: var(--text-secondary);
}

.target-bucket-select {
  height: 28px;
  padding: 0 8px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-sm);
  background: var(--bg-input);
  font-size: 12px;
  color: var(--text-primary);
}

.inline-warn-banner {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 9px 12px;
  margin-bottom: 14px;
  border-radius: var(--radius-md);
  background: var(--warning-bg);
  border: 1px solid var(--warning-border);
  color: var(--warning);
  font-size: 12.5px;
}

.banner-ico {
  flex-shrink: 0;
}

.banner-text {
  flex: 1;
  min-width: 0;
  line-height: 1.45;
}

.local-picker-row,
.cloud-input-row {
  display: flex;
  align-items: center;
  gap: 8px;
}

.local-path-box {
  flex: 1;
  min-width: 0;
  height: 34px;
  padding: 0 10px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md);
  background: var(--bg-subtle);
  display: flex;
  align-items: center;
  gap: 7px;
  color: var(--text-primary);
}

.local-path-box.empty {
  color: var(--text-tertiary);
}

.local-path-box.has-error {
  border-color: var(--danger);
}

.path-box-icon {
  color: var(--text-secondary);
  flex-shrink: 0;
}

.local-path-val {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-family: var(--font-mono);
  font-size: 12.5px;
}

.local-path-box.empty .local-path-val {
  font-family: var(--font-sans);
}

.label-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  flex-wrap: wrap;
}

.drive-mode-badge {
  display: inline-flex;
  align-items: center;
  height: 19px;
  padding: 0 7px;
  border-radius: 999px;
  font-size: 11px;
  font-weight: 600;
  color: var(--accent);
  background: var(--accent-soft);
}

.drive-count-summary {
  font-size: 12px;
  color: var(--text-secondary);
  white-space: nowrap;
}

.drive-count-summary strong {
  color: var(--accent);
  font-weight: 600;
}

.drive-disabled-count {
  color: var(--text-tertiary);
}

/* Windows Drive Folder Checklist */
.drive-panel {
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md);
  background: var(--bg-surface);
  overflow: hidden;
}

.drive-panel.has-error {
  border-color: var(--danger);
}

.drive-toolbar {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 6px 8px;
  background: var(--bg-chrome);
  border-bottom: 1px solid var(--border);
}

.drive-search-wrap {
  flex: 1;
  min-width: 0;
  height: 26px;
  display: flex;
  align-items: center;
  gap: 5px;
  padding: 0 7px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-sm);
  background: var(--bg-input);
  transition: border-color 0.12s ease;
}

.drive-search-wrap:focus-within {
  border-color: var(--accent);
}

.drive-search-ico {
  color: var(--text-tertiary);
  flex-shrink: 0;
}

.drive-search-input {
  flex: 1;
  min-width: 0;
  height: 100%;
  border: none;
  background: transparent;
  font-size: 12px;
  color: var(--text-primary);
}

.drive-search-clear {
  width: 18px;
  height: 18px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-tertiary);
  flex-shrink: 0;
}

.drive-search-clear:hover:not(:disabled) {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.drive-toolbar-actions {
  display: flex;
  align-items: center;
  gap: 4px;
  flex-shrink: 0;
}

.drive-tool-btn {
  height: 26px;
  padding: 0 8px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-surface);
  font-size: 11.5px;
  font-weight: 500;
  color: var(--text-primary);
  white-space: nowrap;
  transition: background-color 0.1s ease, border-color 0.1s ease;
}

.drive-tool-btn:hover:not(:disabled) {
  background: var(--bg-subtle);
  border-color: var(--accent);
  color: var(--accent);
}

.drive-sub-tip {
  padding: 5px 10px;
  font-size: 11.5px;
  color: var(--accent);
  background: var(--accent-soft);
  border-bottom: 1px solid var(--border);
}

.drive-sub-tip-warn {
  color: var(--warning);
  background: var(--warning-bg);
}

.drive-list {
  max-height: 184px;
  overflow-y: auto;
  padding: 4px;
}

.drive-state {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 8px;
  flex-wrap: wrap;
  padding: 20px 12px;
  font-size: 12.5px;
  color: var(--text-secondary);
  text-align: center;
}

.drive-state-error {
  color: var(--danger);
}

.drive-row {
  display: flex;
  align-items: center;
  gap: 7px;
  min-height: 30px;
  padding: 4px 8px;
  border-radius: var(--radius-sm);
  cursor: pointer;
  user-select: none;
  transition: background-color 0.08s ease;
}

.drive-row:hover:not(.unavailable):not(.locked) {
  background: var(--bg-subtle);
}

.drive-row.checked {
  background: var(--bg-selected);
}

.drive-row.checked:hover:not(.locked) {
  background: var(--bg-selected-hover);
}

.drive-row.unavailable,
.drive-row.locked {
  cursor: default;
}

.drive-row.unavailable {
  color: var(--text-tertiary);
}

.drive-checkbox {
  width: 14px;
  height: 14px;
  margin: 0;
  accent-color: var(--accent);
  cursor: pointer;
  flex-shrink: 0;
}

.drive-checkbox:disabled {
  cursor: default;
}

.drive-folder-ico {
  color: var(--accent);
  flex-shrink: 0;
}

.drive-row.unavailable .drive-folder-ico {
  color: var(--text-tertiary);
}

.drive-folder-name {
  flex: 1;
  min-width: 0;
  font-size: 12.5px;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.drive-row.unavailable .drive-folder-name {
  color: var(--text-tertiary);
}

.drive-reason-tag {
  max-width: 48%;
  padding: 1px 7px;
  border-radius: var(--radius-sm);
  background: var(--bg-subtle);
  border: 1px solid var(--border);
  font-size: 11px;
  color: var(--text-secondary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  flex-shrink: 0;
}

.drive-scope-bar {
  padding: 6px 10px;
  font-size: 11.5px;
  line-height: 1.4;
  color: var(--text-secondary);
  background: var(--bg-subtle);
  border-top: 1px solid var(--border);
}

.cloud-example-row {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 5px 9px;
  border-radius: var(--radius-sm);
  background: var(--bg-subtle);
  border: 1px solid var(--border);
  font-size: 12px;
  min-width: 0;
}

.cloud-example-label {
  color: var(--text-secondary);
  flex-shrink: 0;
}

.cloud-example-path {
  flex: 1;
  min-width: 0;
  font-family: var(--font-mono);
  font-size: 12px;
  color: var(--accent);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.cloud-example-more,
.cloud-example-muted {
  font-size: 11.5px;
  color: var(--text-secondary);
  white-space: nowrap;
  flex-shrink: 0;
}

.cloud-example-muted {
  color: var(--text-tertiary);
}

.path-preview {
  font-size: 11.5px;
  font-family: var(--font-mono);
  color: var(--accent);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  max-width: 65%;
}

.cloud-input-wrap {
  flex: 1;
  min-width: 0;
  height: 34px;
  display: flex;
  align-items: center;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md);
  background: var(--bg-input);
  overflow: hidden;
  transition: border-color 0.12s ease, box-shadow 0.12s ease;
}

.cloud-input-wrap:focus-within {
  border-color: var(--accent);
  box-shadow: 0 0 0 2px var(--focus-ring);
}

.cloud-input-wrap.has-error {
  border-color: var(--danger);
}

.cloud-prefix {
  padding: 0 2px 0 10px;
  color: var(--text-tertiary);
  font-family: var(--font-mono);
  font-size: 13px;
  user-select: none;
}

.cloud-input {
  flex: 1;
  min-width: 0;
  height: 100%;
  padding: 0 10px 0 4px;
  border: none;
  background: transparent;
  color: var(--text-primary);
}

.btn-browse-active {
  background: var(--accent-soft);
  border-color: var(--border-selected);
  color: var(--accent);
}

/* Inline Cloud Browser */
.cloud-browser {
  margin-top: 6px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md);
  background: var(--bg-surface);
  overflow: hidden;
}

.browser-bar {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 6px 8px;
  background: var(--bg-chrome);
  border-bottom: 1px solid var(--border);
}

.browser-up-btn {
  width: 26px;
  height: 26px;
  flex-shrink: 0;
}

.browser-crumbs {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 2px;
  overflow-x: auto;
  scrollbar-width: none;
}

.browser-crumbs::-webkit-scrollbar {
  display: none;
}

.browser-crumb {
  height: 24px;
  padding: 0 5px;
  border-radius: var(--radius-sm);
  font-size: 12px;
  color: var(--text-secondary);
  white-space: nowrap;
  flex-shrink: 0;
}

.browser-crumb:hover:not(:disabled) {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.browser-crumb.current {
  color: var(--text-primary);
  font-weight: 600;
}

.browser-crumb-sep {
  color: var(--text-tertiary);
  flex-shrink: 0;
}

.browser-pick-cur {
  height: 26px;
  padding: 0 9px;
  font-size: 12px;
  flex-shrink: 0;
}

.browser-root-tip {
  padding: 5px 10px;
  font-size: 11.5px;
  color: var(--text-secondary);
  background: var(--bg-subtle);
  border-bottom: 1px solid var(--border);
}

.browser-list {
  max-height: 176px;
  overflow-y: auto;
  padding: 4px;
}

.browser-state {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding: 20px 12px;
  font-size: 12.5px;
  color: var(--text-secondary);
}

.browser-state-error {
  color: var(--danger);
  flex-wrap: wrap;
}

.browser-row {
  display: flex;
  align-items: center;
  gap: 8px;
  height: 30px;
  padding: 0 8px;
  border-radius: var(--radius-sm);
  cursor: pointer;
  transition: background-color 0.08s ease;
}

.browser-row:hover {
  background: var(--bg-subtle);
}

.browser-row.active {
  background: var(--bg-selected);
}

.browser-folder-ico {
  color: var(--accent);
  flex-shrink: 0;
}

.browser-row-name {
  flex: 1;
  min-width: 0;
  font-size: 12.5px;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.browser-row-pick {
  height: 22px;
  padding: 0 8px;
  border-radius: var(--radius-sm);
  font-size: 11.5px;
  font-weight: 500;
  color: var(--accent);
  background: var(--accent-soft);
  flex-shrink: 0;
}

.browser-row-pick:hover:not(:disabled) {
  background: var(--bg-selected-hover);
}

.browser-row-arrow {
  color: var(--text-tertiary);
  flex-shrink: 0;
}

.browser-more {
  display: flex;
  justify-content: center;
  padding: 6px 4px 4px;
}

/* Mode selector */
.mode-list {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.mode-option {
  width: 100%;
  display: flex;
  align-items: flex-start;
  gap: 9px;
  padding: 9px 11px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-surface);
  text-align: left;
  transition: border-color 0.1s ease, background-color 0.1s ease;
}

.mode-option:hover:not(:disabled) {
  background: var(--bg-subtle);
}

.mode-option.active {
  border-color: var(--accent);
  background: var(--bg-selected);
}

.mode-radio {
  width: 15px;
  height: 15px;
  margin-top: 2px;
  border-radius: 50%;
  border: 1.5px solid var(--border-strong);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
  background: var(--bg-input);
}

.mode-option.active .mode-radio {
  border-color: var(--accent);
}

.mode-radio-dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--accent);
}

.mode-ico {
  margin-top: 2px;
  color: var(--text-secondary);
  flex-shrink: 0;
}

.mode-option.active .mode-ico {
  color: var(--accent);
}

.mode-content {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.mode-title {
  font-size: 13px;
  font-weight: 600;
  color: var(--text-primary);
}

.mode-desc {
  font-size: 12px;
  color: var(--text-secondary);
  line-height: 1.4;
}

/* Sync note */
.sync-rule-note {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  padding: 9px 11px;
  border-radius: var(--radius-md);
  background: var(--bg-subtle);
  border: 1px solid var(--border);
  color: var(--text-secondary);
  font-size: 12px;
  line-height: 1.5;
}

.sync-rule-note.note-warn {
  background: var(--warning-bg);
  border-color: var(--warning-border);
  color: var(--warning);
}

.note-ico {
  margin-top: 2px;
  flex-shrink: 0;
}

.note-lines {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.submit-error-box {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  margin-top: 12px;
  padding: 9px 11px;
  border-radius: var(--radius-md);
  background: var(--danger-bg);
  border: 1px solid var(--danger-border);
  color: var(--danger);
  font-size: 12.5px;
  line-height: 1.45;
  word-break: break-word;
}

@media (max-width: 520px) {
  .local-picker-row,
  .cloud-input-row {
    flex-wrap: wrap;
  }

  .local-path-box,
  .cloud-input-wrap {
    flex-basis: 100%;
  }

  .inline-warn-banner {
    flex-wrap: wrap;
  }

  .drive-toolbar {
    flex-wrap: wrap;
  }

  .drive-search-wrap {
    flex-basis: 100%;
  }

  .drive-toolbar-actions {
    width: 100%;
    justify-content: flex-end;
  }

  .drive-row {
    flex-wrap: wrap;
    row-gap: 3px;
  }

  .drive-reason-tag {
    max-width: 100%;
    margin-left: 21px;
  }

  .cloud-example-row {
    flex-wrap: wrap;
  }

  .cloud-example-path {
    flex-basis: 100%;
  }
}
</style>
