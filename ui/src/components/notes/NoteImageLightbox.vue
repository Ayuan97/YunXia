<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue';
import UiIcon from '../UiIcon.vue';
import { isSafeDataImageUrl } from '../../utils/noteMarkdown';

const MAX_SCALE = 4;
const SCALE_EPSILON = 0.002;

const props = defineProps<{
  open: boolean;
  src: string;
  alt?: string;
}>();

const emit = defineEmits<{
  close: [];
}>();

const dialogRef = ref<HTMLDialogElement | null>(null);
const stageRef = ref<HTMLElement | null>(null);
const imgRef = ref<HTMLImageElement | null>(null);

const naturalWidth = ref(0);
const naturalHeight = ref(0);
const stageWidth = ref(0);
const stageHeight = ref(0);
const mode = ref<'fit' | 'custom'>('fit');
const customScale = ref(1);
const panX = ref(0);
const panY = ref(0);
const isPanning = ref(false);

let previousFocus: HTMLElement | null = null;
let resizeObserver: ResizeObserver | null = null;
let panPointerId: number | null = null;
let panStartX = 0;
let panStartY = 0;
let panOriginX = 0;
let panOriginY = 0;
let panMoved = false;

const safeSrc = computed(() => (isSafeDataImageUrl(props.src) ? props.src : ''));

const fitScale = computed(() => {
  if (
    naturalWidth.value <= 0 ||
    naturalHeight.value <= 0 ||
    stageWidth.value <= 0 ||
    stageHeight.value <= 0
  ) {
    return 1;
  }
  return Math.min(1, stageWidth.value / naturalWidth.value, stageHeight.value / naturalHeight.value);
});

const currentScale = computed(() =>
  mode.value === 'fit' ? fitScale.value : Math.max(fitScale.value, Math.min(MAX_SCALE, customScale.value))
);

const zoomPercent = computed(() => Math.round(currentScale.value * 100));

const canZoomOut = computed(() => currentScale.value > fitScale.value + SCALE_EPSILON);
const canZoomIn = computed(() => currentScale.value < MAX_SCALE - SCALE_EPSILON);
const isAtOneToOne = computed(() => Math.abs(currentScale.value - 1) < 0.01);

const canPan = computed(() => {
  if (naturalWidth.value <= 0 || naturalHeight.value <= 0) return false;
  return (
    naturalWidth.value * currentScale.value > stageWidth.value + 1 ||
    naturalHeight.value * currentScale.value > stageHeight.value + 1
  );
});

const imgStyle = computed(() => {
  if (naturalWidth.value <= 0 || naturalHeight.value <= 0) {
    return {};
  }
  return {
    width: `${naturalWidth.value}px`,
    height: `${naturalHeight.value}px`,
    transform: `translate3d(${panX.value}px, ${panY.value}px, 0) scale(${currentScale.value})`
  };
});

function clampPan(nextX: number, nextY: number, scale: number) {
  const maxX = Math.max(0, (naturalWidth.value * scale - stageWidth.value) / 2);
  const maxY = Math.max(0, (naturalHeight.value * scale - stageHeight.value) / 2);
  return {
    x: Math.max(-maxX, Math.min(maxX, nextX)),
    y: Math.max(-maxY, Math.min(maxY, nextY))
  };
}

function measureStage() {
  const stage = stageRef.value;
  if (!stage) return;
  const style = window.getComputedStyle(stage);
  const padX = (parseFloat(style.paddingLeft) || 0) + (parseFloat(style.paddingRight) || 0);
  const padY = (parseFloat(style.paddingTop) || 0) + (parseFloat(style.paddingBottom) || 0);
  stageWidth.value = Math.max(1, stage.clientWidth - padX);
  stageHeight.value = Math.max(1, stage.clientHeight - padY);
  if (mode.value === 'fit') {
    panX.value = 0;
    panY.value = 0;
  } else {
    const clampedScale = Math.max(fitScale.value, Math.min(MAX_SCALE, customScale.value));
    if (clampedScale <= fitScale.value + SCALE_EPSILON) {
      mode.value = 'fit';
      customScale.value = fitScale.value;
      panX.value = 0;
      panY.value = 0;
    } else {
      customScale.value = clampedScale;
      const clamped = clampPan(panX.value, panY.value, clampedScale);
      panX.value = clamped.x;
      panY.value = clamped.y;
    }
  }
}

