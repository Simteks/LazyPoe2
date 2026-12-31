<script setup lang="ts">
// The Runeshape window's prices, in the overlay's own panel past the edge of the game's window: one pane level
// with each reward. A reward that wasn't read leaves its place empty. Every size comes from the space between
// two rewards, so it fits a game of any height; every colour is the theme's, or follows the background chosen.
// Its place and width never change once it shows: an answer longer than the button it replaces stays in its pane.
import { computed, nextTick, onMounted, ref, watch, type ComponentPublicInstance } from "vue";

/** In physical pixels, from the game's top-left corner, as the labels. */
export interface Column {
  x: number;
  /** Where it must end when there is no room past the window: before the rewards' texts. */
  left: number;
  row: number;
  title: string;
  tag: string;
  note: string;
}
export interface Row {
  id: string;
  label: { y: number; height: number; text: string; muted?: boolean; best?: boolean; icon?: string };
  /** A gem without a quote: its button, then what it answers. */
  gem?: { text: string; more?: string; press?: boolean; busy?: boolean; asked?: boolean };
}
const props = defineProps<{
  column: Column;
  rows: Row[];
  /** The button under the mouse. */
  hovered: string | null;
  /** Keeps the elements of the buttons. */
  keep: (id: string) => (el: Element | ComponentPublicInstance | null) => void;
  /** How solid its background is, from 0 to 1. */
  glass: number;
  /** Its colours (column-colors.ts), or the best price's alone. */
  colors: Record<string, string>;
}>();
const emit = defineEmits<{ placed: [] }>();
/** A pane's height, the space between two panes left out, and the header's: in rows. */
const [PANE, HEADER] = [0.86, 1];
/** The width kept for a gem's answers, in letters. */
const ANSWERS = 14.5;
/** Letters smaller than this part of their size are too small: the column goes to the other side. */
const SMALLEST = 0.6;

const panel = ref<HTMLElement | null>(null);
/** Its width with letters of their usual size; 0 until it is known. */
const width = ref(0);
const gems = computed(() => props.rows.some((r) => r.gem));
const size = computed(() => {
  const dpr = window.devicePixelRatio || 1;
  const row = props.column.row / dpr;
  const middles = props.rows.map(({ label: l }) => (l.y + l.height / 2) / dpr);
  const top = Math.max(0, Math.min(...middles) - (HEADER + 0.62) * row);
  return { x: props.column.x / dpr, left: props.column.left / dpr, row, middles, top, height: Math.max(...middles) + 0.62 * row - top };
});
const place = computed(() => {
  const { x, left, row, top, height } = size.value;
  const room = window.innerWidth - x - 2;
  // Beside the window, smaller if the game ends close to it; else before the rewards: never over them.
  const beside = !width.value || room >= width.value * SMALLEST || room >= left;
  const scale = width.value ? Math.max(0.3, Math.min(1, (beside ? room : left) / width.value)) : 1;
  const letter = row * 0.3 * scale;
  return {
    left: `${beside ? x : Math.max(0, left - width.value * scale)}px`, visibility: width.value ? undefined : "hidden",
    top: `${top}px`, height: `${height}px`, fontSize: `${letter}px`,
    ...(gems.value ? { width: `${letter * ANSWERS}px` } : { minWidth: `${letter * 12}px` }),
    "--best": "var(--accent)", ...props.colors,
  } as Record<string, string>;
});
async function measure() {
  width.value = 0;
  await nextTick();
  width.value = Math.ceil(panel.value?.offsetWidth ?? 0);
  await nextTick();
  emit("placed");
}
onMounted(measure);
// Another read: not an answer to one of its buttons.
watch(() => props.column, measure);
</script>

<template>
  <section ref="panel" class="panel column" :class="{ 'see-through': glass < 1, own: colors.background }" :style="place">
    <header class="item-head" :style="{ height: `${size.row * HEADER}px` }">
      <h2>{{ column.title }} <span class="badge">{{ column.tag }}</span></h2>
      <p>{{ column.note }}</p>
    </header>
    <div
      v-for="({ id, label: l, gem }, i) in rows"
      :key="id"
      :ref="gem && keep(id)"
      class="pane"
      :class="gem ? { gem: true, press: gem.press, hover: gem.press && hovered === id, asked: gem.asked, muted: !gem.press && !gem.asked } : { muted: l.muted, best: l.best }"
      :role="gem?.press ? 'button' : undefined"
      :style="{ top: `${size.middles[i]! - size.top - (size.row * PANE) / 2}px`, height: `${size.row * PANE}px` }"
    >
      <template v-if="gem"><span class="answer"><span>{{ gem.text }}</span><small v-if="gem.more">{{ gem.more }}</small></span></template>
      <template v-else><span v-if="l.best" class="star" aria-hidden="true">★</span><span>{{ l.text }}</span><span class="unit"><img v-if="l.icon" :src="l.icon" alt="" /></span></template>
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
p { margin: 0; color: var(--text2); font-size: 0.85em; }
.panel .pane { position: absolute; left: 0.4em; right: 0.4em; box-sizing: border-box; display: flex; align-items: center; justify-content: flex-end; padding: 0 0.6em; font-size: 1.05em; font-weight: 600; white-space: nowrap; }
.pane.muted { color: var(--muted); font-weight: 400; font-size: 0.9em; }
.panel .pane.best { color: var(--best); font-weight: 800; box-shadow: inset 0 0 0 2px var(--best); }
.star { margin-right: auto; }
.unit { display: flex; justify-content: center; width: 1.5em; margin-left: 0.35em; }
.unit img { height: 1.2em; }
/* A gem's answer, on as many lines as its pane has: what is longer is cut there. */
.panel .pane.gem { overflow: hidden; font-size: 0.94em; line-height: 1.12; }
.answer { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 3; overflow: hidden; text-align: right; white-space: normal; }
.answer small { display: block; font-size: 0.8em; font-weight: 400; color: var(--text2); }
.panel .pane.press { background: var(--btn); box-shadow: inset 0 0 0 1.5px var(--accent); }
.panel .pane.press.hover { background: var(--btn-hover); box-shadow: inset 0 0 0 3px var(--accent); }
/* Asked by sellers: not one of poe.ninja's prices, which the header names. */
.panel .pane.asked { box-shadow: inset 0 0 0 1px var(--muted); font-style: italic; }
.asked small { font-style: normal; }
/* The art of the header stays under its word "Experimental": the age of the prices is read on a calm ground. */
.panel .item-head, .panel.see-through .item-head::before { background: linear-gradient(90deg, var(--head) 0 66%, transparent 140%), var(--head-art) var(--head-art-place) / var(--head-art-size) no-repeat, var(--head); }
:root[data-theme="slate"] .panel .item-head::after, :root[data-theme="stained-slate"] .panel.see-through .item-head::before, :root[data-theme="slate"] .panel.see-through .item-head::before { background: none; box-shadow: none; }
:root[data-theme$="slate"] .panel .item-head { background: none; }
:root[data-theme="stained-slate"] .panel .item-head::after { width: 7.5em; }
/* The background chosen, in every theme: no stone, no art under the texts. */
.panel.own { text-shadow: 0 0 2px var(--edge-ink), 0 0 3px var(--edge-ink); }
.panel.own .item-head { background: var(--pane); text-shadow: inherit; }
.panel.own h2 { text-shadow: inherit; }
.panel.own .item-head::before, .panel.own .item-head::after { content: none !important; }
</style>
