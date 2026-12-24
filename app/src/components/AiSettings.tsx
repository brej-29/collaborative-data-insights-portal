import { useEffect, useRef, useState } from "react";
import { api } from "../lib/api";
import type { AiSettings as Settings, AiStatus, AiUsage, Provider } from "../lib/types";

const providers: { value: Provider; label: string; detail: string }[] = [
  { value: "off", label: "Off", detail: "Notes and numbers only. Nothing is sent anywhere." },
  { value: "ollama", label: "Ollama on this computer", detail: "Free and private: nothing leaves this computer. Needs Ollama running." },
  { value: "openrouter", label: "OpenRouter account", detail: "Pay as you go from your OpenRouter credits, with a spend limit you set." },
  { value: "custom", label: "My own key", detail: "Any OpenAI-compatible service, billed by that service." },
];

const money = (n: number | null) => (n === null ? "no limit" : `$${n.toFixed(2)}`);

/** Where questions are sent. Keys go to the OS credential store; the page never keeps them. */
export function AiSettings({ onClose }: { onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [status, setStatus] = useState<AiStatus | null>(null);
  const [draft, setDraft] = useState<Settings>({ provider: "off", baseUrl: "", model: "" });
  const [key, setKey] = useState("");
  const [models, setModels] = useState<string[]>([]);
  const [limit, setLimit] = useState("5");
  const [usage, setUsage] = useState<AiUsage | null>(null);
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    dialog.current?.showModal();
    api.aiSettings().then((s) => {
      setStatus(s);
      setDraft(s.settings);
    }, (e) => setMessage(String(e)));
  }, []);

  useEffect(() => {
    setModels([]);
    setUsage(null);
    if (draft.provider === "off") return;
    // Models for a new address are listed after Save, so a saved key never goes to a half-typed address.
    if (draft.provider === "custom" && (status?.settings.provider !== "custom" || status.settings.baseUrl !== draft.baseUrl)) return;
    if (draft.provider === "openrouter" && !(status?.hasKey && status.settings.provider === "openrouter")) return;
    let live = true;
    api.aiModels(draft).then((m) => live && setModels(m), (e) => live && setMessage(String(e)));
    if (draft.provider === "openrouter") api.openrouterUsage().then((u) => live && setUsage(u), () => {});
    return () => {
      live = false;
    };
  }, [draft.provider, draft.baseUrl, status]);

  async function run(work: () => Promise<AiStatus>, done: string) {
    setBusy(true);
    setMessage("");
    try {
      const s = await work();
      setStatus(s);
      setDraft(s.settings);
      setKey("");
      setMessage(done);
    } catch (e) {
      setMessage(String(e));
    } finally {
      setBusy(false);
    }
  }

  const signedIn = status?.hasKey && status.settings.provider === "openrouter";
  // A new address is saved first (with its key) so its models can be listed.
  const needsModel = draft.provider !== "off" && draft.provider !== "custom" && !draft.model;

  return (
    <dialog ref={dialog} className="tile settings" onClose={onClose} aria-labelledby="ai-title">
      <form
        className="check"
        onSubmit={(e) => {
          e.preventDefault();
          run(() => api.saveAiSettings(draft, draft.provider === "custom" && key ? key : undefined), "Saved.");
        }}
      >
        <div className="note__top">
          <h2 id="ai-title">Asking questions</h2>
          <button type="button" className="link-btn" onClick={() => dialog.current?.close()}>
            Close
          </button>
        </div>
        <p className="muted">
          Ledgerlight works out every number itself. The AI only reads your question and puts the answer into words. It is
          sent the column names, the names in columns you have not marked private, and the figures for your answer. Never
          your rows.
        </p>

        <fieldset className="check__row" disabled={busy}>
          <legend>Where to send questions</legend>
          <div className="check__choices" style={{ flexDirection: "column" }}>
            {providers.map((p) => (
              <label key={p.value} className="choice">
                <input
                  type="radio"
                  name="provider"
                  checked={draft.provider === p.value}
                  onChange={() => setDraft({ ...draft, provider: p.value, model: p.value === status?.settings.provider ? status.settings.model : "" })}
                />
                <span>
                  {p.label}
                  <small style={{ display: "block", marginLeft: 0 }}>{p.detail}</small>
                </span>
              </label>
            ))}
          </div>
        </fieldset>

        {draft.provider === "openrouter" && (
          <div className="check__row">
            <span>
              OpenRouter
              <small>{signedIn ? "Signed in. The key is kept in your computer's credential store." : "You approve the key and its spend limit on OpenRouter's page."}</small>
            </span>
            <div style={{ display: "grid", gap: 8 }}>
              {usage && (
                <div className="muted" role="status">
                  Limit {money(usage.limit)}
                  {usage.remaining !== null && ` · ${money(usage.remaining)} left`}
                  {usage.usedThisMonth !== null && ` · $${usage.usedThisMonth.toFixed(2)} used this month`}
                </div>
              )}
              <label className="muted" style={{ display: "flex", alignItems: "center", gap: 8 }}>
                Spend limit in US dollars
                <input className="field" inputMode="decimal" value={limit} onChange={(e) => setLimit(e.target.value)} style={{ width: 90 }} />
              </label>
              <button
                type="button"
                className="btn btn--ghost"
                disabled={busy}
                onClick={() => {
                  const n = Number(limit);
                  run(() => api.openrouterSignIn(Number.isFinite(n) && n > 0 ? n : null), "Signed in to OpenRouter. Now choose a model.");
                  setMessage("Finish signing in on the OpenRouter page that just opened in your browser.");
                }}
              >
                {signedIn ? "Sign in again with a new limit" : "Sign in with OpenRouter"}
              </button>
            </div>
          </div>
        )}

        {draft.provider === "custom" && (
          <>
            <label className="check__row">
              <span>
                Service address
                <small>For example https://api.openai.com/v1</small>
              </span>
              <input className="field" value={draft.baseUrl} onChange={(e) => setDraft({ ...draft, baseUrl: e.target.value.trim() })} />
            </label>
            <label className="check__row">
              <span>
                Key
                <small>{status?.hasKey && status.settings.provider === "custom" && status.settings.baseUrl === draft.baseUrl ? "A key is saved. Type a new one to replace it." : "Kept in your computer's credential store. Save, then pick a model."}</small>
              </span>
              <input className="field" type="password" autoComplete="off" value={key} onChange={(e) => setKey(e.target.value)} />
            </label>
          </>
        )}

        {draft.provider !== "off" && (
          <label className="check__row">
            <span>
              Model
              <small>{draft.provider === "ollama" ? "One you have pulled with Ollama" : "As the service names it"}</small>
            </span>
            <input className="field" list="ai-models" value={draft.model} onChange={(e) => setDraft({ ...draft, model: e.target.value.trim() })} />
            <datalist id="ai-models">
              {models.map((m) => (
                <option key={m} value={m} />
              ))}
            </datalist>
          </label>
        )}

        <div className="check__foot">
          <span role="status">{message}</span>
          <button className="btn" disabled={busy || needsModel || (draft.provider === "openrouter" && !signedIn)}>
            Save
          </button>
        </div>
      </form>
    </dialog>
  );
}
