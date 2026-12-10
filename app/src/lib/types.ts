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
