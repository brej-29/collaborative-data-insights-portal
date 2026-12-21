import { motion } from "motion/react";
import { useRef, useState } from "react";
import { api } from "../lib/api";
import { formatWhole } from "../lib/format";
import { readable, reportLines } from "../lib/note";
import type { Check, DatasetInfo, MeasureChoice, Meaning } from "../lib/types";

const NONE = "";
const measureKey = (m: MeasureChoice) => JSON.stringify(m, ["type", "column", "price", "quantity"]);

/** "Check what this means": the app proposes, the owner confirms. Nothing here changes the imported rows. */
export function CheckPanel({
  dataset,
  initial,
  onDone,
  onCancel,
}: {
  dataset: DatasetInfo;
  initial: Check;
  onDone: () => void;
  onCancel?: () => void;
}) {
  const [check, setCheck] = useState(initial);
  const [meaning, setMeaning] = useState(initial.meaning);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [pending, setPending] = useState(0);
  const latest = useRef(0);
  // Every column that started out private or comparable stays listed, so a choice can be reversed.
  const [people] = useState(() => [...new Set([...initial.categoryOptions, ...initial.meaning.personal])]);

  async function change(patch: Partial<Meaning>) {
    const next = { ...meaning, ...patch };
    const turn = ++latest.current;
    setMeaning(next);
    setPending((n) => n + 1);
    setError(null);
    try {
      const result = await api.tryMeaning(dataset.name, next);
      if (turn === latest.current) setCheck(result);
    } catch (e) {
      if (turn === latest.current) setError(String(e));
    } finally {
      setPending((n) => n - 1);
    }
  }

  async function confirm() {
    setSaving(true);
    try {
      await api.confirmMeaning(dataset.name, meaning);
      onDone();
    } catch (e) {
      setError(String(e));
      setSaving(false);
    }
  }

  const measures = measureOptions(initial);
  const statusOptions = [...new Set([initial.meaning.statusColumn, meaning.statusColumn, ...initial.categoryOptions, ...check.categoryOptions])]
    .filter((c): c is string => c !== null);
  const lines = reportLines(check);
  const toggle = (list: string[], value: string) => (list.includes(value) ? list.filter((v) => v !== value) : [...list, value]);

  return (
    <motion.form
      className="tile check"
      initial={{ opacity: 0, y: 16 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ type: "spring", stiffness: 170, damping: 22 }}
      onSubmit={(e) => {
        e.preventDefault();
        if (!saving && !pending && !error) confirm();
      }}
    >
      <div>
        <h2>Is this what your file means?</h2>
        <p className="muted">
          These are my best guesses. Change anything that looks wrong: you can come back to this at any time, and your file
          is never altered.
        </p>
      </div>

      <label className="check__row">
        <span>
          When did it happen?
          <small>The date each row belongs to</small>
        </span>
        <select disabled={saving} value={meaning.dateColumn ?? NONE} onChange={(e) => change({ dateColumn: e.target.value || null })}>
          {check.dateOptions.map((c) => (
            <option key={c} value={c}>
              {readable(c)}
            </option>
          ))}
          <option value={NONE}>There is no date</option>
        </select>
      </label>

      {check.dateAmbiguous && (
        <fieldset className="check__row" disabled={saving}>
          <legend>
            In this file, what is 5/1/2026?
            <small>The dates could be read either way</small>
          </legend>
          <div className="check__choices">
            <Choice type="radio" name="order" checked={meaning.dayFirst} onChange={() => change({ dayFirst: true })}>
              5 January
            </Choice>
            <Choice type="radio" name="order" checked={!meaning.dayFirst} onChange={() => change({ dayFirst: false })}>
              May 1
            </Choice>
          </div>
        </fieldset>
      )}

      <label className="check__row">
        <span>
          What should I measure?
          <small>The number you care about most</small>
        </span>
        <select disabled={saving} value={measureKey(meaning.measure)} onChange={(e) => change({ measure: JSON.parse(e.target.value) })}>
          {measures.map(([value, text]) => (
            <option key={value} value={value}>
              {text}
            </option>
          ))}
        </select>
      </label>

      {statusOptions.length > 0 && (
        <label className="check__row">
          <span>
            Which column shows cancelled or refunded rows?
            <small>So they are not counted as business done</small>
          </span>
          <select
            disabled={saving}
            value={meaning.statusColumn ?? NONE}
            onChange={(e) => {
              const column = e.target.value;
              change({
                statusColumn: column || null, excludedValues: [],
                categories: meaning.categories.filter((c) => c !== column),
                personal: meaning.personal.filter((c) => c !== column),
              });
            }}
          >
            <option value={NONE}>None of them</option>
            {statusOptions.map((c) => (
              <option key={c} value={c}>
                {readable(c)}
              </option>
            ))}
          </select>
        </label>
      )}

      {meaning.statusColumn && check.statusValues.length > 0 && (
        <fieldset className="check__row" disabled={saving}>
          <legend>
            Leave out rows marked
            <small>Ticked rows are not counted</small>
          </legend>
          <div className="check__choices">
            {check.statusValues.map((v) => (
              <Choice
                key={v.value}
                type="checkbox"
                checked={meaning.excludedValues.includes(v.value)}
                onChange={() => change({ excludedValues: toggle(meaning.excludedValues, v.value) })}
              >
                {v.value || "blank"} <small>{formatWhole(v.rows)}</small>
              </Choice>
            ))}
          </div>
        </fieldset>
      )}

      {people.length > 0 && (
        <fieldset className="check__row" disabled={saving}>
          <legend>
            Which columns are private?
            <small>Names and contact details never appear in explanations</small>
          </legend>
          <div className="check__choices">
            {people
              .filter((c) => c !== meaning.statusColumn)
              .map((c) => (
                <Choice
                  key={c}
                  type="checkbox"
                  checked={meaning.personal.includes(c)}
                  onChange={() => {
                    const personal = toggle(meaning.personal, c);
                    const hide = personal.includes(c);
                    const canCompare = check.categoryOptions.includes(c);
                    change({
                      personal,
                      categories: hide ? meaning.categories.filter((x) => x !== c) : canCompare ? [...meaning.categories, c] : meaning.categories,
                    });
                  }}
                >
                  {readable(c)}
                </Choice>
              ))}
          </div>
        </fieldset>
      )}

      {check.duplicateRows > 0 && (
        <fieldset className="check__row" disabled={saving}>
          <legend>
            Repeated rows
            <small>Two identical sales can be real, so this is off unless you say so</small>
          </legend>
          <div className="check__choices">
            <Choice
              type="checkbox"
              checked={meaning.removeDuplicates}
              onChange={() => change({ removeDuplicates: !meaning.removeDuplicates })}
            >
              Count {formatWhole(check.duplicateRows)} exact {check.duplicateRows === 1 ? "copy" : "copies"} only once
            </Choice>
          </div>
        </fieldset>
      )}

      {lines.length > 0 && (
        <ul className="health" aria-label="While reading the file">
          {lines.map((l) => (
            <li key={l}>
              <span className="dot" aria-hidden="true" />
              <span>{l}</span>
            </li>
          ))}
        </ul>
      )}

      {error && <p role="alert">That choice does not work for this file: {error}</p>}

      <div className="check__foot">
        <span role="status">
          Using {formatWhole(check.rowsUsed)} of {formatWhole(check.rowsTotal)} rows
        </span>
        {onCancel && (
          <button type="button" className="btn btn--ghost" disabled={saving} onClick={onCancel}>
            Keep as it was
          </button>
        )}
        <button className="btn" disabled={saving || pending > 0 || error !== null}>
          {saving ? "Working it out…" : "That’s right, show my note"}
        </button>
      </div>
    </motion.form>
  );
}

