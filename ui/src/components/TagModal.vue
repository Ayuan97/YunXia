<script setup lang="ts">
import { nextTick, ref, watch } from 'vue';
import UiIcon from './UiIcon.vue';
import { TAG_COLOR_PRESETS } from '../types';

const props = defineProps<{
  visible: boolean;
  submitting: boolean;
}>();

const emit = defineEmits<{
  close: [];
  submit: [name: string, color: string];
}>();

const name = ref('');
const color = ref<string>(TAG_COLOR_PRESETS[0]);
const errorText = ref('');
const inputRef = ref<HTMLInputElement | null>(null);

watch(
  () => props.visible,
  async (v) => {
    if (v) {
      name.value = '';
      color.value = TAG_COLOR_PRESETS[0];
      errorText.value = '';
      await nextTick();
      inputRef.value?.focus();
    }
  }
);

function handleSubmit() {
  const trimmed = name.value.trim();
  if (!trimmed) {
    errorText.value = '请输入标签名称';
    return;
  }
  if (trimmed.length > 32) {
    errorText.value = '标签名称不能超过 32 个字符';
    return;
  }
  errorText.value = '';
  emit('submit', trimmed, color.value);
}
</script>

<template>
  <Teleport to="body">
    <div v-if="visible" class="modal-backdrop" @mousedown.self="emit('close')">
      <form class="modal-card tag-modal" @submit.prevent="handleSubmit">
        <div class="modal-header">
          <h3 class="modal-title">新建标签</h3>
          <button type="button" class="icon-btn" title="关闭" @click="emit('close')">
            <UiIcon name="close" :size="15" />
          </button>
        </div>

        <div class="modal-body">
          <div class="field-group">
            <label class="field-label" for="new-tag-name">标签名称</label>
            <input
              id="new-tag-name"
              ref="inputRef"
              v-model="name"
              type="text"
              class="field-input"
              placeholder="例如：重要、待审阅"
              :disabled="submitting"
            />
            <span v-if="errorText" class="field-error">{{ errorText }}</span>
          </div>

          <div class="field-group">
            <label class="field-label">标签颜色</label>
            <div class="swatch-row">
              <button
                v-for="c in TAG_COLOR_PRESETS"
                :key="c"
                type="button"
                class="swatch"
                :class="{ active: color.toLowerCase() === c.toLowerCase() }"
                :style="{ backgroundColor: c }"
                @click="color = c"
              >
                <UiIcon
                  v-if="color.toLowerCase() === c.toLowerCase()"
                  name="check"
                  :size="12"
                  class="chk"
                />
              </button>
              <label class="custom-pick" title="自定义颜色">
                <input v-model="color" type="color" class="native-color" />
                <span>自定义</span>
              </label>
            </div>
          </div>
        </div>

        <div class="modal-footer">
          <button type="button" class="btn btn-secondary" :disabled="submitting" @click="emit('close')">
            取消
          </button>
          <button type="submit" class="btn btn-primary" :disabled="submitting">
            <span v-if="submitting" class="spinner spinner-light" />
            <span>创建</span>
          </button>
        </div>
      </form>
    </div>
  </Teleport>
</template>

<style scoped>
.tag-modal {
  max-width: 390px;
}

.swatch-row {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
}

.swatch {
  width: 24px;
  height: 24px;
  border-radius: 50%;
  display: inline-flex;
  align-items: center;
  justify-content: center;
}

.swatch.active {
  box-shadow: 0 0 0 2px var(--bg-elevated), 0 0 0 4px var(--accent);
}

.chk {
  color: #ffffff;
}

.custom-pick {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 24px;
  padding: 0 9px;
  border-radius: 999px;
  border: 1px solid var(--border-strong);
  font-size: 12px;
  color: var(--text-secondary);
  cursor: pointer;
}

.native-color {
  width: 14px;
  height: 14px;
  border: none;
  padding: 0;
  background: transparent;
}
</style>
