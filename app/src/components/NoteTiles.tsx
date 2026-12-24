import { motion } from "motion/react";
import { Fragment, useState } from "react";
import { api } from "../lib/api";
import { buildNote, howIGotThis, periodSpan, readable, type NoteText } from "../lib/note";
import { amount, percent, signedAmount } from "../lib/story";
import type { Breakdown, Check, Note } from "../lib/types";
import { tiles } from "./tiles";

export function Highlighted({ segments }: { segments: NoteText["segments"] }) {
  return (
    <>
      {segments.map(({ text, highlight }, i) => (highlight ? <mark key={i}>{text}</mark> : <Fragment key={i}>{text}</Fragment>))}
    </>
  );
}

/** The note for one period, with steps to earlier and later ones. */
export function NoteTiles({ dataset, latest, check }: { dataset: string; latest: Note; check: Check }) {
  const [note, setNote] = useState(latest);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const text = buildNote(note, check.meaning.measure);
  const working = howIGotThis(note, check);

  async function open(period: string) {
    setBusy(true);
    setMessage("");
    try {
      const next = await api.note(dataset, period);
      if (next) setNote(next);
    } catch (e) {
      setMessage(`Could not open that ${note.grain}: ${String(e)}`);
    } finally {
      setBusy(false);
    }
  }

  async function saveCsv() {
    setBusy(true);
    setMessage("");
    try {
      if (await api.saveNoteCsv(dataset)) setMessage("CSV saved");
    } catch (e) {
      setMessage(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function copy() {
    try {
      await navigator.clipboard.writeText([text.headline, ...text.details, ...text.asides, working].join("\n"));
      setMessage("Copied");
    } catch {
      setMessage("Could not copy. Select the text instead.");
    }
    setTimeout(() => setMessage(""), 2500);
  }

  const step = (to: string | null, label: string, arrow: string) => (
    <button
      className="chip chip--outline chip--button step"
      // aria-disabled keeps keyboard focus on the button while the next note loads.
      aria-disabled={!to || busy}
      onClick={() => to && !busy && open(to)}
      aria-label={label}
      title={label}
    >
      {arrow}
    </button>
  );

  return (
    <>
      <motion.section className="tile tile--full note" variants={tiles} initial="hidden" animate="shown" custom={0}>
        <div className="note__top">
          <div className="note__nav">
            {step(note.earlier, `Earlier ${note.grain}`, "←")}
            {step(note.later, `Later ${note.grain}`, "→")}
            <span className="mono-label" aria-live="polite">
              {note.later ? "" : `Latest full ${note.grain} · `}
              {periodSpan(note)}
              {note.grain === "week" && ` ${note.periodEnd.slice(0, 4)}`}
            </span>
          </div>
          <div className="note__nav no-print">
            <span className="muted" role="status">
              {message}
            </span>
            <button className="chip chip--outline chip--button" onClick={copy}>
              Copy note
            </button>
            <button className="chip chip--outline chip--button" onClick={() => window.print()}>
              Print or save as PDF
            </button>
            <button className="chip chip--outline chip--button" disabled={busy} onClick={saveCsv}>
              Save as CSV
            </button>
          </div>
        </div>
        <h2 className="story__headline">
          <Highlighted segments={text.segments} />
        </h2>
        {text.details.map((d) => (
          <p className="story__detail" key={d}>
            {d}
          </p>
        ))}
        {text.asides.length > 0 && (
          <ul className="health">
            {text.asides.map((a) => (
              <li key={a}>
                <span className="dot" aria-hidden="true" />
                <span>{a}</span>
              </li>
            ))}
          </ul>
        )}
        <details className="note__how">
          <summary>How I got this</summary>
          <p>{working}</p>
        </details>
      </motion.section>
      {note.breakdowns.length > 0 && <CompareTile note={note} />}
    </>
  );
}

/** Each category this period against its usual level. The bar is now, the line is usual. */
function CompareTile({ note }: { note: Note }) {
  const [picked, setPicked] = useState<string | null>(null);
  const shown: Breakdown =
    note.breakdowns.find((b) => b.column === (picked ?? note.driverColumn)) ?? note.breakdowns[0];
  const max = Math.max(...shown.parts.flatMap((p) => [Math.abs(p.now), Math.abs(p.typical)]), 1e-9);
  const width = (v: number) => `${(Math.max(0, v) / max) * 100}%`;
  return (
    <motion.section className="tile tile--full" variants={tiles} initial="hidden" animate="shown" custom={1}>
      <div className="note__top">
        <h2>Compared with a normal {note.grain}</h2>
        {note.breakdowns.length > 1 && (
          <label className="chip chip--outline no-print">
            <span>By</span>
            <select className="plain-select" value={shown.column} onChange={(e) => setPicked(e.target.value)}>
              {note.breakdowns.map((b) => (
                <option key={b.column} value={b.column}>
                  {readable(b.column)}
                </option>
              ))}
            </select>
          </label>
        )}
      </div>
      <table className="compare">
        <thead>
          <tr>
            <th scope="col">{readable(shown.column)}</th>
            <th scope="col" className="compare__bar-cell">
              <span className="visually-hidden">Size</span>
            </th>
            <th scope="col">This {note.grain}</th>
            <th scope="col">Usual</th>
            <th scope="col">Difference</th>
          </tr>
        </thead>
        <tbody>
          {shown.parts.map((p) => {
            const change = p.now - p.typical;
            return (
              <tr key={p.category}>
                <th scope="row">{p.category}</th>
                <td className="compare__bar-cell">
                  <div className="compare__track" aria-hidden="true">
                    <div className="compare__bar" style={{ width: width(p.now) }} />
                    <div className="compare__usual" style={{ left: width(p.typical) }} />
                  </div>
                </td>
                <td>{amount(p.now)}</td>
                <td>{amount(p.typical)}</td>
                <td>
                  {signedAmount(change)}
                  {p.typical > 0 && change !== 0 && <span className="muted"> {percent(change / p.typical, true)}</span>}
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
      <span className="muted compare__foot">
        Bar: this {note.grain}. Line: usual level, the average of the {note.typicalPeriods} full {note.grain}s before it.
        {shown.more > 0 && ` ${shown.more} more with smaller changes are not shown.`}
      </span>
    </motion.section>
  );
}
