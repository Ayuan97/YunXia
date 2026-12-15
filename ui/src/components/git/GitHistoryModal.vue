<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue';
import UiIcon from '../UiIcon.vue';
import { rpc } from '../../api/rpc';
import { formatError } from '../../utils/format';
import type { GitRepo } from '../../types';

const props = defineProps<{
  repo: GitRepo | null;
}>();

const emit = defineEmits<{
  close: [];
}>();

const lines = ref<string[]>([]);
const loading = ref(false);
const errorText = ref('');

async function loadHistory() {
  if (!props.repo) return;
  loading.value = true;
  errorText.value = '';
  try {
    const res = await rpc.git.history(props.repo.path);
    lines.value = Array.isArray(res) ? res : [];
  } catch (err) {
    errorText.value = formatError(err);
  } finally {
    loading.value = false;
  }
}

watch(
  () => props.repo,
  (r) => {
    if (!r) return;
    lines.value = [];
    errorText.value = '';
    loadHistory();
  }
);

function onKeyDown(e: KeyboardEvent) {
  if (props.repo && e.key === 'Escape') {
    e.stopPropagation();
    emit('close');
  }
}

onMounted(() => window.addEventListener('keydown', onKeyDown, true));
onBeforeUnmount(() => window.removeEventListener('keydown', onKeyDown, true));
</script>

<template>
  <Teleport to="body">
    <div v-if="repo" class="modal-backdrop" @mousedown.self="emit('close')">
      <div class="modal-card history-card" role="dialog" aria-modal="true">
        <div class="modal-header">
          <h3 class="modal-title">提交历史 · {{ repo.name }}</h3>
          <button type="button" class="icon-btn" title="关闭" @click="emit('close')">
            <UiIcon name="close" :size="15" />
          </button>
        </div>

        <div class="modal-body history-body">
          <div v-if="errorText" class="inline-err">
            <UiIcon name="alert" :size="14" />
            <span>{{ errorText }}</span>
          </div>

          <div v-if="loading" class="center-box">
            <span class="spinner" />
            <span>正在加载提交历史...</span>
          </div>

          <div v-else-if="lines.length === 0" class="center-box">
            <span>暂无提交记录</span>
          </div>

          <div v-else class="history-list">
            <div v-for="(line, idx) in lines" :key="idx" class="history-row">
              <UiIcon name="gitCommit" :size="13" class="commit-ico" />
              <span class="history-text">{{ line }}</span>
            </div>
          </div>
        </div>

        <div class="modal-footer">
          <button type="button" class="btn btn-secondary" @click="emit('close')">关闭</button>
        </div>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.history-card {
  max-width: 600px;
}

.history-body {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.inline-err {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 8px 10px;
  border-radius: var(--radius-md);
  background: var(--danger-bg);
  color: var(--danger);
  font-size: 12.5px;
}

.center-box {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding: 28px 12px;
  color: var(--text-secondary);
  font-size: 12.5px;
}

.history-list {
  display: flex;
  flex-direction: column;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  max-height: 360px;
  overflow-y: auto;
}

.history-row {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  padding: 7px 10px;
  border-bottom: 1px solid var(--border);
  font-family: var(--font-mono);
  font-size: 12px;
  line-height: 1.45;
  user-select: text;
}

.history-row:last-child {
  border-bottom: none;
}

.history-row:hover {
  background: var(--bg-subtle);
}

.commit-ico {
  margin-top: 2px;
  color: var(--accent);
  flex-shrink: 0;
}

.history-text {
  min-width: 0;
  word-break: break-word;
}
</style>
