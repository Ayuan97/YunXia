<script setup lang="ts">
import UiIcon, { type UiIconName } from './UiIcon.vue';
import { syncModeLabel } from '../utils/format';
import type { ErrorRecord, Mapping } from '../types';

defineProps<{
  mappings: Mapping[];
  connected: boolean;
  currentBucket?: string;
  busy: boolean;
  statusText: string;
  lastError: ErrorRecord | null;
}>();

const emit = defineEmits<{
  addSync: [];
  openCloudFolder: [path: string];
  openLocal: [path: string];
  unmap: [mapping: Mapping];
  sync: [];
  rescan: [];
  goAllFiles: [];
  openSettings: [];
  retryLastError: [];
}>();

function modeIcon(m: Mapping): UiIconName {
  if (m.git) return 'gitBranch';
  if (m.mode === 'upload') return 'upload';
  if (m.mode === 'download') return 'download';
  return 'sync';
}

function modeToneClass(m: Mapping): string {
  if (m.git) return 'mode-git';
  if (m.mode === 'upload') return 'mode-upload';
  if (m.mode === 'download') return 'mode-download';
  return 'mode-both';
}

function modeText(m: Mapping): string {
  if (m.git) return 'Git · 普通同步已暂停';
  return syncModeLabel(m.mode);
}
</script>

<template>
  <section class="sync-page">
    <div class="sync-container">
      <!-- Status Summary Banner -->
      <div class="sync-card summary-card">
        <div class="summary-left">
          <div class="summary-icon" :class="{ active: connected }">
            <UiIcon :name="connected ? 'desktop' : 'cloudOff'" :size="22" />
          </div>
          <div>
            <h2 class="summary-title">
              本机同步
              <span v-if="connected && currentBucket" class="bucket-tag">{{ currentBucket }}</span>
            </h2>
            <p class="summary-desc">
              <template v-if="busy">
                {{ statusText || '正在同步云端与本机目录...' }}
              </template>
              <template v-else-if="!connected">
                尚未连接阿里云 OSS 仓库，配置后可添加本机同步目录，也可从资源管理器拖入文件夹或盘符快速配置。
              </template>
              <template v-else>
                {{ statusText || `已配置 ${mappings.length} 个同步目录，可直接从资源管理器拖入文件夹或盘符添加` }}
              </template>
            </p>
          </div>
        </div>

        <div class="summary-actions">
          <button
            type="button"
            class="btn btn-primary"
            @click="emit('addSync')"
          >
            <UiIcon name="plus" :size="15" />
            <span>添加同步目录</span>
          </button>

          <button
            v-if="!connected"
            type="button"
            class="btn btn-secondary btn-sm"
            @click="emit('openSettings')"
          >
            前往配置 OSS
          </button>
          <template v-else>
            <button
              type="button"
              class="btn btn-secondary btn-sm"
              :disabled="busy"
              @click="emit('sync')"
            >
              <span v-if="busy" class="spinner" />
              <UiIcon v-else name="sync" :size="14" />
              <span>立即同步</span>
            </button>
            <button
              type="button"
              class="btn btn-secondary btn-sm"
              :disabled="busy"
              @click="emit('rescan')"
            >
              <UiIcon name="rescan" :size="14" />
              <span>重扫云端</span>
            </button>
          </template>
        </div>
      </div>

      <!-- Sync Info Callout -->
      <div class="notice-bar">
        <UiIcon name="folderOpen" :size="15" class="notice-icon" />
        <span>
          点击右上角<strong>「+ 添加同步目录」</strong>或直接从 <strong>Windows 资源管理器拖入文件夹或盘符</strong>到窗口即可配置同步（选择盘符可勾选一级文件夹分别映射）。支持双向同步、仅上传与仅下载；其他已连接桶在后台持续同步，同一本机目录不可跨桶重复映射；取消映射仅解除关联，会保留双端现有文件。
        </span>
      </div>

      <!-- Last Error Box -->
      <div v-if="lastError" class="error-banner">
        <UiIcon name="alert" :size="16" />
        <div class="error-banner-body">
          <strong>最近异常（{{ lastError.time }} · {{ lastError.actionLabel }}）</strong>
          <span>{{ lastError.message }}</span>
        </div>
        <button
          v-if="lastError.retry"
          type="button"
          class="btn btn-secondary btn-sm"
          :disabled="busy"
          @click="emit('retryLastError')"
        >
          重试
        </button>
      </div>

      <!-- Mappings List -->
      <div class="section-head">
        <h3>已映射目录（{{ mappings.length }}）</h3>
        <button type="button" class="btn btn-ghost btn-sm" @click="emit('goAllFiles')">
          在「全部文件」中右键文件夹添加映射 →
        </button>
      </div>

      <div v-if="mappings.length === 0" class="empty-card">
        <UiIcon name="folderOpen" :size="32" class="empty-icon" />
        <p class="empty-title">暂无本机同步目录</p>
        <p class="empty-sub">
          点击下方按钮选择本机文件夹或盘符，或直接从 Windows 资源管理器将其拖入窗口，即可快速建立云端同步映射。
        </p>
        <div class="empty-actions">
          <button type="button" class="btn btn-primary" @click="emit('addSync')">
            <UiIcon name="plus" :size="15" />
            <span>添加同步目录</span>
          </button>
          <button type="button" class="btn btn-secondary" @click="emit('goAllFiles')">
            前往全部文件
          </button>
        </div>
      </div>

      <div v-else class="mapping-list">
        <div v-for="m in mappings" :key="m.path" class="mapping-item">
          <div class="mapping-info">
            <div class="mapping-row">
              <span class="mapping-badge">云端</span>
              <button
                type="button"
                class="cloud-path-link"
                :title="`打开云端目录 /${m.path}`"
                @click="emit('openCloudFolder', m.path)"
              >
                /{{ m.path || '根目录' }}
              </button>
              <span class="mode-badge" :class="modeToneClass(m)">
                <UiIcon :name="modeIcon(m)" :size="12" />
                <span>{{ modeText(m) }}</span>
              </span>
            </div>
            <div class="mapping-row">
              <span class="mapping-badge local-badge">本机</span>
              <span class="local-path-text" :title="m.local">{{ m.local }}</span>
            </div>
          </div>

          <div class="mapping-actions">
            <button
              type="button"
              class="btn btn-secondary btn-sm"
              @click="emit('openLocal', m.path)"
            >
              <UiIcon name="folderOpen" :size="14" />
              <span>打开本地</span>
            </button>
            <button
              type="button"
              class="btn btn-ghost btn-sm danger-text"
              @click="emit('unmap', m)"
            >
              <UiIcon name="unlink" :size="14" />
              <span>取消映射</span>
            </button>
          </div>
        </div>
      </div>
    </div>
  </section>
