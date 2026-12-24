// Mirrors the serde types in crates/ledger-core.

export interface DatasetInfo {
  name: string;
  label: string;
  sourcePath: string;
  rows: number;
  columns: number;
}

export interface ColumnInfo {
  name: string;
  dataType: string;
}

export interface Preview {
  columns: ColumnInfo[];
  rows: (string | null)[][];
  totalRows: number;
}

export interface ColumnProfile {
  name: string;
  dataType: string;
  min: string | null;
  max: string | null;
  approxUnique: number;
  nullPercent: number;
}

export interface Profile {
  rows: number;
  duplicateRows: number;
  columns: ColumnProfile[];
}

export type ImportResult = { Ok: DatasetInfo } | { Err: string };

export interface Measure {
  label: string;
  explanation: string;
  kind: "money" | "number" | "count";
}

export interface Point {
  period: string;
  value: number;
}

export interface Driver {
  column: string;
  category: string;
  change: number;
  share: number;
}

export interface CategoryChange {
  category: string;
  change: number;
}

export interface Move {
  index: number;
  period: string;
  previousPeriod: string;
  value: number;
  previousValue: number;
  change: number;
  percent: number;
  driver: Driver | null;
  breakdown: CategoryChange[];
}

export interface CategoryShare {
  column: string;
  category: string;
  value: number;
  share: number;
}

export interface Insights {
  dateColumn: string;
  measure: Measure;
  grain: "month" | "week" | "day";
  series: Point[];
  partialLast: boolean;
  first: Point | null;
  last: Point | null;
  overallPercent: number | null;
  biggestDrop: Move | null;
  biggestRise: Move | null;
  peak: Point | null;
  risingStreak: number;
  topCategory: CategoryShare | null;
}

export interface Unreadable {
  column: string;
  cells: number;
  examples: string[];
}

export interface ImportReport {
  headerRow: number;
  titleRows: number;
  totalRows: number;
  unreadable: Unreadable[];
  sheet: string | null;
  otherSheets: string[];
}

export type MeasureChoice =
  | { type: "sum"; column: string }
  | { type: "product"; price: string; quantity: string }
  | { type: "average"; column: string }
  | { type: "count" };

/** What the columns mean and which rows count. Chosen by the owner, applied on reading. */
export interface Meaning {
  dateColumn: string | null;
  dayFirst: boolean;
  measure: MeasureChoice;
  categories: string[];
  personal: string[];
  statusColumn: string | null;
  excludedValues: string[];
  removeDuplicates: boolean;
}

export interface ValueCount {
  value: string;
  rows: number;
}

export interface Check {
  meaning: Meaning;
  confirmed: boolean;
  reused: boolean;
  dateOptions: string[];
  amountOptions: string[];
  categoryOptions: string[];
  statusValues: ValueCount[];
  dateAmbiguous: boolean;
  duplicateRows: number;
  futureRows: number;
  rowsTotal: number;
  rowsUsed: number;
  report: ImportReport;
}

export interface Effect {
  now: number;
  typical: number;
  contribution: number;
}

export interface Note {
  grain: "week" | "month";
  period: string;
  periodEnd: string;
  value: number;
  previous: number | null;
  typical: number | null;
  typicalPeriods: number;
  versusTypical: number | null;
  unusual: boolean;
  volume: Effect | null;
  average: Effect | null;
  drivers: CategoryChange[];
  driverColumn: string | null;
  closedBefore: string[];
  ignoredPartial: string | null;
  blankMeasureRows: number;
  rowsUsed: number;
  earlier: string | null;
  later: string | null;
  breakdowns: Breakdown[];
}

export interface Breakdown {
  column: string;
  parts: { category: string; now: number; typical: number }[];
  more: number;
}

export type Provider = "off" | "ollama" | "openrouter" | "custom";
export interface AiSettings {
  provider: Provider;
  baseUrl: string;
  model: string;
}
export interface AiStatus {
  settings: AiSettings;
  hasKey: boolean;
}
export interface AiUsage {
  limit: number | null;
  remaining: number | null;
  usedThisMonth: number | null;
}
export interface AskRequest {
  from: string;
  to: string;
  filters: { column: string; values: string[] }[];
  split_by: string | null;
  compare_previous: boolean;
}
export interface AskAnswer {
  request: AskRequest;
  measure: string;
  measureKind: string;
  value: number | null;
  rows: number;
  split: { category: string; value: number }[];
  previous: { from: string; to: string; value: number | null } | null;
}
export interface AskOutcome {
  text: string;
  wordedByAi: boolean;
  refused: boolean;
  answer: AskAnswer | null;
  sent: string[];
  cost: number;
}
