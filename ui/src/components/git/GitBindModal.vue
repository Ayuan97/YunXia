<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue';
import UiIcon from '../UiIcon.vue';
import { rpc } from '../../api/rpc';
import { formatError } from '../../utils/format';
import {
  accountDisplayName,
  gitModeLabel,
  providerLabel,
  serverHostLabel
} from '../../utils/gitAccounts';
import type { Account, GitRemoteTarget, GitRepo } from '../../types';

const props = defineProps<{
  repo: GitRepo | null;
  accounts: Account[];
}>();

const emit = defineEmits<{
  close: [];
  bound: [message: string];
  pushed: [message: string];
  addRemote: [repo: GitRepo];
  manageAccounts: [];
}>();

const draftAccountIds = reactive<Record<string, string>>({});
const selectedPushRemotes = ref<Set<string>>(new Set());
const confirmPushOpen = ref(false);
const busyRemote = ref('');
const pushingMany = ref(false);
const errorText = ref('');

const accountsMap = computed(() => {
  const m = new Map<string, Account>();
  for (const acc of props.accounts) {
    m.set(acc.id, acc);
  }
  return m;
});

const targets = computed(() => props.repo?.targets || []);
const defaultRemoteName = computed(() => props.repo?.remoteName || 'origin');

function isTargetDirty(t: GitRemoteTarget): boolean {
  return (draftAccountIds[t.name] || '') !== (t.accountId || '');
}

const dirtyTargetNames = computed(() =>
  targets.value.filter((t) => isTargetDirty(t)).map((t) => t.name)
);

const boundTargets = computed(() =>
  targets.value.filter((t) => Boolean(t.accountId) && !isTargetDirty(t))
);
const selectedPushList = computed(() =>
  targets.value.filter(
    (t) => Boolean(t.accountId) && !isTargetDirty(t) && selectedPushRemotes.value.has(t.name)
  )
);

function onDraftAccountChange(remoteName: string) {
  confirmPushOpen.value = false;
  const target = targets.value.find((t) => t.name === remoteName);
  if (target && isTargetDirty(target) && selectedPushRemotes.value.has(remoteName)) {
    const next = new Set(selectedPushRemotes.value);
    next.delete(remoteName);
    selectedPushRemotes.value = next;
  }
}

function syncFromRepo(r: GitRepo | null) {
  for (const k of Object.keys(draftAccountIds)) {
    delete draftAccountIds[k];
  }
  selectedPushRemotes.value = new Set();
  confirmPushOpen.value = false;
  errorText.value = '';
  if (!r) return;
  for (const t of r.targets || []) {
    draftAccountIds[t.name] = t.accountId || '';
  }
}

watch(
  () => props.repo,
  (r) => {
    syncFromRepo(r);
  },
  { immediate: true }
);

function onKeyDown(e: KeyboardEvent) {
  if (!props.repo) return;
  if (e.key === 'Escape' && !busyRemote.value && !pushingMany.value) {
    e.stopPropagation();
    if (confirmPushOpen.value) {
      confirmPushOpen.value = false;
    } else {
      emit('close');
    }
  }
}

onMounted(() => window.addEventListener('keydown', onKeyDown, true));
onBeforeUnmount(() => window.removeEventListener('keydown', onKeyDown, true));

function accountLabelById(id: string): string {
  if (!id) return '待绑定';
  const acc = accountsMap.value.get(id);
  if (!acc) return '未知账户';
  const base = accountDisplayName(acc);
  const prov = providerLabel(acc.provider);
  return base.includes(prov) ? base : `${base} (${prov})`;
}

function accountDraftBucketById(id: string): string {
  if (!id) return '';
  return accountsMap.value.get(id)?.draftBucket || '';
}

async function handleBind(remoteName: string) {
  if (!props.repo || busyRemote.value || pushingMany.value) return;
  busyRemote.value = remoteName;
  errorText.value = '';
  confirmPushOpen.value = false;
  try {
    const accountId = draftAccountIds[remoteName] || '';
    const msg = await rpc.git.bind(props.repo.path, remoteName, accountId);
    emit('bound', msg || `已将默认远程设为 ${remoteName}`);
  } catch (err) {
    errorText.value = formatError(err);
  } finally {
    busyRemote.value = '';
  }
}

function togglePushRemote(name: string) {
  confirmPushOpen.value = false;
  const next = new Set(selectedPushRemotes.value);
  if (next.has(name)) {
    next.delete(name);
  } else {
    next.add(name);
  }
  selectedPushRemotes.value = next;
}

