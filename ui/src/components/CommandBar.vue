<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue';
import UiIcon from './UiIcon.vue';
import type { ActiveSection, ClipboardState, Entry, SortField, ViewMode } from '../types';

const props = defineProps<{
  section: ActiveSection;
  connected: boolean;
  busy: boolean;
  selectedEntries: Entry[];
  clipboard: ClipboardState | null;
  sortField: SortField;
  sortDesc: boolean;
  viewMode: ViewMode;
}>();

const emit = defineEmits<{
  mkdir: [];
  upload: [];
  download: [entry: Entry];
  cut: [];
  copy: [];
  paste: [];
  rename: [entry: Entry];
  delete: [];
  preview: [entry: Entry];
  decorate: [entry: Entry];
  versions: [entry: Entry];
  map: [entry: Entry];
  unmap: [entry: Entry];
  openLocal: [entry: Entry];
  openProjectExplorer: [];
  undelete: [];
  addSync: [];
  sync: [];
  rescan: [];
  changeSort: [field: SortField, desc: boolean];
  changeView: [mode: ViewMode];
}>();

const openMenu = ref<'sort' | 'view' | 'more' | null>(null);
const barRef = ref<HTMLElement | null>(null);

const isFileSection = computed(
  () => props.section === 'all' || props.section === 'recent' || props.section === 'tag'
);

const singleSelected = computed(() =>
  props.selectedEntries.length === 1 ? props.selectedEntries[0] : null
);

const hasLocalOnlySelected = computed(() =>
  props.selectedEntries.some((entry) => entry.localOnly)
);

const hasProjectSelected = computed(() =>
  props.selectedEntries.some((entry) => Boolean(entry.projectRoot))
);

const singleCloudSelected = computed(() =>
  singleSelected.value && !singleSelected.value.localOnly ? singleSelected.value : null
);

const canCreateOrUpload = computed(() => props.section === 'all' && props.connected);
const canDownload = computed(
  () => !!singleCloudSelected.value && !singleCloudSelected.value.folder
);
const canCutOrCopy = computed(
  () => isFileSection.value && props.selectedEntries.length > 0 && !hasLocalOnlySelected.value
);
const canPaste = computed(
  () => props.section === 'all' && !!props.clipboard && props.clipboard.entries.length > 0
);
const canRename = computed(() => isFileSection.value && !!singleCloudSelected.value);
const canDelete = computed(
  () => isFileSection.value && props.selectedEntries.length > 0 && !hasLocalOnlySelected.value
);
const canUndelete = computed(() => props.section === 'trash' && props.selectedEntries.length > 0);

function toggleMenu(name: 'sort' | 'view' | 'more') {
  openMenu.value = openMenu.value === name ? null : name;
}

function closeMenu() {
  openMenu.value = null;
}

function onDocClick(e: MouseEvent) {
  if (!openMenu.value) return;
  if (barRef.value && !barRef.value.contains(e.target as Node)) {
    openMenu.value = null;
  }
}

onMounted(() => {
  window.addEventListener('mousedown', onDocClick);
});

onUnmounted(() => {
  window.removeEventListener('mousedown', onDocClick);
});

function selectSortField(field: SortField) {
  emit('changeSort', field, props.sortDesc);
  closeMenu();
}

function selectSortOrder(desc: boolean) {
  emit('changeSort', props.sortField, desc);
  closeMenu();
}

function selectViewMode(mode: ViewMode) {
  emit('changeView', mode);
  closeMenu();
}
</script>

