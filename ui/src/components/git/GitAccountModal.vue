<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue';
import UiIcon from '../UiIcon.vue';
import { rpc } from '../../api/rpc';
import { formatError } from '../../utils/format';
import {
  PROVIDER_OPTIONS,
  gitModeLabel,
  isOutboundGitMode
} from '../../utils/gitAccounts';
import type { Account, AccountAuth, AccountProvider, GitSyncMode } from '../../types';

const props = defineProps<{
  visible: boolean;
  account: Account | null;
  stores: string[];
}>();

const emit = defineEmits<{
  close: [];
  saved: [message: string];
}>();

const MODE_OPTIONS: ReadonlyArray<{ value: GitSyncMode; label: string; outbound?: boolean }> = [
  { value: 'manual', label: '手动（不自动拉取/推送）' },
  { value: 'smart', label: '智能拉取（仅快进）' },
  { value: 'draft', label: '智能 + OSS 草稿（默认）' },
  { value: 'push', label: '智能 + 自动推送（对外发送）', outbound: true },
  { value: 'auto', label: '自动草稿分支（对外发送）', outbound: true }
];

const form = reactive({
  id: '',
  label: '',
  provider: 'github' as AccountProvider,
  server: 'https://github.com',
  login: '',
  author: '',
  email: '',
  sshKey: '',
  managedSsh: false,
  mode: 'draft' as GitSyncMode,
  draftBucket: '',
  auth: 'gcm' as AccountAuth,
  token: ''
});

const showToken = ref(false);
const pickingKey = ref(false);
const pickedSshKey = ref('');
const submitting = ref(false);
const confirmStep = ref(false);
const errorText = ref('');
const errorRef = ref<HTMLElement | null>(null);
const confirmRef = ref<HTMLElement | null>(null);

async function showError(msg: string) {
  errorText.value = msg;
  await nextTick();
  errorRef.value?.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
}

async function scrollToConfirm() {
  await nextTick();
  confirmRef.value?.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
}

const isEdit = computed(() => Boolean(props.account));

const canSwitchGithubGcmToToken = computed(
  () => isEdit.value && props.account?.provider === 'github' && props.account?.auth === 'gcm'
);

const isSwitchingGcmToToken = computed(
  () => canSwitchGithubGcmToToken.value && form.auth === 'token'
);

const isFixedServer = computed(
  () => form.provider === 'github' || form.provider === 'gitee'
);

const authOptions = computed<ReadonlyArray<{ value: AccountAuth; label: string; desc: string }>>(
  () => {
    if (form.provider === 'github') {
      return [
        { value: 'gcm', label: '浏览器 GCM', desc: '通过 Git Credential Manager 授权并自动识别账号' },
        { value: 'token', label: '个人访问令牌', desc: '通过 GitHub Token 访问 API 并自动识别账号' },
        { value: 'ssh', label: '仅 SSH', desc: '仅用于 Git 传输，不调用平台 API' }
      ];
    }
    return [
      {
        value: 'token',
        label: '访问令牌',
        desc:
          form.provider === 'custom'
            ? '用于 HTTPS 认证（自定义服务器仅支持 Git 操作）'
            : '通过平台 API 自动识别账号，支持列远程与创建私库'
      },
      { value: 'ssh', label: '仅 SSH', desc: '仅用于 Git 传输，不调用平台 API（不列远程/不创建）' }
    ];
  }
);

const isSshSyncProvider = computed(
  () => form.provider === 'github' || form.provider === 'gitlab'
);

const hasManagedSsh = computed(() => Boolean(form.managedSsh && !form.sshKey.trim()));

const isUnchangedLocalSsh = computed(
  () =>
    isEdit.value &&
    Boolean(form.sshKey.trim()) &&
    form.sshKey.trim() === (props.account?.sshKey || '').trim() &&
    form.sshKey.trim() !== pickedSshKey.value
);

const needsManualLogin = computed(
  () => !isEdit.value && (form.provider === 'custom' || form.auth === 'ssh')
);

const needsSshKey = computed(() => form.auth === 'ssh');

