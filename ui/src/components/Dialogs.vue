<script setup lang="ts">
import { nextTick, ref, watch } from 'vue';
import UiIcon from './UiIcon.vue';

export interface ConfirmState {
  title: string;
  message: string;
  detail?: string;
  confirmText?: string;
  danger?: boolean;
  onConfirm: () => Promise<void> | void;
}

export interface PromptState {
  title: string;
  label: string;
  initialValue: string;
  placeholder?: string;
  confirmText?: string;
  validate?: (value: string) => string | null;
  onSubmit: (value: string) => Promise<void> | void;
}

const props = defineProps<{
  confirmState: ConfirmState | null;
  promptState: PromptState | null;
}>();

const emit = defineEmits<{
  closeConfirm: [];
  closePrompt: [];
}>();

const confirmBusy = ref(false);
const promptBusy = ref(false);
const promptValue = ref('');
const promptError = ref('');
const promptInputRef = ref<HTMLInputElement | null>(null);

watch(
  () => props.promptState,
  async (state) => {
    if (state) {
      promptValue.value = state.initialValue;
      promptError.value = '';
      promptBusy.value = false;
      await nextTick();
      const input = promptInputRef.value;
      if (input) {
        input.focus();
        const dot = state.initialValue.lastIndexOf('.');
        if (dot > 0) {
          input.setSelectionRange(0, dot);
        } else {
          input.select();
        }
      }
    }
  }
);

watch(
  () => props.confirmState,
  (state) => {
    if (state) {
      confirmBusy.value = false;
    }
  }
);

async function handleConfirm() {
  if (!props.confirmState || confirmBusy.value) return;
  confirmBusy.value = true;
  try {
    await props.confirmState.onConfirm();
    emit('closeConfirm');
  } finally {
    confirmBusy.value = false;
  }
}

async function handlePromptSubmit() {
  if (!props.promptState || promptBusy.value) return;
  const val = promptValue.value.trim();
  if (props.promptState.validate) {
    const err = props.promptState.validate(val);
    if (err) {
      promptError.value = err;
      return;
    }
  }
  promptError.value = '';
  promptBusy.value = true;
  try {
    await props.promptState.onSubmit(val);
    emit('closePrompt');
  } finally {
    promptBusy.value = false;
  }
}
</script>

<template>
  <Teleport to="body">
    <!-- Confirm Dialog -->
    <div
      v-if="confirmState"
      class="modal-backdrop dialog-backdrop"
      @mousedown.self="!confirmBusy && emit('closeConfirm')"
    >
      <div class="modal-card dialog-card" role="alertdialog" aria-modal="true">
        <div class="modal-header">
          <h3 class="modal-title">{{ confirmState.title }}</h3>
          <button
            type="button"
            class="icon-btn"
            :disabled="confirmBusy"
            @click="emit('closeConfirm')"
          >
            <UiIcon name="close" :size="15" />
          </button>
        </div>

        <div class="modal-body">
          <p class="confirm-msg">{{ confirmState.message }}</p>
          <p v-if="confirmState.detail" class="confirm-detail">{{ confirmState.detail }}</p>
        </div>

        <div class="modal-footer">
          <button
            type="button"
            class="btn btn-secondary"
            :disabled="confirmBusy"
            @click="emit('closeConfirm')"
          >
            取消
          </button>
          <button
            type="button"
            class="btn"
            :class="confirmState.danger ? 'btn-danger' : 'btn-primary'"
            :disabled="confirmBusy"
            @click="handleConfirm"
          >
            <span v-if="confirmBusy" class="spinner spinner-light" />
            <span>{{ confirmState.confirmText || '确认' }}</span>
          </button>
        </div>
      </div>
    </div>

    <!-- Prompt Dialog -->
    <div
      v-if="promptState"
      class="modal-backdrop dialog-backdrop"
      @mousedown.self="!promptBusy && emit('closePrompt')"
    >
      <form class="modal-card dialog-card" @submit.prevent="handlePromptSubmit">
        <div class="modal-header">
          <h3 class="modal-title">{{ promptState.title }}</h3>
          <button
            type="button"
            class="icon-btn"
            :disabled="promptBusy"
            @click="emit('closePrompt')"
          >
            <UiIcon name="close" :size="15" />
          </button>
        </div>

        <div class="modal-body">
          <div class="field-group">
            <label class="field-label" for="prompt-field">{{ promptState.label }}</label>
            <input
              id="prompt-field"
              ref="promptInputRef"
              v-model="promptValue"
              type="text"
              class="field-input"
              :placeholder="promptState.placeholder || ''"
              :disabled="promptBusy"
              @keydown.esc.prevent="!promptBusy && emit('closePrompt')"
            />
            <span v-if="promptError" class="field-error">{{ promptError }}</span>
          </div>
        </div>

        <div class="modal-footer">
          <button
            type="button"
            class="btn btn-secondary"
            :disabled="promptBusy"
            @click="emit('closePrompt')"
          >
            取消
          </button>
          <button type="submit" class="btn btn-primary" :disabled="promptBusy">
            <span v-if="promptBusy" class="spinner spinner-light" />
            <span>{{ promptState.confirmText || '确定' }}</span>
          </button>
        </div>
      </form>
    </div>
  </Teleport>
</template>

<style scoped>
.dialog-backdrop {
  z-index: 1300;
}

.dialog-card {
  max-width: 420px;
}

.confirm-msg {
  margin: 0;
  font-size: 13.5px;
  color: var(--text-primary);
  line-height: 1.55;
  white-space: pre-line;
}

.confirm-detail {
  margin: 10px 0 0;
  padding: 8px 10px;
  border-radius: var(--radius-md);
  background: var(--bg-subtle);
  font-size: 12.5px;
  color: var(--text-secondary);
  line-height: 1.5;
  white-space: pre-line;
}
</style>
