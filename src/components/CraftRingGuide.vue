<script setup lang="ts">
// Advanced Crafting, the ring guide (experimental): the modifiers wanted on a ring, then the orb with
// the lowest average cost left, its chance and what follows. It only advises: nothing acts in the game.
import { computed, onBeforeUnmount, ref, shallowRef, watch } from "vue";
import { openUrl } from "@tauri-apps/plugin-opener";
import AppIcon from "./AppIcon.vue";
import CraftAdvice from "./CraftAdvice.vue";
import { modData } from "../mod-data";
import { gameName, itemModText, t } from "../i18n";
import { prices, valueLabel } from "../prices";
import { anyModText, firstChoice, goalRules, tierProblem, type Said, type SlotProblem, type WantedMod } from "../item/craft-method-goal";
import { formatChance } from "../item/chances";
import type { ParsedItem } from "../item/parser";
import { weightsDated, findBaseName, type AffixKind, type ModFamily } from "../item/possible-mods";
import { solveCase, solvedCase } from "../item/ring-guide-client";
import type { RingMove, RingSolution } from "../item/ring-guide-solver";
import { keepRingGoal, RING_GOAL_MAX, ringAdvice, ringBlocked, ringCase, ringGoalOf, ringGoalProblems, ringSlotProblem, type RingGoal } from "../item/ring-guide";

const props = defineProps<{
  /** The ring as the steps leave it. */
  item: ParsedItem;
  /** The ring shown, before any step: the goal is kept with it. */
  source: ParsedItem;
  units?: string[];
  /** What several materials cost together, "" when a price is missing. */
  costOf: (materials: { name: string; count: number }[]) => string;
}>();
const emit = defineEmits<{ open: [action: { method: string; omens: string[] }]; layout: [] }>();
const CREDIT = "https://github.com/purplecofe/poe-crafting-blueprint";

const kept = ringGoalOf(props.source, modData);
const shown = ref(!!kept);
const goal = ref<RingGoal | null>(kept?.goal.wanted ?? null);
const carried = ref(!!kept?.carried);
const draft = ref<RingGoal>([...(kept?.goal.wanted ?? [])]);
/** Price of another ring, in Exalted Orbs: only the player knows it. */
const spare = ref<number | "">(kept?.goal.spare ?? "");
const editing = ref(!kept);
const sparePrice = computed(() => (typeof spare.value === "number" && spare.value > 0 && Number.isFinite(spare.value) ? spare.value : undefined));
const keep = () => keepRingGoal(props.source, goal.value ? { wanted: goal.value, spare: sparePrice.value } : undefined, modData);
if (kept) keep();
watch(() => props.source, (source) => {
  const next = ringGoalOf(source, modData);
  shown.value = !!next;
  goal.value = next?.goal.wanted ?? null;
  carried.value = !!next?.carried;
  draft.value = [...(next?.goal.wanted ?? [])];
  spare.value = next?.goal.spare ?? "";
  editing.value = !next;
  if (next) keep();
});

const tell = (s: Said) => t(s.text, s.vars);
const because = (why?: SlotProblem) => (why ? ` — ${tell(why)}` : "");
const blocked = computed(() => ringBlocked(props.item, modData));
const rules = computed(() => (shown.value ? goalRules(props.item, modData) : undefined));
const choosing = computed(() => editing.value || !goal.value || (!blocked.value && ringGoalProblems(goal.value, props.item, modData).some((p) => !p.fixed)));

