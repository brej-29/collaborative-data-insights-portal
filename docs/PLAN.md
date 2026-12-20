# Ledgerlight: rebuild plan

> **Superseded where they differ by [PRODUCT_PLAN.md](PRODUCT_PLAN.md) (draft, 2026-12-20).**

Date: 2026-12-10. Working name "Ledgerlight" (rename freely). Builds on [RESEARCH.md](RESEARCH.md).

## 1. What we are building

A desktop app (Windows `.exe`/`.msi` first; macOS and Linux come almost free) that turns a spreadsheet into answers
someone without Excel skills can read:

1. **Drop in** a CSV/XLSX. It is profiled and checked for problems in seconds, all on the user's machine.
2. **Fix** problems with one-click, previewable, undoable fixes (dates, blanks, duplicates, outliers, units).
   Fixes are saved as a *recipe* that is replayed on next month's file.
3. **Ask** in plain English. Each answer has, in this order: a one-sentence answer, the right chart, a short "why"
   breakdown, and "how I got this" (steps in plain words, plus the query for people who want it).
4. **Pin** answers to boards. Boards refresh when the data is replaced.
5. **Comment** on a board, an answer or a single data point ("Riverside was closed that week"). Comments travel with the
   board and later become the base for multi-user collaboration.

Users: small-business owners and people who struggle with spreadsheets and dense numbers. Also a portfolio piece, so
the engineering has to stand up to review (tests, an evaluation set, clean architecture).

Non-goals for v1: multi-user sync, cloud hosting, database connectors, mobile.

## 2. Stack decision

| Option | Installer size | Startup/RAM | Data engine | Verdict |
|---|---|---|---|---|
| **Rust + Tauri 2 + React** | small (system WebView2, roughly a few MB to tens of MB, plus DuckDB) | low | DuckDB in-process via `duckdb` crate (`bundled`) | **Chosen** |
| Java + Spring + JavaFX/Electron | large (bundled JRE, ~80–200 MB) | slow JVM start | DuckDB JDBC | Familiar, but heavy for a desktop app |
| Python + Electron/PyInstaller | large, fragile packaging | slow | duckdb-python | Fastest to prototype, worst to ship as an `.exe` |

