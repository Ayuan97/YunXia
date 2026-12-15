<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import UiIcon from '../UiIcon.vue';
import { rpc } from '../../api/rpc';
import { formatError } from '../../utils/format';
import type { GitChangeItem, GitRepo } from '../../types';

const props = defineProps<{
  repo: GitRepo | null;
  mode: 'view' | 'commit' | 'save';
}>();

const emit = defineEmits<{
  close: [];
  done: [message: string];
  openAccounts: [];
}>();

const changes = ref<GitChangeItem[]>([]);
const selectedFiles = ref<Set<string>>(new Set());
const commitMessage = ref('');
const loading = ref(false);
const submitting = ref(false);
const errorText = ref('');

const isViewMode = computed(() => props.mode === 'view');
const allowedItems = computed(() => changes.value.filter((c) => c.allowed));
const selectedCount = computed(() => selectedFiles.value.size);
const allAllowedSelected = computed(
  () => allowedItems.value.length > 0 && selectedCount.value === allowedItems.value.length
);
const draftBlocked = computed(() => props.mode === 'save' && !props.repo?.draftBucket);
const modalTitle = computed(() => {
  if (props.mode === 'view') return '查看修改';
  if (props.mode === 'commit') return '提交改动';
  return '保存 OSS 草稿';
});

async function loadChanges() {
  if (!props.repo) return;
  loading.value = true;
  errorText.value = '';
  try {
    const res = await rpc.git.changes(props.repo.path);
    changes.value = Array.isArray(res) ? res : [];
    const next = new Set<string>();
    for (const item of changes.value) {
      if (item.allowed) next.add(item.file);
    }
    selectedFiles.value = next;
  } catch (err) {
    errorText.value = formatError(err);
  } finally {
    loading.value = false;
  }
}

watch(
  () => [props.repo, props.mode] as const,
  ([r]) => {
    if (!r) return;
    changes.value = [];
    selectedFiles.value = new Set();
    commitMessage.value = '';
    errorText.value = '';
    submitting.value = false;
    loadChanges();
  }
);

function onKeyDown(e: KeyboardEvent) {
  if (props.repo && e.key === 'Escape' && !submitting.value) {
    e.stopPropagation();
    emit('close');
  }
}

onMounted(() => window.addEventListener('keydown', onKeyDown, true));
onBeforeUnmount(() => window.removeEventListener('keydown', onKeyDown, true));

function toggleFile(item: GitChangeItem) {
  if (!item.allowed) return;
  const next = new Set(selectedFiles.value);
  if (next.has(item.file)) {
    next.delete(item.file);
  } else {
    next.add(item.file);
  }
  selectedFiles.value = next;
}

function toggleSelectAll() {
  if (allAllowedSelected.value) {
    selectedFiles.value = new Set();
  } else {
    selectedFiles.value = new Set(allowedItems.value.map((i) => i.file));
  }
}

function statusClass(status: string): string {
  const s = status.trim().toUpperCase();
  if (s.includes('D')) return 'st-del';
  if (s.includes('A') || s.includes('?')) return 'st-add';
  return 'st-mod';
}

async function handleSubmit() {
  if (!props.repo || submitting.value || isViewMode.value) return;
  if (draftBlocked.value) {
    errorText.value = '当前项目未授权 OSS 草稿桶，请先在代码账户设置中选择并授权草稿桶';
    return;
  }
  const files = Array.from(selectedFiles.value);
  if (files.length === 0) {
    errorText.value = '请至少选择一个允许的文件';
    return;
  }
  if (props.mode === 'commit' && !commitMessage.value.trim()) {
    errorText.value = '请输入提交说明';
    return;
  }
  submitting.value = true;
  errorText.value = '';
  try {
    const msg =
      props.mode === 'commit'
        ? await rpc.git.commit(props.repo.path, files, commitMessage.value.trim())
        : await rpc.git.save(props.repo.path, files);
    emit(
      'done',
      msg || (props.mode === 'commit' ? '已提交所选改动' : '已保存 OSS 草稿')
    );
  } catch (err) {
    errorText.value = formatError(err);
  } finally {
    submitting.value = false;
  }
}
</script>

