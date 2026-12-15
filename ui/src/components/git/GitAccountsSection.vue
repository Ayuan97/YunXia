<script setup lang="ts">
import { ref } from 'vue';
import UiIcon from '../UiIcon.vue';
import GitAccountModal from './GitAccountModal.vue';
import type { ConfirmState } from '../Dialogs.vue';
import { rpc } from '../../api/rpc';
import {
  accountDisplayName,
  authLabel,
  gitModeLabel,
  isOutboundGitMode,
  providerLabel,
  serverHostLabel
} from '../../utils/gitAccounts';
import type { Account } from '../../types';

defineProps<{
  accounts: Account[];
  stores: string[];
  loading?: boolean;
}>();

const emit = defineEmits<{
  changed: [];
  notify: [text: string, kind?: 'info' | 'success' | 'error'];
  recordError: [actionLabel: string, err: unknown, retry?: () => Promise<void>];
  requestConfirm: [state: ConfirmState];
}>();

const modalOpen = ref(false);
const editingAccount = ref<Account | null>(null);

function openCreate() {
  editingAccount.value = null;
  modalOpen.value = true;
}

function openEdit(acc: Account) {
  editingAccount.value = acc;
  modalOpen.value = true;
}

function handleSaved(msg: string) {
  modalOpen.value = false;
  editingAccount.value = null;
  emit('notify', msg, 'success');
  emit('changed');
}

function requestRemove(acc: Account) {
  const titleName = accountDisplayName(acc);
  emit('requestConfirm', {
    title: `移除代码账户「${titleName}」`,
    message: `确认从云匣移除代码账户「${titleName}」吗？`,
    detail: '仅移除云匣中的账户配置，不会删除任何本机目录或 Git 仓库文件。',
    confirmText: '确认移除',
    danger: true,
    onConfirm: async () => {
      try {
        const msg = await rpc.git.removeAccount(acc.id);
        emit('notify', msg || `已移除账户「${titleName}」`, 'info');
        emit('changed');
      } catch (err) {
        emit('recordError', `移除账户「${titleName}」`, err);
      }
    }
  });
}

defineExpose({ openCreate });
</script>

<template>
  <div class="accounts-manager">
    <div v-if="loading && accounts.length === 0" class="acc-empty">
      <span class="spinner" />
      <span>正在加载代码账户...</span>
    </div>

    <div v-else-if="accounts.length === 0" class="acc-empty">
      <span>尚未添加代码账户。支持 GitHub、GitLab（含自建）、Gitee 与自定义 Git 服务器。</span>
      <button type="button" class="btn btn-primary btn-sm" @click="openCreate">
        <UiIcon name="plus" :size="14" />
        <span>添加代码账户</span>
      </button>
    </div>

    <div v-else class="acc-list">
      <div v-for="acc in accounts" :key="acc.id" class="acc-row">
        <div class="acc-main">
          <div class="acc-title-line">
            <span class="acc-name">{{ accountDisplayName(acc) }}</span>
            <span class="acc-pill pill-provider">{{ providerLabel(acc.provider) }}</span>
            <span class="acc-pill">{{ authLabel(acc.auth) }}</span>
            <span v-if="acc.sshKey" class="acc-pill pill-ssh" :title="`SSH 私钥：${acc.sshKey}`">SSH</span>
          </div>
          <div class="acc-meta-line">
            <span v-if="acc.login" class="meta-item">@{{ acc.login }}</span>
            <span v-if="acc.server" class="meta-item" :title="acc.server">{{ serverHostLabel(acc.server) }}</span>
            <span class="meta-item" :class="{ 'meta-warn': isOutboundGitMode(acc.mode) }">
              策略：{{ gitModeLabel(acc.mode) }}
            </span>
            <span class="meta-item" :class="acc.draftBucket ? 'meta-accent' : ''">
              草稿桶：{{ acc.draftBucket || '禁用' }}
            </span>
            <span v-if="acc.author || acc.email" class="meta-item">
              提交者：{{ acc.author || '默认' }}<template v-if="acc.email"> &lt;{{ acc.email }}&gt;</template>
            </span>
          </div>
        </div>

        <div class="acc-actions">
          <button type="button" class="btn btn-secondary btn-sm" @click="openEdit(acc)">
            编辑
          </button>
          <button type="button" class="btn btn-ghost btn-sm danger-btn" @click="requestRemove(acc)">
            移除
          </button>
        </div>
      </div>
    </div>

    <GitAccountModal
      :visible="modalOpen"
      :account="editingAccount"
      :stores="stores"
      @close="modalOpen = false"
      @saved="handleSaved"
    />
  </div>
</template>

<style scoped>
.acc-empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
  padding: 20px 14px;
  border: 1px dashed var(--border-strong);
  border-radius: var(--radius-md);
  color: var(--text-secondary);
  font-size: 12.5px;
  text-align: center;
}

.acc-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.acc-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 10px 12px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-surface);
  flex-wrap: wrap;
}

.acc-main {
  flex: 1;
  min-width: 220px;
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.acc-title-line {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
}

.acc-name {
  font-size: 13px;
  font-weight: 600;
  color: var(--text-primary);
}

.acc-pill {
  font-size: 11px;
  padding: 0 6px;
  line-height: 18px;
  border-radius: 4px;
  background: var(--bg-subtle);
  border: 1px solid var(--border);
  color: var(--text-secondary);
}

.pill-provider {
  background: var(--accent-soft);
  border-color: var(--border-selected);
  color: var(--accent);
  font-weight: 500;
}

.pill-ssh {
  background: var(--git-bg);
  border-color: var(--git-border);
  color: var(--git-text);
}

.acc-meta-line {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 10px;
  font-size: 11.5px;
  color: var(--text-secondary);
}

.meta-accent {
  color: var(--accent);
  font-weight: 500;
}

.meta-warn {
  color: var(--warning);
  font-weight: 500;
}

.acc-actions {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
}

.danger-btn {
  color: var(--danger);
}

.danger-btn:hover:not(:disabled) {
  background: var(--danger-bg);
}
</style>
