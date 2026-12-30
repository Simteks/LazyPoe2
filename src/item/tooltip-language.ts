/**
 * The game's own words on its advanced tooltip in French and Spanish, for tooltip-marks.ts: each English text of the
 * data as the game writes it there, the bases' names and the affixes' ones. From scripts/build-tooltip-data.mjs.
 * Marks and rules stay in English, whatever the game's language: here only what is read on screen changes.
 */
import tooltip from "../data/local/tooltip.json";
import type { ModData } from "./possible-mods";

/** The languages whose tooltip can be read: Windows reads their letters with the same recognition as English. */
export const TOOLTIP_LANGUAGES = ["en", "fr", "es"] as const;
export type TooltipLanguage = (typeof TOOLTIP_LANGUAGES)[number];
type Local = Exclude<TooltipLanguage, "en">;

interface LocalTooltip {
  /** [English text, this language's, where each English value is in it when the order differs], "#" for each number. */
  texts: [string, string, number[]?][];
  /** English base → names mod-data.json lacks, or that another base has too. */
  names: Record<string, string[]>;
  prefixes: string[];
  suffixes: string[];
}
const LOCAL = tooltip as unknown as Record<Local, LocalTooltip>;

export const NUMBER = String.raw`[+-]?\d+(?:\.\d+)?`;
/** The ranges and numbers of a text of the data. */
export const DATA = new RegExp(String.raw`\((${NUMBER})-(${NUMBER})\)|(${NUMBER})`, "g");

/** Letters only, as capitals: Windows' OCR reads the small capitals as capitals, with stray spaces. Accents come and go
 *  with it: left out, in the languages that have some. */
export function lettersOf(text: string, language: TooltipLanguage): string {
  const plain = language === "en" ? text : text.normalize("NFD").replace(/\p{M}/gu, "").replace(/œ/gi, "OE").replace(/æ/gi, "AE");
  return plain.toUpperCase().replace(/[^A-Z]/g, "");
}

/** "Waystone (Tier 15)": the word before its number. */
export const TIER_WORD: Record<TooltipLanguage, RegExp> = {
  en: /TIER\W{0,3}(\d{1,2})(?!\d)/i,
  fr: /PALIER\W{0,3}(\d{1,2})(?!\d)/i,
  es: /GRADO\W{0,3}(\d{1,2})(?!\d)/i,
};
/** Added by the game after a waystone's modifier without numbers: "… — Unscalable Value". */
export const UNSCALABLE: Record<TooltipLanguage, string> = { en: "UNSCALABLEVALUE", fr: "VALEURFIXE", es: "VALORFIJO" };

export interface LocalText {
  /** As the game writes it, with the numbers of the English text. */
  text: string;
  /** Where each number of the English text is in it; undefined: at the same place. */
  order?: number[];
}
const byEnglish = new Map<Local, Map<string, [string, number[]?][]>>();
/** What the game writes for an English text of the data; empty when it isn't known. */
export function localTexts(english: string, language: TooltipLanguage): LocalText[] {
  if (language === "en") return [{ text: english }];
  let texts = byEnglish.get(language);
  if (!texts) {
    byEnglish.set(language, (texts = new Map()));
    for (const [key, local, order] of LOCAL[language].texts) texts.set(key, [...(texts.get(key) ?? []), [local, order]]);
  }
  const numbers = english.match(DATA) ?? [];
  return (texts.get(english.replace(DATA, "#")) ?? []).map(([local, order]) => {
    let at = 0;
    return { text: local.replace(/#/g, () => numbers[order ? order.indexOf(at++) : at++] ?? "#"), order };
  });
}

/** [Name on screen, English name] of every base. */
export function baseNames(data: ModData, language: TooltipLanguage): [string, string][] {
  const english = Object.keys(data.bases);
  if (language === "en") return english.map((name) => [name, name]);
  const own = Object.entries(data[language]?.bases ?? {}).filter(([, name]) => data.bases[name]);
  const more = Object.entries(LOCAL[language].names).filter(([name]) => data.bases[name]).flatMap(([name, all]) => all.map((local): [string, string] => [local, name]));
  return [...own, ...more];
}

/** The affixes' names in this language, every gender and number. */
export const affixNames = (language: Local, kind: "prefix" | "suffix"): string[] => LOCAL[language][kind === "prefix" ? "prefixes" : "suffixes"];