<template>
  <Teleport to="body">
    <div v-if="repo" class="modal-backdrop" @mousedown.self="!submitting && emit('close')">
      <form class="modal-card changes-card" role="dialog" aria-modal="true" @submit.prevent="handleSubmit">
        <div class="modal-header">
          <h3 class="modal-title">
            {{ modalTitle }} · {{ repo.name }}
          </h3>
          <button type="button" class="icon-btn" :disabled="submitting" @click="emit('close')">
            <UiIcon name="close" :size="15" />
          </button>
        </div>

        <div class="modal-body changes-body">
          <div class="sub-strip">
            <span class="branch-tag">
              <UiIcon name="gitBranch" :size="12" />
              <span>{{ repo.branch || '未知分支' }}</span>
            </span>
            <span v-if="mode === 'save' && repo.draftBucket" class="bucket-dest-pill">
              <UiIcon name="cloud" :size="12" />
              <span>目标 OSS 桶：{{ repo.draftBucket }}</span>
            </span>
            <span class="sub-hint">
              {{
                isViewMode
                  ? '只读查看工作区修改文件，不执行提交或保存'
                  : mode === 'commit'
                    ? '会提交选中文件的整个当前内容，请勾选文件并输入提交说明'
                    : '保存 OSS 草稿前需先推送基础提交，且会保存选中文件的整个当前内容'
              }}
            </span>
          </div>

          <div v-if="draftBlocked" class="draft-blocked-box">
            <UiIcon name="alert" :size="15" class="blocked-ico" />
            <div class="blocked-text">
              <strong>未授权 OSS 草稿桶，禁止保存草稿</strong>
              <span>请前往「代码账户」设置，为该项目所属账户选择并确认 OSS 草稿目标桶。</span>
            </div>
            <button
              type="button"
              class="btn btn-secondary btn-sm"
              @click="
                emit('close');
                emit('openAccounts');
              "
            >
              去设置授权
            </button>
          </div>

          <div v-if="errorText" class="inline-err">
            <UiIcon name="alert" :size="14" />
            <span>{{ errorText }}</span>
          </div>

          <div class="list-toolbar">
            <span v-if="isViewMode" class="view-count-label">
              修改文件（{{ changes.length }}）
            </span>
            <label v-else class="select-all-chk">
              <input
                type="checkbox"
                :checked="allAllowedSelected"
                :disabled="allowedItems.length === 0 || loading"
                @change="toggleSelectAll"
              />
              <span>全选可选文件（已选 {{ selectedCount }} / {{ allowedItems.length }}）</span>
            </label>
            <button
              type="button"
              class="btn btn-ghost btn-sm"
              :disabled="loading"
              @click="loadChanges"
            >
              <UiIcon name="refresh" :size="13" />
              <span>刷新</span>
            </button>
          </div>

          <div v-if="loading" class="center-box">
            <span class="spinner" />
            <span>正在扫描工作区改动...</span>
          </div>

          <div v-else-if="changes.length === 0" class="center-box">
            <span>{{ isViewMode ? '当前工作区干净，没有未提交修改' : '当前工作区干净，没有可选择的改动文件' }}</span>
          </div>

          <div v-else-if="isViewMode" class="change-list">
            <div v-for="item in changes" :key="item.file" class="change-row readonly">
              <span class="status-code" :class="statusClass(item.status)">
                {{ item.status || 'M' }}
              </span>
              <span class="file-path" :title="item.file">{{ item.file }}</span>
              <span v-if="!item.allowed" class="blocked-badge" title="该文件受保护，默认不纳入自动同步/提交">
                受保护
              </span>
            </div>
          </div>

          <div v-else class="change-list">
            <label
              v-for="item in changes"
              :key="item.file"
              class="change-row"
              :class="{ disabled: !item.allowed }"
            >
              <input
                type="checkbox"
                :checked="selectedFiles.has(item.file)"
                :disabled="!item.allowed || submitting"
                @change="toggleFile(item)"
              />
              <span class="status-code" :class="statusClass(item.status)">
                {{ item.status || 'M' }}
              </span>
              <span class="file-path" :title="item.file">{{ item.file }}</span>
              <span v-if="!item.allowed" class="blocked-badge" title="该文件受保护或不允许选择">
                禁选
              </span>
            </label>
          </div>

          <div v-if="mode === 'commit'" class="field-group msg-group">
            <label class="field-label" for="git-commit-msg">提交说明</label>
            <textarea
              id="git-commit-msg"
              v-model="commitMessage"
              rows="3"
              class="field-textarea"
              placeholder="简要描述本次改动内容..."
              :disabled="submitting"
            />
          </div>
        </div>

        <div class="modal-footer">
          <button type="button" class="btn btn-secondary" :disabled="submitting" @click="emit('close')">
            {{ isViewMode ? '关闭' : '取消' }}
          </button>
          <button
            v-if="!isViewMode"
            type="submit"
            class="btn btn-primary"
            :disabled="submitting || loading || selectedCount === 0 || draftBlocked"
          >
            <span v-if="submitting" class="spinner spinner-light" />
            <span>
              {{
                mode === 'commit'
                  ? '确认提交'
                  : repo.draftBucket
                    ? `保存到 ${repo.draftBucket}`
                    : '保存 OSS 草稿'
              }}
            </span>
          </button>
        </div>
      </form>
    </div>
  </Teleport>
