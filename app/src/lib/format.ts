const compact = new Intl.NumberFormat("en", { notation: "compact", maximumFractionDigits: 1 });
const whole = new Intl.NumberFormat("en");

export const formatCompact = (n: number) => compact.format(n);
export const formatWhole = (n: number) => whole.format(n);

/** A friendly word for a DuckDB type, for people who don't know what VARCHAR means. */
export function friendlyType(dataType: string): string {
  const t = dataType.toUpperCase();
  if (t.startsWith("DECIMAL") || ["DOUBLE", "FLOAT", "REAL"].includes(t)) return "Number";
  if (t.includes("INT")) return "Whole number";
  if (t === "DATE") return "Date";
  if (t.startsWith("TIMESTAMP")) return "Date and time";
  if (t === "TIME") return "Time";
  if (t === "BOOLEAN") return "Yes / no";
  return "Text";
}
