<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue';
import UiIcon, { type UiIconName } from './UiIcon.vue';

export interface ContextMenuColorOption {
  value: string;
  label: string;
  active: boolean;
}

export interface ContextMenuTagOption {
  id: string;
  name: string;
  color: string;
  selected: boolean;
}

export interface ContextMenuItem {
  id: string;
  label?: string;
  title?: string;
  icon?: UiIconName;
  shortcut?: string;
  danger?: boolean;
  disabled?: boolean;
  divider?: boolean;
  kind?: 'colors' | 'tags';
  colors?: ContextMenuColorOption[];
  tags?: ContextMenuTagOption[];
  children?: ContextMenuItem[];
}

const props = defineProps<{
  visible: boolean;
  x: number;
  y: number;
  items: ContextMenuItem[];
}>();

const emit = defineEmits<{
  select: [id: string];
  selectColor: [color: string];
  toggleTag: [tagId: string];
  close: [];
}>();

const menuRef = ref<HTMLElement | null>(null);
const posX = ref(props.x);
const posY = ref(props.y);
const activeSubmenuId = ref<string | null>(null);

const activeSubmenu = computed<ContextMenuItem | null>(() => {
  if (!activeSubmenuId.value) return null;
  const found = props.items.find(
    (item) => item.id === activeSubmenuId.value && Array.isArray(item.children) && item.children.length > 0
  );
  return found || null;
});

const displayItems = computed<ContextMenuItem[]>(() =>
  activeSubmenu.value ? activeSubmenu.value.children || [] : props.items
);

async function clampPosition() {
  posX.value = props.x;
  posY.value = props.y;
  await nextTick();
  const el = menuRef.value;
  if (!el) return;
  const rect = el.getBoundingClientRect();
  const pad = 8;
  const maxX = Math.max(pad, window.innerWidth - rect.width - pad);
  const maxY = Math.max(pad, window.innerHeight - rect.height - pad);
  posX.value = Math.max(pad, Math.min(props.x, maxX));
  posY.value = Math.max(pad, Math.min(props.y, maxY));
}

watch(
  () => [props.visible, props.x, props.y, props.items],
  () => {
    activeSubmenuId.value = null;
    if (props.visible) {
      clampPosition();
    }
  },
  { immediate: true }
);

watch(activeSubmenuId, () => {
  if (props.visible) {
    clampPosition();
  }
});

const menuStyle = computed(() => ({
  left: `${posX.value}px`,
  top: `${posY.value}px`
}));

function onGlobalPointer(e: MouseEvent) {
  if (!props.visible) return;
  if (menuRef.value && !menuRef.value.contains(e.target as Node)) {
    emit('close');
  }
}

function onKeyDown(e: KeyboardEvent) {
  if (!props.visible) return;
  if (e.key === 'Escape') {
    e.stopPropagation();
    if (activeSubmenu.value) {
      activeSubmenuId.value = null;
    } else {
      emit('close');
    }
  } else if (e.key === 'ArrowLeft' && activeSubmenu.value) {
    e.stopPropagation();
    activeSubmenuId.value = null;
  }
}

function onResize() {
  if (props.visible) emit('close');
}

onMounted(() => {
  window.addEventListener('mousedown', onGlobalPointer, true);
  window.addEventListener('resize', onResize);
  window.addEventListener('keydown', onKeyDown, true);
});

onUnmounted(() => {
  window.removeEventListener('mousedown', onGlobalPointer, true);
  window.removeEventListener('resize', onResize);
  window.removeEventListener('keydown', onKeyDown, true);
});

function handleSelect(item: ContextMenuItem) {
  if (item.disabled || item.divider) return;
  if (item.children && item.children.length > 0) {
    activeSubmenuId.value = item.id;
    return;
  }
  emit('select', item.id);
  emit('close');
}

function goBackSubmenu() {
  activeSubmenuId.value = null;
}

function handleSelectColor(item: ContextMenuItem, color: string) {
  if (item.disabled) return;
  emit('selectColor', color);
  emit('close');
}

function handleToggleTag(item: ContextMenuItem, tagId: string) {
  if (item.disabled) return;
  emit('toggleTag', tagId);
  emit('close');
}
</script>

