// Mirrors the serde types in crates/ledger-core/src/workspace.rs.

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