function resetToFit() {
  mode.value = 'fit';
  customScale.value = fitScale.value;
  panX.value = 0;
  panY.value = 0;
}

function zoomTo(targetScale: number, clientX?: number, clientY?: number) {
  const minS = fitScale.value;
  const nextScale = Math.max(minS, Math.min(MAX_SCALE, targetScale));
  if (nextScale <= minS + SCALE_EPSILON) {
    resetToFit();
    return;
  }

  const oldScale = currentScale.value;
  let nextPanX = panX.value;
  let nextPanY = panY.value;

  if (
    stageRef.value &&
    typeof clientX === 'number' &&
    typeof clientY === 'number' &&
    oldScale > 0
  ) {
    const rect = stageRef.value.getBoundingClientRect();
    const cx = rect.left + rect.width / 2;
    const cy = rect.top + rect.height / 2;
    const ratio = nextScale / oldScale;
    nextPanX = clientX - cx - (clientX - cx - panX.value) * ratio;
    nextPanY = clientY - cy - (clientY - cy - panY.value) * ratio;
  } else if (oldScale > 0) {
    const ratio = nextScale / oldScale;
    nextPanX = panX.value * ratio;
    nextPanY = panY.value * ratio;
  }

  const clamped = clampPan(nextPanX, nextPanY, nextScale);
  mode.value = 'custom';
  customScale.value = nextScale;
  panX.value = clamped.x;
  panY.value = clamped.y;
}

function zoomByStep(factor: number) {
  zoomTo(currentScale.value * factor);
}

function setOneToOne() {
  if (fitScale.value >= 1 - SCALE_EPSILON) {
    resetToFit();
    return;
  }
  zoomTo(1);
}

function onImageLoad() {
  const img = imgRef.value;
  if (!img) return;
  naturalWidth.value = img.naturalWidth || 0;
  naturalHeight.value = img.naturalHeight || 0;
  measureStage();
  resetToFit();
}

function restoreFocus() {
  const prev = previousFocus;
  previousFocus = null;
  if (prev && prev.isConnected && typeof prev.focus === 'function') {
    prev.focus({ preventScroll: true });
  }
}

function close() {
  if (!props.open) return;
  emit('close');
}

function onImgDblClick(e: MouseEvent) {
  if (mode.value === 'fit') {
    const target = fitScale.value >= 1 - SCALE_EPSILON ? 2 : 1;
    zoomTo(target, e.clientX, e.clientY);
  } else {
    resetToFit();
  }
}

function onWheel(e: WheelEvent) {
  if (!props.open || naturalWidth.value <= 0) return;
  const factor = Math.min(1.35, Math.max(0.74, Math.exp(-e.deltaY * 0.0015)));
  zoomTo(currentScale.value * factor, e.clientX, e.clientY);
}

function onDialogKeyDown(e: KeyboardEvent) {
  if (e.key === 'Escape') {
    e.preventDefault();
    e.stopPropagation();
    close();
    return;
  }
  if (e.key === '+' || e.key === '=') {
    e.preventDefault();
    e.stopPropagation();
    zoomByStep(1.25);
    return;
  }
  if (e.key === '-' || e.key === '_') {
    e.preventDefault();
    e.stopPropagation();
    zoomByStep(1 / 1.25);
    return;
  }
  if (e.key === '0') {
    e.preventDefault();
    e.stopPropagation();
    resetToFit();
  }
}

function onStageClick(e: MouseEvent) {
  if (panMoved) {
    panMoved = false;
    return;
  }
  if (e.target === stageRef.value) {
    close();
  }
}

