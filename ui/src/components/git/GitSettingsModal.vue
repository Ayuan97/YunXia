<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import EntryIcon from '../EntryIcon.vue';
import UiIcon from '../UiIcon.vue';
import {
  FOLDER_COLOR_PRESETS,
  type Account,
  type GitRepo,
  type GitSyncMode,
  type Tag
} from '../../types';
import { accountDisplayName, gitModeLabel } from '../../utils/gitAccounts';

interface ModeOption {
  value: GitSyncMode;
  label: string;
  badge?: string;
  outbound?: boolean;
  desc: string;
}

const MODE_OPTIONS: ReadonlyArray<ModeOption> = [
  {
    value: 'manual',
    label: '手动',
    desc: '不自动执行拉取、推送或草稿备份，所有操作均由您手动触发。'
  },
  {
    value: 'smart',
    label: '智能拉取',
    desc: '每 5 分钟自动 fetch，仅在工作区干净且可快进（fast-forward）时自动拉取。'
  },
  {
    value: 'draft',
    label: '智能 + OSS 草稿',
    badge: '默认',
    desc: '包含智能拉取，并支持手动保存与恢复 OSS 草稿，安全跨电脑交接未提交改动。'
  },
  {
    value: 'push',
    label: '智能 + 自动推送',
    badge: '对外发送',
    outbound: true,
    desc: '包含智能拉取，并自动将当前分支已提交内容推送至远程仓库。'
  },
  {
    value: 'auto',
    label: '自动草稿分支',
    badge: '对外发送',
    outbound: true,
    desc: '每 5 分钟将允许的变更自动提交并推送至独立 yunxia/ 分支，不切换当前分支；另一台电脑自动 fetch，可预览差异后手动恢复。'
  }
];

const COLOR_OPTIONS = FOLDER_COLOR_PRESETS.filter(
  (p) => p.value.toLowerCase() !== '#4da3ff'
);

function isColorActive(presetVal: string): boolean {
  const cur = color.value.toLowerCase();
  if (presetVal === '') return cur === '' || cur === '#4da3ff';
  return cur === presetVal.toLowerCase();
}

const props = defineProps<{
  repo: GitRepo | null;
  account: Account | null;
  tags: Tag[];
  submitting: boolean;
}>();

const emit = defineEmits<{
  close: [];
  save: [
    payload: {
      path: string;
      mode: GitSyncMode;
      color: string;
      tags: string[];
      inherited: boolean;
    }
  ];
  openAddTag: [];
}>();

const inherited = ref(true);
const mode = ref<GitSyncMode>('draft');
const color = ref('');
const selectedTags = ref<Set<string>>(new Set());
const confirmOutboundOpen = ref(false);

const effectiveMode = computed<GitSyncMode>(() =>
  inherited.value && props.account ? props.account.mode : mode.value
);

const selectedModeMeta = computed(
  () => MODE_OPTIONS.find((m) => m.value === effectiveMode.value) || MODE_OPTIONS[2]
);

const needsOutboundConfirm = computed(
  () =>
    !!props.repo &&
    !inherited.value &&
    (mode.value === 'push' || mode.value === 'auto') &&
    (props.repo.inherited || props.repo.mode !== mode.value)
);

watch(
  () => props.repo,
  (r) => {
    if (!r) return;
    inherited.value = Boolean(r.inherited && props.account);
    mode.value = r.mode || 'draft';
    color.value = r.color || '';
    selectedTags.value = new Set(r.tags || []);
    confirmOutboundOpen.value = false;
  },
  { immediate: true }
);

function onKeyDown(e: KeyboardEvent) {
  if (!props.repo) return;
  if (e.key === 'Escape' && !props.submitting) {
    e.stopPropagation();
    if (confirmOutboundOpen.value) {
      confirmOutboundOpen.value = false;
    } else {
      emit('close');
    }
  }
}

onMounted(() => window.addEventListener('keydown', onKeyDown, true));
onBeforeUnmount(() => window.removeEventListener('keydown', onKeyDown, true));

function toggleTag(id: string) {
  const next = new Set(selectedTags.value);
  if (next.has(id)) {
    next.delete(id);
  } else {
    next.add(id);
  }
  selectedTags.value = next;
}

function submitSave() {
  if (!props.repo || props.submitting) return;
  if (needsOutboundConfirm.value && !confirmOutboundOpen.value) {
    confirmOutboundOpen.value = true;
    return;
  }
  confirmOutboundOpen.value = false;
  emit('save', {
    path: props.repo.path,
    mode: effectiveMode.value,
    color: color.value,
    tags: Array.from(selectedTags.value),
    inherited: Boolean(props.account && inherited.value)
  });
}
</script>

