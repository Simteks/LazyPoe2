<script setup lang="ts">
// The Runeshape window's prices, in the overlay's own panel past the edge of the game's window: one pane level
// with each reward. A reward that wasn't read leaves its place empty. Every size comes from the space between
// two rewards, so it fits a game of any height; every colour is the theme's.
import { computed, nextTick, onMounted, ref, watch } from "vue";

/** In physical pixels, from the game's top-left corner, as the labels. */
export interface Column {
  x: number;
  row: number;
  title: string;
  tag: string;
  note: string;
}
const props = defineProps<{
  column: Column;
  labels: { y: number; height: number; text: string; muted?: boolean; best?: boolean; icon?: string }[];
  /** How solid its background is, from 0 to 1. */
  glass: number;
  best: string;
}>();
/** A pane's height, the space between two panes left out, and the header's: in rows. */
const [PANE, HEADER] = [0.86, 1];

const panel = ref<HTMLElement | null>(null);
const width = ref(0);
const size = computed(() => {
  const dpr = window.devicePixelRatio || 1;
  const row = props.column.row / dpr;
  const middles = props.labels.map((l) => (l.y + l.height / 2) / dpr);
  const top = Math.max(0, Math.min(...middles) - (HEADER + 0.62) * row);
  return { x: props.column.x / dpr, row, middles, top, height: Math.max(...middles) + 0.62 * row - top };
});
const place = computed(() => {
  const { x, row, top, height } = size.value;
  return {
    // Whole on screen when the game's window is close to its side.
    left: `${width.value ? Math.max(0, Math.min(x, window.innerWidth - width.value)) : x}px`,
    top: `${top}px`, height: `${height}px`, minWidth: `${row * 3.6}px`, fontSize: `${row * 0.3}px`, "--row": `${row}px`, "--best": props.best,
  };
});
const measure = async () => { await nextTick(); width.value = panel.value?.offsetWidth ?? 0; };
onMounted(measure);
watch(() => [props.column, props.labels], measure);
</script>

<template>
  <section ref="panel" class="panel prices" :class="{ 'see-through': glass < 1 }" :style="place">
    <header class="item-head" :style="{ height: `${size.row * HEADER}px` }">
      <h2>{{ column.title }} <span class="badge">{{ column.tag }}</span></h2>
      <p>{{ column.note }}</p>
    </header>
    <div
      v-for="(l, i) in labels"
      :key="i"
      class="pane"
      :class="{ muted: l.muted, best: l.best }"
      :style="{ top: `${size.middles[i]! - size.top - (size.row * PANE) / 2}px`, height: `${size.row * PANE}px` }"
    >
      <span v-if="l.best" class="star" aria-hidden="true">★</span><span>{{ l.text }}</span><span class="unit"><img v-if="l.icon" :src="l.icon" alt="" /></span>
    </div>
  </section>
</template>

<style scoped>
.panel { position: absolute; box-sizing: border-box; padding: 0.4em; background: var(--lead); border: 1px solid var(--edge); border-radius: 16px; line-height: 1.25; color: var(--text); --actions-room: 6em; }
/* As the overlay: letters keep a dark edge over a bright scene. */
.panel.see-through { text-shadow: 0 0 2px var(--edge-ink), 0 0 3px var(--edge-ink), 0 1px 2px var(--edge-ink); }
.panel .badge { text-shadow: none; }
.panel .item-head { position: relative; isolation: isolate; box-sizing: border-box; display: flex; flex-direction: column; justify-content: center; padding: 0 0.7em; border-radius: 12px 12px 5px 5px; white-space: nowrap; }
h2 { display: flex; justify-content: space-between; align-items: center; gap: 0.6em; margin: 0; font-size: 1.05em; }
p { margin: 0; color: var(--text2); font-size: 0.8em; }
.panel .pane { position: absolute; left: 0.4em; right: 0.4em; box-sizing: border-box; display: flex; align-items: center; justify-content: flex-end; padding: 0 0.6em; font-size: 1.05em; font-weight: 600; white-space: nowrap; }
.pane.muted { color: var(--muted); font-weight: 400; font-size: 0.9em; }
.panel .pane.best { color: var(--best); font-weight: 800; box-shadow: inset 0 0 0 2px var(--best); }
.star { margin-right: auto; }
.unit { display: flex; justify-content: center; width: 1.5em; margin-left: 0.35em; }
.unit img { height: 1.2em; }
</style>
