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
import type { Account, GitRemoteRepo } from '../../types';

const props = defineProps<{
  visible: boolean;
  initialTab: 'remotes' | 'url';
  accounts: Account[];
  initialAccountId?: string;
  localRemotes: Set<string>;
}>();

const emit = defineEmits<{
  close: [];
  cloned: [message: string];
  manageAccounts: [];
}>();

const activeTab = ref<'remotes' | 'url'>('remotes');
const selectedAccountId = ref('');
const remotes = ref<GitRemoteRepo[]>([]);
const loadedAccountId = ref('');
const loading = ref(false);
const errorText = ref('');
const search = ref('');
const onlyUncloned = ref(true);
const cloningKey = ref('');
let loadSeq = 0;

const pasteUrl = ref('');
const urlError = ref('');

const selectedAccount = computed<Account | null>(
  () => props.accounts.find((a) => a.id === selectedAccountId.value) || null
);

const supportsApi = computed(() => canUseAccountApi(selectedAccount.value));

function isRemoteLocal(name: string): boolean {
  const accId = selectedAccountId.value;
  if (!accId) return false;
  return props.localRemotes.has(`${accId}::${name.trim().toLowerCase()}`);
}

const filteredRemotes = computed(() => {
  const q = search.value.trim().toLowerCase();
  return remotes.value.filter((item) => {
    if (onlyUncloned.value && isRemoteLocal(item.name)) return false;
    if (!q) return true;
    return (
      item.name.toLowerCase().includes(q) ||
      item.branch.toLowerCase().includes(q)
    );
  });
});

function pickDefaultAccountId(): string {
  if (props.initialAccountId && props.accounts.some((a) => a.id === props.initialAccountId)) {
    return props.initialAccountId;
  }
  const apiAcc = props.accounts.find((a) => canUseAccountApi(a));
  return apiAcc?.id || props.accounts[0]?.id || '';
}

async function loadRemotes() {
  const acc = selectedAccount.value;
  if (!acc || !canUseAccountApi(acc)) {
    loadSeq += 1;
    remotes.value = [];
    loadedAccountId.value = '';
    loading.value = false;
    return;
  }
  const seq = ++loadSeq;
  const accId = acc.id;
  loading.value = true;
  errorText.value = '';
  try {
    const res = await rpc.git.remotes(accId);
    if (seq !== loadSeq || !props.visible || selectedAccountId.value !== accId) return;
    remotes.value = Array.isArray(res) ? res : [];
    loadedAccountId.value = accId;
  } catch (err) {
    if (seq !== loadSeq || !props.visible || selectedAccountId.value !== accId) return;
    errorText.value = formatError(err);
  } finally {
    if (seq === loadSeq) {
      loading.value = false;
    }
  }
}

function onAccountChange(nextId: string) {
  if (nextId === selectedAccountId.value) return;
  loadSeq += 1;
  selectedAccountId.value = nextId;
  remotes.value = [];
  loadedAccountId.value = '';
  loading.value = false;
  search.value = '';
  pasteUrl.value = '';
  urlError.value = '';
  errorText.value = '';

  if (!supportsApi.value) {
    activeTab.value = 'url';
  } else if (activeTab.value === 'remotes') {
    loadRemotes();
  }
}

function switchTab(tab: 'remotes' | 'url') {
  if (tab === 'remotes' && !supportsApi.value) return;
  activeTab.value = tab;
  if (
    tab === 'remotes' &&
    supportsApi.value &&
    loadedAccountId.value !== selectedAccountId.value &&
    !loading.value
  ) {
    loadRemotes();
  }
}

watch(
  () => props.visible,
  (open) => {
    loadSeq += 1;
    if (!open) {
      loading.value = false;
      return;
    }
    selectedAccountId.value = pickDefaultAccountId();
    remotes.value = [];
    loadedAccountId.value = '';
    loading.value = false;
    search.value = '';
    pasteUrl.value = '';
    urlError.value = '';
    errorText.value = '';
    cloningKey.value = '';
    if (props.initialTab === 'remotes' && !supportsApi.value) {
      activeTab.value = 'url';
    } else {
      activeTab.value = props.initialTab;
    }
    if (activeTab.value === 'remotes' && supportsApi.value) {
      loadRemotes();
    }
  }
);

