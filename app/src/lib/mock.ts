// A stand-in backend for working on the UI in a browser. It serves a small made-up
// bakery dataset so every screen can be seen without the desktop shell.
import type { Api } from "./api";
import type { DatasetInfo, Insights, Preview, Profile } from "./types";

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
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

export const mockApi: Api = {
  async listDatasets() {
    await wait(120);
    return datasets;
  },
  async importFiles(paths) {
    await wait(700);
    datasets = [bakery];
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
      totalRows: bakery.rows,
    };
  },
  async profile(): Promise<Profile> {
    await wait(200);
    return {
      rows: bakery.rows,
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
  async pickFiles() {
    return ["Bakery sales 2026.csv"];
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
