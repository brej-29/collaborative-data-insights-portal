# Next build: combined exports, saved notes, and AI questions (M2)

Rule that does not change: code computes every number. AI only turns a question into a request the
engine can run, and puts the engine's numbers into words.

## 1. Combine exports into one dataset

| Item | Decision |
|---|---|
| Where | "Add more rows" on a dataset's page, opens the file picker |
| Match | Same column names (spaces and case ignored). Missing or extra columns: refused, with the names listed |
| Types | New rows are read with the dataset's existing column types. Cells that do not read become blank and are counted in the report |
| Same file twice | Refused (content fingerprint kept per dataset) |
| Overlap | Report says which dates overlap rows already there and points to "Count exact copies only once" |
| Meaning | The confirmed meaning stays; the check screen is not shown again |

## 2. Save the note's numbers

| Item | Decision |
|---|---|
| Where | "Save as CSV" next to "Print or save as PDF" |
| Contents | Every week (or month): start, end, value, entries, usual level, difference, full or not judged |
| Excel | CSV opens in Excel, so no separate .xlsx for now |
| Safety | Text cells starting with `=`, `+`, `-` or `@` get a leading `'` so Excel does not run them as formulas |
| Writing | The save dialog picks the path; Rust writes the file. No file-system access for the page |

## 3. Ask in plain English (M2)

### Providers (all optional, AI is off by default)

| Option | How it connects | Money |
|---|---|---|
| Ollama on this computer | `http://localhost:11434/v1`, model picked from what is installed | Free; nothing leaves the computer |
| OpenRouter account | "Sign in with OpenRouter" (PKCE, localhost callback). The user's spend limit is put on the new key (`limit` in the sign-in link) | Pays from the user's OpenRouter credits; app shows `limit_remaining` and usage from `GET /api/v1/key`; each answer shows its `cost` |
| Own key | Any OpenAI-compatible base URL, key and model | The user's own provider billing |

- Keys are kept in the Windows Credential Manager (OS keychain), never in a file or the page.
- All network calls are made from Rust. The page's security policy stays closed to the internet.
- OpenRouter's sign-in has the user confirm the limit on OpenRouter's own page; they can change it there.

### How a question is answered

1. The model gets the question and a summary of the dataset: the column roles, the date range, and
   category names from columns that are not private. No rows, no private columns.
2. The model replies with a small JSON request from a fixed set: the dates (or any day of a week,
   which the engine turns into Monday to Sunday), optional category filters, an optional "split by"
   column, and whether to add the same length of time just before.
3. Rust checks the request (known columns only, private columns refused, valid dates) and the engine
   computes the table.
4. The model writes one to three sentences from that table only. The app checks that every number
   in the sentences appears in the table; if any does not, it shows a plain sentence of its own.
5. "How I got this" shows the request in plain words, the table, and exactly what was sent.

### Checks

- Unit tests with a fake model: request validation, private columns refused, number check.
- An evaluation set on the example bakery file (`app/src-tauri/eval/bakery.json`, answers from
  pandas), run against any provider with `cargo run --release -p ledgerlight --example ai_eval`.

| Model (run on 24 Dec 2026) | Right | Notes |
|---|---|---|
| qwen2.5:7b on Ollama | 15 of 16 | Missed one: used a single day for "the week of 29 June" |
| Hosted models through OmniRoute | not run | The service listed no models |

Not in this build: chat history, charts drawn by AI, answers across several datasets.
