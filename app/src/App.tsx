import { AnimatePresence, MotionConfig, motion } from "motion/react";
import { useCallback, useEffect, useState } from "react";
import { AiSettings } from "./components/AiSettings";
import { DatasetView } from "./components/DatasetView";
import { EmptyState } from "./components/EmptyState";
import { PlusIcon } from "./components/Icons";
import { Rail, type Theme } from "./components/Rail";
import { api, inDesktop } from "./lib/api";
import { formatWhole } from "./lib/format";
import type { DatasetInfo } from "./lib/types";

function initialTheme(): Theme {
  const saved = localStorage.getItem("ledgerlight.theme");
  if (saved === "light" || saved === "dark") return saved;
  return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

export function App() {
  const [theme, setTheme] = useState<Theme>(initialTheme);
  const [datasets, setDatasets] = useState<DatasetInfo[] | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [fatal, setFatal] = useState<string | null>(null);
  const [pending, setPending] = useState(0);
  const busy = pending > 0;
  const [dragging, setDragging] = useState(false);
  const [toast, setToast] = useState<string | null>(null);
  const [removing, setRemoving] = useState(false);
  const [settings, setSettings] = useState(false);

  useEffect(() => setRemoving(false), [selected]);

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    localStorage.setItem("ledgerlight.theme", theme);
    api.setTitleBar(theme === "dark").catch(() => {}); // cosmetic
  }, [theme]);

  useEffect(() => {
    api
      .listDatasets()
      .then((list) => {
        setDatasets(list);
        if (list.length) setSelected(list[list.length - 1].name);
      })
      .catch((e) => setFatal(String(e)));
  }, []);

  useEffect(() => {
    if (!toast) return;
    const t = setTimeout(() => setToast(null), 5000);
    return () => clearTimeout(t);
  }, [toast]);

  const importPaths = useCallback(async (paths: string[]) => {
    if (!paths.length) return;
    setPending((n) => n + 1);
    try {
      const results = await api.importFiles(paths);
      const ok = results.flatMap((r) => ("Ok" in r ? [r.Ok] : []));
      const failed = results.flatMap((r) => ("Err" in r ? [r.Err] : []));
      const list = await api.listDatasets();
      setDatasets(list);
      if (ok.length) setSelected(ok[ok.length - 1].name);
      if (failed.length) setToast(`Could not read ${failed.length === 1 ? "a file" : `${failed.length} files`}: ${failed[0]}`);
    } catch (e) {
      setToast(`Import failed: ${String(e)}`);
    } finally {
      setPending((n) => n - 1);
    }
  }, []);

  useEffect(() => {
    let off: (() => void) | undefined;
    let cancelled = false;
    api.onFileDrop({ over: setDragging, drop: importPaths }).then((unlisten) => {
      if (cancelled) unlisten();
      else off = unlisten;
    });
    return () => {
      cancelled = true;
      off?.();
    };
  }, [importPaths]);

  async function remove(name: string) {
    setRemoving(false);
    setPending((n) => n + 1);
    try {
      await api.removeDataset(name);
      const list = await api.listDatasets();
      setDatasets(list);
      setSelected((current) => current === name ? list.at(-1)?.name ?? null : current);
    } catch (e) {
      setToast(`Could not remove it: ${String(e)}`);
    } finally {
      setPending((n) => n - 1);
    }
  }

  async function example() {
    setPending((n) => n + 1);
    try {
      const added = await api.importExample();
      setDatasets(await api.listDatasets());
      setSelected(added.name);
    } catch (e) {
      setToast(`Could not load the example: ${String(e)}`);
    } finally {
      setPending((n) => n - 1);
    }
  }

  const pick = async () => importPaths(await api.pickFiles());
  const current = datasets?.find((d) => d.name === selected) ?? null;

  return (
    <MotionConfig reducedMotion="user">
      <div className="shell">
        <div className="shell__glow" />
        <Rail theme={theme} onToggleTheme={() => setTheme(theme === "dark" ? "light" : "dark")} onSettings={() => setSettings(true)} />
        <main className="main">
          {fatal ? (
            <section className="tile" role="alert" style={{ margin: "auto", maxWidth: 560 }}>
              <h2>Ledgerlight could not open your saved data.</h2>
              <p className="story__detail">{fatal}</p>
              <p className="story__detail">
                Your original spreadsheets are safe. Restart the computer and try again. If it still fails, move the file
                named above somewhere else and Ledgerlight will start fresh.
              </p>
            </section>
          ) : datasets === null ? null : datasets.length === 0 || !current ? (
            <EmptyState busy={busy} onPick={pick} onExample={example} />
          ) : (
            <>
              <header className="topbar">
                <h1 className="topbar__title">{current.label}</h1>
                <span className="chip">{formatWhole(current.rows)} rows</span>
                <div style={{ flex: 1 }} />
                {datasets.length > 1 && (
                  <label className="chip chip--outline">
                    <span className="visually-hidden">Dataset</span>
                    <select
                      value={current.name}
                      onChange={(e) => setSelected(e.target.value)}
                      style={{ border: 0, background: "transparent", color: "inherit", font: "inherit" }}
                    >
                      {datasets.map((d) => (
                        <option key={d.name} value={d.name}>
                          {d.label}
                        </option>
                      ))}
                    </select>
                  </label>
                )}
                <button className="chip chip--outline chip--button" onClick={pick} disabled={busy}>
                  <PlusIcon /> {busy ? "Reading…" : "Add data"}
                </button>
                {removing ? (
                  <span className="chip chip--outline" role="group" aria-label="Remove this data?">
                    Remove from Ledgerlight? Your file stays.
                    <button className="link-btn" disabled={busy} onClick={() => remove(current.name)}>
                      Remove
                    </button>
                    <button className="link-btn" onClick={() => setRemoving(false)} autoFocus>
                      Keep
                    </button>
                  </span>
                ) : (
                  <button className="chip chip--outline chip--button" onClick={() => setRemoving(true)} disabled={busy}>
                    Remove
                  </button>
                )}
                {!inDesktop && <span className="chip">Browser preview · sample data</span>}
              </header>
              <DatasetView key={current.name} dataset={current} onSettings={() => setSettings(true)} onRowsAdded={(name, rows) =>
                setDatasets((list) => list?.map((d) => d.name === name ? { ...d, rows: d.rows + rows } : d) ?? null)
              } />
            </>
          )}
        </main>
      </div>
      {settings && <AiSettings onClose={() => setSettings(false)} />}
      <AnimatePresence>
        {dragging && (
          <motion.div
            className="drop-overlay"
            initial={{ opacity: 0, scale: 0.98 }}
            animate={{ opacity: 1, scale: 1 }}
            exit={{ opacity: 0, scale: 0.98 }}
            transition={{ duration: 0.18 }}
          >
            Drop to add it to your workspace
          </motion.div>
        )}
        {toast && (
          <motion.div
            className="toast"
            role="status"
            initial={{ opacity: 0, y: 12 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: 12 }}
          >
            {toast}
          </motion.div>
        )}
      </AnimatePresence>
    </MotionConfig>
  );
}
