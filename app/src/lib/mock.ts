// A stand-in backend for working on the UI in a browser. It serves a small made-up
// bakery dataset so every screen can be seen without the desktop shell.
import type { Api } from "./api";
import type { AiStatus, Check, DatasetInfo, Insights, Meaning, Note, Preview, Profile } from "./types";

const stores = ["Riverside", "Harbor", "Old Town", "Online"];
const products = ["Sourdough", "Croissant", "Baguette", "Cinnamon bun", "Rye loaf"];
const rows: (string | null)[][] = Array.from({ length: 48 }, (_, i) => {
  const month = String(1 + (i % 6)).padStart(2, "0");
  const day = String(3 + (i % 24)).padStart(2, "0");
  return [
    `2026-${month}-${day}`,
    stores[i % stores.length],
    products[(i * 7) % products.length],
    String(4 + ((i * 13) % 29)),
    i % 11 === 5 ? null : (2.8 + ((i * 3) % 5) * 0.95).toFixed(2),
  ];
});

const bakery: DatasetInfo = {
  name: "bakery_sales_2026",
  label: "Bakery sales 2026.csv",
  sourcePath: "C:\\Users\\you\\Documents\\Bakery sales 2026.csv",
  rows: 8412,
  columns: 5,
};

let datasets: DatasetInfo[] = [];
let confirmed = false;
let meaning: Meaning = {
  dateColumn: "day",
  dayFirst: true,
  measure: { type: "product", price: "price", quantity: "qty" },
  categories: ["store", "product"],
  personal: ["customer_name"],
  statusColumn: "status",
  excludedValues: ["Refunded"],
  removeDuplicates: false,
};
const rowCount = () => datasets[0]?.rows ?? bakery.rows;
const checkOf = (m: Meaning): Check => ({
  meaning: m,
  confirmed,
  reused: false,
  dateOptions: ["day"],
  amountOptions: ["qty", "price"],
  categoryOptions: ["store", "product"],
  statusValues: m.statusColumn === "status" ? [{ value: "Paid", rows: 8371 }, { value: "Refunded", rows: 41 }] : [],
  dateAmbiguous: true,
  duplicateRows: 6,
  futureRows: 0,
  rowsTotal: rowCount(),
  rowsUsed: rowCount() - (m.excludedValues.includes("Refunded") ? 41 : 0) - (m.excludedValues.includes("Paid") ? 8371 : 0) - (m.removeDuplicates ? 6 : 0),
  report: {
    headerRow: 4,
    titleRows: 3,
    totalRows: 1,
    unreadable: [{ column: "price", cells: 2, examples: ["ERROR"] }],
    sheet: null,
    otherSheets: [],
  },
});
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

let ai: AiStatus = { settings: { provider: "off", baseUrl: "", model: "" }, hasKey: false };

