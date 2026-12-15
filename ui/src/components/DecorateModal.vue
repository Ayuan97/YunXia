<script setup lang="ts">
import { ref, watch } from 'vue';
import EntryIcon from './EntryIcon.vue';
import UiIcon from './UiIcon.vue';
import { FOLDER_COLOR_PRESETS, FOLDER_ICONS, type Entry, type FolderIconName, type Tag } from '../types';

const props = defineProps<{
  entry: Entry | null;
  tags: Tag[];
  submitting: boolean;
}>();

const emit = defineEmits<{
  close: [];
  save: [payload: { path: string; color: string; icon: string; tags: string[] }];
  openAddTag: [];
}>();

const color = ref('');
const icon = ref<FolderIconName>('folder');
const selectedTags = ref<Set<string>>(new Set());

watch(
  () => props.entry,
  (e) => {
    if (!e) return;
    color.value = e.folder ? e.color || '' : '';
    const validIcons = FOLDER_ICONS.map((i) => i.value);
    icon.value = e.folder && validIcons.includes(e.icon as FolderIconName)
      ? (e.icon as FolderIconName)
      : 'folder';
    selectedTags.value = new Set(e.tags || []);
  },
  { immediate: true }
);

function toggleTag(id: string) {
  const next = new Set(selectedTags.value);
  if (next.has(id)) {
    next.delete(id);
  } else {
    next.add(id);
  }
  selectedTags.value = next;
}

function handleSave() {
  if (!props.entry) return;
  emit('save', {
    path: props.entry.path,
    color: props.entry.folder ? color.value : '',
    icon: props.entry.folder ? icon.value : '',
    tags: Array.from(selectedTags.value)
  });
}
</script>

<template>
  <Teleport to="body">
    <div v-if="entry" class="modal-backdrop" @mousedown.self="emit('close')">
      <div class="modal-card decorate-card" role="dialog" aria-modal="true">
        <div class="modal-header">
          <h3 class="modal-title">
            {{ entry.folder ? '文件夹外观与标签' : '管理文件标签' }}
          </h3>
          <button type="button" class="icon-btn" title="关闭" @click="emit('close')">
            <UiIcon name="close" :size="15" />
          </button>
        </div>

        <div class="modal-body">
          <!-- Live Preview -->
          <div class="preview-strip">
            <EntryIcon
              :name="entry.name"
              :folder="entry.folder"
              :color="entry.folder ? color : ''"
              :icon="entry.folder ? icon : ''"
              :mapped="entry.mapped"
              :local="entry.local"
              :size="44"
            />
            <div class="preview-info">
              <div class="preview-name">{{ entry.name }}</div>
              <div class="preview-path">/{{ entry.path }}</div>
            </div>
          </div>

          <!-- Folder Color & Icon (folders only per brief.md) -->
          <template v-if="entry.folder">
            <div class="field-group">
              <label class="field-label">文件夹颜色</label>
              <div class="color-row">
                <button
                  v-for="preset in FOLDER_COLOR_PRESETS"
                  :key="preset.label"
                  type="button"
                  class="color-swatch"
                  :class="{ active: color.toLowerCase() === preset.value.toLowerCase() }"
                  :style="{ backgroundColor: preset.value || '#4DA3FF' }"
                  :title="preset.label"
                  @click="color = preset.value"
                >
                  <UiIcon
                    v-if="color.toLowerCase() === preset.value.toLowerCase()"
                    name="check"
                    :size="13"
                    class="swatch-check"
                  />
                </button>

                <label class="custom-color-btn" title="自定义颜色">
                  <input
                    type="color"
                    :value="color || '#4DA3FF'"
                    class="color-native"
                    @input="color = ($event.target as HTMLInputElement).value"
                  />
                  <span>自定义</span>
                </label>
              </div>
            </div>

            <div class="field-group">
              <label class="field-label">文件夹图标</label>
              <div class="icon-grid">
                <button
                  v-for="opt in FOLDER_ICONS"
                  :key="opt.value"
                  type="button"
                  class="icon-choice"
                  :class="{ active: icon === opt.value }"
                  @click="icon = opt.value"
                >
                  <EntryIcon
                    :name="opt.label"
                    :folder="true"
                    :color="color"
                    :icon="opt.value"
                    :size="30"
                  />
                  <span>{{ opt.label }}</span>
                </button>
              </div>
            </div>
          </template>

          <!-- Tags Selection -->
          <div class="field-group">
            <div class="tags-head">
              <label class="field-label">标签</label>
              <button type="button" class="add-inline-btn" @click="emit('openAddTag')">
                <UiIcon name="plus" :size="13" />
                <span>新建标签</span>
              </button>
            </div>

            <p v-if="tags.length === 0" class="field-hint">暂无可用标签，可点击上方新建标签。</p>
            <div v-else class="tag-picker">
              <button
                v-for="tag in tags"
                :key="tag.id"
                type="button"
                class="tag-option"
                :class="{ selected: selectedTags.has(tag.id) }"
                @click="toggleTag(tag.id)"
              >
                <span class="tag-dot" :style="{ backgroundColor: tag.color }" />
                <span>{{ tag.name }}</span>
                <UiIcon v-if="selectedTags.has(tag.id)" name="check" :size="13" class="tag-chk" />
              </button>
            </div>
          </div>
        </div>

        <div class="modal-footer">
          <button type="button" class="btn btn-secondary" :disabled="submitting" @click="emit('close')">
            取消
          </button>
          <button type="button" class="btn btn-primary" :disabled="submitting" @click="handleSave">
            <span v-if="submitting" class="spinner spinner-light" />
            <span>保存</span>
          </button>
        </div>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.decorate-card {
  max-width: 460px;
}