const bucketOptions = computed(() => {
  const list = [...props.stores];
  if (form.draftBucket && !list.includes(form.draftBucket)) {
    list.push(form.draftBucket);
  }
  return list;
});

const targetVaultBucket = computed(() => props.account?.vaultBucket || props.stores[0] || '');

const needsOutboundConfirm = computed(
  () =>
    isOutboundGitMode(form.mode) &&
    (!props.account || props.account.mode !== form.mode)
);

const needsDraftConfirm = computed(
  () =>
    Boolean(form.draftBucket) &&
    (!props.account || props.account.draftBucket !== form.draftBucket)
);

const needsAnyConfirm = computed(
  () => needsOutboundConfirm.value || needsDraftConfirm.value
);

function resetForm() {
  errorText.value = '';
  confirmStep.value = false;
  showToken.value = false;
  submitting.value = false;
  pickingKey.value = false;
  pickedSshKey.value = '';

  if (props.account) {
    form.id = props.account.id;
    form.label = props.account.label || '';
    form.provider = props.account.provider;
    form.server = props.account.server || '';
    form.login = props.account.login || '';
    form.author = props.account.author || '';
    form.email = props.account.email || '';
    form.sshKey = props.account.sshKey || '';
    form.managedSsh = Boolean(props.account.managedSsh);
    form.mode = props.account.mode || 'draft';
    form.draftBucket = props.account.draftBucket || '';
    form.auth = props.account.auth;
    form.token = '';
  } else {
    form.id = '';
    form.label = '';
    form.provider = 'github';
    form.server = 'https://github.com';
    form.login = '';
    form.author = '';
    form.email = '';
    form.sshKey = '';
    form.managedSsh = false;
    form.mode = 'draft';
    form.draftBucket = '';
    form.auth = 'gcm';
    form.token = '';
  }
}

watch(
  () => [props.visible, props.account] as const,
  ([vis]) => {
    if (vis) {
      resetForm();
    } else {
      form.token = '';
      showToken.value = false;
      confirmStep.value = false;
    }
  },
  { immediate: true }
);

function onProviderChange(next: AccountProvider) {
  if (isEdit.value) return;
  form.provider = next;
  const meta = PROVIDER_OPTIONS.find((p) => p.value === next);
  form.server = meta?.fixedServer ?? meta?.defaultServer ?? '';
  form.auth = next === 'github' ? 'gcm' : 'token';
  form.token = '';
  form.draftBucket = '';
  if (isOutboundGitMode(form.mode)) {
    form.mode = 'draft';
  }
  confirmStep.value = false;
  errorText.value = '';
}

function onAuthChange(next: AccountAuth) {
  if (isEdit.value && (!canSwitchGithubGcmToToken.value || next === 'ssh')) return;
  form.auth = next;
  if (next !== 'token') {
    form.token = '';
  }
  confirmStep.value = false;
  errorText.value = '';
}

async function handlePickKey() {
  if (pickingKey.value || submitting.value) return;
  pickingKey.value = true;
  errorText.value = '';
  try {
    const picked = await rpc.git.pickKey();
    if (picked) {
      form.sshKey = picked;
      pickedSshKey.value = picked;
      confirmStep.value = false;
    }
  } catch (err) {
    await showError(formatError(err));
  } finally {
    pickingKey.value = false;
  }
}

function validate(): string | null {
  const server = form.server.trim();
  if (form.provider === 'gitlab') {
    if (!/^https:\/\/.+/i.test(server)) {
      return 'GitLab 地址需以 https:// 开头（支持端口和子路径）';
    }
  } else if (form.provider === 'custom') {
    if (!/^https:\/\/.+/i.test(server)) {
      return '自定义 Git 服务器地址需以 https:// 开头';
    }
  }

  if (form.auth === 'ssh' && !form.sshKey.trim() && !form.managedSsh) {
    return isSshSyncProvider.value && targetVaultBucket.value
      ? '仅 SSH 认证无其他凭据，请点击「选择私钥」选取私钥文件'
      : '仅 SSH 认证无其他凭据，必须选择或填写 SSH 私钥路径';
  }

  if (!isEdit.value) {
    if (form.auth === 'token' && !form.token.trim()) {
      return '请填写访问令牌';
    }
    if (needsManualLogin.value && !form.login.trim()) {
      return '请填写该账户的用户名 (login)';
    }
  } else if (isSwitchingGcmToToken.value && !form.token.trim()) {
    return '切换为个人访问令牌时必须输入同一 GitHub 账号的令牌';
  }

  if (isSshSyncProvider.value && targetVaultBucket.value) {
    const sshPath = form.sshKey.trim();
    if (sshPath && sshPath !== pickedSshKey.value && !isUnchangedLocalSsh.value) {
      return '同步 GitHub/GitLab SSH 私钥请点击「选择私钥」选取文件，不支持手填路径';
    }
  }
  return null;
}

