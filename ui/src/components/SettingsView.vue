<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue';
import type { UnlistenFn } from '@tauri-apps/api/event';
import UiIcon from './UiIcon.vue';
import GitAccountsSection from './git/GitAccountsSection.vue';
import type { ConfirmState } from './Dialogs.vue';
import { onGitChanged, rpc } from '../api/rpc';
import { formatError } from '../utils/format';
import { setThemeMode, themeMode, type ThemeMode } from '../utils/theme';
import type {
  Account,
  ConnectParams,
  ErrorRecord,
  OssConfig,
  OssStoreSummary,
  Tag
} from '../types';

const props = defineProps<{
  connected: boolean;
  config: OssConfig;
  stores: OssStoreSummary[];
  switchingStore?: boolean;
  busy: boolean;
  statusText: string;
  tags: Tag[];
  errors: ErrorRecord[];
}>();

const emit = defineEmits<{
  connect: [params: ConnectParams, done: (err?: string) => void];
  selectStore: [bucket: string];
  sync: [];
  rescan: [];
  addTag: [];
  removeTag: [tag: Tag];
  retryError: [record: ErrorRecord];
  clearErrors: [];
  notify: [text: string, kind?: 'info' | 'success' | 'error'];
  recordError: [actionLabel: string, err: unknown, retry?: () => Promise<void>];
  requestConfirm: [state: ConfirmState];
}>();

const formMode = ref<'edit' | 'add'>(props.connected ? 'edit' : 'add');
const formDirty = ref(false);

const form = reactive({
  bucket: props.config.bucket || '',
  region: props.config.region || '',
  endpoint: props.config.endpoint || '',
  keyId: props.config.keyId || '',
  secret: ''
});

const showSecret = ref(false);
const submitting = ref(false);
const formError = ref('');
const formSuccess = ref('');

function handleThemeChange(event: Event) {
  const val = (event.target as HTMLSelectElement).value as ThemeMode;
  setThemeMode(val);
}

// Code accounts state
const accountsRef = ref<InstanceType<typeof GitAccountsSection> | null>(null);
const gitAccounts = ref<Account[]>([]);
const gitStores = ref<string[]>([]);
const loadingAccounts = ref(false);
let unlistenGit: UnlistenFn | null = null;
let isUnmounted = false;

const availableStoreNames = computed(() => {
  const set = new Set<string>(gitStores.value);
  for (const s of props.stores) {
    if (s.bucket) set.add(s.bucket);
  }
  return Array.from(set);
});

async function loadGitAccounts(silent = false) {
  if (!silent) loadingAccounts.value = true;
  try {
    const res = await rpc.git.accounts();
    if (isUnmounted) return;
    gitAccounts.value = Array.isArray(res?.accounts) ? res.accounts : [];
    gitStores.value = Array.isArray(res?.stores) ? res.stores : [];
  } catch (err) {
    if (!silent && !isUnmounted) {
      emit('recordError', '获取代码账户', err, () => loadGitAccounts(false));
    }
  } finally {
    if (!silent && !isUnmounted) loadingAccounts.value = false;
  }
}

onMounted(async () => {
  isUnmounted = false;
  loadGitAccounts(false);
  try {
    const fn = await onGitChanged(() => {
      if (!isUnmounted) loadGitAccounts(true);
    });
    if (isUnmounted) fn();
    else unlistenGit = fn;
  } catch {
    // Non-Tauri fallback
  }
});

onBeforeUnmount(() => {
  isUnmounted = true;
  if (unlistenGit) {
    unlistenGit();
    unlistenGit = null;
  }
});

function syncFormFromCurrentConfig() {
  form.bucket = props.config.bucket || '';
  form.region = props.config.region || '';
  form.endpoint = props.config.endpoint || '';
  form.keyId = props.config.keyId || '';
  form.secret = '';
  showSecret.value = false;
}

