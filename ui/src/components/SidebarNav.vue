<script setup lang="ts">
import UiIcon from './UiIcon.vue';
import type { ActiveSection, Mapping, Tag } from '../types';

defineProps<{
  section: ActiveSection;
  activeTagId: string;
  tags: Tag[];
  mappings: Mapping[];
  gitRepoCount?: number;
  connected: boolean;
  hasErrors: boolean;
  collapsed: boolean;
  mobileOpen: boolean;
}>();

const emit = defineEmits<{
  selectSection: [section: ActiveSection];
  selectTag: [tagId: string];
  addTag: [];
  removeTag: [tag: Tag];
  closeMobile: [];
}>();
</script>

<template>
  <!-- Mobile overlay backdrop -->
  <div v-if="mobileOpen" class="sidebar-mobile-backdrop" @click="emit('closeMobile')" />

  <aside
    class="sidebar"
    :class="{
      collapsed,
      'mobile-open': mobileOpen
    }"
    aria-label="主导航"
  >
    <div class="sidebar-scroll">
      <!-- Primary Navigation -->
      <nav class="nav-group">
        <button
          type="button"
          class="nav-item"
          :class="{ active: section === 'all' }"
          @click="emit('selectSection', 'all')"
        >
          <span class="active-pill" />
          <UiIcon name="home" :size="17" class="nav-icon" />
          <span class="nav-label">全部文件</span>
        </button>

        <button
          type="button"
          class="nav-item"
          :class="{ active: section === 'recent' }"
          @click="emit('selectSection', 'recent')"
        >
          <span class="active-pill" />
          <UiIcon name="clock" :size="17" class="nav-icon" />
          <span class="nav-label">最近使用</span>
        </button>

        <button
          type="button"
          class="nav-item"
          :class="{ active: section === 'sync' }"
          @click="emit('selectSection', 'sync')"
        >
          <span class="active-pill" />
          <UiIcon name="desktop" :size="17" class="nav-icon" />
          <span class="nav-label">本机同步</span>
          <span v-if="mappings.length > 0" class="count-pill">{{ mappings.length }}</span>
        </button>

        <button
          type="button"
          class="nav-item"
          :class="{ active: section === 'git' || section === 'project' }"
          @click="emit('selectSection', 'git')"
        >
          <span class="active-pill" />
          <UiIcon name="gitBranch" :size="17" class="nav-icon" />
          <span class="nav-label">项目</span>
          <span v-if="gitRepoCount && gitRepoCount > 0" class="count-pill">{{ gitRepoCount }}</span>
        </button>

        <button
          type="button"
          class="nav-item"
          :class="{ active: section === 'notes' }"
          @click="emit('selectSection', 'notes')"
        >
          <span class="active-pill" />
          <UiIcon name="note" :size="17" class="nav-icon" />
          <span class="nav-label">笔记</span>
        </button>

        <button
          type="button"
          class="nav-item"
          :class="{ active: section === 'trash' }"
          @click="emit('selectSection', 'trash')"
        >
          <span class="active-pill" />
          <UiIcon name="trash" :size="17" class="nav-icon" />
          <span class="nav-label">回收站</span>
        </button>
      </nav>

      <div class="sidebar-divider" />

      <!-- Tags Section -->
      <div class="section-header">
        <span class="section-title">标签</span>
        <button type="button" class="add-tag-btn" title="新建标签" @click="emit('addTag')">
          <UiIcon name="plus" :size="15" />
        </button>
      </div>

      <nav class="nav-group tags-group" aria-label="标签筛选">
        <div
          v-for="tag in tags"
          :key="tag.id"
          class="tag-row"
          :class="{ active: (section === 'tag' || section === 'notes') && activeTagId === tag.id }"
        >
          <button
            type="button"
            class="nav-item tag-item-btn"
            :class="{ active: (section === 'tag' || section === 'notes') && activeTagId === tag.id }"
            @click="emit('selectTag', tag.id)"
          >
            <span class="active-pill" />
            <span class="sidebar-tag-dot" :style="{ backgroundColor: tag.color }" />
            <span class="nav-label">{{ tag.name }}</span>
          </button>
          <button
            type="button"
            class="tag-remove-btn"
            :title="`删除标签「${tag.name}」`"
            @click.stop="emit('removeTag', tag)"
          >
            <UiIcon name="close" :size="12" />
          </button>
        </div>

        <p v-if="tags.length === 0" class="tags-empty">暂无标签</p>
      </nav>
    </div>

    <!-- Bottom Settings -->
    <div class="sidebar-footer">
      <button
        type="button"
        class="nav-item"
        :class="{ active: section === 'settings' }"
        @click="emit('selectSection', 'settings')"
      >
        <span class="active-pill" />
        <UiIcon name="settings" :size="17" class="nav-icon" />
        <span class="nav-label">设置</span>
        <span
          v-if="!connected"
          class="status-dot dot-warn"
          title="尚未配置 OSS 连接"
        />
        <span
          v-else-if="hasErrors"
          class="status-dot dot-danger"
          title="存在同步或操作异常"
        />
      </button>
    </div>
  </aside>