.preview-strip {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 12px;
  border-radius: var(--radius-lg);
  background: var(--bg-subtle);
  margin-bottom: 16px;
}

.preview-info {
  min-width: 0;
}

.preview-name {
  font-size: 14px;
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.preview-path {
  font-size: 12px;
  color: var(--text-secondary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.color-row {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
}

.color-swatch {
  width: 26px;
  height: 26px;
  border-radius: 50%;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border: 2px solid transparent;
  transition: transform 0.1s ease;
}

.color-swatch:hover {
  transform: scale(1.08);
}

.color-swatch.active {
  box-shadow: 0 0 0 2px var(--bg-elevated), 0 0 0 4px var(--accent);
}

.swatch-check {
  color: #ffffff;
}

.custom-color-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 26px;
  padding: 0 10px;
  border-radius: 999px;
  border: 1px solid var(--border-strong);
  font-size: 12px;
  color: var(--text-secondary);
  cursor: pointer;
}

.custom-color-btn:hover {
  background: var(--bg-subtle);
  color: var(--text-primary);
}

.color-native {
  width: 14px;
  height: 14px;
  padding: 0;
  border: none;
  background: transparent;
  cursor: pointer;
}

.icon-grid {
  display: grid;
  grid-template-columns: repeat(5, 1fr);
  gap: 8px;
}

.icon-choice {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 4px;
  padding: 8px 4px;
  border-radius: var(--radius-md);
  border: 1px solid var(--border);
  font-size: 12px;
  color: var(--text-secondary);
  transition: background-color 0.1s ease, border-color 0.1s ease;
}

.icon-choice:hover {
  background: var(--bg-subtle);
  color: var(--text-primary);
}

.icon-choice.active {
  background: var(--bg-selected);
  border-color: var(--accent);
  color: var(--accent);
  font-weight: 500;
}

.tags-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
}

.add-inline-btn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: 12px;
  color: var(--accent);
}

.add-inline-btn:hover {
  text-decoration: underline;
}

.tag-picker {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}

.tag-option {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 30px;
  padding: 0 10px;
  border-radius: 999px;
  border: 1px solid var(--border-strong);
  background: var(--bg-surface);
  font-size: 12.5px;
  color: var(--text-primary);
}

.tag-option:hover {
  background: var(--bg-subtle);
}

.tag-option.selected {
  background: var(--bg-selected);
  border-color: var(--accent);
  color: var(--accent);
  font-weight: 500;
}

.tag-chk {
  color: var(--accent);
}
</style>