function startAddBucket() {
  formMode.value = 'add';
  formDirty.value = true;
  form.bucket = '';
  form.region = '';
  form.endpoint = '';
  form.keyId = '';
  form.secret = '';
  showSecret.value = false;
  formError.value = '';
  formSuccess.value = '';
}

function startEditCurrentBucket() {
  formMode.value = 'edit';
  formDirty.value = false;
  syncFormFromCurrentConfig();
  formError.value = '';
  formSuccess.value = '';
}

watch(
  () => [props.connected, props.config] as const,
  ([ok]) => {
    // Never overwrite inputs while adding a new bucket or editing
    if (ok && !formDirty.value) {
      formMode.value = 'edit';
      syncFormFromCurrentConfig();
    }
  },
  { deep: true }
);

function submitConnect() {
  formError.value = '';
  formSuccess.value = '';

  const bucket = form.bucket.trim();
  const region = form.region.trim();
  const endpoint = form.endpoint.trim();
  const keyId = form.keyId.trim();
  const secret = form.secret.trim();

  if (!bucket) {
    formError.value = '请填写 Bucket 名称';
    return;
  }
  if (!region) {
    formError.value = '请填写地域（例如 cn-hangzhou）';
    return;
  }
  if (endpoint && !/^https:\/\//i.test(endpoint)) {
    formError.value = '自定义域名需以 https:// 开头，或留空使用默认域名';
    return;
  }
  if (!keyId) {
    formError.value = '请填写 AccessKey ID';
    return;
  }
  if (!secret) {
    formError.value = '请填写 AccessKey Secret（不会保存在前端）';
    return;
  }

  submitting.value = true;
  const isUpdate = props.stores.some((s) => s.bucket === bucket);
  emit(
    'connect',
    { bucket, region, endpoint, keyId, secret },
    (err?: string) => {
      submitting.value = false;
      form.secret = '';
      showSecret.value = false;
      if (err) {
        formError.value = formatError(err);
      } else {
        formSuccess.value = isUpdate ? '连接凭据已更新，正在重新加载...' : '已新增并切换到该 Bucket，正在重新加载...';
      }
    }
  );
}
</script>

