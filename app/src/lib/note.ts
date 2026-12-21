// Turns the engine's latest-period numbers into the note an owner reads.
// Every number comes from the engine. Arithmetic is described as arithmetic, never as a cause.
import { amount, makeHeadline, percent, periodName } from "./story.ts";
import type { Check, MeasureChoice, Note } from "./types";

export interface NoteText {
  headline: string;
  segments: { text: string; highlight: boolean }[];
  details: string[];
  asides: string[];
}

const plural = (n: number, one: string, many: string) => `${new Intl.NumberFormat("en").format(n)} ${n === 1 ? one : many}`;

/** "fee_paid" becomes "fee paid". */
export const readable = (column: string) => column.replace(/[_-]+/g, " ").trim();

export function measureName(m: MeasureChoice): string {
  if (m.type === "sum") return readable(m.column);
  if (m.type === "average") return `average ${readable(m.column)}`;
  return m.type === "product" ? "sales" : "entries";
}

/** "15 to 21 June", "29 June to 5 July", or "June 2026". */
export function periodSpan(note: Note): string {
  if (note.grain === "month") return periodName(note.period, "month", true);
  const from = periodName(note.period, "day").split(" ");
  const to = periodName(note.periodEnd, "day");
  return from[1] === to.split(" ")[1] ? `${from[0]} to ${to}` : `${from.join(" ")} to ${to}`;
}

export function buildNote(note: Note, measure: MeasureChoice): NoteText {
  const unit = note.grain;
  const value = amount(note.value);
  const name = measureName(measure);
  const details: string[] = [];
  const asides: string[] = [];
  const gap = note.typical === null ? 0 : note.value - note.typical;
  const side = gap < 0 ? "below" : "above";
  let headline;

  if (note.typical === null) {
    headline = makeHeadline(`${periodSpan(note)}: ${name} came to `, { mark: value }, ".");
    if (note.previous === note.value) {
      details.push(`That is the same as the ${unit} before.`);
    } else if (note.previous !== null && note.previous !== 0) {
      const change = (note.value - note.previous) / Math.abs(note.previous);
      details.push(`That is ${percent(change)} ${change < 0 ? "less" : "more"} than the ${unit} before.`);
    }
    details.push(`There are not enough earlier ${unit}s yet to say what is normal for you.`);
  } else if (!note.unusual) {
    headline = makeHeadline(`A normal ${unit}: ${name} came to `, { mark: value }, ".");
    details.push(`Your usual ${unit} is about ${amount(note.typical)}, so nothing here needs your attention.`);
  } else {
    // A percentage of zero means nothing, so fall back to the amounts.
    const size = note.versusTypical === null ? amount(Math.abs(gap)) : percent(note.versusTypical);
    headline = makeHeadline(`${periodSpan(note)}: ${name} came to `, { mark: value }, ", ", { mark: size }, ` ${side} a normal ${unit}.`);
    const main = mainEffect(note);
    if (main) details.push(main);
    const top = note.drivers.find((d) => Math.sign(d.change) === Math.sign(gap));
    if (top && note.driverColumn) {
      details.push(
        `By ${readable(note.driverColumn)}, the biggest part is ${top.category}: ${amount(Math.abs(top.change))} ${side} its usual level.`,
      );
    }
  }

  if (note.blankMeasureRows > 0) {
    const effect = measure.type === "average"
      ? `${note.blankMeasureRows === 1 ? "it is" : "they are"} left out of the average`
      : "the total may be too low";
    asides.push(`${plural(note.blankMeasureRows, "entry", "entries")} in this ${unit} had no amount, so ${effect}.`);
  }
  for (const closed of note.closedBefore) {
    asides.push(`Nothing was recorded in ${periodName(closed, unit)}, so it is left out of what counts as normal.`);
  }
  if (note.ignoredPartial) {
    const p = periodName(note.ignoredPartial, unit);
    asides.push(`${p.charAt(0).toUpperCase()}${p.slice(1)} is not complete in this file, so it is not judged.`);
  }
  return { headline: headline.text, segments: headline.segments, details, asides };
}

/** Was it the number of entries, or the size of each one? */
function mainEffect(note: Note): string | null {
  const { volume, average } = note;
  if (!volume || !average) return null;
  const byVolume = Math.abs(volume.contribution) >= Math.abs(average.contribution);
  const e = byVolume ? volume : average;
  const word = e.now < e.typical ? (byVolume ? "fewer" : "smaller") : byVolume ? "more" : "larger";
  return byVolume
    ? `The main difference is ${word} entries: ${amount(e.now)}, usually ${amount(e.typical)}.`
    : `The main difference is ${word} amounts: ${amount(e.now)} per entry, usually ${amount(e.typical)}.`;
}

/** The working behind the note, in plain words. */
export function howIGotThis(note: Note, check: Check): string {
  const m = check.meaning;
  const how =
    m.measure.type === "sum"
      ? `added up “${m.measure.column}”`
      : m.measure.type === "product"
        ? `multiplied “${m.measure.price}” by “${m.measure.quantity}” and added it up`
        : m.measure.type === "average"
          ? `took the average of “${m.measure.column}”`
          : "counted the rows";
  const left = check.rowsTotal - check.rowsUsed;
  const base = note.typical === null ? "" : ` Normal is the average of the ${note.typicalPeriods} full ${note.grain}s before it.`;
  const out = left > 0 ? ` ${plural(left, "row was", "rows were")} left out by your choices.` : "";
  return `I ${how} for ${plural(note.rowsUsed, "row", "rows")} dated ${periodSpan(note)}, using “${m.dateColumn}”.${base}${out}`;
}

/** What happened while reading the file, so nothing is skipped in silence. */
export function reportLines(check: Check): string[] {
  const r = check.report;
  const out: string[] = [];
  if (r.titleRows > 0) out.push(`Skipped ${plural(r.titleRows, "row", "rows")} above the headings.`);
  if (r.totalRows > 0) out.push(`Skipped ${plural(r.totalRows, "total row", "total rows")} so nothing is counted twice.`);
  for (const u of r.unreadable) {
    out.push(`${plural(u.cells, "cell", "cells")} in “${u.column}” could not be read, such as “${u.examples[0] ?? ""}”. They count as blank.`);
  }
  if (check.futureRows > 0) {
    out.push(`${plural(check.futureRows, "row is", "rows are")} dated after today, so ${check.futureRows === 1 ? "it does" : "they do"} not count yet.`);
  }
  if (r.otherSheets.length) out.push(`Read the sheet “${r.sheet}”. Not read: ${r.otherSheets.join(", ")}.`);
  return out;
}
