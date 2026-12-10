import { motion, type Variants } from "motion/react";
import { useEffect, useState } from "react";
import { api } from "../lib/api";
import { formatCompact, formatWhole, friendlyType } from "../lib/format";
import { healthIssues } from "../lib/health";
import type { DatasetInfo, Preview, Profile } from "../lib/types";
import { CountUp } from "./CountUp";

const tiles: Variants = {
  hidden: { opacity: 0, y: 16, scale: 0.985 },
  shown: (i: number) => ({
    opacity: 1,
    y: 0,
    scale: 1,
    transition: { type: "spring", stiffness: 170, damping: 20, delay: 0.08 * i },
  }),
};

const isNumeric = (t: string) => /INT|DOUBLE|FLOAT|DECIMAL|REAL/i.test(t);

export function DatasetView({ dataset }: { dataset: DatasetInfo }) {
  const [preview, setPreview] = useState<Preview | null>(null);
  const [profile, setProfile] = useState<Profile | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let live = true;
    setPreview(null);
    setProfile(null);
    setError(null);
    Promise.all([api.preview(dataset.name, 100), api.profile(dataset.name)])
      .then(([p, pr]) => {
        if (!live) return;
        setPreview(p);
        setProfile(pr);
      })
      .catch((e) => live && setError(String(e)));
    return () => {
      live = false;
    };
  }, [dataset.name]);

  if (error) return <p role="alert">Could not read this dataset: {error}</p>;
  if (!preview || !profile) return <p className="muted">Reading {dataset.label}…</p>;

  const issues = healthIssues(profile);

  return (
    <div className="grid" key={dataset.name}>
      <motion.section className="tile tile--hero" variants={tiles} initial="hidden" animate="shown" custom={0}>
        <div className="hero-orb" />
        <span className="mono-label">Rows in this file</span>
        <div style={{ display: "flex", flexDirection: "column", gap: 6, position: "relative" }}>
          <div className="hero-number">
            <CountUp value={profile.rows} format={formatCompact} />
          </div>
          <div className="hero-sub">
            {formatWhole(profile.rows)} rows · {profile.columns.length} columns
          </div>
        </div>
      </motion.section>

      <motion.section className="tile tile--wide" variants={tiles} initial="hidden" animate="shown" custom={1}>
        <span className="mono-label">Data health</span>
        <h2>
          {issues.length === 0
            ? "This file looks clean. You can trust the totals."
            : `${issues.length} ${issues.length === 1 ? "thing" : "things"} to know before you trust the totals.`}
        </h2>
        {issues.length > 0 && (
          <ul className="health">
            {issues.map((issue) => (
              <li key={issue.id}>
                <span className="dot" aria-hidden="true" />
                <span>{issue.text}</span>
              </li>
            ))}
          </ul>
        )}
        <span className="muted" style={{ fontSize: 12, marginTop: "auto" }}>
          One-click fixes arrive in the next update.
        </span>
      </motion.section>

      <motion.section className="tile tile--full" variants={tiles} initial="hidden" animate="shown" custom={2}>
        <span className="mono-label">What is in each column</span>
        <div className="columns">
          {profile.columns.map((col, i) => {
            const filled = Math.max(0, 100 - col.nullPercent);
            return (
              <div className="column-card" key={col.name}>
                <span className="column-card__name" title={col.name}>
                  {col.name}
                </span>
                <span className="muted" style={{ fontSize: 12 }}>
                  {friendlyType(col.dataType)} · {formatWhole(col.approxUnique)} different values
                </span>
                {col.min !== null && col.max !== null && (
                  <span className="column-card__range" title={`${col.min} to ${col.max}`}>
                    {col.min} → {col.max}
                  </span>
                )}
                <div className="fill-bar" aria-label={`${filled.toFixed(1)}% filled in`}>
                  <motion.div
                    initial={{ scaleX: 0 }}
                    animate={{ scaleX: filled / 100 }}
                    transition={{ duration: 0.9, ease: [0.2, 0.8, 0.2, 1], delay: 0.35 + i * 0.05 }}
                    style={{ background: col.nullPercent > 0 ? "var(--hot)" : undefined }}
                  />
                </div>
              </div>
            );
          })}
        </div>
      </motion.section>

      <motion.section className="tile tile--full" variants={tiles} initial="hidden" animate="shown" custom={3}>
        <div style={{ display: "flex", alignItems: "baseline", gap: 12 }}>
          <span className="mono-label">First rows</span>
          <span className="muted" style={{ fontSize: 12 }}>
            showing {preview.rows.length} of {formatWhole(preview.totalRows)}
          </span>
        </div>
        <div className="table-wrap" tabIndex={0} aria-label={`First rows of ${dataset.label}`}>
          <table className="data-table">
            <thead>
              <tr>
                {preview.columns.map((c) => (
                  <th key={c.name} scope="col" className={isNumeric(c.dataType) ? "num" : undefined}>
                    {c.name}
                    <span>{friendlyType(c.dataType)}</span>
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {preview.rows.map((row, r) => (
                <tr key={r}>
                  {row.map((cell, c) =>
                    cell === null ? (
                      <td key={c} className={isNumeric(preview.columns[c].dataType) ? "blank num" : "blank"}>
                        blank
                      </td>
                    ) : (
                      <td key={c} className={isNumeric(preview.columns[c].dataType) ? "num" : undefined}>
                        {cell}
                      </td>
                    ),
                  )}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </motion.section>
    </div>
  );
}