async function executePushMany() {
  if (!props.repo || pushingMany.value || busyRemote.value) return;
  const remotes = selectedPushList.value.map((t) => t.name);
  if (remotes.length === 0) return;
  pushingMany.value = true;
  errorText.value = '';
  try {
    const msg = await rpc.git.pushMany(props.repo.path, remotes);
    confirmPushOpen.value = false;
    emit('pushed', msg || `已推送至 ${remotes.join('、')}`);
  } catch (err) {
    errorText.value = formatError(err);
  } finally {
    pushingMany.value = false;
  }
}
</script>

<template>
  <Teleport to="body">
    <div
      v-if="repo"
      class="modal-backdrop"
      @mousedown.self="!busyRemote && !pushingMany && emit('close')"
    >
      <div class="modal-card bind-card" role="dialog" aria-modal="true">
        <div class="modal-header">
          <h3 class="modal-title">远程与账户 · {{ repo.name }}</h3>
          <button
            type="button"
            class="icon-btn"
            :disabled="Boolean(busyRemote) || pushingMany"
            @click="emit('close')"
          >
            <UiIcon name="close" :size="15" />
          </button>
        </div>

        <div class="modal-body bind-body">
          <div v-if="errorText" class="inline-err">
            <UiIcon name="alert" :size="14" />
            <span>{{ errorText }}</span>
          </div>

          <!-- Current repo binding & destination summary -->
          <div class="repo-summary-strip">
            <span class="summary-item">
              默认远程：<strong>{{ repo.remote ? defaultRemoteName : '未关联' }}</strong>
            </span>
            <span class="summary-item">
              当前账户：<strong>{{ accountLabelById(repo.accountId) }}</strong>
            </span>
            <span class="summary-item">
              策略：<strong>{{ gitModeLabel(repo.mode) }}</strong>{{ repo.inherited && repo.accountId ? '（跟随账户）' : '（独立）' }}
            </span>
            <span class="summary-item">
              OSS 草稿桶：<strong>{{ repo.draftBucket || '未授权' }}</strong>
            </span>
          </div>

          <div class="section-head">
            <div>
              <div class="section-title">远程地址与默认拉取/推送账户</div>
              <div class="section-sub">
                保存默认绑定后，项目将跟随新账户的默认策略与草稿授权桶；清空账户绑定则会暂停该项目的远程同步。
              </div>
            </div>
            <div class="head-btns">
              <button
                type="button"
                class="btn btn-secondary btn-sm"
                :disabled="Boolean(busyRemote) || pushingMany"
                @click="emit('addRemote', repo)"
              >
                <UiIcon name="plus" :size="13" />
                <span>添加远程</span>
              </button>
            </div>
          </div>

          <div v-if="targets.length === 0" class="empty-box">
            <span>当前项目尚未配置任何远程地址。</span>
            <button type="button" class="btn btn-primary btn-sm" @click="emit('addRemote', repo)">
              添加远程地址
            </button>
          </div>

          <div v-else class="target-list">
            <div
              v-for="t in targets"
              :key="t.name"
              class="target-row"
              :class="{ active: t.name === defaultRemoteName }"
            >
              <div class="target-top">
                <div class="target-name-wrap">
                  <span class="remote-badge">{{ t.name }}</span>
                  <span v-if="t.name === defaultRemoteName" class="default-pill">当前默认</span>
                  <span v-if="isTargetDirty(t)" class="dirty-pill">未保存</span>
                  <span class="target-url" :title="t.url">{{ t.url }}</span>
                </div>
              </div>

              <div class="target-controls">
                <select
                  v-model="draftAccountIds[t.name]"
                  class="field-input acc-select"
                  :disabled="Boolean(busyRemote) || pushingMany"
                  :aria-label="`远程 ${t.name} 绑定账户`"
                  @change="onDraftAccountChange(t.name)"
                >
                  <option value="">（不绑定账户 / 暂停远程同步）</option>
                  <option v-for="acc in accounts" :key="acc.id" :value="acc.id">
                    {{ accountDisplayName(acc) }} · {{ providerLabel(acc.provider) }}
                    <template v-if="acc.server"> ({{ serverHostLabel(acc.server) }})</template>
                    <template v-if="acc.draftBucket"> · 草稿桶:{{ acc.draftBucket }}</template>
                  </option>
                </select>

                <button
                  type="button"
                  class="btn btn-sm"
                  :class="isTargetDirty(t) ? 'btn-primary' : 'btn-secondary'"
                  :disabled="Boolean(busyRemote) || pushingMany"
                  @click="handleBind(t.name)"
                >
                  <span v-if="busyRemote === t.name" class="spinner" :class="{ 'spinner-light': isTargetDirty(t) }" />
                  <span>{{ t.name === defaultRemoteName ? '保存默认绑定' : '设为默认并绑定' }}</span>
                </button>
              </div>
              <div v-if="isTargetDirty(t)" class="dirty-hint">
                已选择「{{ draftAccountIds[t.name] ? accountLabelById(draftAccountIds[t.name]) : '清空账户（暂停远程同步）' }}」<template v-if="draftAccountIds[t.name] && accountDraftBucketById(draftAccountIds[t.name])">（草稿桶：{{ accountDraftBucketById(draftAccountIds[t.name]) }}）</template>，点击右侧保存后生效。
              </div>
            </div>
          </div>

          <div v-if="accounts.length === 0" class="hint-bar">
            <span>尚未添加代码账户，请先添加账户后再绑定远程。</span>
            <button type="button" class="link-btn" @click="emit('manageAccounts')">管理代码账户</button>
          </div>

          <!-- Multi-Remote Push Section -->
          <div v-if="targets.length > 0" class="push-many-section">
            <div class="section-head">
              <div>
                <div class="section-title">推送到多个已绑定远程</div>
                <div class="section-sub">
                  显式勾选要推送的远程并二次确认，仅允许推送至已绑定账户的远程。
                </div>
              </div>
            </div>

            <div class="push-check-list">
              <label
                v-for="t in targets"
                :key="`push-${t.name}`"
                class="push-check-row"
                :class="{ disabled: !t.accountId || isTargetDirty(t) }"
              >
                <input
                  type="checkbox"
                  :checked="selectedPushRemotes.has(t.name)"
                  :disabled="!t.accountId || isTargetDirty(t) || pushingMany || Boolean(busyRemote)"
                  @change="togglePushRemote(t.name)"
                />
                <span class="remote-badge">{{ t.name }}</span>
                <span v-if="isTargetDirty(t)" class="dirty-pill">修改未保存</span>
                <span v-else class="push-acc-tag" :class="{ unbound: !t.accountId }">
                  {{ accountLabelById(t.accountId) }}
                </span>
                <span class="target-url" :title="t.url">{{ t.url }}</span>
              </label>
            </div>

            <div v-if="dirtyTargetNames.length > 0" class="unsaved-push-warn">
              <UiIcon name="alert" :size="13" />
              <span>
                远程 {{ dirtyTargetNames.join('、') }} 的账户已修改但尚未保存，请先保存绑定后再推送，避免按旧账户推送。
              </span>
            </div>

            <div v-if="confirmPushOpen && selectedPushList.length > 0" class="confirm-push-box">
              <div class="confirm-push-title">
                请确认将当前分支「{{ repo.branch || 'HEAD' }}」推送到以下 {{ selectedPushList.length }} 个已绑定远程：
              </div>
              <ul class="confirm-push-list">
                <li v-for="t in selectedPushList" :key="t.name">
                  <strong>{{ t.name }}</strong> · 账户：<strong>{{ accountLabelById(t.accountId) }}</strong> → <code>{{ t.url }}</code>
                </li>
              </ul>
              <div class="confirm-push-actions">
                <button
                  type="button"
                  class="btn btn-secondary btn-sm"
                  :disabled="pushingMany"
                  @click="confirmPushOpen = false"
                >
                  取消
                </button>
                <button
                  type="button"
                  class="btn btn-primary btn-sm"
                  :disabled="pushingMany || dirtyTargetNames.length > 0"
                  @click="executePushMany"
                >
                  <span v-if="pushingMany" class="spinner spinner-light" />
                  <span>确认推送</span>
                </button>
              </div>
            </div>

            <div v-else class="push-action-bar">
              <span class="push-hint">
                {{
                  dirtyTargetNames.length > 0
                    ? '请先保存上方未保存的绑定修改'
                    : boundTargets.length === 0
                      ? '请先为远程绑定代码账户'
                      : `已勾选 ${selectedPushList.length} / ${boundTargets.length} 个已绑定远程`
                }}
              </span>
              <button
                type="button"
                class="btn btn-primary btn-sm"
                :disabled="
                  selectedPushList.length === 0 ||
                  dirtyTargetNames.length > 0 ||
                  pushingMany ||
                  Boolean(busyRemote)
                "
                @click="confirmPushOpen = true"
              >
                <UiIcon name="upload" :size="13" />
                <span>推送所选远程...</span>
              </button>
            </div>
          </div>
        </div>

        <div class="modal-footer">
          <button
            type="button"
            class="btn btn-secondary"
            :disabled="Boolean(busyRemote) || pushingMany"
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
.bind-card {
  max-width: 600px;
}