// --- The goal ------------------------------------------------------------------------------------
const keyOf = (w?: Pick<WantedMod, "kind" | "type">) => (w ? `${w.kind}:${w.type}` : "");
const familyOf = (w?: Pick<WantedMod, "kind" | "type">): ModFamily | undefined => w && [...(rules.value?.choices.usual.prefixes ?? []), ...(rules.value?.choices.usual.suffixes ?? [])].find((f) => f.kind === w.kind && f.type === w.type);
const textOf = (family: ModFamily, tier = 1) => itemModText((family.allTiers.find((x) => x.tier === tier) ?? family.allTiers[0]!).text, props.item.language).split("\n").join(" / ");
const strayText = (w: WantedMod) => itemModText(anyModText(w, modData), props.item.language).split("\n").join(" / ");
/** One more line than chosen, up to six. */
const rows = computed(() => Array.from({ length: Math.min(RING_GOAL_MAX, draft.value.length + 1) }, (_, rank) => rank));
const lists = computed(() => {
  if (!shown.value || !choosing.value || !rules.value) return [];
  const { usual } = rules.value.choices;
  return rows.value.map((rank) => ([["Prefixes", usual.prefixes], ["Suffixes", usual.suffixes]] as const).map(([title, families]) => {
    const list = families.map((f) => {
      const first = firstChoice(f, rules.value!);
      return { key: keyOf(first), text: textOf(f, first.tier), why: ringSlotProblem(draft.value, rank, first, rules.value!) };
    }).sort((a, b) => a.text.localeCompare(b.text));
    return { title, rows: list, full: list.find((r) => r.why?.side)?.why };
  }));
});
const valueOf = (event: Event) => (event.target as HTMLSelectElement).value;
function choose(rank: number, key: string) {
  const [kind, type] = key.split(":") as [AffixKind, string];
  const family = key ? familyOf({ kind, type }) : undefined;
  draft.value = family ? Object.assign([...draft.value], { [rank]: firstChoice(family, rules.value!) }) : draft.value.filter((_, i) => i !== rank);
}
const accept = (rank: number, tier: number) => { draft.value = draft.value.map((w, i) => (i === rank ? { ...w, tier } : w)); };
const tiersOf = (rank: number) => {
  const wanted = draft.value[rank], family = familyOf(wanted);
  return family?.allTiers.map((x) => ({ ...x, why: tierProblem({ ...wanted!, tier: x.tier }, family, rules.value!) })) ?? [];
};
const problems = computed(() => (shown.value && choosing.value && !blocked.value ? ringGoalProblems(draft.value, props.item, modData) : []));
const problemOf = (rank: number) => problems.value.find((p) => p.rank === rank);
const refused = computed(() => problems.value.some((p) => !p.fixed));
function start() {
  if (refused.value) return;
  goal.value = [...draft.value];
  carried.value = false;
  editing.value = false;
  keep();
}
function keepCurrent() {
  draft.value = [...goal.value!];
  editing.value = false;
}
function change() {
  draft.value = [...goal.value!];
  editing.value = true;
}
function forget() {
  goal.value = null;
  draft.value = [];
  carried.value = false;
  editing.value = true;
  keep();
}

// --- The calculation: in the background, and only looked up for another copy of the same craft ----
const exalted = computed(() => prices.snapshot?.units.exalted);
const asked = computed(() => {
  if (!shown.value || choosing.value || !goal.value || blocked.value) return undefined;
  return ringCase(props.item, goal.value, modData, props.units?.length && exalted.value ? prices.snapshot?.values : undefined, sparePrice.value && exalted.value ? sparePrice.value * exalted.value : undefined);
});
const known = computed(() => (asked.value && "problem" in asked.value ? asked.value : undefined));
const refusal = computed(() => (blocked.value ? [blocked.value] : asked.value && "why" in asked.value ? asked.value.why : []));
/** null: the calculation failed. */
const solution = shallowRef<RingSolution | null>();
let stop = () => {};
watch(known, (ring) => {
  stop();
  stop = () => {};
  solution.value = ring && solvedCase(ring);
  if (ring && !solution.value) stop = solveCase(ring, (found) => { solution.value = found ?? null; });
}, { immediate: true });
onBeforeUnmount(() => stop());

const advice = computed(() => (known.value && solution.value?.exact ? ringAdvice(known.value, solution.value.table, props.item, goal.value!, modData) : undefined));
const title = computed(() => {
  const state = advice.value?.state;
  return state === "done" ? t("Goal reached") : state === "restart" ? t("Take another ring") : state === "stuck" ? t("No way from this ring") : t("Next orb");
});
const cost = computed(() => (advice.value?.cost === undefined ? "" : valueLabel(advice.value.cost, props.units ?? [])));
const dated = computed(() => weightsDated(findBaseName(props.item, modData) ?? "", modData));
const nameOf = (m: RingMove) => (m.kind === "restart" ? t("another ring") : [m.method, ...m.omens].map(gameName).join(" + "));
const wanted = computed(() => (goal.value ?? []).map((w, rank) => {
  const family = familyOf(w), index = known.value?.read.got[rank];
  return { text: family ? textOf(family, w.tier) : strayText(w), tier: w.tier, got: index !== undefined, fractured: index !== undefined && !!props.item.mods[index]?.qualifier?.includes("Fractured") };
}));
const slotName = (rank: number) => wanted.value[rank]?.text ?? "";

watch([shown, choosing, draft, advice, refusal, solution], () => emit("layout"), { flush: "post" });
</script>