<template>
  <Teleport to="body">
    <div
      v-if="visible"
      ref="menuRef"
      class="context-menu"
      :style="menuStyle"
      role="menu"
      @contextmenu.prevent
    >
      <div v-if="activeSubmenu" class="ctx-sub-header">
        <button type="button" class="ctx-back-btn" @click="goBackSubmenu">
          <UiIcon name="back" :size="14" />
          <span class="ctx-back-label">{{ activeSubmenu.label }}</span>
        </button>
      </div>

      <template v-for="item in displayItems" :key="item.id">
        <div v-if="item.divider" class="ctx-divider" />
        <div v-else-if="item.kind === 'colors'" class="ctx-section ctx-colors-section">
          <div v-if="item.label" class="ctx-section-title">{{ item.label }}</div>
          <div class="ctx-color-row" role="group" :aria-label="item.label || '颜色'">
            <button
              v-for="opt in item.colors || []"
              :key="opt.label"
              type="button"
              class="ctx-color-dot"
              :class="{ active: opt.active }"
              :style="{ backgroundColor: opt.value || '#4DA3FF' }"
              :title="opt.label"
              :aria-label="opt.label"
              :aria-pressed="opt.active"
              :disabled="item.disabled"
              @click="handleSelectColor(item, opt.value)"
            >
              <UiIcon v-if="opt.active" name="check" :size="11" class="ctx-color-check" />
            </button>
          </div>
        </div>
        <div v-else-if="item.kind === 'tags'" class="ctx-section ctx-tags-section">
          <div v-if="item.label" class="ctx-section-title ctx-tags-title">{{ item.label }}</div>
          <div
            class="ctx-tag-list"
            :class="{ 'in-submenu': Boolean(activeSubmenu) }"
            role="group"
            :aria-label="item.label || activeSubmenu?.label || '标签'"
          >
            <button
              v-for="tag in item.tags || []"
              :key="tag.id"
              type="button"
              class="ctx-tag-item"
              :class="{ selected: tag.selected }"
              :title="tag.name"
              :disabled="item.disabled"
              role="menuitemcheckbox"
              :aria-checked="tag.selected"
              @click="handleToggleTag(item, tag.id)"
            >
              <span class="tag-dot" :style="{ backgroundColor: tag.color }" />
              <span class="ctx-tag-name">{{ tag.name }}</span>
              <UiIcon v-if="tag.selected" name="check" :size="13" class="ctx-tag-check" />
            </button>
          </div>
        </div>
        <button
          v-else
          type="button"
          class="ctx-item"
          :class="{ danger: item.danger }"
          :title="item.title"
          :disabled="item.disabled"
          role="menuitem"
          :aria-haspopup="item.children && item.children.length > 0 ? 'menu' : undefined"
          @click="handleSelect(item)"
        >
          <span class="ctx-ico">
            <UiIcon v-if="item.icon" :name="item.icon" :size="15" />
          </span>
          <span class="ctx-label">{{ item.label }}</span>
          <span v-if="item.shortcut" class="ctx-shortcut">{{ item.shortcut }}</span>
          <UiIcon
            v-else-if="item.children && item.children.length > 0"
            name="chevronRight"
            :size="13"
            class="ctx-chevron"
          />
        </button>
      </template>
    </div>
  </Teleport>
</template>

<style scoped>
.context-menu {
  position: fixed;
  z-index: 1200;
  min-width: 196px;
  max-width: min(260px, calc(100vw - 16px));
  max-height: calc(100vh - 16px);
  overflow-y: auto;
  overflow-x: hidden;
  padding: 5px;
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-popover);
}

.ctx-item {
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
  transition: background-color 0.08s ease;
}

.ctx-item:hover:not(:disabled) {
  background: var(--bg-hover);
}

.ctx-item.danger {
  color: var(--danger);
}

.ctx-item.danger:hover:not(:disabled) {
  background: var(--danger-bg);
}

.ctx-ico {
  width: 16px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
}

.ctx-item.danger .ctx-ico {
  color: var(--danger);
}

.ctx-label {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.ctx-shortcut {
  font-size: 11.5px;
  color: var(--text-tertiary);
}

.ctx-chevron {
  color: var(--text-tertiary);
  flex-shrink: 0;
}

.ctx-sub-header {
  padding-bottom: 4px;
  margin-bottom: 4px;
  border-bottom: 1px solid var(--border);
}

.ctx-back-btn {
  width: 100%;
  display: flex;
  align-items: center;
  gap: 7px;
  height: 28px;
  padding: 0 8px;
  border-radius: var(--radius-sm);
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text-primary);
  text-align: left;
  transition: background-color 0.08s ease;
}

.ctx-back-btn:hover {
  background: var(--bg-hover);
}

.ctx-back-label {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.ctx-divider {
  height: 1px;
  background: var(--border);
  margin: 4px 6px;
}

.ctx-section {
  min-width: 0;
}

.ctx-colors-section {
  padding: 4px 10px 6px;
}

.ctx-section-title {
  font-size: 11px;
  font-weight: 500;
  color: var(--text-tertiary);
  line-height: 1.2;
  margin-bottom: 6px;
}

.ctx-color-row {
  display: flex;
  align-items: center;
  flex-wrap: nowrap;
  gap: 6px;
  padding: 2px 1px;
}

.ctx-color-dot {
  width: 20px;
  height: 20px;
  border-radius: 50%;
  flex-shrink: 0;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border: 1px solid rgba(15, 23, 42, 0.1);
  transition: transform 0.1s ease, box-shadow 0.1s ease;
}

.ctx-color-dot:hover:not(:disabled) {
  transform: scale(1.12);
}

.ctx-color-dot.active {
  border-color: transparent;
  box-shadow: 0 0 0 1.5px var(--bg-elevated), 0 0 0 3px var(--accent);
}

.ctx-color-check {
  color: #ffffff;
}

.ctx-tags-section {
  padding: 4px 0 4px;
}

.ctx-tags-title {
  padding: 0 10px;
  margin-bottom: 4px;
}

.ctx-tag-list {
  max-height: 112px;
  overflow-y: auto;
  overflow-x: hidden;
  display: flex;
  flex-direction: column;
  gap: 1px;
}

.ctx-tag-list.in-submenu {
  max-height: 220px;
}

.ctx-tag-item {
  width: 100%;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 8px;
  height: 27px;
  flex-shrink: 0;
  padding: 0 10px;
  border-radius: var(--radius-sm);
  font-size: 12.5px;
  color: var(--text-primary);
  text-align: left;
  transition: background-color 0.08s ease;
}

.ctx-tag-item:hover:not(:disabled) {
  background: var(--bg-hover);
}

.ctx-tag-item.selected {
  background: var(--bg-selected);
  color: var(--accent);
  font-weight: 500;
}

.ctx-tag-item.selected:hover:not(:disabled) {
  background: var(--bg-selected-hover);
}

.ctx-tag-name {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.ctx-tag-check {
  color: var(--accent);
  flex-shrink: 0;
}
</style>
