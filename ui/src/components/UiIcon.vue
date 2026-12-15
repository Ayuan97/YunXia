<script setup lang="ts">
export type UiIconName =
  | 'back'
  | 'forward'
  | 'up'
  | 'refresh'
  | 'sidebar'
  | 'search'
  | 'close'
  | 'plus'
  | 'upload'
  | 'download'
  | 'cut'
  | 'copy'
  | 'paste'
  | 'rename'
  | 'delete'
  | 'sort'
  | 'viewList'
  | 'viewTiles'
  | 'more'
  | 'chevronDown'
  | 'chevronRight'
  | 'home'
  | 'clock'
  | 'desktop'
  | 'trash'
  | 'settings'
  | 'folder'
  | 'cloud'
  | 'cloudCheck'
  | 'cloudOff'
  | 'sync'
  | 'rescan'
  | 'eye'
  | 'history'
  | 'palette'
  | 'tag'
  | 'restore'
  | 'folderOpen'
  | 'link'
  | 'unlink'
  | 'check'
  | 'alert'
  | 'arrowUp'
  | 'arrowDown'
  | 'eyeOff'
  | 'gitBranch'
  | 'gitCommit'
  | 'code'
  | 'globe'
  | 'lock'
  | 'shield'
  | 'archive'
  | 'note'
  | 'pin'
  | 'focus'
  | 'file'
  | 'listChecks'
  | 'edit';

withDefaults(
  defineProps<{
    name: UiIconName;
    size?: number;
  }>(),
  {
    size: 16
  }
);
</script>