<template>
  <section class="settings-page">
    <div class="settings-container">
      <!-- Appearance -->
      <div class="settings-card appearance-card">
        <div class="appearance-row">
          <div class="appearance-meta">
            <label class="appearance-label" for="appearance-theme-select">外观</label>
            <span v-if="themeMode === 'auto'" class="appearance-hint">07:00 浅色，19:00 深色</span>
          </div>
          <select
            id="appearance-theme-select"
            class="field-input appearance-select"
            :value="themeMode"
            @change="handleThemeChange"
          >
            <option value="auto">自动（日夜）</option>
            <option value="system">跟随系统</option>
            <option value="light">浅色</option>
            <option value="dark">深色</option>
          </select>
        </div>
      </div>

      <!-- Section 1: OSS Connection (Multi-Bucket) -->
      <div class="settings-card">
        <div class="card-head">
          <div>
            <h2 class="card-title">阿里云 OSS 仓库管理</h2>
            <p class="card-sub">
              支持连接多个 OSS Bucket；切换当前桶后，其他桶仍在后台持续同步，同一本机目录不可跨桶重复映射。
            </p>
          </div>
          <div class="card-actions">
            <span class="conn-pill" :class="connected ? 'pill-ok' : 'pill-idle'">
              <span class="pill-dot" />
              {{ connected ? `已连接 ${stores.length || 1} 桶` : '未连接' }}
            </span>
            <button
              v-if="connected && formMode !== 'add'"
              type="button"
              class="btn btn-secondary btn-sm"
              :disabled="submitting"
              @click="startAddBucket"
            >
              <UiIcon name="plus" :size="14" />
              <span>新增 Bucket</span>
            </button>
          </div>
        </div>

        <!-- Connected Stores List -->
        <div v-if="stores.length > 0" class="stores-list">
          <div
            v-for="s in stores"
            :key="s.bucket"
            class="store-row"
            :class="{ current: s.bucket === config.bucket }"
          >
            <div class="store-main">
              <div class="store-title-line">
                <UiIcon name="cloud" :size="14" class="store-ico" />
                <span class="store-name">{{ s.bucket }}</span>
                <span v-if="s.bucket === config.bucket" class="store-cur-pill">当前</span>
                <span v-if="s.region" class="store-meta-pill">{{ s.region }}</span>
                <span class="store-meta-pill">{{ s.mappings }} 个映射</span>
              </div>
              <div class="store-status-line">
                <span v-if="s.busy" class="spinner store-spin" />
                <span>{{ s.status || (s.busy ? '后台同步中...' : '就绪') }}</span>
              </div>
            </div>

            <div class="store-actions">
              <button
                v-if="s.bucket !== config.bucket"
                type="button"
                class="btn btn-secondary btn-sm"
                :disabled="switchingStore || submitting"
                @click="emit('selectStore', s.bucket)"
              >
                切换
              </button>
              <button
                v-else-if="formMode === 'add'"
                type="button"
                class="btn btn-ghost btn-sm"
                :disabled="submitting"
                @click="startEditCurrentBucket"
              >
                更新当前桶
              </button>
            </div>
          </div>
        </div>

        <div class="req-box">
          <div class="req-title">
            {{ formMode === 'add' ? '添加新 Bucket（提交后将自动切换）' : `更新「${config.bucket}」连接凭据` }}
          </div>
          <ul class="req-list">
            <li>需使用阿里云 OSS <strong>私有</strong>标准存储 Bucket，并已开启<strong>版本控制</strong>。</li>
            <li>云匣仅使用专属 <code>files/</code>（文件）与 <code>.yunxia/</code>（元数据）前缀；同名桶更新凭据，不同桶自动新增并切换。</li>
            <li>AccessKey Secret 仅在提交时发送至本机客户端，绝不缓存在前端界面或日志中。</li>
          </ul>
        </div>

        <form class="oss-form" autocomplete="off" @submit.prevent="submitConnect">
          <div class="form-grid">
            <div class="field-group">
              <label class="field-label" for="oss-bucket">Bucket 名称 *</label>
              <input
                id="oss-bucket"
                v-model="form.bucket"
                type="text"
                class="field-input"
                placeholder="例如 my-yunxia-vault"
                :disabled="submitting"
                @input="formDirty = true"
              />
            </div>

            <div class="field-group">
              <label class="field-label" for="oss-region">地域 (Region) *</label>
              <input
                id="oss-region"
                v-model="form.region"
                type="text"
                class="field-input"
                placeholder="例如 cn-hangzhou"
                :disabled="submitting"
                @input="formDirty = true"
              />
            </div>
          </div>

          <div class="field-group">
            <label class="field-label" for="oss-endpoint">自定义域名 (Endpoint，选填)</label>
            <input
              id="oss-endpoint"
              v-model="form.endpoint"
              type="text"
              class="field-input"
              placeholder="留空使用默认域名，或填写 https://绑定域名"
              :disabled="submitting"
              @input="formDirty = true"
            />
          </div>

          <div class="form-grid">
            <div class="field-group">
              <label class="field-label" for="oss-keyid">AccessKey ID *</label>
              <input
                id="oss-keyid"
                v-model="form.keyId"
                type="text"
                class="field-input"
                placeholder="LTAI..."
                :disabled="submitting"
                @input="formDirty = true"
              />
            </div>

            <div class="field-group">
              <label class="field-label" for="oss-secret">AccessKey Secret *</label>
              <div class="secret-wrap">
                <input
                  id="oss-secret"
                  v-model="form.secret"
                  :type="showSecret ? 'text' : 'password'"
                  class="field-input secret-input"
                  placeholder="每次连接或更新凭据时必填"
                  :disabled="submitting"
                  @input="formDirty = true"
                />
                <button
                  type="button"
                  class="secret-toggle"
                  :title="showSecret ? '隐藏' : '显示'"
                  @click="showSecret = !showSecret"
                >
                  <UiIcon :name="showSecret ? 'eyeOff' : 'eye'" :size="15" />
                </button>
              </div>
            </div>
          </div>

          <div v-if="formError" class="msg-box msg-error">
            <UiIcon name="alert" :size="15" />
            <span>{{ formError }}</span>
          </div>
          <div v-if="formSuccess" class="msg-box msg-success">
            <UiIcon name="check" :size="15" />
            <span>{{ formSuccess }}</span>
          </div>

          <div class="form-actions">
            <button
              v-if="connected && formMode === 'add'"
              type="button"
              class="btn btn-secondary"
              :disabled="submitting"
              @click="startEditCurrentBucket"
            >
              取消新增
            </button>
            <button type="submit" class="btn btn-primary" :disabled="submitting">
              <span v-if="submitting" class="spinner spinner-light" />
              <span>{{ formMode === 'add' ? '连接并切换 Bucket' : '更新连接凭据' }}</span>
            </button>
          </div>
        </form>
      </div>

      <!-- Section 1.5: Code Accounts Management -->
      <div class="settings-card">
        <div class="card-head">
          <div>
            <h2 class="card-title">代码账户</h2>
            <p class="card-sub">
              管理个人与公司代码平台账户（GitHub、GitLab/自建、Gitee、自定义），独立配置 SSH 私钥、提交身份、默认策略与 OSS 草稿授权桶。
            </p>
          </div>
          <button
            type="button"
            class="btn btn-secondary btn-sm"
            @click="accountsRef?.openCreate()"
          >
            <UiIcon name="plus" :size="14" />
            <span>添加账户</span>
          </button>
        </div>

        <GitAccountsSection
          ref="accountsRef"
          :accounts="gitAccounts"
          :stores="availableStoreNames"
          :loading="loadingAccounts"
          @changed="loadGitAccounts(true)"
          @notify="(t, k) => emit('notify', t, k)"
          @record-error="(l, e, r) => emit('recordError', l, e, r)"
          @request-confirm="(s) => emit('requestConfirm', s)"
        />
      </div>

      <!-- Section 2: Sync Status & Error Log -->
      <div class="settings-card">
        <div class="card-head">
          <div>
            <h2 class="card-title">同步状态与维护</h2>
            <p class="card-sub">查看后台同步消息、手动增量同步或重扫云端 files/ 变更。</p>
          </div>
          <div class="card-actions">
            <button
              type="button"
              class="btn btn-secondary btn-sm"
              :disabled="!connected || busy"
              @click="emit('sync')"
            >
              <UiIcon name="sync" :size="14" />
              <span>立即同步</span>
            </button>
            <button
              type="button"
              class="btn btn-secondary btn-sm"
              :disabled="!connected || busy"
              @click="emit('rescan')"
            >
              <UiIcon name="rescan" :size="14" />
              <span>重扫云端</span>
            </button>
          </div>
        </div>

        <div class="status-panel">
          <div class="status-kv">
            <span class="kv-label">当前状态</span>
            <span class="kv-val">
              <span v-if="busy" class="spinner" />
              <span>{{ statusText || (connected ? '就绪' : '未连接') }}</span>
            </span>
          </div>
        </div>

        <div class="errors-block">
          <div class="errors-head">
            <span class="errors-title">最近异常与重试（{{ errors.length }}）</span>
            <button
              v-if="errors.length > 0"
              type="button"
              class="link-btn"
              @click="emit('clearErrors')"
            >
              清空记录
            </button>
          </div>

          <p v-if="errors.length === 0" class="muted-empty">本次会话暂无异常报错。</p>

          <div v-else class="error-list">
            <div v-for="rec in errors" :key="rec.id" class="error-item">
              <UiIcon name="alert" :size="15" class="err-ico" />
              <div class="err-content">
                <div class="err-meta">
                  <span class="err-action">{{ rec.actionLabel }}</span>
                  <span class="err-time">{{ rec.time }}</span>
                </div>
                <div class="err-msg">{{ rec.message }}</div>
              </div>
              <button
                v-if="rec.retry"
                type="button"
                class="btn btn-secondary btn-sm"
                :disabled="busy"
                @click="emit('retryError', rec)"
              >
                重试
              </button>
            </div>
          </div>
        </div>
      </div>

      <!-- Section 3: Tag Management -->
      <div class="settings-card">
        <div class="card-head">
          <div>
            <h2 class="card-title">标签管理</h2>
            <p class="card-sub">自定义彩色标签用于整理文件夹与文件。</p>
          </div>
          <button type="button" class="btn btn-secondary btn-sm" @click="emit('addTag')">
            <UiIcon name="plus" :size="14" />
            <span>新建标签</span>
          </button>
        </div>

        <div v-if="tags.length === 0" class="muted-empty">暂无标签</div>
        <div v-else class="tags-wrap">
          <span v-for="tag in tags" :key="tag.id" class="tag-pill">
            <span class="tag-dot" :style="{ backgroundColor: tag.color }" />
            <span>{{ tag.name }}</span>
            <button
              type="button"
              class="tag-del"
              :title="`删除标签「${tag.name}」`"
              @click="emit('removeTag', tag)"
            >
              <UiIcon name="close" :size="12" />
            </button>
          </span>
        </div>
      </div>
    </div>
  </section>