async function handleSubmit() {
  if (submitting.value || pickingKey.value) return;
  errorText.value = '';
  const err = validate();
  if (err) {
    await showError(err);
    return;
  }

  if (needsAnyConfirm.value && !confirmStep.value) {
    confirmStep.value = true;
    await scrollToConfirm();
    return;
  }

  submitting.value = true;
  try {
    const msg = await rpc.git.saveAccount({
      id: isEdit.value ? form.id : '',
      label: form.label.trim(),
      provider: form.provider,
      server:
        form.provider === 'github'
          ? 'https://github.com'
          : form.provider === 'gitee'
            ? 'https://gitee.com'
            : form.server.trim(),
      login: form.login.trim(),
      author: form.author.trim(),
      email: form.email.trim(),
      sshKey: form.sshKey.trim(),
      managedSsh: form.managedSsh,
      mode: form.mode,
      draftBucket: form.draftBucket,
      vaultBucket: targetVaultBucket.value,
      auth: form.auth,
      token: form.auth === 'token' ? form.token.trim() : ''
    });
    form.token = '';
    showToken.value = false;
    confirmStep.value = false;
    emit('saved', msg || (isEdit.value ? '代码账户已更新' : '代码账户已添加'));
  } catch (e) {
    await showError(formatError(e));
  } finally {
    submitting.value = false;
  }
}

function onKeyDown(e: KeyboardEvent) {
  if (!props.visible) return;
  if (e.key === 'Escape' && !submitting.value) {
    e.stopPropagation();
    if (confirmStep.value) {
      confirmStep.value = false;
    } else {
      emit('close');
    }
  }
}

onMounted(() => window.addEventListener('keydown', onKeyDown, true));
onBeforeUnmount(() => window.removeEventListener('keydown', onKeyDown, true));
</script>