.bind-body {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.repo-summary-strip {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px 14px;
  padding: 7px 10px;
  border-radius: var(--radius-md);
  background: var(--bg-subtle);
  border: 1px solid var(--border);
  font-size: 12px;
  color: var(--text-secondary);
}

.summary-item strong {
  color: var(--text-primary);
  font-weight: 600;
}

.dirty-pill {
  font-size: 10.5px;
  font-weight: 600;
  padding: 0 6px;
  line-height: 17px;
  border-radius: 4px;
  background: var(--warning-bg);
  color: var(--warning);
  flex-shrink: 0;
}

.dirty-hint {
  font-size: 11.5px;
  color: var(--warning);
}

.unsaved-push-warn {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 7px 10px;
  border-radius: var(--radius-md);
  background: var(--warning-bg);
  color: var(--warning);
  font-size: 12px;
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

.section-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 10px;
}

.section-title {
  font-size: 13px;
  font-weight: 600;
  color: var(--text-primary);
}

.section-sub {
  font-size: 11.5px;
  color: var(--text-secondary);
  margin-top: 2px;
}

.head-btns {
  display: flex;
  gap: 6px;
  flex-shrink: 0;
}

.empty-box {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  padding: 20px 14px;
  border: 1px dashed var(--border-strong);
  border-radius: var(--radius-md);
  color: var(--text-secondary);
  font-size: 12.5px;
}

.target-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.target-row {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 9px 11px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-surface);
}

