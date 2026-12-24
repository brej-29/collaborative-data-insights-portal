import assert from "node:assert/strict";
import test from "node:test";
import { buildNote, howIGotThis, periodSpan, reportLines } from "../src/lib/note.ts";
import type { Check, Note } from "../src/lib/types.ts";

const base: Note = {
  grain: "week", period: "2026-06-15", periodEnd: "2026-06-21", value: 84000, previous: 90000, typical: 95000,
  typicalPeriods: 8, versusTypical: -0.1158, unusual: true,
  volume: { now: 40, typical: 41, contribution: -2300 }, average: { now: 2100, typical: 2317, contribution: -8700 },
  drivers: [{ category: "Root canal", change: -9500 }, { category: "Cleaning", change: 500 }], driverColumn: "treatment",
  closedBefore: [], ignoredPartial: null, blankMeasureRows: 0, rowsUsed: 40,
  earlier: null, later: null, breakdowns: [],
};
const fee = { type: "sum", column: "fee_paid" } as const;

test("an unusual week says how far, what kind of change, and where", () => {
  const t = buildNote(base, fee);
  assert.equal(t.headline, "15 to 21 Jun: fee paid came to 84k, 12% below a normal week.");
  assert.match(t.details[0], /smaller amounts: 2\.1k per entry, usually 2\.3k/);
  assert.match(t.details[1], /By treatment, the biggest part is Root canal: 9\.5k below/);
  assert.doesNotMatch(t.details.join(" "), /because|caused/);
});

test("a normal week does not invent a story", () => {
  const t = buildNote({ ...base, unusual: false, value: 94000, versusTypical: -0.01 }, fee);
  assert.match(t.headline, /^A normal week/);
  assert.equal(t.details.length, 1);
});

test("too little history is admitted", () => {
  const t = buildNote({ ...base, typical: null, versusTypical: null, unusual: false }, fee);
  assert.match(t.details.join(" "), /7% less than the week before|6\.7% less than the week before/);
  assert.match(t.details.join(" "), /not enough earlier weeks/);
});

test("equal weeks read as the same", () => {
  const t = buildNote({ ...base, typical: null, previous: base.value }, fee);
  assert.equal(t.details[0], "That is the same as the week before.");
});

test("blank ratings are left out of the average", () => {
  const t = buildNote({ ...base, blankMeasureRows: 2 }, { type: "average", column: "rating" });
  assert.match(t.asides[0], /2 entries.*left out of the average/);
  assert.doesNotMatch(t.asides[0], /total/);
});

test("headline highlights only the stated amounts", () => {
  const t = buildNote({ ...base, value: 5, typical: 0, versusTypical: null }, fee);
  assert.deepEqual(t.segments, [
    { text: "15 to 21 Jun: fee paid came to ", highlight: false },
    { text: "5", highlight: true },
    { text: ", ", highlight: false },
    { text: "5", highlight: true },
    { text: " above a normal week.", highlight: false },
  ]);
  assert.equal(t.segments.map((part) => part.text).join(""), t.headline);
});

test("a driver that moved the other way is never named", () => {
  const t = buildNote({ ...base, drivers: [{ category: "Cleaning", change: 500 }] }, fee);
  assert.doesNotMatch(t.details.join(" "), /Cleaning/);
});

test("a rise and a zero baseline read correctly", () => {
  const t = buildNote({ ...base, value: 5000, typical: 0, versusTypical: null, drivers: [], volume: null, average: null }, { type: "count" });
  assert.equal(t.headline, "15 to 21 Jun: entries came to 5k, 5k above a normal week.");
});

test("closures, blanks and unfinished weeks are mentioned", () => {
  const t = buildNote({ ...base, closedBefore: ["2026-05-04"], blankMeasureRows: 1, ignoredPartial: "2026-06-22" }, fee);
  assert.deepEqual(t.asides, [
    "1 entry in this week had no amount, so the total may be too low.",
    "Nothing was recorded in the week of 4 May, so it is left out of what counts as normal.",
    "The week of 22 Jun is not complete in this file, so it is not judged.",
  ]);
});

test("amounts are rounded the way people say them", () => {
  const t = buildNote({ ...base, volume: { now: 110, typical: 138.1, contribution: -9000 } }, fee);
  assert.match(t.details[0], /fewer entries: 110, usually 138\./);
});

test("spans across months and whole months", () => {
  assert.equal(periodSpan({ ...base, period: "2026-06-29", periodEnd: "2026-07-05" }), "29 Jun to 5 Jul");
  assert.equal(periodSpan({ ...base, grain: "month", period: "2026-06-01", periodEnd: "2026-06-30" }), "June 2026");
});

test("the working and the import report name what was left out", () => {
  const check = {
    meaning: { dateColumn: "visit_date", measure: fee }, rowsTotal: 100, rowsUsed: 93, futureRows: 3,
    report: { headerRow: 5, titleRows: 4, totalRows: 1, unreadable: [{ column: "fee_paid", cells: 2, examples: ["ERROR"] }], sheet: "May", otherSheets: ["June"] },
  } as unknown as Check;
  assert.match(howIGotThis(base, check), /added up “fee_paid” for 40 rows dated 15 to 21 Jun.*average of the 8 full weeks.*7 rows were left out/);
  assert.equal(reportLines(check).length, 5);
  assert.ok(reportLines(check).includes("3 rows are dated after today, so they do not count yet."));
});
