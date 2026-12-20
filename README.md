<div align="center">
  <h1>Ledgerlight</h1>
  <p><i>Drop in a spreadsheet. Ask questions in plain English. Get answers you can actually read.</i></p>
  <p>A private, local-first desktop app for small businesses and anyone who finds spreadsheets hard to read.</p>
</div>

---

> **Status: in development, no release yet.** Ledgerlight reads Excel and CSV exports, asks you to confirm what the
> columns mean, and writes a plain-English note about your latest week. Asking questions is next.
> See [docs/PRODUCT_PLAN.md](docs/PRODUCT_PLAN.md) for the roadmap.

## Why

Most small businesses have a spreadsheet, not an analyst. Ledgerlight aims to:

- **answer in words first**, with the chart second, and show how it got the answer;
- **ask instead of guessing** what your columns mean, and remember it for next time;
- **say when nothing unusual happened**, and never claim to know a cause the data cannot show;
- **keep your files on your computer**, with no account and no tracking;
- **make AI optional**: your own key, credits with a limit you set, or a free local model. Code does all the maths.

## Stack

| Part | Choice |
|---|---|
| Desktop shell | [Tauri 2](https://tauri.app) (Rust), small native installer, system WebView |
| Data engine | [DuckDB](https://duckdb.org) embedded in `crates/ledger-core` |
| UI | React 19, TypeScript, Vite, [Motion](https://motion.dev), custom SVG charts |
| AI (coming, optional) | Your own key, OpenRouter credits with a limit, or Ollama on your computer |

Plan and decisions: [docs/PRODUCT_PLAN.md](docs/PRODUCT_PLAN.md). Earlier research: [docs/RESEARCH.md](docs/RESEARCH.md).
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
npm test               # wording of the note
# import files into a workspace without the UI (e.g. for a demo)
cargo run -p ledger-core --example seed -- <workspace.duckdb> <file.csv>
```

The first Rust build compiles DuckDB from source and takes several minutes; later builds are fast.

Every push that touches `app/` runs the tests and builds a Windows installer in GitHub Actions
(download it from the run's artifacts).

## License

MIT. See [LICENSE](LICENSE).