.target-row.active {
  border-color: var(--border-selected);
  background: var(--bg-selected);
}

.target-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.target-name-wrap {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
  flex: 1;
}

.remote-badge {
  font-family: var(--font-mono);
  font-size: 11.5px;
  font-weight: 600;
  padding: 1px 6px;
  border-radius: 4px;
  background: var(--git-bg);
  color: var(--git-text);
  flex-shrink: 0;
}

.default-pill {
  font-size: 10.5px;
  font-weight: 600;
  padding: 0 6px;
  line-height: 17px;
  border-radius: 999px;
  background: var(--btn-primary-bg);
  color: #ffffff;
  flex-shrink: 0;
}

.target-url {
  font-family: var(--font-mono);
  font-size: 11.5px;
  color: var(--text-secondary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  min-width: 0;
}

.target-controls {
  display: flex;
  align-items: center;
  gap: 8px;
}

.acc-select {
  flex: 1;
  height: 30px;
  font-size: 12px;
}

.hint-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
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

.push-many-section {
  border-top: 1px solid var(--border);
  padding-top: 12px;
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.push-check-list {
  display: flex;
  flex-direction: column;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  overflow: hidden;
}

.push-check-row {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 7px 10px;
  border-bottom: 1px solid var(--border);
  cursor: pointer;
  font-size: 12px;
}

.push-check-row:last-child {
  border-bottom: none;
}

.push-check-row:hover:not(.disabled) {
  background: var(--bg-subtle);
}

.push-check-row.disabled {
  opacity: 0.58;
  cursor: not-allowed;
  background: var(--bg-chrome);
}

.push-acc-tag {
  font-size: 11px;
  padding: 1px 6px;
  border-radius: 4px;
  background: var(--accent-soft);
  color: var(--accent);
  flex-shrink: 0;
}

.push-acc-tag.unbound {
  background: var(--bg-hover);
  color: var(--text-tertiary);
}

.push-action-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.push-hint {
  font-size: 12px;
  color: var(--text-secondary);
}

.confirm-push-box {
  padding: 10px 12px;
  border-radius: var(--radius-md);
  background: var(--warning-bg);
  border: 1px solid var(--warning-border);
  color: var(--warning);
  font-size: 12px;
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.confirm-push-title {
  font-weight: 600;
}

.confirm-push-list {
  margin: 0;
  padding-left: 18px;
  line-height: 1.5;
  word-break: break-all;
}

.confirm-push-actions {
  display: flex;
  justify-content: flex-end;
  gap: 6px;
}
</style>