<template>
  <div class="guide">
    <button type="button" class="toggle" :aria-expanded="shown" @click="shown = !shown">
      <AppIcon :name="shown ? 'chevron-down' : 'chevron-right'" /> <strong>{{ t("Ring guide") }}</strong> <span class="badge">{{ t("Experimental") }}</span>
      <span class="hint">{{ t("Choose the modifiers you want: LazyPoe2 works out the next orb, its chance and the average cost left.") }}</span>
    </button>
    <div v-if="shown" class="pane body">
      <p v-if="blocked && choosing" class="warn note-warn">{{ tell(blocked) }}</p>
      <template v-else-if="choosing">
        <p class="hint">{{ t("Pick one to six modifiers and the worst tier you accept for each: the more you accept, the less it costs. The goal is a Rare ring that has them all, whatever its other modifiers.") }}</p>
        <div v-for="rank in rows" :key="rank" class="slot">
          <span class="name">{{ t("Modifier {n}", { n: rank + 1 }) }}</span>
          <select class="family" :class="{ wrong: problemOf(rank) }" :aria-label="t('Modifier {n}', { n: rank + 1 })" :value="keyOf(draft[rank])" @change="choose(rank, valueOf($event))">
            <option value="">{{ rank ? t("None") : t("Choose a modifier…") }}</option>
            <option v-if="draft[rank] && !familyOf(draft[rank])" :value="keyOf(draft[rank])">{{ strayText(draft[rank]!) }}</option>
            <optgroup v-for="g in lists[rank]" :key="g.title" :label="g.full ? tell(g.full) : t(g.title)">
              <option v-for="r in g.rows" :key="r.key" :value="r.key" :disabled="!!r.why && r.key !== keyOf(draft[rank])">{{ r.text }}{{ r.why?.side || r.key === keyOf(draft[rank]) ? "" : because(r.why) }}</option>
            </optgroup>
          </select>
          <select v-if="familyOf(draft[rank])" class="worst" :aria-label="t('Worst tier accepted: {slot}', { slot: t('Modifier {n}', { n: rank + 1 }) })" :value="String(draft[rank]!.tier)" @change="accept(rank, Number(valueOf($event)))">
            <option v-for="x in tiersOf(rank)" :key="x.tier" :value="String(x.tier)" :disabled="!!x.why && x.tier !== draft[rank]!.tier">{{ x.tier === 1 ? t("T1 only (level {level})", { level: x.level }) : t("T{tier} or better (level {level})", { tier: x.tier, level: x.level }) }}{{ x.why?.fixed ? because(x.why) : "" }}</option>
          </select>
          <p v-if="problemOf(rank)" class="warn why">{{ tell(problemOf(rank)!) }}</p>
        </div>
        <label class="spare">
          <span>{{ t("Price of another ring like this one, in Exalted Orbs") }}</span>
          <input v-model.number="spare" type="number" min="0" step="any" :placeholder="t('optional')" />
        </label>
        <p class="hint">{{ t("The same base, Normal, at the same item level. LazyPoe2 doesn't know this price. Starting again is often far cheaper than saving a ring: without it, the guide only works on this one.") }}</p>
        <template v-for="(p, i) in problems" :key="`p${i}`"><p v-if="p.rank === undefined" class="hint">{{ tell(p) }}</p></template>
        <p class="buttons">
          <button type="button" class="apply" :disabled="refused" @click="start">{{ t("Guide me") }}</button>
          <button v-if="goal && !blocked" type="button" @click="keepCurrent">{{ t("Keep the current goal") }}</button>
        </p>
      </template>

      <template v-else>
        <p v-if="carried" class="hint">{{ t("Goal kept from the last item of the same base and item level. The plan is read again from this copy.") }}</p>
        <ul class="wanted">
          <li v-for="(w, i) in wanted" :key="i" :class="{ got: w.got }">
            <span class="mark" aria-hidden="true">{{ w.got ? "✓" : "–" }}</span>
            <span>{{ w.text }} <span class="hint">{{ w.tier === 1 ? t("T1 only") : t("T{tier} or better", { tier: w.tier }) }}<template v-if="known"> · {{ t(w.fractured ? "Fractured" : w.got ? "On the item" : "Missing") }}</template></span></span>
          </li>
        </ul>
        <p class="hint">{{ sparePrice ? t("Another ring: {price} ex", { price: sparePrice }) : t("Another ring: no price given, the guide only works on this one.") }}</p>
        <p class="buttons">
          <button type="button" @click="change">{{ t("Change the goal") }}</button>
          <button type="button" @click="forget">{{ t("Forget it") }}</button>
        </p>

        <p v-for="(w, i) in refusal" :key="`r${i}`" class="warn note-warn">{{ tell(w) }}</p>
        <template v-if="known">
          <p v-if="solution === undefined" class="wait" role="status">{{ t("Working it out…") }}</p>
          <p v-else-if="!advice" class="warn note-warn">{{ t("The calculation didn't give a figure sure enough to be shown. Try fewer modifiers or lower tiers.") }}</p>
          <template v-else>
            <CraftAdvice :plan="{ ...advice, chance: undefined }" :title="title" :others-title="t('Or:')" :slot-name="slotName" priced :cost-of="costOf" @open="emit('open', $event)">
              <p v-if="advice.chance !== undefined && advice.hope">{{ tell(advice.hope) }} <strong class="figure">{{ dated ? "≈ " : "" }}{{ formatChance(advice.chance) }}</strong></p>
              <p v-if="cost">{{ advice.state === "restart" ? t("Average cost left, the other ring included:") : t("Average cost left, this orb included:") }} <strong class="figure">≈ {{ cost }}</strong> <span class="hint">{{ t("an estimate, not a promise") }}</span></p>
              <p v-if="advice.then.length"><strong>{{ t("If not:") }}</strong>
                <template v-for="(n, i) in advice.then.slice(0, 3)" :key="i">{{ i ? ", " : " " }}{{ n.same ? t("the same again") : nameOf(n.move) }} ({{ formatChance(n.share) }})</template><template v-if="advice.then.length > 3">…</template>
              </p>
            </CraftAdvice>
            <template v-if="advice.state !== 'done'">
              <p class="hint">{{ t("Do it in the game, then copy the ring again: the advice follows what you got. The cost is an average over many crafts at today's prices: yours can cost far less, or far more.") }}</p>
              <p v-if="known.incomplete" class="hint">{{ t("Increased Cast Speed can also appear, but its weight isn't known: the real chances are a bit lower than shown, and the cost a bit higher.") }}</p>
              <p v-if="known.unpriced.length" class="hint">{{ t("Left out, no price known: {names}.", { names: known.unpriced.map(gameName).join(", ") }) }}</p>
              <p class="hint">{{ t("Never advised, their rules or chances aren't known for sure: Omen of Whittling, bones, Orb of Alchemy, Perfect and Corrupted Essences, Alloys, catalysts, Reforging.") }}</p>
            </template>
          </template>
        </template>
      </template>
      <p class="hint credit">
        {{ t("Inspired by PoE Crafting Blueprint, by purplecofe (GPL-3.0). Rules, weights and prices are LazyPoe2's.") }}
        <button type="button" class="small" @click="openUrl(CREDIT)">{{ t("GitHub page") }}</button>
      </p>
    </div>
  </div>