</template>

<style scoped>
.settings-page {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 20px 24px 32px;
  background: var(--bg-app);
  user-select: text;
}

.settings-container {
  max-width: 760px;
  margin: 0 auto;
  display: flex;
  flex-direction: column;
  gap: 18px;
}

.settings-card {
  border: 1px solid var(--border);
  border-radius: var(--radius-xl);
  background: var(--bg-surface);
  padding: 18px 20px;
}

.appearance-card {
  padding: 12px 20px;
}

.appearance-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
}

.appearance-meta {
  display: flex;
  align-items: baseline;
  gap: 10px;
  flex-wrap: wrap;
}

.appearance-label {
  font-size: 13.5px;
  font-weight: 600;
  color: var(--text-primary);
}

.appearance-hint {
  font-size: 12px;
  color: var(--text-secondary);
}

.appearance-select {
  width: auto;
  min-width: 148px;
  height: 30px;
  padding: 0 26px 0 10px;
  font-size: 12.5px;
}

.card-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  margin-bottom: 14px;
  flex-wrap: wrap;
}

.card-title {
  margin: 0 0 3px;
  font-size: 15px;
  font-weight: 600;
}

.card-sub {
  margin: 0;
  font-size: 12.5px;
  color: var(--text-secondary);
}

.card-actions {
  display: flex;
  align-items: center;
  gap: 8px;
}