</template>

<style scoped>
.changes-card {
  max-width: 540px;
}

.changes-body {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.sub-strip {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
  padding: 7px 10px;
  border-radius: var(--radius-md);
  background: var(--bg-subtle);
}

.branch-tag {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-family: var(--font-mono);
  font-size: 12px;
  font-weight: 600;
  color: var(--accent);
}

.sub-hint {
  font-size: 12px;
  color: var(--text-secondary);
}

.bucket-dest-pill {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 1px 8px;
  border-radius: 999px;
  background: var(--accent-soft);
  border: 1px solid var(--border-selected);
  color: var(--accent);
  font-size: 11.5px;
  font-weight: 600;
}

.draft-blocked-box {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 9px 11px;
  border-radius: var(--radius-md);
  background: var(--warning-bg);
  border: 1px solid var(--warning-border);
  color: var(--warning);
  font-size: 12px;
}

.blocked-ico {
  flex-shrink: 0;
}

.blocked-text {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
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

.list-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.select-all-chk {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: 12.5px;
  color: var(--text-primary);
  cursor: pointer;
}

.view-count-label {
  font-size: 12.5px;
  font-weight: 500;
  color: var(--text-secondary);
}

.center-box {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding: 24px 12px;
  color: var(--text-secondary);
  font-size: 12.5px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
}

.change-list {
  display: flex;
  flex-direction: column;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  max-height: 230px;
  overflow-y: auto;
}

.change-row {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 6px 10px;
  border-bottom: 1px solid var(--border);
  cursor: pointer;
  font-size: 12.5px;
}

.change-row:last-child {
  border-bottom: none;
}

.change-row:hover:not(.disabled) {
  background: var(--bg-subtle);
}

.change-row.readonly {
  cursor: default;
}

.change-row.disabled {
  opacity: 0.56;
  cursor: not-allowed;
  background: var(--bg-chrome);
}

.status-code {
  min-width: 22px;
  text-align: center;
  font-family: var(--font-mono);
  font-size: 11px;
  font-weight: 600;
  padding: 1px 4px;
  border-radius: 3px;
  flex-shrink: 0;
}

.st-add {
  background: var(--success-bg);
  color: var(--success);
}

.st-del {
  background: var(--danger-bg);
  color: var(--danger);
}

.st-mod {
  background: var(--warning-bg);
  color: var(--warning);
}

.file-path {
  flex: 1;
  min-width: 0;
  font-family: var(--font-mono);
  font-size: 12px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.blocked-badge {
  font-size: 10.5px;
  padding: 1px 5px;
  border-radius: 4px;
  background: var(--danger-bg);
  color: var(--danger);
  flex-shrink: 0;
}

.msg-group {
  margin-top: 2px;
}

.field-textarea {
  width: 100%;
  padding: 8px 10px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md);
  background: var(--bg-input);
  resize: vertical;
  min-height: 68px;
  outline: none;
  font-size: 12.5px;
}

.field-textarea:focus {
  border-color: var(--accent);
  box-shadow: 0 0 0 2px var(--focus-ring);
}
</style>