<template>
  <div v-if="section !== 'settings' && section !== 'git' && section !== 'notes'" ref="barRef" class="command-bar">
    <!-- Left Command Group -->
    <div class="cmd-left">
      <template v-if="isFileSection">
        <button
          type="button"
          class="cmd-btn"
          :disabled="!canCreateOrUpload"
          title="在当前目录新建文件夹"
          @click="emit('mkdir')"
        >
          <UiIcon name="plus" :size="15" />
          <span>新建</span>
        </button>

        <span class="cmd-sep" />

        <button
          type="button"
          class="cmd-btn"
          :disabled="!canCreateOrUpload"
          title="上传文件到当前目录"
          @click="emit('upload')"
        >
          <UiIcon name="upload" :size="15" />
          <span>上传</span>
        </button>

        <button
          type="button"
          class="cmd-btn"
          :disabled="!canDownload"
          :title="
            singleSelected?.projectRoot
              ? '本机项目文件为只读，无需从云端下载'
              : singleSelected?.localOnly
                ? '仅本机文件，尚未同步到云端'
                : '下载所选文件到本机'
          "
          @click="singleCloudSelected && emit('download', singleCloudSelected)"
        >
          <UiIcon name="download" :size="15" />
          <span>下载</span>
        </button>

        <span class="cmd-sep" />

        <button
          type="button"
          class="cmd-icon-btn"
          :disabled="!canCutOrCopy"
          :title="
            hasProjectSelected
              ? '包含本机项目内容，不支持云端移动'
              : hasLocalOnlySelected
                ? '包含仅本机项目，暂不支持云端移动'
                : '剪切 (Ctrl+X)'
          "
          @click="emit('cut')"
        >
          <UiIcon name="cut" :size="16" />
        </button>

        <button
          type="button"
          class="cmd-icon-btn"
          :disabled="!canCutOrCopy"
          :title="
            hasProjectSelected
              ? '包含本机项目内容，不支持云端复制'
              : hasLocalOnlySelected
                ? '包含仅本机项目，暂不支持云端复制'
                : '复制 (Ctrl+C)'
          "
          @click="emit('copy')"
        >
          <UiIcon name="copy" :size="16" />
        </button>

        <button
          type="button"
          class="cmd-icon-btn"
          :class="{ active: canPaste }"
          :disabled="!canPaste"
          :title="
            clipboard
              ? `粘贴 (${clipboard.mode === 'move' ? '移动' : '复制'} ${clipboard.entries.length} 项)`
              : '粘贴 (Ctrl+V)'
          "
          @click="emit('paste')"
        >
          <UiIcon name="paste" :size="16" />
          <span v-if="clipboard && clipboard.entries.length > 0" class="clip-badge">
            {{ clipboard.entries.length }}
          </span>
        </button>

        <button
          type="button"
          class="cmd-icon-btn"
          :disabled="!canRename"
          :title="
            singleSelected?.projectRoot
              ? '本机项目为只读，不支持重命名'
              : singleSelected?.localOnly
                ? '仅本机项目，暂不支持云端重命名'
                : '重命名 (F2)'
          "
          @click="singleCloudSelected && emit('rename', singleCloudSelected)"
        >
          <UiIcon name="rename" :size="16" />
        </button>

        <button
          type="button"
          class="cmd-icon-btn danger-hover"
          :disabled="!canDelete"
          :title="
            hasProjectSelected
              ? '包含本机项目内容，不支持云端删除'
              : hasLocalOnlySelected
                ? '包含仅本机项目，暂不支持云端删除'
                : '删除 (Delete)'
          "
          @click="emit('delete')"
        >
          <UiIcon name="delete" :size="16" />
        </button>
      </template>

      <template v-else-if="section === 'project'">
        <button
          type="button"
          class="cmd-btn"
          title="在 Windows 资源管理器中打开项目根目录"
          @click="emit('openProjectExplorer')"
        >
          <UiIcon name="folderOpen" :size="15" />
          <span>在资源管理器中打开</span>
        </button>
      </template>

      <template v-else-if="section === 'trash'">
        <button
          type="button"
          class="cmd-btn"
          :disabled="!canUndelete"
          title="恢复所选项目到原路径"
          @click="emit('undelete')"
        >
          <UiIcon name="restore" :size="15" />
          <span>恢复所选</span>
        </button>
      </template>

      <template v-else-if="section === 'sync'">
        <button
          type="button"
          class="cmd-btn cmd-btn-accent"
          @click="emit('addSync')"
        >
          <UiIcon name="plus" :size="15" />
          <span>添加同步目录</span>
        </button>
        <span class="cmd-sep" />
        <button
          type="button"
          class="cmd-btn"
          :disabled="!connected || busy"
          @click="emit('sync')"
        >
          <UiIcon name="sync" :size="15" />
          <span>立即同步</span>
        </button>
        <button
          type="button"
          class="cmd-btn"
          :disabled="!connected || busy"
          @click="emit('rescan')"
        >
          <UiIcon name="rescan" :size="15" />
          <span>重扫云端</span>
        </button>
      </template>
    </div>

    <!-- Right Command Group -->
    <div class="cmd-right">
      <!-- Sort Dropdown -->
      <div v-if="isFileSection || section === 'trash' || section === 'project'" class="dropdown-anchor">
        <button
          type="button"
          class="cmd-btn"
          :class="{ open: openMenu === 'sort' }"
          @click="toggleMenu('sort')"
        >
          <UiIcon name="sort" :size="15" />
          <span>排序</span>
          <UiIcon name="chevronDown" :size="13" class="caret" />
        </button>
        <div v-if="openMenu === 'sort'" class="dropdown-menu">
          <button type="button" class="menu-item" @click="selectSortField('name')">
            <span class="menu-check">
              <UiIcon v-if="sortField === 'name'" name="check" :size="14" />
            </span>
            <span>名称</span>
          </button>
          <button type="button" class="menu-item" @click="selectSortField('type')">
            <span class="menu-check">
              <UiIcon v-if="sortField === 'type'" name="check" :size="14" />
            </span>
            <span>文件类型</span>
          </button>
          <button type="button" class="menu-item" @click="selectSortField('modified')">
            <span class="menu-check">
              <UiIcon v-if="sortField === 'modified'" name="check" :size="14" />
            </span>
            <span>修改日期</span>
          </button>
          <button type="button" class="menu-item" @click="selectSortField('size')">
            <span class="menu-check">
              <UiIcon v-if="sortField === 'size'" name="check" :size="14" />
            </span>
            <span>大小</span>
          </button>
          <div class="menu-divider" />
          <button type="button" class="menu-item" @click="selectSortOrder(false)">
            <span class="menu-check">
              <UiIcon v-if="!sortDesc" name="check" :size="14" />
            </span>
            <span>升序</span>
          </button>
          <button type="button" class="menu-item" @click="selectSortOrder(true)">
            <span class="menu-check">
              <UiIcon v-if="sortDesc" name="check" :size="14" />
            </span>
            <span>降序</span>
          </button>
        </div>
      </div>

      <!-- View Dropdown -->
      <div v-if="isFileSection || section === 'trash' || section === 'project'" class="dropdown-anchor">
        <button
          type="button"
          class="cmd-btn"
          :class="{ open: openMenu === 'view' }"
          @click="toggleMenu('view')"
        >
          <UiIcon :name="viewMode === 'list' ? 'viewList' : 'viewTiles'" :size="15" />
          <span>查看</span>
          <UiIcon name="chevronDown" :size="13" class="caret" />
        </button>
        <div v-if="openMenu === 'view'" class="dropdown-menu">
          <button type="button" class="menu-item" @click="selectViewMode('list')">
            <span class="menu-check">
              <UiIcon v-if="viewMode === 'list'" name="check" :size="14" />
            </span>
            <UiIcon name="viewList" :size="14" />
            <span>详细信息</span>
          </button>
          <button type="button" class="menu-item" @click="selectViewMode('tiles')">
            <span class="menu-check">
              <UiIcon v-if="viewMode === 'tiles'" name="check" :size="14" />
            </span>
            <UiIcon name="viewTiles" :size="14" />
            <span>横向平铺</span>
          </button>
        </div>
      </div>

      <!-- More Actions Dropdown -->
      <div v-if="isFileSection" class="dropdown-anchor">
        <button
          type="button"
          class="cmd-icon-btn"
          :class="{ open: openMenu === 'more' }"
          title="更多操作"
          @click="toggleMenu('more')"
        >
          <UiIcon name="more" :size="16" />
        </button>
        <div v-if="openMenu === 'more'" class="dropdown-menu dropdown-menu-wide">
          <template v-if="singleCloudSelected">
            <button
              v-if="!singleCloudSelected.folder"
              type="button"
              class="menu-item"
              @click="
                emit('preview', singleCloudSelected);
                closeMenu();
              "
            >
              <UiIcon name="eye" :size="15" />
              <span>预览 (空格)</span>
            </button>
            <button
              type="button"
              class="menu-item"
              @click="
                emit('decorate', singleCloudSelected);
                closeMenu();
              "
            >
              <UiIcon :name="singleCloudSelected.folder ? 'palette' : 'tag'" :size="15" />
              <span>{{ singleCloudSelected.folder ? '外观与标签...' : '管理标签...' }}</span>
            </button>
            <button
              v-if="!singleCloudSelected.folder"
              type="button"
              class="menu-item"
              @click="
                emit('versions', singleCloudSelected);
                closeMenu();
              "
            >
              <UiIcon name="history" :size="15" />
              <span>历史版本...</span>
            </button>
            <template v-if="singleCloudSelected.folder">
              <button
                v-if="!singleCloudSelected.mapped"
                type="button"
                class="menu-item"
                @click="
                  emit('map', singleCloudSelected);
                  closeMenu();
                "
              >
                <UiIcon name="link" :size="15" />
                <span>添加到本机映射...</span>
              </button>
              <template v-else>
                <button
                  type="button"
                  class="menu-item"
                  @click="
                    emit('openLocal', singleCloudSelected);
                    closeMenu();
                  "
                >
                  <UiIcon name="folderOpen" :size="15" />
                  <span>打开本机目录</span>
                </button>
                <button
                  type="button"
                  class="menu-item"
                  @click="
                    emit('unmap', singleCloudSelected);
                    closeMenu();
                  "
                >
                  <UiIcon name="unlink" :size="15" />
                  <span>取消本机映射</span>
                </button>
              </template>
            </template>
            <div class="menu-divider" />
          </template>
          <template v-else-if="singleSelected && singleSelected.projectRoot">
            <button
              v-if="!singleSelected.folder"
              type="button"
              class="menu-item"
              @click="
                emit('preview', singleSelected);
                closeMenu();
              "
            >
              <UiIcon name="eye" :size="15" />
              <span>预览 (空格)</span>
            </button>
            <button type="button" class="menu-item" disabled>
              <UiIcon name="gitBranch" :size="15" />
              <span>本机项目（只读）</span>
            </button>
            <div class="menu-divider" />
          </template>
          <template v-else-if="singleSelected && singleSelected.localOnly">
            <button
              v-if="singleSelected.folder && singleSelected.mapped"
              type="button"
              class="menu-item"
              @click="
                emit('openLocal', singleSelected);
                closeMenu();
              "
            >
              <UiIcon name="folderOpen" :size="15" />
              <span>打开本机目录</span>
            </button>
            <button type="button" class="menu-item" disabled>
              <UiIcon name="desktop" :size="15" />
              <span>仅本机项目，无云端操作</span>
            </button>
            <div class="menu-divider" />
          </template>
          <button
            type="button"
            class="menu-item"
            :disabled="!connected || busy"
            @click="
              emit('sync');
              closeMenu();
            "
          >
            <UiIcon name="sync" :size="15" />
            <span>立即增量同步</span>
          </button>
          <button
            type="button"
            class="menu-item"
            :disabled="!connected || busy"
            @click="
              emit('rescan');
              closeMenu();
            "
          >
            <UiIcon name="rescan" :size="15" />
            <span>重新扫描云端仓库</span>
          </button>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.command-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  height: 44px;
  padding: 0 12px;
  background: var(--bg-app);
  border-bottom: 1px solid var(--border);
  flex-shrink: 0;
}

