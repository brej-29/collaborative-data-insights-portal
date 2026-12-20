# Research: Reviving the Collaborative Data Insights Portal

Date: 2026-12-10. Status: research only, no code changed.

Evidence note: web research was done with search snippets, mostly vendor and dev blogs. Claims are marked
**[sourced]** (found in a source), **[code]** (verified in this repo) or **[judgment]** (my opinion).
Verify tool pricing and features before committing to a stack.

## 1. What the project is today [code]

A CSV-upload -> AI chart suggestion -> shared dashboard app.

| Layer | Stack |
|---|---|
| Frontend | React 19, CRA (`react-scripts` 5, deprecated), TS 4.9, Chart.js, Apollo, STOMP/SockJS |
| Backend | Spring Boot 3.3, Postgres, JPA, JWT, GraphQL, WebSocket (STOMP), opencsv |
| AI | Browser calls OpenRouter directly; prompt gets headers + 5 sample rows + column summary, returns 5 chart configs |
| Size | ~3.1k lines |

Working: signup/login, CSV upload, column summary/null warnings, 8 chart types, AI chart suggestions, save/load charts per dataset.
Per its own README, never finished: multi-user collaboration, drag/drop layout, export, Docker, data-cleaning actions.

Problems that block a "real, runnable local app" [code]:
- Needs Postgres and Redis (Redis is declared in `pom.xml`/properties but no Java code uses it); no Docker/compose, so setup is manual.
- `JwtUtil` hardcodes `SECRET_KEY = "your_secret_key_here"`.
- `PasswordPrinter` prints a bcrypt hash at every startup (debug leftover).
- OpenRouter key is a `REACT_APP_` var, so it is bundled into the browser JS. Fine locally, unsafe if hosted.
- The LLM only sees 5 rows and returns chart *configs*, not answers. It cannot answer a question about the data.
- Charts are aggregated client-side, and datasets are stored as JSON strings per row. Both will not scale past tens of thousands of rows.
- Data cleaning buttons are placeholders. "Collaboration" is the same user across tabs.
- Three transports (REST, GraphQL, STOMP) for a tiny domain.

Verdict [judgment]: the *idea* is still valid but the *product* is generic. "Upload CSV, get charts" is now a commodity. The
code is worth keeping as reference, not as a base. Spring/Postgres/Redis is heavy for something meant to run locally.

## 2. Landscape (2026)