</template>

<style scoped>
.sync-page {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 20px 24px;
  background: var(--bg-app);
}

.sync-container {
  max-width: 820px;
  margin: 0 auto;
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.sync-card {
  border: 1px solid var(--border);
  border-radius: var(--radius-xl);
  background: var(--bg-chrome);
  padding: 16px 18px;
}

.summary-card {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  flex-wrap: wrap;
}

.summary-left {
  display: flex;
  align-items: center;
  gap: 14px;
  min-width: 0;
}

.summary-icon {
  width: 44px;
  height: 44px;
  border-radius: 10px;
  background: var(--bg-hover);
  color: var(--text-secondary);
  display: flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
}

.summary-icon.active {
  background: var(--accent-soft);
  color: var(--accent);
}

.summary-title {
  margin: 0 0 3px;
  font-size: 15px;
  font-weight: 600;
  display: inline-flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}

.bucket-tag {
  font-size: 11.5px;
  font-weight: 600;
  color: var(--accent);
  background: var(--accent-soft);
  padding: 1px 8px;
  border-radius: 999px;
}

.summary-desc {
  margin: 0;
  font-size: 12.5px;
  color: var(--text-secondary);
}

.summary-actions {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
}

.notice-bar {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  padding: 10px 14px;
  border-radius: var(--radius-lg);
  background: var(--bg-subtle);
  border: 1px solid var(--border);
  color: var(--text-secondary);
  font-size: 12.5px;
  line-height: 1.5;
}

.notice-icon {
  margin-top: 2px;
  color: var(--accent);
  flex-shrink: 0;
}

.error-banner {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 10px 14px;
  border-radius: var(--radius-lg);
  background: var(--danger-bg);
  border: 1px solid var(--danger-border);
  color: var(--danger);
  font-size: 12.5px;
}

.error-banner-body {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.section-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin-top: 4px;
}

.section-head h3 {
  margin: 0;
  font-size: 14px;
  font-weight: 600;
}

.empty-card {
  border: 1px dashed var(--border-strong);
  border-radius: var(--radius-xl);
  padding: 36px 20px;
  text-align: center;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
}

.empty-icon {
  color: var(--text-tertiary);
}

.empty-title {
  margin: 0;
  font-size: 14px;
  font-weight: 600;
}

.empty-sub {
  margin: 0 0 8px;
  max-width: 460px;
  font-size: 12.5px;
  color: var(--text-secondary);
}

.empty-actions {
  display: flex;
  align-items: center;
  justify-content: center;
  flex-wrap: wrap;
  gap: 8px;
}

.mapping-list {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.mapping-item {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  padding: 14px 16px;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--bg-surface);
  flex-wrap: wrap;
}

.mapping-info {
  flex: 1;
  min-width: 240px;
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.mapping-row {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.mapping-badge {
  font-size: 11px;
  font-weight: 600;
  padding: 1px 6px;
  border-radius: 4px;
  background: var(--accent-soft);
  color: var(--accent);
  flex-shrink: 0;
}

.local-badge {
  background: var(--bg-hover);
  color: var(--text-secondary);
}

.mode-badge {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  height: 20px;
  padding: 0 7px;
  border-radius: 999px;
  font-size: 11.5px;
  font-weight: 500;
  flex-shrink: 0;
}

.mode-both {
  background: var(--accent-soft);
  color: var(--accent);
}

.mode-upload {
  background: var(--warning-bg);
  color: var(--warning);
}

.mode-download {
  background: var(--info-bg);
  color: var(--info);
}

.mode-git {
  background: var(--git-bg);
  color: var(--git-text);
}

.cloud-path-link {
  font-size: 13.5px;
  font-weight: 600;
  color: var(--accent);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.cloud-path-link:hover {
  text-decoration: underline;
}

.local-path-text {
  font-size: 12.5px;
  color: var(--text-secondary);
  font-family: var(--font-mono);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  user-select: text;
}

.mapping-actions {
  display: flex;
  align-items: center;
  gap: 8px;
}

.danger-text {
  color: var(--danger);
}

.danger-text:hover:not(:disabled) {
  background: var(--danger-bg);
}
</style>