.cmd-left,
.cmd-right {
  display: flex;
  align-items: center;
  gap: 4px;
}

.cmd-left {
  overflow-x: auto;
  scrollbar-width: none;
}

.cmd-left::-webkit-scrollbar {
  display: none;
}

.cmd-btn {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 30px;
  padding: 0 10px;
  border-radius: var(--radius-md);
  font-size: 13px;
  color: var(--text-primary);
  white-space: nowrap;
  transition: background-color 0.12s ease;
}

.cmd-btn:hover:not(:disabled),
.cmd-btn.open {
  background: var(--bg-hover);
}

.cmd-btn-accent {
  color: var(--accent);
  font-weight: 500;
}

.cmd-btn-accent:hover:not(:disabled) {
  background: var(--accent-soft);
}

.cmd-icon-btn {
  position: relative;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 32px;
  height: 30px;
  border-radius: var(--radius-md);
  color: var(--text-primary);
  transition: background-color 0.12s ease, color 0.12s ease;
}

.cmd-icon-btn:hover:not(:disabled),
.cmd-icon-btn.open {
  background: var(--bg-hover);
}

.cmd-icon-btn.active {
  color: var(--accent);
}

.cmd-icon-btn.danger-hover:hover:not(:disabled) {
  color: var(--danger);
  background: var(--danger-bg);
}