function onKeyDown(e: KeyboardEvent) {
  if (props.visible && e.key === 'Escape' && !cloningKey.value) {
    e.stopPropagation();
    emit('close');
  }
}

onMounted(() => window.addEventListener('keydown', onKeyDown, true));
onBeforeUnmount(() => window.removeEventListener('keydown', onKeyDown, true));

async function cloneRemote(remote: string) {
  if (cloningKey.value || !selectedAccount.value) return;
  const target = remote.trim();
  if (!target) return;
  cloningKey.value = target;
  errorText.value = '';
  try {
    const msg = await rpc.git.clone(target, selectedAccount.value.id);
    emit('cloned', msg || `已克隆 ${target}`);
  } catch (err) {
    errorText.value = formatError(err);
  } finally {
    cloningKey.value = '';
  }
}

async function handleCloneByUrl() {
  if (!selectedAccount.value) {
    urlError.value = '请先选择代码账户';
    return;
  }
  const target = pasteUrl.value.trim();
  if (!target) {
    urlError.value = '请输入匹配的 HTTPS / SSH 仓库地址或 group/project 路径';
    return;
  }
  if (/\s/.test(target)) {
    urlError.value = '仓库地址不能包含空格';
    return;
  }
  urlError.value = '';
  await cloneRemote(target);
}
</script>

