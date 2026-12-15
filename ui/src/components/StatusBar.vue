<script setup lang="ts">
import { computed } from 'vue';
import UiIcon from './UiIcon.vue';
import { formatBytes } from '../utils/format';
import type { ActiveSection, Entry, ErrorRecord, ViewMode } from '../types';

const props = defineProps<{
  section: ActiveSection;
  loadedCount: number;
  totalCount: number;
  selectedEntries: Entry[];
  connected: boolean;
  busy: boolean;
  statusText: string;
  lastError: ErrorRecord | null;
  viewMode: ViewMode;
  currentBucket?: string;
  projectRoot?: string;
  gitCount?: number;
  gitTotal?: number;
  gitAccountCount?: number;
}>();

const emit = defineEmits<{
  download: [entry: Entry];
  openLocal: [entry: Entry];
  openSettings: [];
  changeView: [mode: ViewMode];
}>();

const isListLikeSection = computed(
  () =>
    props.section === 'all' ||
    props.section === 'recent' ||
    props.section === 'tag' ||
    props.section === 'project' ||
    props.section === 'trash'
);

const singleSelected = computed(() =>
  props.selectedEntries.length === 1 ? props.selectedEntries[0] : null
);

const selectedFilesSize = computed(() => {
  let sum = 0;
  let hasFile = false;
  for (const item of props.selectedEntries) {
    if (!item.folder) {
      sum += item.size || 0;
      hasFile = true;
    }
  }
  return hasFile ? formatBytes(sum) : '';
});

const itemCountLabel = computed(() => {
  if (props.section === 'git') {
    const c = props.gitCount ?? 0;
    const t = props.gitTotal ?? 0;
    if (c < t) return `显示 ${c} / ${t} 个项目`;
    return `${t} 个项目`;
  }
  if (!isListLikeSection.value) return '';
  if (props.totalCount > props.loadedCount) {
    return `已加载 ${props.loadedCount} / ${props.totalCount} 个项目`;
  }
  return `${props.totalCount} 个项目`;
});
</script>

