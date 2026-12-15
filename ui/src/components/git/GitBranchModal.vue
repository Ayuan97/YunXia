<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import UiIcon from '../UiIcon.vue';
import { rpc } from '../../api/rpc';
import { formatError } from '../../utils/format';
import type { GitRepo } from '../../types';

const props = defineProps<{
  repo: GitRepo | null;
}>();

const emit = defineEmits<{
  close: [];
  switched: [message: string];
}>();

const branches = ref<string[]>([]);
const loading = ref(false);
const busy = ref(false);
const errorText = ref('');
const filter = ref('');
const newBranchName = ref('');
const newBranchError = ref('');

const remotePrefixes = computed(() => {
  const set = new Set<string>();
  set.add(`${props.repo?.remoteName || 'origin'}/`);
  for (const t of props.repo?.targets || []) {
    if (t.name) set.add(`${t.name}/`);
  }
  return Array.from(set);
});

function isRemoteBranch(branch: string): boolean {
  return remotePrefixes.value.some((prefix) => branch.startsWith(prefix));
}

const filteredBranches = computed(() => {
  const q = filter.value.trim().toLowerCase();
  return branches.value.filter((b) => {
    if (remotePrefixes.value.some((prefix) => b.startsWith(`${prefix}yunxia/`))) return false;
    if (!q) return true;
    return b.toLowerCase().includes(q);
  });
});

async function loadBranches() {
  if (!props.repo) return;
  loading.value = true;
  errorText.value = '';
  try {
    const list = await rpc.git.branches(props.repo.path);
    branches.value = Array.isArray(list) ? list : [];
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
    branches.value = [];
    filter.value = '';
    newBranchName.value = '';
    newBranchError.value = '';
    errorText.value = '';
    busy.value = false;
    loadBranches();
  }
);

function onKeyDown(e: KeyboardEvent) {
  if (props.repo && e.key === 'Escape' && !busy.value) {
    e.stopPropagation();
    emit('close');
  }
}

onMounted(() => window.addEventListener('keydown', onKeyDown, true));
onBeforeUnmount(() => window.removeEventListener('keydown', onKeyDown, true));

async function switchTo(branch: string) {
  if (!props.repo || busy.value) return;
  if (branch === props.repo.branch) return;
  busy.value = true;
  errorText.value = '';
  try {
    const msg = await rpc.git.switch(props.repo.path, branch, false);
    emit('switched', msg || `已切换到分支 ${branch}`);
  } catch (err) {
    errorText.value = formatError(err);
  } finally {
    busy.value = false;
  }
}