</template>

<style scoped>
.sidebar-mobile-backdrop {
  display: none;
}

.sidebar {
  width: 210px;
  background: var(--bg-sidebar);
  border-right: 1px solid var(--border);
  display: flex;
  flex-direction: column;
  flex-shrink: 0;
  transition: width 0.16s ease, transform 0.18s ease;
  overflow: hidden;
}

.sidebar.collapsed {
  width: 0;
  border-right: none;
}

.sidebar-scroll {
  flex: 1;
  overflow-y: auto;
  padding: 10px 8px;
}

.nav-group {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.nav-item {
  position: relative;
  width: 100%;
  height: 36px;
  padding: 0 10px 0 12px;
  border-radius: var(--radius-md);
  display: flex;
  align-items: center;
  gap: 10px;
  color: var(--text-primary);
  font-size: 13.5px;
  text-align: left;
  transition: background-color 0.12s ease;
}

.nav-item:hover {
  background: var(--bg-hover);
}

.nav-item.active {
  background: var(--bg-selected);
  font-weight: 500;
}

.active-pill {
  position: absolute;
  left: 0;
  top: 9px;
  bottom: 9px;
  width: 3px;
  border-radius: 999px;
  background: transparent;
}

.nav-item.active .active-pill {
  background: var(--accent);
}

.nav-icon {
  color: var(--text-secondary);
}

.nav-item.active .nav-icon {
  color: var(--accent);
}

.nav-label {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.count-pill {
  font-size: 11px;
  font-weight: 600;
  color: var(--text-secondary);
  background: var(--bg-pill);
  padding: 1px 6px;
  border-radius: 999px;
}

.sidebar-divider {
  height: 1px;
  background: var(--border);
  margin: 12px 6px 10px;
}

.section-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 0 8px 4px 12px;
}

.section-title {
  font-size: 12px;
  font-weight: 500;
  color: var(--text-secondary);
}

.add-tag-btn {
  width: 24px;
  height: 24px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
}

.add-tag-btn:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.tag-row {
  position: relative;
  display: flex;
  align-items: center;
  border-radius: var(--radius-md);
}

.tag-item-btn {
  padding-right: 28px;
}

.sidebar-tag-dot {
  width: 9px;
  height: 9px;
  border-radius: 50%;
  flex-shrink: 0;
  margin: 0 4px;
}

.tag-remove-btn {
  position: absolute;
  right: 6px;
  width: 22px;
  height: 22px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-tertiary);
  opacity: 0;
  transition: opacity 0.12s ease, background-color 0.12s ease, color 0.12s ease;
}

.tag-row:hover .tag-remove-btn,
.tag-remove-btn:focus-visible {
  opacity: 1;
}

.tag-remove-btn:hover {
  background: rgba(209, 52, 56, 0.1);
  color: var(--danger);
}

.tags-empty {
  margin: 6px 12px;
  font-size: 12px;
  color: var(--text-tertiary);
}

.sidebar-footer {
  padding: 8px;
  border-top: 1px solid var(--border);
}

.status-dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  flex-shrink: 0;
}

.dot-warn {
  background: #f59e0b;
}

.dot-danger {
  background: var(--danger);
}

@media (max-width: 780px) {
  .sidebar-mobile-backdrop {
    display: block;
    position: fixed;
    inset: 0;
    background: var(--bg-backdrop);
    z-index: 400;
  }

  .sidebar {
    position: fixed;
    top: 46px;
    bottom: 0;
    left: 0;
    width: 224px;
    z-index: 450;
    box-shadow: var(--shadow-modal);
    transform: translateX(-100%);
  }

  .sidebar.collapsed {
    width: 224px;
    border-right: 1px solid var(--border);
  }

  .sidebar.mobile-open {
    transform: translateX(0);
  }
}
</style>