</template>

<style scoped>
p { margin: 0.3em 0; font-size: calc(var(--u) * 0.93); line-height: 1.32; }
ul { list-style: none; margin: 0.3em 0; padding: 0; }
.hint { color: var(--muted); font-size: calc(var(--u) * 0.88); font-weight: 400; }
.warn { color: var(--warn); }
.toggle { display: flex; flex-wrap: wrap; align-items: center; gap: 0 0.5em; width: 100%; padding: 0.4em 0.95em; background: var(--pane); border-radius: 5px; }
.toggle .hint { color: var(--text2); }
.body { margin-top: 0.15em; }
.slot { display: flex; flex-wrap: wrap; align-items: center; gap: 0.2em 0.6em; margin-top: 0.3em; }
.slot .name { flex: 0 0 7em; font-size: calc(var(--u) * 0.93); font-weight: 700; }
.slot .family { flex: 1 1 14em; min-width: 0; }
.slot .worst { flex: 0 1 auto; }
.slot .wrong { border-color: var(--warn); }
.slot .why { flex: 1 0 100%; margin: 0; }
.spare { display: flex; flex-wrap: wrap; align-items: center; gap: 0.2em 0.6em; margin-top: 0.7em; font-size: calc(var(--u) * 0.93); font-weight: 700; }
.spare input { width: 6em; }
.buttons { display: flex; flex-wrap: wrap; gap: 0.35em; }
.wanted li { display: flex; gap: 0.5em; padding: 0.1em 0; font-size: calc(var(--u) * 0.93); line-height: 1.3; overflow-wrap: anywhere; }
.wanted .got { color: var(--good); }
.mark { flex: none; width: 1em; text-align: center; font-weight: 800; }
.wait { padding: 0.55em 0.9em; border-radius: 9px; background: var(--info-pane); }
.figure { color: var(--text); font-size: calc(var(--u) * 1.06); }
.now .hint { color: var(--text2); }
.credit { border-top: 1px solid var(--line2); margin-top: 0.5em; padding-top: 0.3em; }
</style>