.clip-badge {
  position: absolute;
  top: 2px;
  right: 2px;
  min-width: 14px;
  height: 14px;
  padding: 0 3px;
  border-radius: 999px;
  background: var(--btn-primary-bg);
  color: #ffffff;
  font-size: 10px;
  font-weight: 600;
  line-height: 14px;
  text-align: center;
}

.cmd-sep {
  width: 1px;
  height: 18px;
  background: var(--border);
  margin: 0 4px;
  flex-shrink: 0;
}

.caret {
  color: var(--text-secondary);
}

.dropdown-anchor {
  position: relative;
}

.dropdown-menu {
  position: absolute;
  top: calc(100% + 4px);
  right: 0;
  min-width: 148px;
  padding: 4px;
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-popover);
  z-index: 200;
}

.dropdown-menu-wide {
  min-width: 184px;
}

.menu-item {
  width: 100%;
  display: flex;
  align-items: center;
  gap: 8px;
  height: 32px;
  padding: 0 10px;
  border-radius: var(--radius-sm);
  font-size: 13px;
  color: var(--text-primary);
  text-align: left;
}

.menu-item:hover:not(:disabled) {
  background: var(--bg-hover);
}

.menu-check {
  width: 14px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--accent);
}

.menu-divider {
  height: 1px;
  background: var(--border);
  margin: 4px 6px;
}
</style>