<template>
  <Teleport to="body">
    <div v-if="repo" class="modal-backdrop" @mousedown.self="!submitting && emit('close')">
      <div class="modal-card settings-card" role="dialog" aria-modal="true">
        <div class="modal-header">
          <h3 class="modal-title">项目设置 · {{ repo.name }}</h3>
          <button type="button" class="icon-btn" :disabled="submitting" @click="emit('close')">
            <UiIcon name="close" :size="15" />
          </button>
        </div>

        <div class="modal-body">
          <!-- Preview -->
          <div class="preview-strip">
            <EntryIcon
              :name="repo.name"
              :folder="true"
              :color="color"
              icon="code"
              :size="38"
            />
            <div class="preview-info">
              <div class="preview-name">{{ repo.name }}</div>
              <div class="preview-path" :title="repo.path">{{ repo.path }}</div>
            </div>
          </div>

          <!-- Sync Strategy -->
          <div class="field-group">
            <label class="field-label">同步策略</label>

            <label v-if="account" class="inherit-toggle">
              <input
                v-model="inherited"
                type="checkbox"
                :disabled="submitting"
                @change="confirmOutboundOpen = false"
              />
              <span>
                跟随账户默认策略（<strong>{{ accountDisplayName(account) }}</strong>：{{ gitModeLabel(account.mode) }}）
              </span>
            </label>
            <div v-else class="field-hint">当前项目未绑定代码账户，使用项目独立策略。</div>

            <div class="mode-list" :class="{ dimmed: Boolean(account && inherited) }">
              <label
                v-for="opt in MODE_OPTIONS"
                :key="opt.value"
                class="mode-option"
                :class="{
                  active: effectiveMode === opt.value,
                  outbound: opt.outbound && effectiveMode === opt.value
                }"
              >
                <input
                  v-model="mode"
                  type="radio"
                  name="git-mode"
                  :value="opt.value"
                  :disabled="Boolean(account && inherited) || submitting"
                  @change="confirmOutboundOpen = false"
                />
                <div class="mode-body">
                  <div class="mode-title-row">
                    <span class="mode-name">{{ opt.label }}</span>
                    <span
                      v-if="opt.badge"
                      class="mode-badge"
                      :class="opt.outbound ? 'badge-warn' : 'badge-accent'"
                    >
                      {{ opt.badge }}
                    </span>
                  </div>
                  <div class="mode-desc">{{ opt.desc }}</div>
                </div>
              </label>
            </div>

            <div v-if="!inherited && (mode === 'push' || mode === 'auto')" class="outbound-notice">
              <UiIcon name="alert" :size="14" class="outbound-ico" />
              <span>
                <strong>自动对外发送提醒：</strong>
                {{
                  mode === 'push'
                    ? '开启后，云匣将自动把当前分支已提交的内容推送至远程仓库，请确认该项目可对外推送。'
                    : '开启后，云匣将每 5 分钟自动把允许的工作区变更（含未忽略的新增文件）提交并推送至远程仓库的 yunxia/ 分支。公开仓库的草稿分支同样公开；按文件名过滤不是内容脱敏，请检查 .gitignore。'
                }}
              </span>
            </div>
          </div>

          <!-- Folder Color -->
          <div class="field-group">
            <label class="field-label">文件夹颜色</label>
            <div class="color-row">
              <button
                v-for="preset in COLOR_OPTIONS"
                :key="preset.label"
                type="button"
                class="color-swatch"
                :class="{ active: isColorActive(preset.value) }"
                :style="{ backgroundColor: preset.value || '#4DA3FF' }"
                :title="preset.label"
                @click="color = preset.value"
              >
                <UiIcon
                  v-if="isColorActive(preset.value)"
                  name="check"
                  :size="12"
                  class="swatch-check"
                />
              </button>
              <label class="custom-color-btn" title="自定义颜色">
                <input
                  type="color"
                  :value="color || '#4DA3FF'"
                  class="color-native"
                  @input="color = ($event.target as HTMLInputElement).value"
                />
                <span>自定义</span>
              </label>
            </div>
          </div>

          <!-- Tags -->
          <div class="field-group">
            <div class="tags-head">
              <label class="field-label">标签</label>
              <button type="button" class="add-inline-btn" @click="emit('openAddTag')">
                <UiIcon name="plus" :size="13" />
                <span>新建标签</span>
              </button>
            </div>
            <p v-if="tags.length === 0" class="field-hint">暂无可用标签，可点击上方新建标签。</p>
            <div v-else class="tag-picker">
              <button
                v-for="tag in tags"
                :key="tag.id"
                type="button"
                class="tag-option"
                :class="{ selected: selectedTags.has(tag.id) }"
                @click="toggleTag(tag.id)"
              >
                <span class="tag-dot" :style="{ backgroundColor: tag.color }" />
                <span>{{ tag.name }}</span>
                <UiIcon v-if="selectedTags.has(tag.id)" name="check" :size="12" class="tag-chk" />
              </button>
            </div>
          </div>

          <!-- Explicit confirmation bar for outbound auto-send strategy -->
          <div v-if="confirmOutboundOpen" class="confirm-outbound-box">
            <div class="confirm-outbound-text">
              <strong>请再次确认启用「{{ selectedModeMeta.label }}」</strong>
              <span>
                此策略会自动向远程仓库发送数据（{{
                  mode === 'push'
                    ? '自动推送已提交内容'
                    : '每 5 分钟自动提交并推送 yunxia/ 草稿分支，含未忽略的新增文件；公开仓库的草稿分支也公开；按文件名过滤不是内容脱敏，请检查 .gitignore'
                }}）。确认启用并保存设置吗？
              </span>
            </div>
            <div class="confirm-outbound-actions">
              <button
                type="button"
                class="btn btn-secondary btn-sm"
                :disabled="submitting"
                @click="confirmOutboundOpen = false"
              >
                返回修改
              </button>
              <button
                type="button"
                class="btn btn-primary btn-sm"
                :disabled="submitting"
                @click="submitSave"
              >
                <span v-if="submitting" class="spinner spinner-light" />
                <span>确认启用并保存</span>
              </button>
            </div>
          </div>
        </div>

        <div class="modal-footer">
          <button type="button" class="btn btn-secondary" :disabled="submitting" @click="emit('close')">
            取消
          </button>
          <button
            v-if="!confirmOutboundOpen"
            type="button"
            class="btn btn-primary"
            :disabled="submitting"
            @click="submitSave"
          >
            <span v-if="submitting" class="spinner spinner-light" />
            <span>{{ needsOutboundConfirm ? '下一步确认...' : '保存设置' }}</span>
          </button>
        </div>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.settings-card {
  max-width: 520px;
}