function Choice({
  type,
  name,
  checked,
  onChange,
  children,
}: {
  type: "radio" | "checkbox";
  name?: string;
  checked: boolean;
  onChange: () => void;
  children: React.ReactNode;
}) {
  return (
    <label className="choice">
      <input type={type} name={name} checked={checked} onChange={onChange} />
      <span>{children}</span>
    </label>
  );
}

function measureOptions(check: Check): [string, string][] {
  const out = new Map<string, string>();
  const add = (m: MeasureChoice, text: string) => out.set(measureKey(m), text);
  const product = (price: string, quantity: string) =>
    add({ type: "product", price, quantity }, `Sales: ${readable(price)} times ${readable(quantity)}`);
  if (check.meaning.measure.type === "product") {
    product(check.meaning.measure.price, check.meaning.measure.quantity);
  }
  const words = (c: string) => c.replace(/([a-z])([A-Z])/g, "$1 $2").toLowerCase().split(/[^a-z0-9]+/);
  const prices = check.amountOptions.filter((c) => words(c).some((w) => ["price", "rate", "cost"].includes(w)));
  const quantities = check.amountOptions.filter((c) => words(c).some((w) => ["qty", "quantity", "units"].includes(w)));
  for (const price of prices) {
    for (const quantity of quantities) if (price !== quantity) product(price, quantity);
  }
  for (const column of check.amountOptions) add({ type: "sum", column }, `Total ${readable(column)}`);
  for (const column of check.amountOptions) add({ type: "average", column }, `Average ${readable(column)}`);
  add({ type: "count" }, "How many rows there are");
  return [...out];
}