async function createAndSwitch() {
  if (!props.repo || busy.value) return;
  const name = newBranchName.value.trim();
  if (!name) {
    newBranchError.value = '请输入新分支名称';
    return;
  }
  if (/[\s~^:?*[\]\\]/.test(name) || name.startsWith('-') || name.includes('..')) {
    newBranchError.value = '分支名称格式无效，请勿包含空格或特殊字符';
    return;
  }
  newBranchError.value = '';
  busy.value = true;
  errorText.value = '';
  try {
    const msg = await rpc.git.switch(props.repo.path, name, true);
    emit('switched', msg || `已创建并切换到分支 ${name}`);
  } catch (err) {
    errorText.value = formatError(err);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <Teleport to="body">
    <div v-if="repo" class="modal-backdrop" @mousedown.self="!busy && emit('close')">
      <div class="modal-card branch-card" role="dialog" aria-modal="true">
        <div class="modal-header">
          <h3 class="modal-title">分支管理 · {{ repo.name }}</h3>
          <button type="button" class="icon-btn" :disabled="busy" @click="emit('close')">
            <UiIcon name="close" :size="15" />
          </button>
        </div>

        <div class="modal-body branch-body">
          <div class="current-strip">
            <span class="current-label">当前分支</span>
            <span class="current-pill">
              <UiIcon name="gitBranch" :size="12" />
              <span>{{ repo.branch || '未知' }}</span>
            </span>
          </div>

          <div v-if="errorText" class="inline-err">
            <UiIcon name="alert" :size="14" />
            <span>{{ errorText }}</span>
          </div>

          <form class="create-row" @submit.prevent="createAndSwitch">
            <input
              v-model="newBranchName"
              type="text"
              class="field-input create-input"
              placeholder="输入新分支名并创建切换..."
              :disabled="busy"
            />
            <button type="submit" class="btn btn-primary btn-sm" :disabled="busy">
              <span v-if="busy" class="spinner spinner-light" />
              <UiIcon v-else name="plus" :size="14" />
              <span>新建分支</span>
            </button>
          </form>
          <span v-if="newBranchError" class="field-error">{{ newBranchError }}</span>

          <div class="search-wrap">
            <UiIcon name="search" :size="14" class="search-ico" />
            <input
              v-model="filter"
              type="text"
              class="search-field"
              placeholder="筛选本地或远程分支..."
            />
          </div>

          <div v-if="loading" class="center-box">
            <span class="spinner" />
            <span>正在加载分支...</span>
          </div>

          <div v-else-if="filteredBranches.length === 0" class="center-box">
            <span>暂无可选分支</span>
          </div>

          <div v-else class="branch-list">
            <button
              v-for="b in filteredBranches"
              :key="b"
              type="button"
              class="branch-item"
              :class="{ current: b === repo.branch }"
              :disabled="busy || b === repo.branch"
              @click="switchTo(b)"
            >
              <UiIcon name="gitBranch" :size="13" class="branch-ico" />
              <span class="branch-name">{{ b }}</span>
              <span v-if="isRemoteBranch(b)" class="branch-badge remote-badge">远程</span>
              <span v-else-if="b === repo.branch" class="branch-badge cur-badge">当前</span>
            </button>
          </div>
        </div>

        <div class="modal-footer">
          <button type="button" class="btn btn-secondary" :disabled="busy" @click="emit('close')">
            关闭
          </button>
        </div>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.branch-card {
  max-width: 460px;
}

.branch-body {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.current-strip {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 8px 10px;
  border-radius: var(--radius-md);
  background: var(--bg-subtle);
}

.current-label {
  font-size: 12px;
  color: var(--text-secondary);
}

.current-pill {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-family: var(--font-mono);
  font-size: 12px;
  font-weight: 600;
  color: var(--accent);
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

.create-row {
  display: flex;
  align-items: center;
  gap: 8px;
}

.create-input {
  height: 30px;
  font-size: 12.5px;
}

.search-wrap {
  height: 30px;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 0 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-input);
}

.search-wrap:focus-within {
  border-color: var(--accent);
}

.search-ico {
  color: var(--text-tertiary);
}

.search-field {
  flex: 1;
  min-width: 0;
  border: none;
  background: transparent;
  font-size: 12.5px;
}

.center-box {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding: 24px 12px;
  color: var(--text-secondary);
  font-size: 12.5px;
}

.branch-list {
  display: flex;
  flex-direction: column;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  max-height: 260px;
  overflow-y: auto;
}

.branch-item {
  width: 100%;
  display: flex;
  align-items: center;
  gap: 8px;
  height: 32px;
  padding: 0 10px;
  border-bottom: 1px solid var(--border);
  text-align: left;
  font-size: 12.5px;
}

.branch-item:last-child {
  border-bottom: none;
}

.branch-item:hover:not(:disabled) {
  background: var(--bg-subtle);
}

.branch-item.current {
  background: var(--bg-selected);
  opacity: 1;
}

.branch-ico {
  color: var(--text-secondary);
  flex-shrink: 0;
}

.branch-item.current .branch-ico {
  color: var(--accent);
}

.branch-name {
  flex: 1;
  min-width: 0;
  font-family: var(--font-mono);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.branch-badge {
  font-size: 10.5px;
  padding: 1px 6px;
  border-radius: 999px;
  flex-shrink: 0;
}

.remote-badge {
  background: var(--bg-hover);
  color: var(--text-secondary);
}

.cur-badge {
  background: var(--btn-primary-bg);
  color: #ffffff;
}
</style>
