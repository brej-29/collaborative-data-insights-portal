import { motion } from "motion/react";
import { useState } from "react";
import { api } from "../lib/api";
import { formatWhole } from "../lib/format";
import { readable } from "../lib/note";
import type { AskAnswer, AskOutcome } from "../lib/types";
import { tiles } from "./tiles";

const amount = (n: number | null) => (n === null ? "none" : n.toLocaleString(undefined, { maximumFractionDigits: 2 }));

/** The request in words, so the owner can see what was actually computed. */
export function describe(a: AskAnswer): string {
  const r = a.request;
  const parts = [`${a.measure} from ${r.from} to ${r.to}`];
  for (const f of r.filters) parts.push(`only ${readable(f.column)} ${f.values.join(" or ")}`);
  if (r.split_by) parts.push(`split by ${readable(r.split_by)}`);
  if (a.previous) parts.push(`compared with ${a.previous.from} to ${a.previous.to}`);
  return parts.join(", ") + ".";
}

export function AskTile({ dataset, order, onSettings }: { dataset: string; order: number; onSettings: () => void }) {
  const [question, setQuestion] = useState("");
  const [busy, setBusy] = useState(false);
  const [outcome, setOutcome] = useState<AskOutcome | null>(null);
  const [error, setError] = useState("");

  async function ask() {
    setBusy(true);
    setError("");
    setOutcome(null);
    try {
      setOutcome(await api.ask(dataset, question));
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  const a = outcome?.answer;
  return (
    <motion.section className="tile tile--full ask no-print" variants={tiles} initial="hidden" animate="shown" custom={order}>
      <span className="mono-label">Ask about this file</span>
      <form
        className="ask__form"
        onSubmit={(e) => {
          e.preventDefault();
          if (question.trim() && !busy) ask();
        }}
      >
        <input
          className="field"
          aria-label="Your question"
          placeholder="For example: how much sourdough did we sell in May?"
          value={question}
          onChange={(e) => setQuestion(e.target.value)}
        />
        <button className="btn" disabled={busy || !question.trim()}>
          {busy ? "Working it out…" : "Ask"}
        </button>
      </form>
      {error && (
        <p role="alert" className="muted">
          {error}{" "}
          {error.includes("Settings") && (
            <button type="button" className="link-btn" onClick={onSettings}>
              Open settings
            </button>
          )}
        </p>
      )}
      {outcome && (
        <div role="status">
          <h2 className="story__headline">{outcome.text}</h2>
          {!outcome.wordedByAi && <p className="muted">The AI's wording had a number that was not in the answer, so this is Ledgerlight's own sentence.</p>}
          <details className="note__how">
            <summary>How I got this</summary>
            {a && <p>Worked out by Ledgerlight: {describe(a)} {formatWhole(a.rows)} rows.</p>}
            {a && a.split.length > 0 && (
              <table className="compare">
                <thead>
                  <tr>
                    <th scope="col">{readable(a.request.split_by ?? "")}</th>
                    <th scope="col">{a.measure}</th>
                  </tr>
                </thead>
                <tbody>
                  {a.split.map((p) => (
                    <tr key={p.category}>
                      <th scope="row">{p.category}</th>
                      <td>{amount(p.value)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
            {a && (
              <p>
                Total {amount(a.value)}
                {a.previous && `; before: ${amount(a.previous.value)}`}.
              </p>
            )}
            {outcome.cost > 0 && <p>This answer cost ${outcome.cost.toFixed(4)}.</p>}
            <p>Exactly what was sent:</p>
            {outcome.sent.map((s, i) => (
              <pre key={i} className="ask__sent">
                {s}
              </pre>
            ))}
          </details>
        </div>
      )}
    </motion.section>
  );
}