export const mockApi: Api = {
  async aiSettings() {
    return ai;
  },
  async saveAiSettings(settings, key) {
    ai = { settings, hasKey: key === undefined ? ai.hasKey : key !== "" };
    return ai;
  },
  async aiModels(settings) {
    if (settings.provider === "ollama") return ["llama3.2:3b", "qwen2.5:7b"];
    return [];
  },
  async openrouterSignIn() {
    throw new Error("Open Ledgerlight on the desktop to sign in.");
  },
  async openrouterUsage() {
    return { limit: null, remaining: null, usedThisMonth: null };
  },
  async ask() {
    throw new Error("Open Ledgerlight on the desktop to ask questions.");
  },
  async appendFile(name) {
    const target = datasets.find((d) => d.name === name);
    if (!target || target.rows !== bakery.rows) throw new Error("This sample has already been added.");
    datasets = [{ ...target, rows: target.rows + rows.length }];
    return { rowsAdded: rows.length, unreadableCells: 0, overlapDates: ["2026-01-03"] };
  },
  async saveNoteCsv() {
    throw new Error("Open Ledgerlight on the desktop to save a CSV.");
  },
  async listDatasets() {
    await wait(120);
    return datasets;
  },
  async importFiles(paths) {
    await wait(700);
    datasets = [bakery];
    confirmed = false;
    return paths.map(() => ({ Ok: bakery }));
  },
  async preview(): Promise<Preview> {
    await wait(150);
    return {
      columns: [
        { name: "day", dataType: "DATE" },
        { name: "store", dataType: "VARCHAR" },
        { name: "product", dataType: "VARCHAR" },
        { name: "qty", dataType: "BIGINT" },
        { name: "price", dataType: "DOUBLE" },
      ],
      rows,
      totalRows: rowCount(),
    };
  },
  async profile(): Promise<Profile> {
    await wait(200);
    return {
      rows: rowCount(),
      duplicateRows: 6,
      columns: [
        { name: "day", dataType: "DATE", min: "2026-01-02", max: "2026-06-29", approxUnique: 171, nullPercent: 0 },
        { name: "store", dataType: "VARCHAR", min: "Harbor", max: "Riverside", approxUnique: 4, nullPercent: 0 },
        { name: "product", dataType: "VARCHAR", min: "Baguette", max: "Sourdough", approxUnique: 5, nullPercent: 0.4 },
        { name: "qty", dataType: "BIGINT", min: "1", max: "64", approxUnique: 61, nullPercent: 0 },
        { name: "price", dataType: "DOUBLE", min: "2.8", max: "6.5", approxUnique: 9, nullPercent: 0.17 },
      ],
    };
  },
  async insights(): Promise<Insights> {
    await wait(250);
    const values = [48600, 50200, 41200, 47900, 53400, 56100];
    const series = values.map((value, i) => ({ period: `2026-0${i + 1}-01`, value }));
    return {
      dateColumn: "day",
      measure: { label: "sales", explanation: "price × qty", kind: "money" },
      grain: "month",
      series,
      partialLast: false,
      first: series[0],
      last: series[5],
      overallPercent: 0.1543,
      biggestDrop: {
        index: 2,
        period: "2026-03-01",
        previousPeriod: "2026-02-01",
        value: 41200,
        previousValue: 50200,
        change: -9000,
        percent: -0.1793,
        driver: { column: "store", category: "Riverside", change: -6300, share: 0.7 },
        breakdown: [
          { category: "Riverside", change: -6300 },
          { category: "Harbor", change: -1900 },
          { category: "Old Town", change: -800 },
          { category: "Online", change: 0 },
        ],
      },
      biggestRise: {
        index: 3,
        period: "2026-04-01",
        previousPeriod: "2026-03-01",
        value: 47900,
        previousValue: 41200,
        change: 6700,
        percent: 0.1626,
        driver: { column: "store", category: "Riverside", change: 5500, share: 0.82 },
        breakdown: [],
      },
      peak: series[5],
      risingStreak: 3,
      topCategory: { column: "store", category: "Riverside", value: 103500, share: 0.346 },
    };
  },
  async check() {
    await wait(100);
    return checkOf(meaning);
  },
  async tryMeaning(_name, m) {
    await wait(60);
    return checkOf(m);
  },
  async confirmMeaning(_name, m) {
    await wait(200);
    confirmed = true;
    meaning = m;
    return checkOf(m);
  },
  async importExample() {
    await wait(400);
    datasets = [bakery];
    confirmed = false;
    return bakery;
  },
  async setTitleBar() {},
  async note(_name, period): Promise<Note> {
    await wait(150);
    const breakdowns = [
      {
        column: "store",
        more: 0,
        parts: [
          { category: "Riverside", now: 3490, typical: 4800 },
          { category: "Harbor", now: 3180, typical: 3600 },
          { category: "Old Town", now: 2830, typical: 2650 },
          { category: "Online", now: 1900, typical: 1900 },
        ],
      },
      {
        column: "product",
        more: 1,
        parts: [
          { category: "Sourdough", now: 5100, typical: 6050 },
          { category: "Croissant", now: 6300, typical: 6900 },
        ],
      },
    ];
    if (period === "2026-06-08") {
      return {
        grain: "week", period, periodEnd: "2026-06-14", value: 13100, previous: 12800, typical: 12900, typicalPeriods: 8,
        versusTypical: 0.0155, unusual: false, volume: null, average: null, drivers: [], driverColumn: "store", closedBefore: [],
        ignoredPartial: null, blankMeasureRows: 0, rowsUsed: 70, earlier: null, later: "2026-06-15", breakdowns,
      };
    }
    return {
      earlier: "2026-06-08",
      later: null,
      breakdowns,
      grain: "week",
      period: "2026-06-15",
      periodEnd: "2026-06-21",
      value: 11400,
      previous: 13100,
      typical: 12950,
      typicalPeriods: 8,
      versusTypical: -0.1197,
      unusual: true,
      volume: { now: 58, typical: 70, contribution: -2220 },
      average: { now: 196.6, typical: 185, contribution: 670 },
      drivers: [
        { category: "Riverside", change: -1310 },
        { category: "Harbor", change: -420 },
        { category: "Old Town", change: 180 },
      ],
      driverColumn: "store",
      closedBefore: ["2026-05-04"],
      ignoredPartial: "2026-06-22",
      blankMeasureRows: 2,
      rowsUsed: 58,
    };
  },
  async removeDataset() {
    datasets = [];
  },
  async pickFiles(multiple = true) {
    return [multiple ? "Bakery sales 2026.csv" : "More bakery sales.csv"];
  },
  async onFileDrop({ over, drop }) {
    const onOver = (e: DragEvent) => {
      e.preventDefault();
      over(true);
    };
    const onLeave = (e: DragEvent) => {
      if (!e.relatedTarget) over(false);
    };
    const onDrop = (e: DragEvent) => {
      e.preventDefault();
      over(false);
      drop(Array.from(e.dataTransfer?.files ?? []).map((f) => f.name));
    };
    window.addEventListener("dragover", onOver);
    window.addEventListener("dragleave", onLeave);
    window.addEventListener("drop", onDrop);
    return () => {
      window.removeEventListener("dragover", onOver);
      window.removeEventListener("dragleave", onLeave);
      window.removeEventListener("drop", onDrop);
    };
  },
};