function onImgPointerDown(e: PointerEvent) {
  if (!canPan.value || e.button !== 0) return;
  panPointerId = e.pointerId;
  panStartX = e.clientX;
  panStartY = e.clientY;
  panOriginX = panX.value;
  panOriginY = panY.value;
  panMoved = false;
  isPanning.value = true;
  (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
}

function onImgPointerMove(e: PointerEvent) {
  if (panPointerId !== e.pointerId) return;
  const dx = e.clientX - panStartX;
  const dy = e.clientY - panStartY;
  if (!panMoved && (Math.abs(dx) > 3 || Math.abs(dy) > 3)) {
    panMoved = true;
  }
  if (panMoved) {
    const clamped = clampPan(panOriginX + dx, panOriginY + dy, currentScale.value);
    panX.value = clamped.x;
    panY.value = clamped.y;
  }
}

function onImgPointerUp(e: PointerEvent) {
  if (panPointerId !== e.pointerId) return;
  panPointerId = null;
  isPanning.value = false;
  const el = e.currentTarget as HTMLElement;
  if (el.hasPointerCapture(e.pointerId)) {
    el.releasePointerCapture(e.pointerId);
  }
}

function attachResizeObserver() {
  detachResizeObserver();
  if (typeof ResizeObserver !== 'undefined' && stageRef.value) {
    resizeObserver = new ResizeObserver(() => {
      measureStage();
    });
    resizeObserver.observe(stageRef.value);
  }
}

function detachResizeObserver() {
  if (resizeObserver) {
    resizeObserver.disconnect();
    resizeObserver = null;
  }
}

watch(
  () => props.src,
  () => {
    naturalWidth.value = 0;
    naturalHeight.value = 0;
    resetToFit();
  }
);

watch(
  () => props.open,
  async (isOpen) => {
    if (isOpen) {
      previousFocus = document.activeElement as HTMLElement | null;
      isPanning.value = false;
      panPointerId = null;
      panMoved = false;
      resetToFit();
      await nextTick();
      const dlg = dialogRef.value;
      if (dlg && !dlg.open) {
        dlg.showModal();
        dlg.focus({ preventScroll: true });
      }
      measureStage();
      attachResizeObserver();
      if (imgRef.value && imgRef.value.complete && imgRef.value.naturalWidth > 0) {
        onImageLoad();
      }
    } else {
      detachResizeObserver();
      const dlg = dialogRef.value;
      if (dlg?.open) {
        dlg.close();
      }
      restoreFocus();
    }
  },
  { immediate: true }
);

onBeforeUnmount(() => {
  detachResizeObserver();
  const dlg = dialogRef.value;
  if (dlg?.open) {
    dlg.close();
  }
  previousFocus = null;
});
</script>

<template>
  <dialog
    ref="dialogRef"
    class="note-img-lightbox"
    data-note-image-lightbox="true"
    aria-label="查看原图"
    tabindex="-1"
    @cancel.prevent="close"
    @keydown="onDialogKeyDown"
  >
    <div v-if="open && safeSrc" class="lightbox-shell" @wheel.prevent.stop="onWheel">
      <div class="lightbox-toolbar">
        <div class="lightbox-controls">
          <button
            type="button"
            class="lightbox-btn lightbox-icon-btn"
            title="缩小 (-)"
            aria-label="缩小"
            :disabled="!canZoomOut"
            @click.stop="zoomByStep(1 / 1.25)"
          >
            −
          </button>
          <span class="lightbox-zoom-readout" aria-live="polite">{{ zoomPercent }}%</span>
          <button
            type="button"
            class="lightbox-btn lightbox-icon-btn"
            title="放大 (+)"
            aria-label="放大"
            :disabled="!canZoomIn"
            @click.stop="zoomByStep(1.25)"
          >
            +
          </button>
          <button
            type="button"
            class="lightbox-btn"
            :class="{ 'is-active': mode === 'fit' }"
            title="适应窗口 (0)"
            @click.stop="resetToFit"
          >
            适应
          </button>
          <button
            type="button"
            class="lightbox-btn"
            :class="{ 'is-active': isAtOneToOne && mode === 'custom' }"
            title="100% 原始大小"
            @click.stop="setOneToOne"
          >
            1:1
          </button>
          <button
            type="button"
            class="lightbox-btn lightbox-close"
            title="关闭 (Esc)"
            aria-label="关闭"
            @click.stop="close"
          >
            <UiIcon name="close" :size="14" />
          </button>
        </div>
      </div>

      <div ref="stageRef" class="lightbox-stage" @click="onStageClick">
        <img
          ref="imgRef"
          :src="safeSrc"
          :alt="alt || '截图'"
          class="lightbox-img"
          :class="{ 'can-pan': canPan, 'is-panning': isPanning }"
          :style="imgStyle"
          draggable="false"
          @load="onImageLoad"
          @dblclick.stop="onImgDblClick"
          @pointerdown="onImgPointerDown"
          @pointermove="onImgPointerMove"
          @pointerup="onImgPointerUp"
          @pointercancel="onImgPointerUp"
        />
      </div>
    </div>
  </dialog>
</template>

<style scoped>
.note-img-lightbox {
  width: 100vw;
  height: 100vh;
  max-width: 100vw;
  max-height: 100vh;
  margin: 0;
  padding: 0;
  border: none;
  background: transparent;
  overflow: hidden;
  outline: none;
}

.note-img-lightbox::backdrop {
  background: rgba(0, 0, 0, 0.72);
}

.lightbox-shell {
  position: relative;
  width: 100%;
  height: 100%;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.lightbox-toolbar {
  flex: none;
  display: flex;
  justify-content: flex-end;
  align-items: center;
  padding: 8px 10px 4px;
  box-sizing: border-box;
  z-index: 2;
}

.lightbox-controls {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  max-width: 100%;
  flex-wrap: nowrap;
}

.lightbox-zoom-readout {
  min-width: 42px;
  height: 26px;
  padding: 0 6px;
  border-radius: var(--radius-md);
  border: 1px solid var(--border);
  background: var(--bg-elevated);
  color: var(--text-primary);
  font-size: 11.5px;
  font-variant-numeric: tabular-nums;
  line-height: 1;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  box-sizing: border-box;
  user-select: none;
  opacity: 0.92;
}

.lightbox-btn {
  height: 26px;
  padding: 0 8px;
  border-radius: var(--radius-md);
  border: 1px solid var(--border);
  background: var(--bg-elevated);
  color: var(--text-primary);
  font-size: 11.5px;
  line-height: 1;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  cursor: pointer;
  box-shadow: var(--shadow-sm, 0 2px 8px rgba(0, 0, 0, 0.2));
  opacity: 0.92;
  white-space: nowrap;
  transition: background-color 0.12s ease, border-color 0.12s ease, opacity 0.12s ease;
}

.lightbox-btn:hover:not(:disabled) {
  background: var(--bg-hover);
  opacity: 1;
}

.lightbox-btn:disabled {
  opacity: 0.45;
  cursor: default;
}

.lightbox-btn.is-active {
  border-color: var(--accent);
  color: var(--accent);
  opacity: 1;
}

.lightbox-icon-btn,
.lightbox-close {
  width: 26px;
  padding: 0;
}

.lightbox-stage {
  flex: 1;
  min-height: 0;
  width: 100%;
  display: flex;
  align-items: center;
  justify-content: center;
  overflow: hidden;
  padding: 9px 12px;
  box-sizing: border-box;
}

.lightbox-img {
  flex: none;
  display: block;
  max-width: none;
  max-height: none;
  border-radius: var(--radius-sm);
  user-select: none;
  cursor: zoom-in;
  transform-origin: center center;
  will-change: transform;
  touch-action: none;
}

.lightbox-img.can-pan {
  cursor: grab;
}

.lightbox-img.can-pan.is-panning {
  cursor: grabbing;
}

@media (max-width: 420px), (max-height: 300px) {
  .lightbox-toolbar {
    padding: 5px 6px 2px;
  }

  .lightbox-controls {
    gap: 3px;
  }

  .lightbox-zoom-readout {
    min-width: 36px;
    height: 22px;
    padding: 0 4px;
    font-size: 10.5px;
  }

  .lightbox-btn {
    height: 22px;
    padding: 0 6px;
    font-size: 10.5px;
  }

  .lightbox-icon-btn,
  .lightbox-close {
    width: 22px;
  }

  .lightbox-stage {
    padding: 5px 6px;
  }
}
</style>
