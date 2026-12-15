<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import UiIcon from '../UiIcon.vue';
import { rpc } from '../../api/rpc';
import { formatError } from '../../utils/format';
import {
  accountDisplayName,
  authLabel,
  canUseAccountApi,
  providerLabel,
  serverHostLabel
} from '../../utils/gitAccounts';
import type { Account, GitRemoteRepo, GitRepo } from '../../types';

const props = defineProps<{
  repo: GitRepo | null;
  mode: 'link' | 'create';
  accounts: Account[];
}>();

const emit = defineEmits<{
  close: [];
  done: [message: string];
  manageAccounts: [];
}>();

const selectedAccountId = ref('');
const remoteName = ref('origin');
const remotes = ref<GitRemoteRepo[]>([]);
const loadingRemotes = ref(false);
const search = ref('');
const manualRemote = ref('');
const createName = ref('');
const confirmCreate = ref(false);
const submitting = ref(false);
const errorText = ref('');
let loadSeq = 0;

const eligibleAccounts = computed(() =>
  props.mode === 'create'
    ? props.accounts.filter((a) => canUseAccountApi(a))
    : props.accounts
);

const selectedAccount = computed<Account | null>(
  () => eligibleAccounts.value.find((a) => a.id === selectedAccountId.value) || null
);

const supportsApi = computed(() => canUseAccountApi(selectedAccount.value));

const filteredRemotes = computed(() => {
  const q = search.value.trim().toLowerCase();
  if (!q) return remotes.value;
  return remotes.value.filter((r) => r.name.toLowerCase().includes(q));
});

async function loadRemotes() {
  const acc = selectedAccount.value;
  if (!acc || !canUseAccountApi(acc)) {
    loadSeq += 1;
    remotes.value = [];
    loadingRemotes.value = false;
    return;
  }
  const seq = ++loadSeq;
  const accId = acc.id;
  loadingRemotes.value = true;
  errorText.value = '';
  try {
    const res = await rpc.git.remotes(accId);
    if (seq !== loadSeq || !props.repo || selectedAccountId.value !== accId) return;
    remotes.value = Array.isArray(res) ? res : [];
  } catch (err) {
    if (seq !== loadSeq || !props.repo || selectedAccountId.value !== accId) return;
    errorText.value = formatError(err);
  } finally {
    if (seq === loadSeq) {
      loadingRemotes.value = false;
    }
  }
}

function onAccountChange(nextId: string) {
  if (nextId === selectedAccountId.value) return;
  loadSeq += 1;
  selectedAccountId.value = nextId;
  remotes.value = [];
  loadingRemotes.value = false;
  search.value = '';
  manualRemote.value = '';
  confirmCreate.value = false;
  errorText.value = '';
  if (props.mode === 'link' && supportsApi.value) {
    loadRemotes();
  }
}

watch(
  () => [props.repo, props.mode] as const,
  ([r, m]) => {
    loadSeq += 1;
    if (!r) {
      loadingRemotes.value = false;
      return;
    }
    remotes.value = [];
    loadingRemotes.value = false;
    search.value = '';
    manualRemote.value = '';
    createName.value = r.name || '';
    confirmCreate.value = false;
    errorText.value = '';
    submitting.value = false;

    const hasOrigin =
      Boolean(r.remote) || (r.targets || []).some((t) => t.name === 'origin');
    remoteName.value = hasOrigin ? 'mirror' : 'origin';

    const list = m === 'create' ? props.accounts.filter((a) => canUseAccountApi(a)) : props.accounts;
    const preferred = list.find((a) => a.id === r.accountId) || list[0] || null;
    selectedAccountId.value = preferred?.id || '';

    if (m === 'link' && preferred && canUseAccountApi(preferred)) {
      loadRemotes();
    }
  }
);

function onKeyDown(e: KeyboardEvent) {
  if (!props.repo) return;
  if (e.key === 'Escape' && !submitting.value) {
    e.stopPropagation();
    if (confirmCreate.value) {
      confirmCreate.value = false;
    } else {
      emit('close');
    }
  }
}

onMounted(() => window.addEventListener('keydown', onKeyDown, true));
onBeforeUnmount(() => window.removeEventListener('keydown', onKeyDown, true));

async function submitLink(targetRemote: string) {
  if (!props.repo || submitting.value) return;
  if (!selectedAccount.value) {
    errorText.value = '请先选择代码账户';
    return;
  }
  const rName = remoteName.value.trim() || 'origin';
  if (/[\s~^:?*[\]\\/]/.test(rName)) {
    errorText.value = '远程名称格式无效（例如 origin、mirror）';
    return;
  }
  const val = targetRemote.trim();
  if (!val) {
    errorText.value = '请选择或输入要关联的远程仓库地址或路径';
    return;
  }
  if (/\s/.test(val)) {
    errorText.value = '远程仓库地址不能包含空格';
    return;
  }
  submitting.value = true;
  errorText.value = '';
  try {
    const msg = await rpc.git.link(props.repo.path, val, selectedAccount.value.id, rName);
    emit('done', msg || `已关联远程 ${rName} → ${val}`);
  } catch (err) {
    errorText.value = formatError(err);
  } finally {
    submitting.value = false;
  }
}