<template>
  <Teleport to="body">
    <div v-if="visible" class="modal-backdrop" @mousedown.self="!cloningKey && emit('close')">
      <div class="modal-card remotes-card" role="dialog" aria-modal="true">
        <div class="modal-header">
          <h3 class="modal-title">克隆项目</h3>
          <button
            type="button"
            class="icon-btn"
            title="关闭"
            :disabled="!!cloningKey"
            @click="emit('close')"
          >
            <UiIcon name="close" :size="15" />
          </button>
        </div>

        <div class="tab-bar">
          <button
            type="button"
            class="tab-btn"
            :class="{ active: activeTab === 'remotes' }"
            :disabled="!supportsApi"
            @click="switchTab('remotes')"
          >
            <UiIcon name="globe" :size="14" />
            <span>远程仓库列表</span>
          </button>
          <button
            type="button"
            class="tab-btn"
            :class="{ active: activeTab === 'url' }"
            @click="switchTab('url')"
          >
            <UiIcon name="link" :size="14" />
            <span>输入地址克隆</span>
          </button>
        </div>

        <div class="modal-body remotes-body">
          <!-- Account selector -->
          <div v-if="accounts.length > 0" class="account-bar">
            <label class="acc-bar-label" for="clone-account">代码账户</label>
            <select
              id="clone-account"
              :value="selectedAccountId"
              class="field-input acc-bar-select"
              :disabled="Boolean(cloningKey)"
              @change="onAccountChange(($event.target as HTMLSelectElement).value)"
            >
              <option v-for="acc in accounts" :key="acc.id" :value="acc.id">
                {{ accountDisplayName(acc) }} · {{ providerLabel(acc.provider) }} ({{ authLabel(acc.auth) }})
              </option>
            </select>
            <span v-if="selectedAccount?.sshKey" class="ssh-tag" :title="`SSH 私钥：${selectedAccount.sshKey}`">
              SSH 克隆
            </span>
          </div>

          <div v-if="errorText" class="inline-err">
            <UiIcon name="alert" :size="14" />
            <span>{{ errorText }}</span>
          </div>

          <div v-if="accounts.length === 0" class="empty-box">
            <UiIcon name="globe" :size="28" class="empty-ico" />
            <p class="empty-title">尚未配置代码账户</p>
            <p class="empty-sub">请先添加 GitHub、GitLab、Gitee 或自定义 Git 账户，再浏览或克隆项目。</p>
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

          <template v-else-if="activeTab === 'remotes'">
            <div v-if="!supportsApi" class="empty-box">
              <p class="empty-title">当前账户不支持列出远程仓库</p>
              <p class="empty-sub">
                自定义 Git 服务器或仅 SSH 账户不调用平台 API，请使用「输入地址克隆」。
              </p>
              <button type="button" class="btn btn-primary btn-sm" @click="activeTab = 'url'">
                切换到输入地址克隆
              </button>
            </div>

            <template v-else>
              <div class="filter-row">
                <div class="search-wrap">
                  <UiIcon name="search" :size="14" class="search-ico" />
                  <input
                    v-model="search"
                    type="text"
                    class="search-field"
                    placeholder="搜索仓库名或分支..."
                  />
                  <button
                    v-if="search"
                    type="button"
                    class="clear-btn"
                    title="清空"
                    @click="search = ''"
                  >
                    <UiIcon name="close" :size="12" />
                  </button>
                </div>

                <label class="only-remote-chk">
                  <input v-model="onlyUncloned" type="checkbox" />
                  <span>仅显示未克隆</span>
                </label>

                <button
                  type="button"
                  class="icon-btn"
                  title="刷新远程列表"
                  :disabled="loading"
                  @click="loadRemotes"
                >
                  <UiIcon name="refresh" :size="14" :class="{ spinning: loading }" />
                </button>
              </div>

              <div v-if="loading && remotes.length === 0" class="center-box">
                <span class="spinner" />
                <span>正在获取远程仓库列表...</span>
              </div>

              <div v-else-if="filteredRemotes.length === 0" class="empty-box compact-empty">
                <p class="empty-sub">
                  {{ search ? '未找到匹配的远程仓库' : onlyUncloned ? '所有远程仓库均已克隆到本机' : '暂无远程仓库' }}
                </p>
              </div>

              <div v-else class="remote-list">
                <div v-for="item in filteredRemotes" :key="item.name" class="remote-row">
                  <div class="remote-main">
                    <div class="remote-name-line">
                      <UiIcon :name="item.private ? 'lock' : 'globe'" :size="13" class="repo-vis-ico" />
                      <span class="remote-name" :title="item.name">{{ item.name }}</span>
                      <span v-if="item.private" class="vis-pill">私有</span>
                    </div>
                    <div class="remote-meta">
                      <span v-if="item.branch" class="branch-chip">
                        <UiIcon name="gitBranch" :size="11" />
                        <span>{{ item.branch }}</span>
                      </span>
                    </div>
                  </div>

                  <div class="remote-action">
                    <span v-if="isRemoteLocal(item.name)" class="local-tag">
                      已在本机
                    </span>
                    <template v-else>
                      <span class="remote-only-tag">仅远程</span>
                      <button
                        type="button"
                        class="btn btn-secondary btn-sm"
                        :disabled="!!cloningKey"
                        @click="cloneRemote(item.name)"
                      >
                        <span v-if="cloningKey === item.name" class="spinner" />
                        <UiIcon v-else name="download" :size="13" />
                        <span>{{ cloningKey === item.name ? '克隆中...' : '克隆' }}</span>
                      </button>
                    </template>
                  </div>
                </div>
              </div>
            </template>
          </template>

          <form v-else class="url-form" @submit.prevent="handleCloneByUrl">
            <div class="field-group">
              <label class="field-label" for="git-clone-url">仓库地址或路径</label>
              <input
                id="git-clone-url"
                v-model="pasteUrl"
                type="text"
                class="field-input"
                :placeholder="
                  selectedAccount?.server
                    ? `例如 ${selectedAccount.server.replace(/\/+$/, '')}/group/project 或 group/project`
                    : '输入 HTTPS / SSH 仓库地址或 group/project'
                "
                :disabled="!!cloningKey"
              />
              <span v-if="urlError" class="field-error">{{ urlError }}</span>
              <span class="field-hint">
                支持输入匹配当前账户（{{ selectedAccount ? serverHostLabel(selectedAccount.server) || providerLabel(selectedAccount.provider) : '' }}）的 HTTPS/SSH URL 或多级 group/project 路径；点击后选择存放父目录并自动登记。
              </span>
            </div>

            <div class="url-submit-row">
              <button type="submit" class="btn btn-primary" :disabled="!!cloningKey">
                <span v-if="cloningKey" class="spinner spinner-light" />
                <UiIcon v-else name="download" :size="14" />
                <span>{{ cloningKey ? '正在克隆...' : '选择父目录并克隆' }}</span>
              </button>
            </div>
          </form>
        </div>

        <div class="modal-footer">
          <button
            type="button"
            class="btn btn-secondary"
            :disabled="!!cloningKey"
            @click="emit('close')"
          >
            关闭
          </button>
        </div>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.remotes-card {
  max-width: 560px;
}

