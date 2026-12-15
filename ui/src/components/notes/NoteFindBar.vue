<script setup lang="ts">
import { nextTick, ref } from 'vue';
import UiIcon from '../UiIcon.vue';

defineProps<{
  modelValue: string;
  matchCount: number;
  activeIndex: number;
}>();

const emit = defineEmits<{
  'update:modelValue': [val: string];
  next: [];
  prev: [];
  close: [];
}>();

const inputRef = ref<HTMLInputElement | null>(null);
const composing = ref(false);

function focusInput(selectAll = true) {
  void nextTick(() => {
    const el = inputRef.value;
    if (!el) return;
    el.focus();
    if (selectAll && el.value) {
      el.select();
    }
  });
}

function onInput(e: Event) {
  emit('update:modelValue', (e.target as HTMLInputElement).value);
}

function onKeyDown(e: KeyboardEvent) {
  if (composing.value || e.isComposing || e.keyCode === 229) return;
  if (e.key === 'Escape') {
    e.preventDefault();
    e.stopPropagation();
    emit('close');
    return;
  }
  if (e.key === 'Enter') {
    e.preventDefault();
    if (e.shiftKey) {
      emit('prev');
    } else {
      emit('next');
    }
  }
}

defineExpose({ focusInput });
</script>

<template>
  <div class="note-find-bar" role="search" aria-label="在本篇中查找">
    <div class="find-input-wrap">
      <UiIcon name="search" :size="13" class="find-icon" />
      <input
        ref="inputRef"
        type="text"
        class="find-input"
        :value="modelValue"
        placeholder="在本篇中查找"
        aria-label="在本篇中查找"
        @input="onInput"
        @keydown="onKeyDown"
        @compositionstart="composing = true"
        @compositionend="composing = false"
      />
      <span
        v-if="modelValue.length > 0"
        class="find-count"
        :class="{ 'find-count-empty': matchCount === 0 }"
      >
        {{ matchCount > 0 ? `${activeIndex + 1}/${matchCount}` : '0/0' }}
      </span>
    </div>
    <div class="find-actions">
      <button
        type="button"
        class="find-btn"
        title="上一个 (Shift+Enter)"
        :disabled="matchCount === 0"
        @mousedown.prevent
        @click="emit('prev')"
      >
        <UiIcon name="arrowUp" :size="13" />
      </button>
      <button
        type="button"
        class="find-btn"
        title="下一个 (Enter)"
        :disabled="matchCount === 0"
        @mousedown.prevent
        @click="emit('next')"
      >
        <UiIcon name="arrowDown" :size="13" />
      </button>
      <button
        type="button"
        class="find-btn"
        title="关闭 (Esc)"
        @mousedown.prevent
        @click="emit('close')"
      >
        <UiIcon name="close" :size="13" />
      </button>
    </div>
  </div>
</template>

<style scoped>
.note-find-bar {
  flex-shrink: 0;
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 6px;
  padding: 5px 12px;
  background: var(--bg-chrome);
  border-bottom: 1px solid var(--border);
}

.find-input-wrap {
  display: flex;
  align-items: center;
  gap: 6px;
  width: 240px;
  max-width: 100%;
  height: 26px;
  padding: 0 8px;
  background: var(--bg-surface);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
}

.find-input-wrap:focus-within {
  border-color: var(--accent);
}

.find-icon {
  color: var(--text-tertiary);
  flex-shrink: 0;
}

.find-input {
  flex: 1;
  min-width: 0;
  border: none;
  background: transparent;
  outline: none;
  font-size: 12px;
  color: var(--text-primary);
}

.find-input::placeholder {
  color: var(--text-tertiary);
}

.find-count {
  font-size: 11px;
  color: var(--text-secondary);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  flex-shrink: 0;
}

.find-count-empty {
  color: var(--danger);
}

.find-actions {
  display: flex;
  align-items: center;
  gap: 2px;
  flex-shrink: 0;
}

.find-btn {
  width: 24px;
  height: 24px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
}

.find-btn:hover:not(:disabled) {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.find-btn:disabled {
  opacity: 0.4;
  cursor: default;
}
</style>