<template>
  <Teleport to="body">
    <div v-if="visible" class="modal-backdrop acc-backdrop" @mousedown.self="!submitting && emit('close')">
      <form class="modal-card acc-card" role="dialog" aria-modal="true" autocomplete="off" @submit.prevent="handleSubmit">
        <div class="modal-header">
          <h3 class="modal-title">{{ isEdit ? '编辑代码账户' : '添加代码账户' }}</h3>
          <button type="button" class="icon-btn" :disabled="submitting" @click="emit('close')">
            <UiIcon name="close" :size="15" />
          </button>
        </div>

        <div class="modal-body acc-body">
          <div v-if="errorText" ref="errorRef" class="inline-err">
            <UiIcon name="alert" :size="14" />
            <span>{{ errorText }}</span>
          </div>

          <!-- Platform & Label -->
          <div class="form-grid">
            <div class="field-group">
              <label class="field-label" for="acc-provider">代码平台</label>
              <select
                id="acc-provider"
                class="field-input"
                :value="form.provider"
                :disabled="isEdit || submitting"
                @change="onProviderChange(($event.target as HTMLSelectElement).value as AccountProvider)"
              >
                <option v-for="p in PROVIDER_OPTIONS" :key="p.value" :value="p.value">
                  {{ p.label }}
                </option>
              </select>
            </div>

            <div class="field-group">
              <label class="field-label" for="acc-label">账户备注名称</label>
              <input
                id="acc-label"
                v-model="form.label"
                type="text"
                class="field-input"
                placeholder="例如 个人 GitHub / 公司 GitLab"
                :disabled="submitting"
              />
            </div>
          </div>

          <!-- Server -->
          <div class="field-group">
            <label class="field-label" for="acc-server">
              服务器地址{{ !isFixedServer ? ' *' : '' }}
            </label>
            <input
              id="acc-server"
              v-model="form.server"
              type="text"
              class="field-input"
              :placeholder="
                form.provider === 'gitlab'
                  ? 'https://gitlab.com 或 https://git.company.com:8443/subpath'
                  : '必须填写 https:// 开头的服务器地址，例如 https://git.company.com'
              "
              :disabled="isEdit || isFixedServer || submitting"
            />
            <span v-if="form.provider === 'gitlab' && !isEdit" class="field-hint">
              支持 GitLab.com 或自建 GitLab HTTPS 地址（含端口和子路径）。
            </span>
            <span v-else-if="form.provider === 'custom'" class="field-hint">
              必须填写 https:// 开头的服务器地址；自定义 Git 仅支持 Git 传输操作，不调用平台远程列表/建库 API。
            </span>
          </div>

          <!-- Auth method -->
          <div class="field-group">
            <label class="field-label">认证方式</label>
            <div class="auth-row">
              <label
                v-for="opt in authOptions"
                :key="opt.value"
                class="auth-opt"
                :class="{
                  active: form.auth === opt.value,
                  disabled: isEdit && (!canSwitchGithubGcmToToken || opt.value === 'ssh')
                }"
              >
                <input
                  type="radio"
                  name="acc-auth"
                  :value="opt.value"
                  :checked="form.auth === opt.value"
                  :disabled="submitting || (isEdit && (!canSwitchGithubGcmToToken || opt.value === 'ssh'))"
                  @change="onAuthChange(opt.value)"
                />
                <div class="auth-opt-text">
                  <span class="auth-opt-name">{{ opt.label }}</span>
                  <span class="auth-opt-desc">{{ opt.desc }}</span>
                </div>
              </label>
            </div>
          </div>

          <!-- Token input (only when auth === 'token') -->
          <div v-if="form.auth === 'token'" class="field-group">
            <label class="field-label" for="acc-token">
              访问令牌 (Token){{ isEdit && !isSwitchingGcmToToken ? '（选填，留空保留原令牌）' : ' *' }}
            </label>
            <div class="secret-wrap">
              <input
                id="acc-token"
                v-model="form.token"
                :type="showToken ? 'text' : 'password'"
                class="field-input secret-input"
                :placeholder="
                  isSwitchingGcmToToken
                    ? '请输入同一 GitHub 账号的个人访问令牌'
                    : isEdit
                      ? '留空保留原令牌'
                      : '请输入个人访问令牌，不回显'
                "
                :disabled="submitting"
                @input="confirmStep = false"
              />
              <button
                type="button"
                class="secret-toggle"
                :title="showToken ? '隐藏' : '显示'"
                @click="showToken = !showToken"
              >
                <UiIcon :name="showToken ? 'eyeOff' : 'eye'" :size="15" />
              </button>
            </div>
            <span v-if="isSwitchingGcmToToken" class="field-hint">
              切换到个人访问令牌时必须输入同一 GitHub 账号{{ props.account?.login ? `（@${props.account.login}）` : '' }}的令牌，保存时将由后端验证。
            </span>
          </div>

          <!-- Login (identity) -->
          <div v-if="needsManualLogin || isEdit" class="field-group">
            <label class="field-label" for="acc-login">
              用户名 (Login){{ needsManualLogin ? ' *' : '' }}
            </label>
            <input
              id="acc-login"
              v-model="form.login"
              type="text"
              class="field-input"
              placeholder="例如 zhangsan"
              :disabled="isEdit || submitting"
            />
          </div>
          <div v-else class="auto-login-tip">
            <UiIcon name="check" :size="13" />
            <span>
              {{
                form.auth === 'gcm'
                  ? '保存时将打开浏览器通过 GCM 授权并自动识别 GitHub 用户名。'
                  : '保存时将通过平台 API 自动验证令牌并识别用户名。'
              }}
            </span>
          </div>

          <!-- SSH Key (required when auth === 'ssh' unless managed, optional otherwise) -->
          <div class="field-group">
            <label class="field-label" for="acc-sshkey">
              SSH 私钥路径{{ needsSshKey && !hasManagedSsh ? ' *（仅 SSH 必填）' : '（可选）' }}
            </label>
            <div class="ssh-row">
              <input
                id="acc-sshkey"
                v-model="form.sshKey"
                type="text"
                class="field-input"
                :placeholder="
                  hasManagedSsh
                    ? '已由云匣托管'
                    : isSshSyncProvider && targetVaultBucket
                      ? '请点击「选择私钥」选取私钥文件'
                      : needsSshKey
                        ? '请选择或填写 SSH 私钥路径（必填）'
                        : '例如 C:\\Users\\you\\.ssh\\id_ed25519（留空不使用）'
                "
                :disabled="submitting"
                @input="confirmStep = false"
              />
              <button
                type="button"
                class="btn btn-secondary btn-sm"
                :disabled="submitting || pickingKey"
                @click="handlePickKey"
              >
                <span v-if="pickingKey" class="spinner" />
                <span>{{ hasManagedSsh ? '选择替换...' : '选择私钥...' }}</span>
              </button>
              <button
                v-if="form.sshKey"
                type="button"
                class="icon-btn"
                title="清空私钥路径"
                :disabled="submitting"
                @click="form.sshKey = ''; confirmStep = false"
              >
                <UiIcon name="close" :size="14" />
              </button>
            </div>
            <span class="field-hint">
              {{
                hasManagedSsh
                  ? '当前账号已有托管私钥，无需重选，如需替换请点击「选择替换」'
                  : isSshSyncProvider && targetVaultBucket && isUnchangedLocalSsh
                    ? '当前为本机路径，仅在本机使用，不会上传，如需同步请点击「选择私钥」重新选取'
                    : isSshSyncProvider && targetVaultBucket
                      ? needsSshKey
                        ? '仅 SSH 认证需通过「选择私钥」选取私钥文件，不支持手填路径'
                        : '如需同步 SSH 私钥请点击「选择私钥」选取文件，不支持手填路径'
                      : needsSshKey
                        ? '仅 SSH 认证无其他凭据，必须指定 SSH 私钥路径，不可留空'
                        : '可与令牌 / GCM 并用，设置 SSH 私钥后，克隆该账户仓库将走 SSH'
              }}
            </span>
          </div>

          <!-- Git Author / Email -->
          <div class="form-grid">
            <div class="field-group">
              <label class="field-label" for="acc-author">Git 提交姓名（选填）</label>
              <input
                id="acc-author"
                v-model="form.author"
                type="text"
                class="field-input"
                placeholder="留空沿用 Git 配置"
                :disabled="submitting"
              />
            </div>
            <div class="field-group">
              <label class="field-label" for="acc-email">Git 提交邮箱（选填）</label>
              <input
                id="acc-email"
                v-model="form.email"
                type="text"
                class="field-input"
                placeholder="留空沿用 Git 配置"
                :disabled="submitting"
              />
            </div>
          </div>

          <!-- Default Strategy & OSS Draft Bucket -->
          <div class="form-grid">
            <div class="field-group">
              <label class="field-label" for="acc-mode">账户默认同步策略</label>
              <select
                id="acc-mode"
                v-model="form.mode"
                class="field-input"
                :disabled="submitting"
                @change="confirmStep = false"
              >
                <option v-for="m in MODE_OPTIONS" :key="m.value" :value="m.value">
                  {{ m.label }}
                </option>
              </select>
            </div>

            <div class="field-group">
              <label class="field-label" for="acc-bucket">OSS 草稿授权桶</label>
              <select
                id="acc-bucket"
                v-model="form.draftBucket"
                class="field-input"
                :disabled="submitting"
                @change="confirmStep = false"
              >
                <option value="">禁用 OSS 草稿（默认）</option>
                <option v-for="b in bucketOptions" :key="b" :value="b">
                  {{ b }}
                </option>
              </select>
            </div>
          </div>
          <span class="field-hint">
            未授权草稿桶时，该账户下仓库禁止保存 OSS 草稿；明确选择桶并确认后才允许上传草稿。
          </span>

          <!-- Compact OSS sync hint -->
          <div v-if="targetVaultBucket" class="sync-tip">
            <span>
              保存时默认将账户资料、手动令牌与选取的 GitHub/GitLab SSH 私钥（若有）同步至桶「{{ targetVaultBucket }}」<template v-if="form.auth === 'gcm'">，GCM 浏览器会话不上传，配置可恢复，平台访问需在新机登录或用令牌</template>
            </span>
          </div>

          <!-- Inline confirmation box for outbound strategy or OSS draft -->
          <div v-if="confirmStep" ref="confirmRef" class="confirm-box">
            <div class="confirm-title">请确认以下安全授权设置：</div>
            <ul class="confirm-list">
              <li v-if="needsDraftConfirm">
                授权将此代码账户下仓库的未提交草稿上传至 OSS 桶 <strong>{{ form.draftBucket }}</strong>。
              </li>
              <li v-if="needsOutboundConfirm">
                启用对外自动发送策略 <strong>{{ gitModeLabel(form.mode) }}</strong>（{{
                  form.mode === 'push'
                    ? '将自动推送已提交内容至远程仓库'
                    : '将每 5 分钟自动提交并推送 yunxia/ 草稿分支至远程仓库'
                }}）。
              </li>
            </ul>
            <div class="confirm-actions">
              <button
                type="button"
                class="btn btn-secondary btn-sm"
                :disabled="submitting"
                @click="confirmStep = false"
              >
                返回修改
              </button>
              <button type="submit" class="btn btn-primary btn-sm" :disabled="submitting">
                <span v-if="submitting" class="spinner spinner-light" />
                <span>{{ targetVaultBucket ? '确认并同步' : '确认并保存' }}</span>
              </button>
            </div>
          </div>
        </div>

        <div class="modal-footer">
          <button type="button" class="btn btn-secondary" :disabled="submitting" @click="emit('close')">
            取消
          </button>
          <button
            v-if="!confirmStep"
            type="submit"
            class="btn btn-primary"
            :disabled="submitting || pickingKey"
          >
            <span v-if="submitting" class="spinner spinner-light" />
            <span>{{
              needsAnyConfirm
                ? '下一步确认...'
                : targetVaultBucket
                  ? '保存并同步'
                  : isEdit
                    ? '保存更改'
                    : '保存账户'
            }}</span>
          </button>
        </div>
      </form>
    </div>
  </Teleport>
