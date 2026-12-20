<div align="center">
  <h1>Ledgerlight</h1>
  <p><i>Drop in a spreadsheet. Ask questions in plain English. Get answers you can actually read.</i></p>
  <p>A private, local-first desktop app for small businesses and anyone who finds spreadsheets hard to read.</p>
</div>

---

> **Status: early development (milestone M0).** Today the app imports CSV files, profiles them and shows a
> plain-language data health check. Asking questions, cleaning fixes, boards and comments are next.
> See [docs/PLAN.md](docs/PLAN.md) for the roadmap.

## Why

Most people with business data have a spreadsheet, not a data team. BI tools assume a warehouse and an analyst;
spreadsheets break past a few hundred thousand rows and make you read walls of numbers. Ledgerlight aims to:

- **answer in words first**, with the right chart second, and show how it got the answer;
- **check every number** in an answer against the data before showing it;
- **keep data on your computer**, with a local model or your own API key (any provider);
- **fix messy data** with one-click, undoable fixes that replay on next month's file;
- **let people leave notes** on a board, an answer or a single data point.

## Stack

| Part | Choice |
|---|---|
| Desktop shell | [Tauri 2](https://tauri.app) (Rust), small native installer, system WebView |
| Data engine | [DuckDB](https://duckdb.org) embedded in `crates/ledger-core` |
| UI | React 19, TypeScript, Vite, [Motion](https://motion.dev), custom SVG charts |
| AI (coming) | Model-agnostic: Ollama locally, or OpenAI-compatible / Anthropic APIs with your key |

Research and decisions: [docs/RESEARCH.md](docs/RESEARCH.md), [docs/PLAN.md](docs/PLAN.md).
Design mockups: [docs/design/](docs/design/).

## Repository layout

```
app/
  crates/ledger-core/   Rust: import, profile and query data with DuckDB (unit + integration tests)
  src-tauri/            Rust: desktop shell, exposes ledger-core to the UI as commands
  src/                  React UI (runs in a browser with sample data, or inside the desktop app)
docs/                   research, plan, design mockups
legacy/                 the original 2025 React + Spring Boot version, kept for reference
```

## Run it

Prerequisites: [Rust](https://rustup.rs) (stable), Node.js 20+, and the
[Tauri prerequisites](https://tauri.app/start/prerequisites/) for your OS (on Windows: WebView2 and the
MSVC build tools).

```bash
cd app
npm install
npm run tauri dev      # desktop app with hot reload
npm run tauri build    # installer in app/target/release/bundle/
npm run dev            # UI only, in a browser, with sample data
cargo test -p ledger-core
# import files into a workspace without the UI (e.g. for a demo)
cargo run -p ledger-core --example seed -- <workspace.duckdb> <file.csv>
```

The first Rust build compiles DuckDB from source and takes several minutes; later builds are fast.

Every push that touches `app/` runs the tests and builds a Windows installer in GitHub Actions
(download it from the run's artifacts).

## License

MIT. See [LICENSE](LICENSE).
