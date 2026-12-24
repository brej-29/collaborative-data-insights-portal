<div align="center">
  <h1>Ledgerlight</h1>
  <p><i>Drop in a spreadsheet. Ask questions in plain English. Get answers you can actually read.</i></p>
  <p>A private, local-first desktop app for small businesses and anyone who finds spreadsheets hard to read.</p>
</div>

---

> **Status: in development, no release yet.** Ledgerlight reads Excel and CSV exports, asks you to confirm what the
> columns mean, and writes a plain-English note about your latest week. Asking questions is next.
> See [docs/PRODUCT_PLAN.md](docs/PRODUCT_PLAN.md) for the roadmap.

## What it does today

- Reads CSV and Excel exports, including title rows, total rows, Indian amounts (`₹1,20,456`, `500 Dr`) and day-first dates.
- Proposes what each column means, keeps personal columns private, and lets you confirm or change it.
- Writes a note on the latest full week or month against a normal one, and says what changed: more or fewer
  entries, bigger or smaller amounts, and which store or product moved most.
- Lets you step back through earlier weeks, compare every category with its usual level, and print or save the note as PDF.
- Says what it left out: cancelled rows, rows dated after today, unreadable cells, unfinished weeks.
- Adds a later export of the same shape to a dataset ("Add more rows"), refusing the same file twice and naming dates that overlap.
- Saves every week's or month's numbers as a CSV for Excel.
- Answers questions in plain English if you turn AI on: Ollama on your computer, an OpenRouter account with a spend
  limit you set, or your own key. The engine works out every number; the AI only turns the question into a request and
  words the answer, and any sentence holding a number that is not in the answer is replaced. Rows and private columns
  are never sent, and "How I got this" shows exactly what was.
- Includes a made-up bakery file to try it without your own data.

## How it is checked

Every week the app reports on seven open datasets (up to 541,909 rows) is recomputed independently with pandas.
All 464 weeks match. Release build on a Windows laptop:

| File | Rows | Import | Each screen after that |
|---|---|---|---|
| Coffee sales (CSV) | 3,636 | 0.3 s | 0.1 s or less, check 0.9 s |
| Gym check-ins (CSV) | 300,000 | 1.3 s | 0.2 s or less |
| Hotel bookings (CSV) | 119,390 | 3.3 s | 0.5 s or less |
| Online retail (Excel) | 541,909 | 6.2 s | 0.3 s or less |

Questions are scored with `cargo run --release -p ledgerlight --example ai_eval` against 16 questions on the example
bakery file, with answers worked out in pandas (`app/src-tauri/eval/bakery.json`). qwen2.5:7b on Ollama: 15 of 16 right,
about 8 s each on a laptop. Its one miss read "the week of 29 June" as a single day. No other model has been scored yet.

To repeat it: `app/scripts/fetch-samples.ps1`, then
`cargo run --release -p ledger-core --example bench -- <files>`.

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
| AI (optional) | Ollama on your computer, OpenRouter (sign-in with a spend limit), or any OpenAI-compatible key; keys in the OS credential store |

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