.tab-bar {
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 8px 18px 0;
  border-bottom: 1px solid var(--border);
  background: var(--bg-chrome);
}

.tab-btn {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 32px;
  padding: 0 12px;
  border-radius: var(--radius-md) var(--radius-md) 0 0;
  font-size: 12.5px;
  color: var(--text-secondary);
  border-bottom: 2px solid transparent;
  margin-bottom: -1px;
}

.tab-btn:hover {
  color: var(--text-primary);
}

.tab-btn.active {
  color: var(--accent);
  font-weight: 600;
  border-bottom-color: var(--accent);
  background: var(--bg-elevated);
}

.remotes-body {
  display: flex;
  flex-direction: column;
  gap: 10px;
  min-height: 220px;
}

.account-bar {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 7px 10px;
  border-radius: var(--radius-md);
  background: var(--bg-subtle);
  border: 1px solid var(--border);
}

.acc-bar-label {
  font-size: 12px;
  font-weight: 600;
  color: var(--text-secondary);
  white-space: nowrap;
}

.acc-bar-select {
  flex: 1;
  height: 28px;
  font-size: 12px;
}

.ssh-tag {
  font-size: 11px;
  padding: 1px 6px;
  border-radius: 4px;
  background: var(--git-bg);
  color: var(--git-text);
  font-weight: 600;
  white-space: nowrap;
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

.filter-row {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}

.search-wrap {
  flex: 1;
  min-width: 170px;
  height: 30px;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 0 8px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md);
  background: var(--bg-input);
}

.search-wrap:focus-within {
  border-color: var(--accent);
}

.search-ico {
  color: var(--text-tertiary);
  flex-shrink: 0;
}

.search-field {
  flex: 1;
  min-width: 0;
  border: none;
  background: transparent;
  font-size: 12.5px;
}

.clear-btn {
  color: var(--text-tertiary);
  display: inline-flex;
}

.only-remote-chk {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  font-size: 12px;
  color: var(--text-secondary);
  cursor: pointer;
  white-space: nowrap;
}

.spinning {
  animation: spin 0.8s linear infinite;
}

.center-box,
.empty-box {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding: 28px 16px;
  text-align: center;
  color: var(--text-secondary);
}

.compact-empty {
  padding: 24px 12px;
}

.empty-ico {
  color: var(--text-tertiary);
}

.empty-title {
  margin: 0;
  font-size: 14px;
  font-weight: 600;
  color: var(--text-primary);
}

.empty-sub {
  margin: 0;
  font-size: 12.5px;
  color: var(--text-secondary);
}

.remote-list {
  display: flex;
  flex-direction: column;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  max-height: 320px;
  overflow-y: auto;
}

.remote-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 8px 10px;
  border-bottom: 1px solid var(--border);
}

.remote-row:last-child {
  border-bottom: none;
}

.remote-row:hover {
  background: var(--bg-subtle);
}

.remote-main {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.remote-name-line {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}

.repo-vis-ico {
  color: var(--text-secondary);
  flex-shrink: 0;
}

.remote-name {
  font-size: 13px;
  font-weight: 500;
  color: var(--text-primary);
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
  flex-shrink: 0;
}

.remote-meta {
  display: flex;
  align-items: center;
  gap: 6px;
}

.branch-chip {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  font-family: var(--font-mono);
  font-size: 11px;
  color: var(--text-secondary);
}

.remote-action {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-shrink: 0;
}

.remote-only-tag {
  font-size: 11.5px;
  color: var(--text-secondary);
  background: var(--bg-subtle);
  border: 1px solid var(--border);
  padding: 2px 7px;
  border-radius: 999px;
  white-space: nowrap;
}

.local-tag {
  font-size: 11.5px;
  color: var(--success);
  background: var(--success-bg);
  padding: 2px 8px;
  border-radius: 999px;
}

.url-form {
  display: flex;
  flex-direction: column;
  gap: 14px;
  padding-top: 4px;
}

.url-submit-row {
  display: flex;
  justify-content: flex-end;
}
</style>
