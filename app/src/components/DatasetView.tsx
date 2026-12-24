import { motion } from "motion/react";
import { useEffect, useState } from "react";
import { api } from "../lib/api";
import { formatCompact, formatWhole, friendlyType } from "../lib/format";
import { healthIssues } from "../lib/health";
import { reportLines } from "../lib/note";
import { amount, buildStory, percent, periodName, signedAmount, type Story } from "../lib/story";
import type { Check, DatasetInfo, Insights, Move, Note, Preview, Profile } from "../lib/types";
import { AskTile } from "./AskTile";
import { CheckPanel } from "./CheckPanel";
import { CountUp } from "./CountUp";
import { Highlighted, NoteTiles } from "./NoteTiles";
import { tiles } from "./tiles";
import { TrendChart } from "./TrendChart";

const isNumeric = (t: string) => /INT|DOUBLE|FLOAT|DECIMAL|REAL/i.test(t);

interface Loaded {
  preview: Preview;
  profile: Profile;
  insights: Insights | null;
  note: Note | null;
  check: Check;
}

export function DatasetView({ dataset, onRowsAdded, onSettings }: { dataset: DatasetInfo; onRowsAdded: (name: string, rows: number) => void; onSettings: () => void }) {
  const [data, setData] = useState<Loaded | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [editing, setEditing] = useState(false);
  const [version, setVersion] = useState(0);

  const [adding, setAdding] = useState(false);
  const [report, setReport] = useState("");

  async function addRows() {
    setAdding(true);
    try {
      const [path] = await api.pickFiles(false);
      if (!path) return;
      const { rowsAdded, unreadableCells, overlapDates } = await api.appendFile(dataset.name, path);
      const days = overlapDates.length;
      const overlap = days
        ? ` ${formatWhole(days)} ${days === 1 ? "date was" : "dates were"} already here (${overlapDates[0]}${days > 1 ? ` to ${overlapDates[days - 1]}` : ""}). If this file repeats those sales, choose “Count exact copies only once”.`
        : "";
      const blanks = unreadableCells ? ` ${formatWhole(unreadableCells)} cells could not be read and were left blank.` : "";
      setReport(`Added ${formatWhole(rowsAdded)} rows.${blanks}${overlap}`);
      onRowsAdded(dataset.name, rowsAdded);
      setVersion((v) => v + 1);
    } catch (e) {
      setReport(String(e));
    } finally {
      setAdding(false);
    }
  }

  useEffect(() => {
    let live = true;
    setData(null);
    setError(null);
    setEditing(false);
    Promise.all([
      api.preview(dataset.name, 100),
      api.profile(dataset.name),
      api.insights(dataset.name),
      api.note(dataset.name),
      api.check(dataset.name),
    ])
      .then(([preview, profile, insights, note, check]) => live && setData({ preview, profile, insights, note, check }))
      .catch((e) => live && setError(String(e)));
    return () => {
      live = false;
    };
  }, [dataset.name, version]);

  if (error) return <p role="alert">Could not read this dataset: {error}</p>;
  if (!data) return <p className="muted">Reading {dataset.label}…</p>;

  const { preview, profile, insights, note, check } = data;
  if (editing || !(check.confirmed || check.reused)) {
    return (
      <CheckPanel
        dataset={dataset}
        initial={check}
        onDone={() => setVersion((v) => v + 1)}
        onCancel={editing ? () => setEditing(false) : undefined}
      />
    );
  }
  const story = insights ? buildStory(insights) : null;
  let n = note ? 2 : 0;

  return (
    <div className="grid" key={dataset.name}>
      <div className="meaning-bar no-print">
        <div className="muted">
          {check.reused && <div>I used the same choices as your last file with these columns.</div>}
          <div>Using {formatWhole(check.rowsUsed)} of {formatWhole(check.rowsTotal)} rows.</div>
          {report && <div role="status">{report}</div>}
          {reportLines(check).map((line) => <div key={line}>{line}</div>)}
        </div>
        <button className="chip chip--outline chip--button" onClick={addRows} disabled={adding}>
          {adding ? "Reading…" : "Add more rows"}
        </button>
        <button className="chip chip--outline chip--button" onClick={() => setEditing(true)}>
          Change what this means
        </button>
      </div>
      {note && <NoteTiles dataset={dataset.name} latest={note} check={check} />}
      {check.meaning.dateColumn && <AskTile dataset={dataset.name} order={n++} onSettings={onSettings} />}
      {insights && story ? (
        <>
          {note && <h2 className="section-title">The longer view</h2>}
          <StoryTile insights={insights} story={story} order={n++} />
          <MoveTile insights={insights} focus={story.focus} order={n++} />
          {story.focus && story.focus.breakdown.length > 1 && (
            <BreakdownTile insights={insights} move={story.focus} order={n++} />
          )}
          <NotesTile
            story={story}
            wide={!(story.focus && story.focus.breakdown.length > 1)}
            insights={insights}
            order={n++}
          />
          <h2 className="section-title no-print">About this file</h2>
        </>
      ) : (
        <motion.section className="tile tile--full" variants={tiles} initial="hidden" animate="shown" custom={n++}>
          <span className="mono-label">What the data says</span>
          <h2>{check.meaning.dateColumn ? "There is not enough history to show a trend yet." : "No date column is chosen, so there is no trend to show."}</h2>
          <span className="muted">Ledgerlight needs a date on each row, and a few weeks or months of them.</span>
        </motion.section>
      )}

      <motion.section className="tile tile--hero no-print" variants={tiles} initial="hidden" animate="shown" custom={n++} style={{ minHeight: 200 }}>
        <div className="hero-orb" />
        <span className="mono-label">Rows in this file</span>
        <div style={{ display: "flex", flexDirection: "column", gap: 6, position: "relative" }}>
          <div className="hero-number" style={{ fontSize: 64 }}>
            <CountUp value={profile.rows} format={formatCompact} />
          </div>
          <div className="hero-sub">
            {formatWhole(profile.rows)} rows · {profile.columns.length} columns
          </div>
        </div>
      </motion.section>

      <HealthTile profile={profile} order={n++} />

      <motion.section className="tile tile--full no-print" variants={tiles} initial="hidden" animate="shown" custom={n++}>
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

      <PreviewTile preview={preview} label={dataset.label} order={n++} />
    </div>
  );
}