<template>
  <svg
    :width="size"
    :height="size"
    viewBox="0 0 20 20"
    fill="none"
    xmlns="http://www.w3.org/2000/svg"
    class="ui-icon"
    aria-hidden="true"
  >
    <template v-if="name === 'back'">
      <path d="M16.5 10H4.5M9.5 5L4.5 10L9.5 15" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
    </template>
    <template v-else-if="name === 'forward'">
      <path d="M3.5 10H15.5M10.5 5L15.5 10L10.5 15" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
    </template>
    <template v-else-if="name === 'up'">
      <path d="M10 16.5V4.5M5 9.5L10 4.5L15 9.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
    </template>
    <template v-else-if="name === 'refresh'">
      <path d="M15.8 10A5.8 5.8 0 1 1 14.1 5.9L16 7.8" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
      <path d="M16 4.2V7.8H12.4" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
    </template>
    <template v-else-if="name === 'sidebar'">
      <rect x="2.75" y="3.75" width="14.5" height="12.5" rx="2.25" stroke="currentColor" stroke-width="1.4" />
      <path d="M7.5 3.75V16.25" stroke="currentColor" stroke-width="1.4" />
    </template>
    <template v-else-if="name === 'search'">
      <circle cx="9" cy="9" r="5.5" stroke="currentColor" stroke-width="1.5" />
      <path d="M13.2 13.2L16.8 16.8" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
    </template>
    <template v-else-if="name === 'close'">
      <path d="M5 5L15 15M15 5L5 15" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
    </template>
    <template v-else-if="name === 'plus'">
      <path d="M10 4V16M4 10H16" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
    </template>
    <template v-else-if="name === 'upload'">
      <path d="M10 13.5V3.5M6.2 7.3L10 3.5L13.8 7.3" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
      <path d="M4 15.8H16" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
    </template>
    <template v-else-if="name === 'download'">
      <path d="M10 3.5V13.5M6.2 9.7L10 13.5L13.8 9.7" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
      <path d="M4 16H16" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
    </template>
    <template v-else-if="name === 'cut'">
      <circle cx="6.2" cy="14.2" r="2.2" stroke="currentColor" stroke-width="1.4" />
      <circle cx="13.8" cy="14.2" r="2.2" stroke="currentColor" stroke-width="1.4" />
      <path d="M7.7 12.6L14.5 4.2M12.3 12.6L5.5 4.2" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
    </template>
    <template v-else-if="name === 'copy'">
      <rect x="6.5" y="6.5" width="9.75" height="9.75" rx="1.8" stroke="currentColor" stroke-width="1.4" />
      <path d="M13.5 6.5V5.3C13.5 4.3 12.7 3.5 11.7 3.5H5.3C4.3 3.5 3.5 4.3 3.5 5.3V11.7C3.5 12.7 4.3 13.5 5.3 13.5H6.5" stroke="currentColor" stroke-width="1.4" />
    </template>
    <template v-else-if="name === 'paste'">
      <rect x="4.5" y="4.5" width="11" height="12.5" rx="1.8" stroke="currentColor" stroke-width="1.4" />
      <path d="M7.5 4.5V3.5C7.5 3 7.9 2.5 8.5 2.5H11.5C12.1 2.5 12.5 3 12.5 3.5V4.5" stroke="currentColor" stroke-width="1.4" />
      <path d="M7.5 9.5H12.5M7.5 12.5H11" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" />
    </template>
    <template v-else-if="name === 'rename'">
      <path d="M13.6 3.7L16.3 6.4L7.2 15.5L3.8 16.2L4.5 12.8L13.6 3.7Z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round" />
    </template>
    <template v-else-if="name === 'delete' || name === 'trash'">
      <path d="M3.8 5.5H16.2" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
      <path d="M7.8 5.5V4.2C7.8 3.6 8.3 3.2 8.9 3.2H11.1C11.7 3.2 12.2 3.6 12.2 4.2V5.5" stroke="currentColor" stroke-width="1.4" />
      <path d="M5.4 5.5L6.1 15.5C6.2 16.3 6.8 16.8 7.6 16.8H12.4C13.2 16.8 13.8 16.3 13.9 15.5L14.6 5.5" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round" />
      <path d="M8.5 8.8V13.8M11.5 8.8V13.8" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" />
    </template>
    <template v-else-if="name === 'sort'">
      <path d="M6.8 4.2V15.8M6.8 4.2L4.3 6.8M6.8 4.2L9.3 6.8" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" />
      <path d="M13.2 15.8V4.2M13.2 15.8L10.7 13.2M13.2 15.8L15.7 13.2" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" />
    </template>
    <template v-else-if="name === 'viewList'">
      <path d="M3.5 5.5H16.5M3.5 10H16.5M3.5 14.5H16.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
    </template>
    <template v-else-if="name === 'viewTiles'">
      <rect x="3.2" y="3.2" width="5.6" height="5.6" rx="1.2" stroke="currentColor" stroke-width="1.4" />
      <rect x="11.2" y="3.2" width="5.6" height="5.6" rx="1.2" stroke="currentColor" stroke-width="1.4" />
      <rect x="3.2" y="11.2" width="5.6" height="5.6" rx="1.2" stroke="currentColor" stroke-width="1.4" />
      <rect x="11.2" y="11.2" width="5.6" height="5.6" rx="1.2" stroke="currentColor" stroke-width="1.4" />
    </template>
    <template v-else-if="name === 'more'">
      <circle cx="4.8" cy="10" r="1.3" fill="currentColor" />
      <circle cx="10" cy="10" r="1.3" fill="currentColor" />
      <circle cx="15.2" cy="10" r="1.3" fill="currentColor" />
    </template>
    <template v-else-if="name === 'chevronDown'">
      <path d="M5.5 7.75L10 12.25L14.5 7.75" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
    </template>
    <template v-else-if="name === 'chevronRight'">
      <path d="M7.75 5.5L12.25 10L7.75 14.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
    </template>
    <template v-else-if="name === 'home'">
      <path d="M3.5 9.2L10 3.7L16.5 9.2V15.5C16.5 16.2 15.9 16.8 15.2 16.8H12V12.2C12 11.6 11.6 11.2 11 11.2H9C8.4 11.2 8 11.6 8 12.2V16.8H4.8C4.1 16.8 3.5 16.2 3.5 15.5V9.2Z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round" />
    </template>
    <template v-else-if="name === 'clock'">
      <circle cx="10" cy="10" r="6.75" stroke="currentColor" stroke-width="1.4" />
      <path d="M10 6.5V10.2L12.6 11.8" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" />
    </template>
    <template v-else-if="name === 'desktop'">
      <rect x="2.8" y="3.8" width="14.4" height="10" rx="1.6" stroke="currentColor" stroke-width="1.4" />
      <path d="M7 16.6H13M10 13.8V16.6" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
    </template>
    <template v-else-if="name === 'settings'">
      <circle cx="10" cy="10" r="2.6" stroke="currentColor" stroke-width="1.4" />
      <path d="M10 3.2V4.8M10 15.2V16.8M3.2 10H4.8M15.2 10H16.8M5.2 5.2L6.3 6.3M13.7 13.7L14.8 14.8M14.8 5.2L13.7 6.3M6.3 13.7L5.2 14.8" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
    </template>
    <template v-else-if="name === 'folder'">
      <path d="M2.8 5.8C2.8 4.9 3.5 4.2 4.4 4.2H7.7L9.3 5.9H15.6C16.5 5.9 17.2 6.6 17.2 7.5V14.4C17.2 15.3 16.5 16 15.6 16H4.4C3.5 16 2.8 15.3 2.8 14.4V5.8Z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round" />
    </template>
    <template v-else-if="name === 'folderOpen'">
      <path d="M2.8 6C2.8 5.1 3.5 4.4 4.4 4.4H7.6L9.1 6H15.2C16 6 16.6 6.6 16.6 7.4V8.5H4.8L3.1 15.1C2.9 14.9 2.8 14.6 2.8 14.3V6Z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round" />
      <path d="M4.8 8.5H17.1L15.6 14.8C15.4 15.4 14.9 15.8 14.3 15.8H4.2C3.5 15.8 3 15.2 3.2 14.5L4.8 8.5Z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round" />
    </template>
    <template v-else-if="name === 'cloud'">
      <path d="M6.2 15.2H14.2C15.9 15.2 17.2 13.9 17.2 12.2C17.2 10.6 16 9.3 14.4 9.2C13.9 6.7 11.7 4.8 9.1 4.8C6.2 4.8 3.9 7 3.8 9.8C2.8 10.4 2.2 11.4 2.2 12.5C2.2 14 3.5 15.2 5.1 15.2H6.2Z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round" />
    </template>
    <template v-else-if="name === 'cloudCheck'">
      <path d="M5.6 15.2H14.2C15.9 15.2 17.2 13.9 17.2 12.2C17.2 10.6 16 9.3 14.4 9.2C13.9 6.7 11.7 4.8 9.1 4.8C6.2 4.8 3.9 7 3.8 9.8C2.8 10.4 2.2 11.4 2.2 12.5C2.2 14 3.5 15.2 5.1 15.2H5.6Z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round" />
      <path d="M7.6 11.2L9.3 12.9L12.6 9.4" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" />
    </template>
    <template v-else-if="name === 'cloudOff'">
      <path d="M3.2 3.2L16.8 16.8" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
      <path d="M6.5 15.2H13.8M16.5 13.4C16.9 12.9 17.2 12.2 17.2 11.4C17.2 9.8 16 8.5 14.4 8.4C13.9 6 11.7 4.2 9.2 4.2C8.4 4.2 7.6 4.4 7 4.7M4.5 7.4C4.1 8 3.9 8.7 3.8 9.4C2.8 10 2.2 11 2.2 12.2C2.2 13.9 3.5 15.2 5.2 15.2H6.5" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" />
    </template>
    <template v-else-if="name === 'sync' || name === 'rescan'">
      <path d="M15.8 8.4A6 6 0 0 0 5.5 6.2L4.2 7.6M4.2 4.2V7.6H7.6" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" />
      <path d="M4.2 11.6A6 6 0 0 0 14.5 13.8L15.8 12.4M15.8 15.8V12.4H12.4" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" />
    </template>
    <template v-else-if="name === 'eye'">
      <path d="M2.5 10C4.2 6.8 6.9 5.2 10 5.2C13.1 5.2 15.8 6.8 17.5 10C15.8 13.2 13.1 14.8 10 14.8C6.9 14.8 4.2 13.2 2.5 10Z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round" />
      <circle cx="10" cy="10" r="2.3" stroke="currentColor" stroke-width="1.4" />
    </template>
    <template v-else-if="name === 'eyeOff'">
      <path d="M3.2 3.2L16.8 16.8" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
      <path d="M8.1 5.4C8.7 5.3 9.3 5.2 10 5.2C13.1 5.2 15.8 6.8 17.5 10C16.8 11.3 15.9 12.4 14.8 13.2M11.9 14.6C11.3 14.7 10.7 14.8 10 14.8C6.9 14.8 4.2 13.2 2.5 10C3.3 8.5 4.4 7.3 5.6 6.5" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" />
    </template>
    <template v-else-if="name === 'history' || name === 'restore'">
      <path d="M4.2 9.8A6 6 0 1 1 6.1 14.3" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
      <path d="M4.2 5.8V9.8H8.2" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" />
      <path d="M10.2 6.8V10.2L12.6 11.6" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" />
    </template>
    <template v-else-if="name === 'palette'">
      <path d="M10 3.2C6.2 3.2 3.2 6.2 3.2 10C3.2 13.8 6.2 16.8 10 16.8C11 16.8 11.8 16 11.8 15C11.8 14.6 11.6 14.2 11.4 13.9C11.2 13.6 11.1 13.2 11.1 12.8C11.1 11.9 11.8 11.2 12.7 11.2H14C15.6 11.2 16.8 10 16.8 8.4C16.8 5.5 13.8 3.2 10 3.2Z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round" />
      <circle cx="6.8" cy="9.5" r="0.9" fill="currentColor" />
      <circle cx="8.6" cy="6.6" r="0.9" fill="currentColor" />
      <circle cx="12.2" cy="6.6" r="0.9" fill="currentColor" />
    </template>
    <template v-else-if="name === 'tag'">
      <path d="M3.6 9.8V4.6C3.6 4 4 3.6 4.6 3.6H9.8L16.2 10L10 16.2L3.6 9.8Z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round" />
      <circle cx="7.2" cy="7.2" r="1" fill="currentColor" />
    </template>
    <template v-else-if="name === 'link'">
      <path d="M8.5 11.5L11.5 8.5" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
      <path d="M7.2 12.8L5.8 14.2C4.7 15.3 2.9 15.3 1.8 14.2C0.7 13.1 0.7 11.3 1.8 10.2L4.2 7.8C5.3 6.7 7.1 6.7 8.2 7.8" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" transform="translate(1.5 -0.8)" />
      <path d="M12.8 7.2L14.2 5.8C15.3 4.7 15.3 2.9 14.2 1.8C13.1 0.7 11.3 0.7 10.2 1.8L7.8 4.2C6.7 5.3 6.7 7.1 7.8 8.2" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" transform="translate(-1.5 0.8)" />
    </template>
    <template v-else-if="name === 'unlink'">
      <path d="M3.5 3.5L16.5 16.5" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
      <path d="M8 14.5L6.5 16C5.4 17.1 3.6 17.1 2.5 16C1.4 14.9 1.4 13.1 2.5 12L4.5 10" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" transform="translate(1.5 -1.5)" />
      <path d="M12 5.5L13.5 4C14.6 2.9 16.4 2.9 17.5 4C18.6 5.1 18.6 6.9 17.5 8L15.5 10" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" transform="translate(-1.5 1.5)" />
    </template>
    <template v-else-if="name === 'check'">
      <path d="M4.5 10.3L8.2 14L15.6 6.4" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
    </template>
    <template v-else-if="name === 'alert'">
      <circle cx="10" cy="10" r="6.8" stroke="currentColor" stroke-width="1.4" />
      <path d="M10 6.5V10.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
      <circle cx="10" cy="13.4" r="0.9" fill="currentColor" />
    </template>
    <template v-else-if="name === 'arrowUp'">
      <path d="M10 15V5M6.5 8.5L10 5L13.5 8.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
    </template>
    <template v-else-if="name === 'arrowDown'">
      <path d="M10 5V15M6.5 11.5L10 15L13.5 11.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
    </template>
    <template v-else-if="name === 'gitBranch'">
      <circle cx="6.2" cy="4.8" r="2" stroke="currentColor" stroke-width="1.4" />
      <circle cx="6.2" cy="15.2" r="2" stroke="currentColor" stroke-width="1.4" />
      <circle cx="14.2" cy="7.2" r="2" stroke="currentColor" stroke-width="1.4" />
      <path d="M6.2 6.8V13.2M14.2 9.2C14.2 12 11.8 13.2 8.2 13.2H6.2" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
    </template>
    <template v-else-if="name === 'gitCommit'">
      <circle cx="10" cy="10" r="3" stroke="currentColor" stroke-width="1.4" />
      <path d="M3 10H7M13 10H17" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
    </template>
    <template v-else-if="name === 'code'">
      <path d="M7 6.5L3.5 10L7 13.5M13 6.5L16.5 10L13 13.5M11.2 4.8L8.8 15.2" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" />
    </template>
    <template v-else-if="name === 'globe'">
      <circle cx="10" cy="10" r="6.8" stroke="currentColor" stroke-width="1.4" />
      <path d="M3.4 10H16.6M10 3.2C11.9 5.2 12.8 7.5 12.8 10C12.8 12.5 11.9 14.8 10 16.8C8.1 14.8 7.2 12.5 7.2 10C7.2 7.5 8.1 5.2 10 3.2Z" stroke="currentColor" stroke-width="1.3" />
    </template>
    <template v-else-if="name === 'lock'">
      <rect x="4.5" y="9" width="11" height="7.5" rx="1.8" stroke="currentColor" stroke-width="1.4" />
      <path d="M7 9V6.8C7 5.1 8.3 3.8 10 3.8C11.7 3.8 13 5.1 13 6.8V9" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
    </template>
    <template v-else-if="name === 'shield'">
      <path d="M10 3.2L15.8 5.5V9.8C15.8 13.3 13.4 15.8 10 17C6.6 15.8 4.2 13.3 4.2 9.8V5.5L10 3.2Z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round" />
      <path d="M7.5 10.1L9.2 11.8L12.7 8.3" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" />
    </template>
    <template v-else-if="name === 'archive'">
      <rect x="3.2" y="4.2" width="13.6" height="3.4" rx="1" stroke="currentColor" stroke-width="1.4" />
      <path d="M4.6 7.6H15.4V14.6C15.4 15.4 14.8 16 14 16H6C5.2 16 4.6 15.4 4.6 14.6V7.6Z" stroke="currentColor" stroke-width="1.4" />
      <path d="M8.2 10.8H11.8" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
    </template>
    <template v-else-if="name === 'note'">
      <rect x="4" y="3" width="12" height="14" rx="1.8" stroke="currentColor" stroke-width="1.4" />
      <path d="M7 7.2H13M7 10.4H13M7 13.4H10.5" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
    </template>
    <template v-else-if="name === 'pin'">
      <path d="M12.2 3.2L16.8 7.8L15.2 9.4L13.9 9L10.7 12.2L11.2 14.2L9.9 15.5L6.5 12.1L3.2 15.4M8.2 9.3L11.4 6.1L11 4.8L12.2 3.2" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" />
    </template>
    <template v-else-if="name === 'focus'">
      <path d="M3.5 7.5V4.5C3.5 3.95 3.95 3.5 4.5 3.5H7.5M12.5 3.5H15.5C16.05 3.5 16.5 3.95 16.5 4.5V7.5M16.5 12.5V15.5C16.5 16.05 16.05 16.5 15.5 16.5H12.5M7.5 16.5H4.5C3.95 16.5 3.5 16.05 3.5 15.5V12.5" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" />
    </template>
    <template v-else-if="name === 'file'">
      <path d="M5.2 3.2H11.2L14.8 6.8V15.6C14.8 16.26 14.26 16.8 13.6 16.8H5.2C4.54 16.8 4 16.26 4 15.6V4.4C4 3.74 4.54 3.2 5.2 3.2Z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round" />
      <path d="M11 3.4V7H14.6" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round" />
    </template>
    <template v-else-if="name === 'listChecks'">
      <path d="M3.5 6.2L4.8 7.5L7.2 5M3.5 11.2L4.8 12.5L7.2 10M9.5 6.5H16.5M9.5 11.5H16.5M9.5 15.5H14.5" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" />
    </template>
    <template v-else-if="name === 'edit'">
      <path d="M13.6 3.7L16.3 6.4L7.2 15.5L3.8 16.2L4.5 12.8L13.6 3.7Z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round" />
    </template>
  </svg>
</template>

<style scoped>
.ui-icon {
  display: inline-block;
  flex-shrink: 0;
}
</style>