</template>

<style scoped>
.acc-backdrop {
  z-index: 1200;
}

.acc-card {
  max-width: 560px;
}

.acc-body {
  display: flex;
  flex-direction: column;
  gap: 10px;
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

.form-grid {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 10px;
}

.form-grid .field-group,
.acc-body .field-group {
  margin-bottom: 0;
}

.auth-row {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 8px;
}

.auth-opt {
  display: flex;
  align-items: flex-start;
  gap: 7px;
  padding: 8px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  cursor: pointer;
}

.auth-opt.active {
  background: var(--bg-selected);
  border-color: var(--accent);
}

.auth-opt.disabled {
  opacity: 0.72;
  cursor: default;
}

.auth-opt input {
  margin-top: 2px;
}

.auth-opt-text {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.auth-opt-name {
  font-size: 12.5px;
  font-weight: 600;
}

.auth-opt-desc {
  font-size: 11px;
  color: var(--text-secondary);
  line-height: 1.35;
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

.auto-login-tip {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 7px 10px;
  border-radius: var(--radius-md);
  background: var(--bg-subtle);
  color: var(--text-secondary);
  font-size: 12px;
}

.ssh-row {
  display: flex;
  align-items: center;
  gap: 6px;
}

.sync-tip {
  padding: 7px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-subtle);
  color: var(--text-secondary);
  font-size: 12px;
  line-height: 1.45;
}

.confirm-box {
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

.confirm-title {
  font-weight: 600;
}

.confirm-list {
  margin: 0;
  padding-left: 18px;
  line-height: 1.5;
}

.confirm-actions {
  display: flex;
  justify-content: flex-end;
  gap: 6px;
  margin-top: 2px;
}

@media (max-width: 600px) {
  .form-grid,
  .auth-row {
    grid-template-columns: 1fr;
  }
}
</style>