.conn-pill {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 3px 10px;
  border-radius: 999px;
  font-size: 12px;
  font-weight: 600;
}

.pill-ok {
  background: var(--success-bg);
  color: var(--success);
}

.pill-idle {
  background: var(--warning-bg);
  color: var(--warning);
}

.pill-dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: currentColor;
}

.req-box {
  background: var(--bg-subtle);
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  padding: 10px 14px;
  margin-bottom: 16px;
}

.req-title {
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text-primary);
  margin-bottom: 6px;
}

.req-list {
  margin: 0;
  padding-left: 18px;
  font-size: 12.5px;
  color: var(--text-secondary);
  line-height: 1.65;
}

.req-list code {
  font-family: var(--font-mono);
  font-size: 12px;
  padding: 1px 4px;
  border-radius: 4px;
  background: var(--bg-code);
  color: var(--text-primary);
}

.form-grid {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 12px;
  margin-bottom: 14px;
}

.form-grid .field-group {
  margin-bottom: 0;
}

.secret-wrap {
  position: relative;
  display: flex;
  align-items: center;
}

.secret-input {
  padding-right: 34px;
}

.secret-toggle {
  position: absolute;
  right: 4px;
  width: 28px;
  height: 28px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
}

.secret-toggle:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.msg-box {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 9px 12px;
  border-radius: var(--radius-md);
  font-size: 12.5px;
  margin-bottom: 14px;
}

