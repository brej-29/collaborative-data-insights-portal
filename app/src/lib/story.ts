// Turns the numbers from ledger-core's insights into sentences people can read.
// Every number in a sentence comes straight from the analysis; nothing is invented here.
import type { Insights, Measure, Move } from "./types";

const compact = new Intl.NumberFormat("en", { notation: "compact", maximumFractionDigits: 1 });

const whole = new Intl.NumberFormat("en", { maximumFractionDigits: 0 });

/** 12.3k, 905, 2.5: no more digits than an owner would say out loud. */
export function amount(value: number, _measure?: Measure): string {
  if (Math.abs(value) >= 100 && Math.abs(value) < 1000) return whole.format(value);
  return compact.format(value).replace("K", "k");
}

export function signedAmount(value: number, measure?: Measure): string {
  const s = amount(Math.abs(value), measure);
  return value < 0 ? `−${s}` : value > 0 ? `+${s}` : "no change";
}

export function percent(fraction: number, signed = false): string {
  const p = Math.abs(fraction * 100);
  const text = `${p >= 10 ? Math.round(p) : Math.round(p * 10) / 10}%`;
  if (!signed) return text;
  return fraction < 0 ? `−${text}` : `+${text}`;
}

/** Fractions as words, which read more easily than percentages. */
export function shareWords(share: number): string {
  if (share >= 0.9) return "Almost all";
  if (share >= 0.73) return "About three quarters";
  if (share >= 0.63) return "About two thirds";
  if (share >= 0.5) return "More than half";
  return `${Math.round(share * 100)}%`;
}

const MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

function parse(iso: string) {
  const [y, m, d] = iso.slice(0, 10).split("-").map(Number);
  return { y, m, d };
}

/** "March", "week of 3 Mar", "3 Mar"; with the year only when the series spans years. */
export function periodName(iso: string, grain: Insights["grain"], withYear = false): string {
  const { y, m, d } = parse(iso);
  const month = MONTHS[m - 1];
  if (grain === "month") return withYear ? `${month} ${y}` : month;
  const short = `${d} ${month.slice(0, 3)}${withYear ? ` ${y}` : ""}`;
  return grain === "week" ? `the week of ${short}` : short;
}

export function axisLabel(iso: string, grain: Insights["grain"]): string {
  const { m, d } = parse(iso);
  const mon = MONTHS[m - 1].slice(0, 3);
  return grain === "month" ? mon : `${d} ${mon}`;
}

const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

export function makeHeadline(...parts: (string | { mark: string })[]) {
  const segments = parts.map((part) =>
    typeof part === "string" ? { text: part, highlight: false } : { text: part.mark, highlight: true },
  );
  return { text: segments.map((s) => s.text).join(""), segments };
}

export interface Story {
  headline: ReturnType<typeof makeHeadline>;
  detail: string;
  notes: { id: string; text: string }[];
  focus: Move | null;
}

export function buildStory(ins: Insights): Story | null {
  const { series, grain, measure } = ins;
  if (series.length < 2 || !ins.first || !ins.last) return null;
  const years = new Set(series.map((p) => p.period.slice(0, 4))).size > 1;
  const name = (iso: string) => periodName(iso, grain, years);
  const m = measure.label;
  const have = m.endsWith("s") ? "have" : "has";
  const grew = (ins.overallPercent ?? 0) >= 0;
  const drop = ins.biggestDrop;
  const notes: Story["notes"] = [];

  // Lead with the biggest drop when it is big enough to matter; otherwise with the overall trend.
  let headline: Story["headline"];
  let detail: string;
  let focus: Move | null = null;
  if (drop && drop.percent <= -0.05) {
    focus = drop;
    const pct = percent(drop.percent);
    const val = amount(drop.value, measure);
    if (drop.driver) {
      headline = makeHeadline(`${cap(name(drop.period))} fell `, { mark: pct },
        ` to ${val}. ${shareWords(drop.driver.share)} of the drop came from `, { mark: drop.driver.category }, ".");
    } else {
      headline = makeHeadline(`${cap(name(drop.period))} fell `, { mark: pct }, ` to ${val}, the biggest drop in this data.`);
    }
    const after = series.length - 1 - drop.index - (ins.partialLast ? 1 : 0);
    if (after >= 1 && ins.risingStreak >= after) {
      detail = `It bounced back straight after and ${m} ${have} grown every ${grain} since, so this looks like a one-off, not a trend.`;
    } else if (after >= 1 && ins.last.value > drop.value) {
      detail = `${cap(m)} ${have} recovered since, ending at ${amount(ins.last.value, measure)} in ${name(ins.last.period)}.`;
    } else {
      detail = `This is the latest full ${grain}, so keep an eye on the next one.`;
    }
  } else {
    const pct = percent(ins.overallPercent ?? 0);
    headline = makeHeadline(`${cap(m)} ${grew ? "grew" : "fell"} `, { mark: pct },
      ` between ${name(ins.first.period)} and ${name(ins.last.period)}.`);
    detail =
      ins.risingStreak >= 2
        ? `${cap(m)} ${have} gone up ${ins.risingStreak} ${grain}s in a row.`
        : `From ${amount(ins.first.value, measure)} to ${amount(ins.last.value, measure)}.`;
  }

  if (ins.peak) {
    notes.push({ id: "peak", text: `${cap(name(ins.peak.period))} was the best ${grain}, at ${amount(ins.peak.value, measure)}.` });
  }
  const rise = ins.biggestRise;
  if (rise && rise.percent >= 0.05) {
    notes.push({
      id: "rise",
      text: `The biggest jump was ${name(rise.period)}: ${percent(rise.percent, true)}${rise.driver ? `, led by ${rise.driver.category}` : ""}.`,
    });
  }
  if (ins.topCategory && ins.topCategory.share < 0.999) {
    notes.push({
      id: "top",
      text: `${ins.topCategory.category} brings in the most ${m}: ${percent(ins.topCategory.share)} of the total.`,
    });
  }
  if (focus && ins.overallPercent !== null) {
    notes.push({
      id: "overall",
      text: `Across the whole period, ${m} ${grew ? "grew" : "fell"} ${percent(ins.overallPercent)}.`,
    });
  }
  if (ins.partialLast) {
    notes.push({ id: "partial", text: `${cap(name(series[series.length - 1].period))} is not over yet, so it is shown but not judged.` });
  }

  return { headline, detail, notes, focus };
}