- Open source BI: Metabase, Apache Superset, Lightdash (dbt-centric), Evidence (code-first, in Git). **[sourced]** Natural-language
  features are mixed: sources disagree on whether Metabase's AI is in the free tier; Superset's is mostly paid/managed (Preset);
  Wren AI is open-source NL-first but its free build was reported to have no UI.
  ([comparison](https://www.basedash.com/blog/best-open-source-bi-tools-compared-2026), [Preset](https://preset.io/blog/self-service-open-source-bi/),
  [NocoBase list](https://dev.to/nocobase/6-best-open-source-ai-tools-to-build-dashboards-4ild))
- These tools target teams with a warehouse and an analyst. They are heavy to set up for one person with a CSV. [judgment]
- Local/in-browser DuckDB + text-to-SQL is an active niche, all early and community-run **[sourced]**:
  [SQLRooms](https://foursquare.com/resources/blog/products/foursquare-introduces-sqlrooms/) (React framework, DuckDB, local LLM),
  [Duck-UI](https://github.com/caioricciuti/duck-ui) (MIT, WebLLM/Ollama/OpenAI), duckbake (Tauri + Ollama),
  [DuckDB-NSQL 7B](https://www.typingmind.com/self-hosted-ai/ollama/duckdb-nsql) (note: trained against old DuckDB syntax).
  These are mostly SQL-workbench-for-people-who-know-SQL, not for spreadsheet users, so the gap is UX, not tech.
- Not verified: current maintenance of the above; Metabase vs Evidence feature tiers.

## 3. Problems people actually have in this domain

Directional only; the sources are vendor blogs, and I found no rigorous survey on non-technical dashboard use.

1. **Spreadsheet errors are routine.** A May 2026 survey (1,003 US ops professionals, by a vendor) reports 53% hit errors weekly, 22% daily
   ([source](https://www.infoworld.com/article/3652609/5-ways-spreadsheets-kill-your-business.html) is a related piece; the survey figure came via search summary, so re-check it).
2. **Messy/inconsistent data** (mixed formats, no validation) and the struggle to import/structure it.
   ([KNIME](https://www.knime.com/blog/ten-common-issues-when-using-excel-for-data-operations), [Product Hunt thread](https://ship.producthunt.com/p/general/what-are-the-biggest-challenges-for-you-working-with-excel-and-csv-sheets))
3. **Joining a CSV with another source** is hard to do cleanly.
4. **Monthly reports rebuilt by hand** (paste new data into the same sheet).
   ([KNIME](https://www.knime.com/blog/spreadsheet-users-guide-to-data-mastery))
5. **Performance past ~100k+ rows** and thin built-in stats.
6. **Version confusion**: many copies of the same file, different numbers in different hands.
7. **Trust in AI answers** [judgment, widely discussed, not verified here]: NL-to-SQL is hit-or-miss on ambiguous questions, and people
   can't tell when it is wrong. Showing the generated query and the underlying rows is the usual mitigation.
8. **Privacy** [judgment]: many users cannot upload finance/HR/customer CSVs to a cloud LLM. Local-first is a real differentiator.

## 4. Candidate directions

Common to all: runs locally with one command, no Postgres/Redis needed, bring-your-own LLM (Ollama local or API key), shows the query behind every answer.

### A. "Ask your spreadsheet": local-first CSV analyst  (recommended)
Drop CSV/Excel -> auto-profile and clean (typed columns, nulls, duplicates, outliers, with one-click fixes) -> ask questions in plain English
-> get a chart + the SQL + the rows. Save as a dashboard; re-upload next month's file and the dashboard refreshes.
- Targets pain points 2, 4, 5, 7, 8. Closest to your existing features (cleaner, AI charts, saved charts).
- Stack option 1: single Python app (FastAPI + DuckDB + Ollama/API) with a small React/Vite UI. Option 2: pure in-browser (DuckDB-WASM, no server).
- Risk: crowded NL-to-SQL space; differentiation must come from the cleaning + repeatability + trust UX.

### B. Recurring report refresher
Narrower: define a report once (cleaning steps + charts), re-run on each new file, export PDF/HTML. Targets pain point 4 only.
Smaller and very shippable, but less "AI portal"; could be a mode of A.

### C. Shared data room with annotated dashboards (closest to the original name)
Multi-user dashboards with comments/annotations and version history. Real collaboration needs a conflict model
(Yjs/CRDT is the common choice **[sourced]**: [overview](https://dev.to/chengyixu/building-real-time-collaborative-apps-with-crdts-and-yjs-o43)),
plus auth, hosting, permissions. Targets pain point 6 but conflicts with "local app" and is the hardest to make useful alone. Not recommended first.

### D. Plug into an existing BI tool
Build only the AI/cleaning layer as a Metabase/Superset extension. Least code, but you inherit their setup weight and licensing, and it is a weaker portfolio story.

## 5. Recommendation [judgment]

Build **A**, keep **B** as its core loop, defer **C**.

Proposed MVP (a weekend-to-two-weeks scope):
1. `docker compose up` or single command starts everything; zero config.
2. Import CSV/XLSX into DuckDB (handles millions of rows).
3. Profile + cleaning suggestions with preview/undo.
4. NL question -> SQL -> chart + table; SQL always visible and editable; validate SQL is read-only.
5. Save a question to a dashboard; "replace data" re-runs everything.
6. LLM: Ollama default, optional API key (kept server-side).
7. Tests: golden set of ~30 questions over sample datasets to measure NL-to-SQL accuracy.

Reuse from the old repo: prompt idea, column-summary logic, Chart.js chart-type set. Rewrite the rest.

## 6. Open questions for you
1. Who is the user: yourself/portfolio, small-business owners, or analysts? This changes the UX a lot.
2. Must it work fully offline with a local model, or is an API key acceptable?
3. Python or Java/Spring? (Java keeps your existing skills; Python+DuckDB is the shorter path.) Is Java a goal in itself?
4. Is real-time multi-user collaboration a requirement, or was it just a feature of the old version?
5. Desktop-style (Tauri/Electron), browser-only, or docker compose?