.msg-error {
  background: var(--danger-bg);
  color: var(--danger);
}

.msg-success {
  background: var(--success-bg);
  color: var(--success);
}

.form-actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
}

.stores-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
  margin-bottom: 14px;
}

.store-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 9px 12px;
  border-radius: var(--radius-md);
  border: 1px solid var(--border);
  background: var(--bg-surface);
  flex-wrap: wrap;
}

.store-row.current {
  border-color: var(--border-selected);
  background: var(--bg-selected);
}

.store-main {
  flex: 1;
  min-width: 200px;
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.store-title-line {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
}

.store-ico {
  color: var(--accent);
  flex-shrink: 0;
}

.store-name {
  font-size: 13px;
  font-weight: 600;
  color: var(--text-primary);
}

.store-cur-pill {
  font-size: 10.5px;
  font-weight: 600;
  padding: 0 6px;
  line-height: 17px;
  border-radius: 999px;
  background: var(--btn-primary-bg);
  color: #ffffff;
}

.store-meta-pill {
  font-size: 11px;
  padding: 0 6px;
  line-height: 17px;
  border-radius: 4px;
  background: var(--bg-pill);
  color: var(--text-secondary);
}

.store-status-line {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 11.5px;
  color: var(--text-secondary);
}

.store-spin {
  width: 11px;
  height: 11px;
  border-width: 1.5px;
}

.store-actions {
  display: flex;
  align-items: center;
  gap: 6px;
}

.status-panel {
  padding: 10px 14px;
  border-radius: var(--radius-md);
  background: var(--bg-subtle);
  margin-bottom: 14px;
}

.status-kv {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.kv-label {
  font-size: 12.5px;
  color: var(--text-secondary);
}

.kv-val {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  font-size: 13px;
  font-weight: 500;
  color: var(--text-primary);
}

.errors-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin-bottom: 8px;
}

.errors-title {
  font-size: 13px;
  font-weight: 600;
}

.link-btn {
  font-size: 12.5px;
  color: var(--accent);
}

.link-btn:hover {
  text-decoration: underline;
}

.muted-empty {
  margin: 0;
  font-size: 12.5px;
  color: var(--text-tertiary);
}

.error-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.error-item {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 10px 12px;
  border-radius: var(--radius-md);
  border: 1px solid var(--danger-border);
  background: var(--danger-bg);
}

.err-ico {
  color: var(--danger);
  flex-shrink: 0;
}

.err-content {
  flex: 1;
  min-width: 0;
}

.err-meta {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 12px;
  color: var(--text-secondary);
  margin-bottom: 2px;
}

.err-action {
  font-weight: 600;
  color: var(--text-primary);
}

.err-msg {
  font-size: 12.5px;
  color: var(--danger);
  word-break: break-word;
}

.tags-wrap {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}

.tag-pill {
  display: inline-flex;
  align-items: center;
  gap: 7px;
  height: 30px;
  padding: 0 8px 0 11px;
  border-radius: 999px;
  border: 1px solid var(--border);
  background: var(--bg-subtle);
  font-size: 12.5px;
}

.tag-del {
  width: 18px;
  height: 18px;
  border-radius: 50%;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-tertiary);
}

.tag-del:hover {
  background: rgba(209, 52, 56, 0.12);
  color: var(--danger);
}

@media (max-width: 680px) {
  .form-grid {
    grid-template-columns: 1fr;
  }
}
</style>