<template>
  <footer class="status-bar">
    <div class="status-left">
      <span v-if="itemCountLabel" class="status-item">
        {{ itemCountLabel }}
      </span>

      <template v-if="section === 'git'">
        <span class="status-sep" />
        <span class="status-item status-muted">
          <UiIcon name="globe" :size="14" />
          <span>{{ gitAccountCount ? `已配置 ${gitAccountCount} 个代码账户` : '未配置代码账户' }}</span>
        </span>
      </template>

      <template v-else-if="section === 'project'">
        <span class="status-sep" />
        <span class="status-item status-muted" :title="projectRoot || '本机项目'">
          <UiIcon name="gitBranch" :size="14" />
          <span>本机项目（只读）</span>
        </span>
      </template>

      <template v-else-if="connected && currentBucket">
        <span class="status-sep" />
        <span class="status-item status-muted" :title="`当前 OSS 桶：${currentBucket}`">
          <UiIcon name="cloud" :size="14" />
          <span>{{ currentBucket }}</span>
        </span>
      </template>

      <template v-if="isListLikeSection && selectedEntries.length > 0">
        <span class="status-sep" />
        <span class="status-item">
          已选择 {{ selectedEntries.length }} 项
          <template v-if="selectedFilesSize">&nbsp;&nbsp;{{ selectedFilesSize }}</template>
        </span>
      </template>

      <!-- Single file cloud/local status -->
      <template v-if="section !== 'trash' && section !== 'project' && singleSelected && !singleSelected.folder">
        <span class="status-sep" />
        <span class="status-item status-cloud">
          <template v-if="singleSelected.projectRoot">
            <UiIcon name="gitBranch" :size="14" class="icon-muted" />
            <span>本机项目（只读）</span>
          </template>
          <template v-else-if="singleSelected.localOnly">
            <UiIcon name="desktop" :size="15" class="icon-muted" />
            <span>{{ singleSelected.syncStatus || '仅本机（尚未同步到云端）' }}</span>
          </template>
          <template v-else-if="singleSelected.local">
            <UiIcon name="cloudCheck" :size="15" class="icon-success" />
            <span>{{ singleSelected.syncStatus || '本机已缓存' }}</span>
          </template>
          <template v-else>
            <UiIcon name="cloud" :size="15" class="icon-muted" />
            <span>{{ singleSelected.syncStatus || '仅云端' }}</span>
            <button
              type="button"
              class="status-link"
              @click="emit('download', singleSelected)"
            >
              下载到本机
            </button>
          </template>
        </span>
      </template>

      <!-- Single folder mapped / localOnly status -->
      <template v-else-if="section !== 'trash' && section !== 'project' && singleSelected && singleSelected.folder && singleSelected.projectRoot">
        <span class="status-sep" />
        <span class="status-item status-cloud">
          <UiIcon name="gitBranch" :size="14" class="icon-muted" />
          <span>本机项目（只读）</span>
        </span>
      </template>
      <template v-else-if="section !== 'trash' && section !== 'project' && singleSelected && singleSelected.folder && singleSelected.localOnly">
        <span class="status-sep" />
        <span class="status-item status-cloud">
          <UiIcon name="desktop" :size="14" class="icon-muted" />
          <span>{{ singleSelected.syncStatus || '仅本机目录' }}</span>
        </span>
      </template>
      <template v-else-if="section !== 'trash' && section !== 'project' && singleSelected && singleSelected.folder && singleSelected.mapped">
        <span class="status-sep" />
        <span class="status-item status-cloud">
          <UiIcon name="sync" :size="14" class="icon-accent" />
          <span>已映射本机</span>
          <button
            type="button"
            class="status-link"
            @click="emit('openLocal', singleSelected)"
          >
            打开本机目录
          </button>
        </span>
      </template>

      <!-- Live sync / busy / connection / error message -->
      <template v-if="busy">
        <span class="status-sep" />
        <span class="status-item status-live" :title="statusText || '正在同步'">
          <span class="spinner" />
          <span class="status-ellipsis">{{ statusText || '正在处理...' }}</span>
        </span>
      </template>
      <template v-else-if="!connected && section !== 'git' && section !== 'project'">
        <span class="status-sep" />
        <span class="status-item status-warn">
          <UiIcon name="cloudOff" :size="14" />
          <span>未连接 OSS</span>
          <button type="button" class="status-link" @click="emit('openSettings')">
            配置连接
          </button>
        </span>
      </template>
      <template v-else-if="lastError">
        <span class="status-sep" />
        <button
          type="button"
          class="status-item status-error-btn"
          :title="lastError.message"
          @click="emit('openSettings')"
        >
          <UiIcon name="alert" :size="14" />
          <span class="status-ellipsis">{{ lastError.message }}</span>
        </button>
      </template>
      <template v-else-if="statusText">
        <span class="status-sep" />
        <span class="status-item status-muted" :title="statusText">
          <span class="status-ellipsis">{{ statusText }}</span>
        </span>
      </template>
    </div>

    <!-- Bottom-right View Toggle -->
    <div v-if="isListLikeSection" class="status-right">
      <button
        type="button"
        class="view-toggle-btn"
        :class="{ active: viewMode === 'list' }"
        title="详细信息"
        @click="emit('changeView', 'list')"
      >
        <UiIcon name="viewList" :size="15" />
      </button>
      <button
        type="button"
        class="view-toggle-btn"
        :class="{ active: viewMode === 'tiles' }"
        title="横向平铺"
        @click="emit('changeView', 'tiles')"
      >
        <UiIcon name="viewTiles" :size="15" />
      </button>
    </div>
  </footer>
</template>

<style scoped>
.status-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  height: 36px;
  padding: 0 14px;
  background: var(--bg-chrome);
  border-top: 1px solid var(--border);
  font-size: 12.5px;
  color: var(--text-secondary);
  flex-shrink: 0;
}

.status-left {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
  overflow: hidden;
}

.status-item {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  white-space: nowrap;
  color: var(--text-primary);
}

.status-muted {
  color: var(--text-secondary);
  min-width: 0;
}

.status-live {
  color: var(--accent);
  min-width: 0;
}

.status-warn {
  color: var(--warning);
}

.status-error-btn {
  color: var(--danger);
  padding: 2px 6px;
  border-radius: var(--radius-sm);
  min-width: 0;
}

.status-error-btn:hover {
  background: var(--danger-bg);
}

.status-ellipsis {
  max-width: 280px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.status-sep {
  width: 1px;
  height: 14px;
  background: var(--border-strong);
  flex-shrink: 0;
}

.status-cloud {
  color: var(--text-secondary);
}

.icon-success {
  color: var(--success);
}

.icon-accent {
  color: var(--accent);
}

.icon-muted {
  color: var(--text-secondary);
}

.status-link {
  color: var(--accent);
  font-size: 12.5px;
  font-weight: 500;
  padding: 0 2px;
}

.status-link:hover {
  text-decoration: underline;
}

.status-right {
  display: flex;
  align-items: center;
  gap: 4px;
  flex-shrink: 0;
}

.view-toggle-btn {
  width: 28px;
  height: 24px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
  transition: background-color 0.12s ease, color 0.12s ease;
}

.view-toggle-btn:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.view-toggle-btn.active {
  background: var(--bg-selected);
  color: var(--accent);
}
</style>
