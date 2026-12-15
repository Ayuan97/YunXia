<script setup lang="ts">
import { ref, watch } from 'vue';
import EntryIcon from './EntryIcon.vue';
import UiIcon from './UiIcon.vue';
import { rpc } from '../api/rpc';
import { formatBytes, formatDateTime, formatError } from '../utils/format';
import type { Entry, VersionItem } from '../types';

const props = defineProps<{
  entry: Entry | null;
}>();

const emit = defineEmits<{
  close: [];
  requestRestore: [entry: Entry, version: VersionItem];
}>();

const loading = ref(false);
const errorMsg = ref('');
const list = ref<VersionItem[]>([]);

let seq = 0;

async function fetchVersions(entry: Entry | null) {
  list.value = [];
  errorMsg.value = '';
  if (!entry || entry.folder) return;
  const cur = ++seq;
  loading.value = true;
  try {
    const items = await rpc.versions(entry.path);
    if (cur !== seq) return;
    list.value = Array.isArray(items) ? items : [];
  } catch (err) {
    if (cur !== seq) return;
    errorMsg.value = formatError(err);
  } finally {
    if (cur === seq) loading.value = false;
  }
}

watch(
  () => props.entry?.path,
  () => {
    fetchVersions(props.entry);
  },
  { immediate: true }
);
</script>

<template>
  <Teleport to="body">
    <div v-if="entry" class="modal-backdrop" @mousedown.self="emit('close')">
      <div class="modal-card versions-card" role="dialog" aria-modal="true">
        <div class="modal-header">
          <div class="ver-head-left">
            <EntryIcon :name="entry.name" :folder="false" :size="22" />
            <h3 class="modal-title">历史版本 · {{ entry.name }}</h3>
          </div>
          <button type="button" class="icon-btn" title="关闭" @click="emit('close')">
            <UiIcon name="close" :size="15" />
          </button>
        </div>

        <div class="modal-body">
          <div v-if="loading" class="ver-center">
            <span class="spinner" />
            <span>正在加载历史版本...</span>
          </div>

          <div v-else-if="errorMsg" class="ver-center">
            <UiIcon name="alert" :size="24" class="err-ico" />
            <p class="err-msg">{{ errorMsg }}</p>
            <button type="button" class="btn btn-secondary btn-sm" @click="fetchVersions(entry)">
              重试
            </button>
          </div>

          <div v-else-if="list.length === 0" class="ver-center">
            <span class="muted">暂无可恢复的历史版本</span>
          </div>

          <div v-else class="ver-list">
            <div v-for="(ver, index) in list" :key="ver.id" class="ver-row">
              <div class="ver-info">
                <div class="ver-top">
                  <span class="ver-date">{{ formatDateTime(ver.modified) }}</span>
                  <span v-if="index === 0" class="ver-badge">当前最新</span>
                </div>
                <div class="ver-sub">
                  <span>大小：{{ formatBytes(ver.size) }}</span>
                  <span class="ver-id" :title="ver.id">版本 ID：{{ ver.id }}</span>
                </div>
              </div>
              <button
                type="button"
                class="btn btn-secondary btn-sm"
                @click="emit('requestRestore', entry, ver)"
              >
                <UiIcon name="restore" :size="14" />
                <span>恢复此版本</span>
              </button>
            </div>
          </div>
        </div>

        <div class="modal-footer">
          <button type="button" class="btn btn-secondary" @click="emit('close')">关闭</button>
        </div>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.versions-card {
  max-width: 540px;
}

.ver-head-left {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.ver-center {
  min-height: 160px;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  color: var(--text-secondary);
}

.err-ico {
  color: var(--danger);
}

.err-msg {
  margin: 0;
  color: var(--danger);
  text-align: center;
}

.muted {
  color: var(--text-tertiary);
}

.ver-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.ver-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 10px 12px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-subtle);
}

.ver-info {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.ver-top {
  display: flex;
  align-items: center;
  gap: 8px;
}

.ver-date {
  font-size: 13.5px;
  font-weight: 600;
  color: var(--text-primary);
  font-variant-numeric: tabular-nums;
}

.ver-badge {
  font-size: 11px;
  font-weight: 600;
  padding: 1px 6px;
  border-radius: 999px;
  background: var(--accent-soft);
  color: var(--accent);
}

.ver-sub {
  display: flex;
  align-items: center;
  gap: 12px;
  font-size: 12px;
  color: var(--text-secondary);
  flex-wrap: wrap;
}

.ver-id {
  max-width: 210px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-family: var(--font-mono);
}
</style>