Why Rust/Tauri:
- One installer, no runtime for the user to install, fast start, low memory. Sources disagree on exact sizes
  (1 MB to 57 MB for Tauri against 85 MB to 323 MB for Electron), but every comparison favours Tauri
  ([1](https://tech-insider.org/tauri-vs-electron-desktop-app-framework-2026/), [2](https://www.digitalapplied.com/blog/desktop-apps-web-stack-tauri-electron-deno-wails-2026), [3](https://betterstack.com/community/guides/scaling-nodejs/tauri-vs-electron-vs-deno-vs-electrobun/)).
- DuckDB embeds directly; the `bundled` feature compiles it from source, so nothing extra is needed on the machine
  ([docs](https://duckdb.org/docs/current/clients/rust/troubleshoot.html)). Known Windows gotcha: the bundled build may
  need a link to `rstrtmgr.lib` (Restart Manager). Verify in the M0 spike.
- The web UI layer gives full control over motion and visuals, which a native toolkit would not.
- It is a stronger portfolio story than another Spring app, and it still reuses the React skills from v1.

Risks: Rust learning curve; WebView2 rendering differences on old Windows 10 (bundle the WebView2 bootstrapper);
DuckDB build time in CI (cache it).

## 3. Architecture

```
┌──────────────────────── React UI (Vite, TS) ────────────────────────┐
│  Ask · Answer cards · Boards · Data health · Comments · Settings    │
│  Motion (motion.dev) for orchestration · custom SVG charts (d3-*)   │
└───────────────▲─────────────── Tauri IPC (typed commands, events) ──┘
                │
┌───────────────┴──────────────── Rust core ───────────────────────────┐
│ ingest     CSV/XLSX (calamine) → DuckDB tables, type inference       │
│ profile    column stats, issue detectors → Issue[]                   │
│ recipe     cleaning steps as data; preview, apply, undo, replay      │
│ ask        question → plan → SQL → validate → run → explain → chart  │
│ llm        provider trait: Ollama, OpenAI-compatible, Anthropic, …   │
│ boards     boards, cards, layouts                                    │
│ notes      comments anchored to board/card/datum                     │
│ store      app state in SQLite (rusqlite); secrets in OS keychain    │
└──────────────────────────────────────────────────────────────────────┘
      DuckDB file per workspace (data)      SQLite (app state)
```

Workspace = a folder (or a single `.ledger` file later) with the data, recipes, boards and comments. It is easy to back
up and to share by hand, which is the first step towards collaboration.

### The "ask" pipeline (where trust is won or lost)
1. **Context**: schema, column profiles, a few sample values per column, glossary the user taught it ("rev" = revenue).
   No raw rows go to a cloud model unless the user allows it. Show this clearly in settings.
2. **Plan + SQL**: the model returns structured JSON (intent, SQL, chart hint). Use DuckDB dialect.
3. **Validate**: parse the SQL with DuckDB's `json_serialize_sql`, allow `SELECT` only, run on a read-only connection with
   external access off, a row limit and a timeout. On error, send the error back to the model once to repair the query.
4. **Run** in DuckDB.
5. **Explain**: the model gets only the (small, aggregated) result and writes the one-sentence answer and the "why".
   **Every number in the text is checked against the result**; if one does not match, the text is regenerated or the
   number is replaced. This is the feature that makes it safe for people who can't check numbers themselves.
6. **Chart**: rules choose the chart from the result's shape (time series → line, parts of a whole → bar, not pie, etc.);
   the model's hint can only pick among valid options.
7. **Steps**: "how I got this" is generated from the SQL plan in plain words, with the SQL behind a toggle.

### Model-agnostic LLM layer
- Trait `LlmProvider { complete_json(schema, messages) }` with adapters for Ollama (local), any OpenAI-compatible
  endpoint (OpenAI, OpenRouter, LM Studio, llama.cpp server), and Anthropic.
- Candidate crate: [`genai`](https://docs.rs/crate/genai) (25+ providers including Ollama and Anthropic). Wrap it behind
  our own trait so we can swap it.
- API keys go in the OS keychain (`keyring` crate), never in files, never in the UI bundle (fixes the v1 leak).
- First-run picks: "Use a local model (private, free, slower)" or "Use an API key (faster, smarter)". Detect a running
  Ollama automatically and offer to pull a recommended model.
- **Evaluation set**: about 40 questions over 3 sample datasets with expected results, run in CI against a mocked
  provider and on demand against real models. Report accuracy per model. This is also a strong portfolio artifact.

### Comments now, collaboration later
- Comment = `{id (ULID), anchor, author, body, created_at, updated_at, resolved}`; anchor =
  `board/card` or `board/card/datum` (datum = a stable key like `month=2026-03`, not a pixel position, so it survives
  refreshes).
- v1 is single-user with a local "author" name. Export/import a board with its comments.
- Later: a CRDT document per board (Automerge has a Rust core, Yjs has `yrs`) synced through a small relay server.
  Using ULIDs and anchors on stable keys now keeps that door open. No server work until v2.

## 4. UI and motion principles

Chosen direction: Lumen (C's structure with A's light and motion). Principles:
- **Words first, chart second.** The answer is a sentence a 12-year-old can read; highlighted numbers are clickable and
  point to the part of the chart they come from.
- **One orchestrated reveal per answer**: question settles → sentence appears → chart draws → breakdown grows → notes
  arrive. About 1.5 s in total, interruptible, and turned off under `prefers-reduced-motion`.
- Custom SVG charts (d3-scale/d3-shape + Motion), not a stock chart library, so the charts animate and annotate the way
  the design needs.
- Honest charts: bars start at zero; at most one highlight colour per chart; annotations in plain words on the chart.
- Accessibility: 4.5:1 contrast, keyboard everything, screen-reader text for every chart (the answer sentence doubles
  as the chart's description).
- Fixes and AI actions are always previewable and undoable.

## 5. Milestones

| # | Goal | Done when |
|---|---|---|
| M0 | Spike: Tauri 2 + DuckDB (`bundled`) + React builds an `.exe` on Windows via GitHub Actions | Installer runs on a clean Windows VM and queries a CSV |
| M1 | Ingest + profile + data health + **automatic story** (trend, biggest move and its driver, written up in plain sentences, big animated chart) | Drop a CSV with dates, see what changed and why without asking |
| M2 | Cleaning recipes with preview/undo/replay | Replace the file, recipe re-applies |
| M3 | LLM layer + ask pipeline + number check + eval set | ≥80% on eval set with one API model; local model result reported |
| M4 | Answer cards + charts + motion system | Design direction implemented end to end |
| M5 | Boards + comments on cards and data points | Pin, refresh on new data, comment, export/import |
| M6 | Polish + release | Signed installer, onboarding, sample datasets, demo video, README |

v2 ideas: sync server and real-time multi-user boards, scheduled refresh from a watched folder, PDF export of a board,
database/Google Sheets connectors, plugin system around D (Metabase/Superset) only if a clear need appears.

## 6. What happens to v1

Move the existing `frontend/` and `backend/` into `legacy/` when M0 starts, so the history stays but the repo
reflects the new app. Reused ideas: the chart-suggestion prompt, the column summary logic, the chart-type set.

## 7. Decisions

1. Design direction: **Lumen**, a mix of C (tiles, chunky type, sticky notes, ask dock) with A (glow, mono labels,
   drawn line chart, dark theme). One component set with light and dark token sets. Mockups: `docs/design/Lumen*.dc.html`.
2. Name: "Ledgerlight" (working name, still open).
3. Rust + Tauri 2 confirmed; v1 moved to `legacy/`. M0 started.