async function submitCreate() {
  if (!props.repo || submitting.value) return;
  if (!selectedAccount.value || !supportsApi.value) {
    errorText.value = '请先选择支持 API 的代码账户（GitHub / GitLab / Gitee）';
    return;
  }
  const name = createName.value.trim();
  if (!name) {
    errorText.value = '请输入新仓库名称或 group/project 路径';
    return;
  }
  if (
    /[\s\\]/.test(name) ||
    name.startsWith('/') ||
    name.endsWith('/') ||
    name.includes('//') ||
    name.includes('..')
  ) {
    errorText.value = '仓库路径格式无效（支持 repo 或 group/project，不能包含空格或非法斜杠）';
    return;
  }
  if (!confirmCreate.value) {
    confirmCreate.value = true;
    errorText.value = '';
    return;
  }
  submitting.value = true;
  errorText.value = '';
  try {
    const msg = await rpc.git.create(props.repo.path, name, selectedAccount.value.id);
    emit('done', msg || `已创建私有仓库 ${name} 并关联（未自动推送）`);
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
      <div class="modal-card link-card" role="dialog" aria-modal="true">
        <div class="modal-header">
          <h3 class="modal-title">
            {{
              mode === 'link'
                ? repo.remote
                  ? '添加远程地址'
                  : '关联现有远程仓库'
                : '创建私有仓库并关联'
            }}
            · {{ repo.name }}
          </h3>
          <button type="button" class="icon-btn" :disabled="submitting" @click="emit('close')">
            <UiIcon name="close" :size="15" />
          </button>
        </div>

        <div class="modal-body link-body">
          <div v-if="errorText" class="inline-err">
            <UiIcon name="alert" :size="14" />
            <span>{{ errorText }}</span>
          </div>

          <div v-if="eligibleAccounts.length === 0" class="center-box col">
            <span>
              {{
                mode === 'create'
                  ? '暂无支持创建私库的代码账户（需配置 GitHub / GitLab / Gitee 的 GCM 或令牌账户）。'
                  : '尚未配置代码账户，请先添加代码账户。'
              }}
            </span>
            <button
              type="button"
              class="btn btn-primary btn-sm"
              @click="
                emit('close');
                emit('manageAccounts');
              "
            >
              管理代码账户
            </button>
          </div>

          <template v-else>
            <!-- Account selector -->
            <div class="field-group compact-field">
              <label class="field-label" for="link-account">目标代码账户</label>
              <select
                id="link-account"
                :value="selectedAccountId"
                class="field-input"
                :disabled="submitting"
                @change="onAccountChange(($event.target as HTMLSelectElement).value)"
              >
                <option v-for="acc in eligibleAccounts" :key="acc.id" :value="acc.id">
                  {{ accountDisplayName(acc) }} · {{ providerLabel(acc.provider) }} ({{ authLabel(acc.auth) }})
                </option>
              </select>
            </div>

            <template v-if="mode === 'link'">
              <div class="field-group compact-field">
                <label class="field-label" for="link-remote-name">远程名称 (remoteName)</label>
                <input
                  id="link-remote-name"
                  v-model="remoteName"
                  type="text"
                  class="field-input manual-input"
                  placeholder="默认 origin，新增镜像可填 mirror"
                  :disabled="submitting"
                />
              </div>

              <form class="manual-row" @submit.prevent="submitLink(manualRemote)">
                <input
                  v-model="manualRemote"
                  type="text"
                  class="field-input manual-input"
                  placeholder="输入匹配平台的 HTTPS/SSH 地址或 group/project..."
                  :disabled="submitting"
                />
                <button type="submit" class="btn btn-primary btn-sm" :disabled="submitting">
                  关联
                </button>
              </form>

              <template v-if="supportsApi">
                <div class="search-wrap">
                  <UiIcon name="search" :size="14" class="search-ico" />
                  <input
                    v-model="search"
                    type="text"
                    class="search-field"
                    placeholder="从该账户的远程仓库中选择..."
                  />
                </div>

                <div v-if="loadingRemotes" class="center-box">
                  <span class="spinner" />
                  <span>正在加载远程仓库...</span>
                </div>

                <div v-else-if="filteredRemotes.length === 0" class="center-box">
                  <span>暂无匹配的远程仓库</span>
                </div>

                <div v-else class="remote-list">
                  <button
                    v-for="r in filteredRemotes"
                    :key="r.name"
                    type="button"
                    class="remote-item"
                    :disabled="submitting"
                    @click="submitLink(r.name)"
                  >
                    <UiIcon :name="r.private ? 'lock' : 'globe'" :size="13" class="remote-ico" />
                    <span class="remote-name">{{ r.name }}</span>
                    <span v-if="r.private" class="vis-pill">私有</span>
                  </button>
                </div>
              </template>

              <div v-else class="login-hint">
                <span>当前账户（仅 SSH / 自定义服务器）不支持 API 列表，请直接在上方手工输入地址。</span>
              </div>
            </template>

            <form v-else class="create-form" @submit.prevent="submitCreate">
              <div class="field-group compact-field">
                <label class="field-label" for="git-create-name">私有仓库名称或路径</label>
                <input
                  id="git-create-name"
                  v-model="createName"
                  type="text"
                  class="field-input"
                  placeholder="例如 my-project 或 group/sub/project"
                  :disabled="submitting"
                  @input="confirmCreate = false"
                />
                <span class="field-hint">
                  将在
                  <strong>{{ selectedAccount ? accountDisplayName(selectedAccount) : '' }}</strong>
                  （{{ selectedAccount ? serverHostLabel(selectedAccount.server) || providerLabel(selectedAccount.provider) : '' }}）下创建私有仓库并关联，<strong>不会自动推送</strong>本机代码。
                </span>
              </div>

              <div v-if="confirmCreate && selectedAccount" class="confirm-box">
                <div class="confirm-text">
                  <strong>请确认创建私有仓库</strong>
                  <span>
                    确认在 {{ providerLabel(selectedAccount.provider) }} 账户「{{ accountDisplayName(selectedAccount) }}」下创建私有仓库「{{ createName.trim() }}」并关联到本机目录「{{ repo.name }}」吗？（不自动推送）
                  </span>
                </div>
                <div class="confirm-actions">
                  <button
                    type="button"
                    class="btn btn-secondary btn-sm"
                    :disabled="submitting"
                    @click="confirmCreate = false"
                  >
                    取消
                  </button>
                  <button type="submit" class="btn btn-primary btn-sm" :disabled="submitting">
                    <span v-if="submitting" class="spinner spinner-light" />
                    <span>确认创建并关联</span>
                  </button>
                </div>
              </div>
            </form>
          </template>
        </div>

        <div class="modal-footer">
          <button type="button" class="btn btn-secondary" :disabled="submitting" @click="emit('close')">
            关闭
          </button>
          <button
            v-if="mode === 'create' && selectedAccount && supportsApi && !confirmCreate"
            type="button"
            class="btn btn-primary"
            :disabled="submitting"
            @click="submitCreate"
          >
            下一步确认...
          </button>
        </div>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.link-card {
  max-width: 500px;
}

.link-body {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.compact-field {
  margin-bottom: 0;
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

.manual-row {
  display: flex;
  align-items: center;
  gap: 8px;
}

.manual-input {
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
  padding: 22px 12px;
  color: var(--text-secondary);
  font-size: 12.5px;
}

.center-box.col {
  flex-direction: column;
}

.remote-list {
  display: flex;
  flex-direction: column;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  max-height: 240px;
  overflow-y: auto;
}

.remote-item {
  width: 100%;
  display: flex;
  align-items: center;
  gap: 7px;
  height: 32px;
  padding: 0 10px;
  border-bottom: 1px solid var(--border);
  text-align: left;
  font-size: 12.5px;
}

.remote-item:last-child {
  border-bottom: none;
}

.remote-item:hover:not(:disabled) {
  background: var(--bg-subtle);
}

.remote-ico {
  color: var(--text-secondary);
  flex-shrink: 0;
}

.remote-name {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.vis-pill {
  font-size: 10.5px;
  padding: 1px 5px;
  border-radius: 4px;
  background: var(--bg-hover);
  color: var(--text-secondary);
}

.login-hint {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 8px 10px;
  border-radius: var(--radius-md);
  background: var(--bg-subtle);
  font-size: 12px;
  color: var(--text-secondary);
}

.link-btn {
  color: var(--accent);
  font-weight: 500;
}

.link-btn:hover {
  text-decoration: underline;
}

.create-form {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.confirm-box {
  padding: 10px 12px;
  border-radius: var(--radius-md);
  background: var(--accent-soft);
  border: 1px solid var(--border-selected);
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.confirm-text {
  display: flex;
  flex-direction: column;
  gap: 3px;
  font-size: 12px;
  color: var(--text-primary);
  line-height: 1.45;
}

.confirm-actions {
  display: flex;
  justify-content: flex-end;
  gap: 6px;
}
</style>