.preview-strip {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 10px 12px;
  border-radius: var(--radius-lg);
  background: var(--bg-subtle);
  margin-bottom: 14px;
}

.preview-info {
  min-width: 0;
}

.preview-name {
  font-size: 13.5px;
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.preview-path {
  font-size: 11.5px;
  font-family: var(--font-mono);
  color: var(--text-secondary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.mode-list {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.mode-list.dimmed {
  opacity: 0.6;
}

.inherit-toggle {
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 7px 10px;
  border-radius: var(--radius-md);
  background: var(--bg-subtle);
  border: 1px solid var(--border);
  font-size: 12px;
  color: var(--text-primary);
  cursor: pointer;
}

.mode-option {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  padding: 8px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  cursor: pointer;
  transition: background-color 0.1s ease, border-color 0.1s ease;
}

.mode-option:hover {
  background: var(--bg-subtle);
}

.mode-option.active {
  background: var(--bg-selected);
  border-color: var(--accent);
}

.mode-option.outbound {
  background: var(--warning-bg);
  border-color: var(--warning-border);
}

.mode-option input {
  margin-top: 2px;
}

.mode-body {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.mode-title-row {
  display: flex;
  align-items: center;
  gap: 6px;
}

.mode-name {
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text-primary);
}

.mode-badge {
  font-size: 10.5px;
  padding: 0 5px;
  border-radius: 4px;
  line-height: 16px;
}

.badge-accent {
  background: var(--accent-soft);
  color: var(--accent);
}

.badge-warn {
  background: var(--warning-bg);
  color: var(--warning);
}

.mode-desc {
  font-size: 11.5px;
  color: var(--text-secondary);
  line-height: 1.4;
}

.outbound-notice {
  display: flex;
  align-items: flex-start;
  gap: 7px;
  margin-top: 4px;
  padding: 8px 10px;
  border-radius: var(--radius-md);
  background: var(--warning-bg);
  border: 1px solid var(--warning-border);
  color: var(--warning);
  font-size: 12px;
  line-height: 1.45;
}

.outbound-ico {
  margin-top: 2px;
  flex-shrink: 0;
}

.color-row {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 7px;
}

.color-swatch {
  width: 24px;
  height: 24px;
  border-radius: 50%;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border: 2px solid transparent;
}

.color-swatch.active {
  box-shadow: 0 0 0 2px var(--bg-elevated), 0 0 0 4px var(--accent);
}

.swatch-check {
  color: #ffffff;
}

.custom-color-btn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  height: 24px;
  padding: 0 8px;
  border-radius: 999px;
  border: 1px solid var(--border-strong);
  font-size: 11.5px;
  color: var(--text-secondary);
  cursor: pointer;
}

.color-native {
  width: 13px;
  height: 13px;
  padding: 0;
  border: none;
  background: transparent;
  cursor: pointer;
}

.tags-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
}

.add-inline-btn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: 12px;
  color: var(--accent);
}

.add-inline-btn:hover {
  text-decoration: underline;
}

.tag-picker {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

.tag-option {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 28px;
  padding: 0 9px;
  border-radius: 999px;
  border: 1px solid var(--border-strong);
  background: var(--bg-surface);
  font-size: 12px;
  color: var(--text-primary);
}

.tag-option.selected {
  background: var(--bg-selected);
  border-color: var(--accent);
  color: var(--accent);
  font-weight: 500;
}

.tag-chk {
  color: var(--accent);
}

.confirm-outbound-box {
  margin-top: 12px;
  padding: 10px 12px;
  border-radius: var(--radius-md);
  background: var(--warning-bg);
  border: 1px solid var(--warning-border);
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.confirm-outbound-text {
  display: flex;
  flex-direction: column;
  gap: 2px;
  font-size: 12px;
  color: var(--warning);
  line-height: 1.45;
}

.confirm-outbound-actions {
  display: flex;
  justify-content: flex-end;
  gap: 6px;
}
</style>