function StoryTile({ insights, story, order }: { insights: Insights; story: Story; order: number }) {
  return (
    <>
      <motion.section className="tile story-text" variants={tiles} initial="hidden" animate="shown" custom={order}>
        <span className="mono-label">What the data says</span>
        <h2 className="story__headline">
          <Highlighted segments={story.headline.segments} />
        </h2>
        <p className="story__detail">{story.detail}</p>
        <span className="story__meta">
          {insights.measure.label} by {insights.grain} · from “{insights.dateColumn}”
        </span>
      </motion.section>
      <motion.section className="tile tile--wide story-chart" variants={tiles} initial="hidden" animate="shown" custom={order + 0.5}>
        <span className="mono-label">
          {insights.measure.label} by {insights.grain}
        </span>
        <TrendChart insights={insights} focus={story.focus} label={`${story.headline.text} ${story.detail}`} />
      </motion.section>
    </>
  );
}

function MoveTile({ insights, focus, order }: { insights: Insights; focus: Move | null; order: number }) {
  const years = new Set(insights.series.map((p) => p.period.slice(0, 4))).size > 1;
  const name = (iso: string) => periodName(iso, insights.grain, years);
  const fraction = focus ? focus.percent : insights.overallPercent ?? 0;
  const from = focus ? focus.previousValue : insights.first?.value ?? 0;
  const to = focus ? focus.value : insights.last?.value ?? 0;
  const label = focus
    ? `${name(focus.period)} vs ${name(focus.previousPeriod)}`
    : insights.first && insights.last
      ? `${name(insights.first.period)} to ${name(insights.last.period)}`
      : "Change";
  const circumference = 2 * Math.PI * 66;
  const arc = Math.min(1, Math.abs(fraction)) * circumference;
  const tone = fraction < 0 ? "#FF8A57" : "#7CC4FF";
  return (
    <motion.section className="tile tile--hero" variants={tiles} initial="hidden" animate="shown" custom={order}>
      <div className="hero-orb" style={{ background: `radial-gradient(closest-side, ${tone}55, transparent)` }} />
      <span className="mono-label">{label}</span>
      <svg className="ring" width="112" height="112" viewBox="0 0 150 150" aria-hidden="true">
        <circle cx="75" cy="75" r="66" fill="none" stroke="#2E2C48" strokeWidth="12" />
        <motion.circle
          cx="75"
          cy="75"
          r="66"
          fill="none"
          stroke={tone}
          strokeWidth="12"
          strokeLinecap="round"
          transform="rotate(-90 75 75)"
          strokeDasharray={circumference}
          initial={{ strokeDashoffset: circumference }}
          animate={{ strokeDashoffset: circumference - arc }}
          transition={{ delay: 0.5, duration: 1.4, ease: [0.3, 0.7, 0.2, 1] }}
        />
      </svg>
      <div style={{ display: "flex", flexDirection: "column", gap: 6, position: "relative" }}>
        <div className="hero-number" style={{ color: tone }}>
          {percent(fraction, true)}
        </div>
        <div className="hero-sub">
          {amount(from, insights.measure)} → {amount(to, insights.measure)}
        </div>
      </div>
    </motion.section>
  );
}

