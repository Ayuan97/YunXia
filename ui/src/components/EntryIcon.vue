<script setup lang="ts">
import { computed, watch } from 'vue';
import { adjustHexColor, getExtension } from '../utils/format';
import { getFileTypeIcon, requestFileType } from '../utils/fileTypes';

const props = withDefaults(
  defineProps<{
    name: string;
    folder: boolean;
    color?: string;
    icon?: string;
    size?: number;
  }>(),
  {
    color: '',
    icon: 'folder',
    size: 40
  }
);

const folderMainColor = computed(() => {
  const c = props.color?.trim();
  return c && /^#([0-9a-fA-F]{3}|[0-9a-fA-F]{6})$/.test(c) ? c : '#4DA3FF';
});

const folderBackColor = computed(() => adjustHexColor(folderMainColor.value, -22));
const folderLightColor = computed(() => adjustHexColor(folderMainColor.value, 18));

const ext = computed(() => getExtension(props.name));

watch(
  [() => props.folder, ext],
  ([isFolder, nextExt]) => {
    if (!isFolder) {
      requestFileType(nextExt);
    }
  },
  { immediate: true }
);

const systemIcon = computed(() => (props.folder ? '' : getFileTypeIcon(ext.value)));

const normalizedFolderIcon = computed(() => {
  const v = (props.icon || 'folder').toLowerCase();
  if (v === 'star' || v === 'image' || v === 'archive' || v === 'code') return v;
  return 'folder';
});
</script>

<template>
  <span class="entry-icon-wrap" :style="{ width: `${size}px`, height: `${size}px` }">
    <!-- Colored Folder Icon -->
    <svg
      v-if="folder"
      :width="size"
      :height="size"
      viewBox="0 0 44 44"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      aria-hidden="true"
    >
      <!-- Back tab -->
      <path
        d="M4 11.5C4 9.3 5.8 7.5 8 7.5H16.2C17.4 7.5 18.5 8 19.3 8.9L21.5 11.5H36C38.2 11.5 40 13.3 40 15.5V33C40 35.2 38.2 37 36 37H8C5.8 37 4 35.2 4 33V11.5Z"
        :fill="folderBackColor"
      />
      <!-- Front body -->
      <rect x="4" y="13.5" width="36" height="23.5" rx="4.5" :fill="folderMainColor" />
      <!-- Subtle top highlight -->
      <path
        d="M8.5 13.5H35.5C37.7 13.5 39.5 15.1 39.9 17.2C39.2 15.7 37.6 14.8 35.8 14.8H8.2C6.4 14.8 4.8 15.7 4.1 17.2C4.5 15.1 6.3 13.5 8.5 13.5Z"
        :fill="folderLightColor"
        opacity="0.55"
      />
      <!-- Optional glyph -->
      <path
        v-if="normalizedFolderIcon === 'star'"
        d="M22 18.2L23.9 22.1L28.2 22.7L25.1 25.7L25.8 30L22 28L18.2 30L18.9 25.7L15.8 22.7L20.1 22.1L22 18.2Z"
        fill="#FFFFFF"
      />
      <g v-else-if="normalizedFolderIcon === 'image'" fill="#FFFFFF">
        <circle cx="17.8" cy="21.5" r="1.7" />
        <path d="M14.5 29.8L19.2 24.4L22.4 27.6L25.2 24.8L29.5 29.8H14.5Z" />
      </g>
      <g v-else-if="normalizedFolderIcon === 'archive'">
        <rect x="15.2" y="19.5" width="13.6" height="3.2" rx="1" fill="#FFFFFF" />
        <path
          d="M16.4 23.8H27.6V29.3C27.6 30.1 27 30.8 26.1 30.8H17.9C17 30.8 16.4 30.1 16.4 29.3V23.8Z"
          fill="#FFFFFF"
          fill-opacity="0.92"
        />
        <rect x="20" y="25.8" width="4" height="1.5" rx="0.75" :fill="folderMainColor" />
      </g>
      <g v-else-if="normalizedFolderIcon === 'code'" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
        <path d="M18.2 22L14.8 25.2L18.2 28.4" />
        <path d="M25.8 22L29.2 25.2L25.8 28.4" />
        <path d="M23.1 20.8L20.9 29.6" />
      </g>
    </svg>

    <!-- Native System File Icon -->
    <img
      v-else-if="systemIcon"
      class="entry-file-img"
      :src="systemIcon"
      :width="size"
      :height="size"
      alt=""
      draggable="false"
      aria-hidden="true"
    />

    <!-- Neutral Generic Document Fallback -->
    <svg
      v-else
      :width="size"
      :height="size"
      viewBox="0 0 44 44"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      aria-hidden="true"
    >
      <path d="M9 6.5C9 5.1 10.1 4 11.5 4H26.5L35 12.5V37.5C35 38.9 33.9 40 32.5 40H11.5C10.1 40 9 38.9 9 37.5V6.5Z" fill="#FFFFFF" stroke="#CFD8E3" stroke-width="1.4" />
      <path d="M26.5 4V10.5C26.5 11.6 27.4 12.5 28.5 12.5H35" fill="#E5EAF2" />
      <rect x="14" y="17" width="16" height="2.4" rx="1.2" fill="#94A3B8" />
      <rect x="14" y="22.5" width="16" height="2.4" rx="1.2" fill="#CBD5E1" />
      <rect x="14" y="28" width="11" height="2.4" rx="1.2" fill="#CBD5E1" />
    </svg>
  </span>
</template>

<style scoped>
.entry-icon-wrap {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
}

.entry-file-img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: contain;
  pointer-events: none;
  user-select: none;
}
</style>
