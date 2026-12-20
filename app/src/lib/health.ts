import type { Profile } from "./types";
import { formatWhole } from "./format";

export interface HealthIssue {
  id: string;
  text: string;
}

/** Turn a profile into plain-language notes a non-expert can act on. */
export function healthIssues(profile: Profile): HealthIssue[] {
  const issues: HealthIssue[] = [];
  if (profile.duplicateRows > 0) {
    const n = profile.duplicateRows;
    issues.push({
      id: "dupes",
      text: `${formatWhole(n)} ${n === 1 ? "row appears" : "rows appear"} twice. If ${n === 1 ? "that is a mistake" : "those are mistakes"}, totals are too high.`,
    });
  }
  for (const col of profile.columns) {
    if (col.nullPercent <= 0) continue;
    const blanks = Math.round((col.nullPercent / 100) * profile.rows);
    if (col.nullPercent >= 99.5) {
      issues.push({ id: `empty-${col.name}`, text: `“${col.name}” is empty. It can probably be removed.` });
    } else {
      issues.push({
        id: `blank-${col.name}`,
        text: `“${col.name}” has ${formatWhole(Math.max(blanks, 1))} blank ${blanks === 1 ? "cell" : "cells"}. Answers will skip those rows.`,
      });
    }
  }
  return issues;
}