function BreakdownTile({ insights, move, order }: { insights: Insights; move: Move; order: number }) {
  const parts = move.breakdown.filter((c) => Math.sign(c.change) === Math.sign(move.change));
  const total = parts.reduce((s, c) => s + Math.abs(c.change), 0) || 1;
  const verb = move.change < 0 ? "went" : "came from";
  return (
    <motion.section className="tile" variants={tiles} initial="hidden" animate="shown" custom={order}>
      <span className="mono-label">
        Where the {amount(Math.abs(move.change), insights.measure)} {verb}
      </span>
      <div className="split-bar" aria-hidden="true">
        {parts.map((c, i) => (
          <motion.div
            key={c.category}
            initial={{ scaleX: 0 }}
            animate={{ scaleX: 1 }}
            transition={{ delay: 0.8 + i * 0.12, duration: 0.8, ease: [0.2, 0.8, 0.2, 1] }}
            style={{ width: `${(Math.abs(c.change) / total) * 100}%`, opacity: Math.max(0.25, 1 - i * 0.3) }}
          />
        ))}
      </div>
      <div className="split-rows">
        {move.breakdown.slice(0, 4).map((c) => (
          <div key={c.category}>
            <span>{c.category}</span>
            <b>{signedAmount(c.change, insights.measure)}</b>
          </div>
        ))}
      </div>
    </motion.section>
  );
}

function NotesTile({ story, wide, insights, order }: { story: Story; wide: boolean; insights: Insights; order: number }) {
  return (
    <motion.section className={wide ? "tile tile--wide" : "tile"} variants={tiles} initial="hidden" animate="shown" custom={order}>
      <span className="mono-label">What else stands out</span>
      <ul className="notes">
        {story.notes.map((note, i) => (
          <li key={note.id}>
            <span className="notes__mark" aria-hidden="true">
              {i + 1}
            </span>
            <span>{note.text}</span>
          </li>
        ))}
      </ul>
      <span className="muted" style={{ fontSize: 12, marginTop: "auto" }}>
        How I got this: added up {insights.measure.explanation} for each {insights.grain} using “{insights.dateColumn}”.
      </span>
    </motion.section>
  );
}

function HealthTile({ profile, order }: { profile: Profile; order: number }) {
  const issues = healthIssues(profile);
  return (
    <motion.section className="tile tile--wide no-print" variants={tiles} initial="hidden" animate="shown" custom={order}>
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
        These describe the whole file, before your choices about what to leave out.
      </span>
    </motion.section>
  );
}

function PreviewTile({ preview, label, order }: { preview: Preview; label: string; order: number }) {
  return (
    <motion.section className="tile tile--full no-print" variants={tiles} initial="hidden" animate="shown" custom={order}>
      <div style={{ display: "flex", alignItems: "baseline", gap: 12 }}>
        <span className="mono-label">First rows</span>
        <span className="muted" style={{ fontSize: 12 }}>
          showing {preview.rows.length} of {formatWhole(preview.totalRows)}
        </span>
      </div>
      <div className="table-wrap" tabIndex={0} aria-label={`First rows of ${label}`}>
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
                {row.map((cell, c) => {
                  const num = isNumeric(preview.columns[c].dataType);
                  return cell === null ? (
                    <td key={c} className={num ? "blank num" : "blank"}>
                      blank
                    </td>
                  ) : (
                    <td key={c} className={num ? "num" : undefined}>
                      {cell}
                    </td>
                  );
                })}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </motion.section>
  );
}
