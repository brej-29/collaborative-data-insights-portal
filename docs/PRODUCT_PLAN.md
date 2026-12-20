# Ledgerlight: product and build plan

Date: 2026-12-20. Status: **revised to the owner's decisions of 2026-12-20** (section 14). Replaces [PLAN.md](PLAN.md) where they differ.

Evidence labels: **[tested]** run on this repo, **[sourced]** from a linked page, **[judgment]** my opinion.
Targets are proposals, not results.

## 1. Decision summary

| Question | Decision | Main reason |
|---|---|---|
| What is it? | An analyst for a small business: a "what changed and why" note, plus plain-English questions | Charts from a CSV are a commodity; a checked answer is not |
| Desktop or web? | **Desktop, local only** | We never receive or hold another business's data |
| How is it released? | Free and open source on GitHub. No launch market chosen | Nothing to host, so no monthly cost |
| What does AI do? | Optional. Turns a question into a small structured request, and may reword a finished answer | Code does all the maths. No AI-written SQL |
| Who pays for AI? | The user: own key, credits with a spending limit, or a free local model | No key, payments or bills on our side |
| What comes first? | Fix the analysis engine | It gives wrong or unhelpful results on realistic files today (section 2) |

## 2. Review of the current branch

### What holds up
- All 13 core tests pass on Windows, not just on Linux in CI. **[tested]**
- The core is cleanly separated from the desktop shell, names are escaped, and the UI only reaches imported tables.
- CI builds an installer. **The installer itself is still unrun**, so M0's own "done when" is not met.

### What does not: the engine is confident when it should not be
I made 11 small synthetic files that imitate real exports. They were designed to probe weak spots, so this is not an
accuracy rate. Only 1 of 11 gave a sound, useful reading. **[tested]**

| File | What happened | Cause |
|---|---|---|
| Clinic bookings | Charted patients by **date of birth** | Uses the first date column it finds |
| Gym payments, column `paid` | Analysed visits, ignored the money | `paid` contains "id", so it is skipped as an identifier |
| Amounts like `₹1,200` | Silently counted rows instead of money | Amount read as text |
| Tally-style dates and `1,20,456.00` | "No dates in this file" | Neither format is parsed |
| Report with title rows and a grand total | "No dates in this file" | Header row not detected |
| Customer ratings | Added ratings together | Everything numeric is summed |
| Cancelled bookings | Counted as revenue | No notion of status |
| Closed for a month | Gap hidden; months either side treated as neighbours | Empty periods are missing from the series |
| Opened on 28 January | Reported a 600% rise in February | Only the last period is checked for being partial |
| Takings collapse in the last week | Headline would be an old February drop | Leads with the biggest drop ever, not the latest change |
| Day/month dates | Read correctly | |

One root cause covers most of these: **the app guesses what columns mean and never asks.** A real analyst would ask.

### Smaller points
- Excel is not supported, though Tally's documented export formats include Excel and not CSV. **[sourced: [Tally](https://help.tallysolutions.com/data-management/export-data-in-tally/)]**
- The README promises "never uploaded". That stays true for files. The AI wording must say exactly what is sent.

## 3. Users and jobs

**First user:** the owner or manager of a gym, clinic, salon or shop. No analyst, exports from Sheets, Tally or a POS,
ten minutes a week, on an ordinary Windows laptop.

| Job | Today | Ledgerlight |
|---|---|---|
| "Was last week good or bad?" | Eyeballs a total | One sentence, compared with a normal week |
| "Why?" | Guesses | Splits the change by service, staff, branch, and by volume against price |
| "Quick question" | Asks the accountant, or gives up | Types it, gets a sentence, a chart and the working |
| "Can I trust this?" | Cannot tell | Every number opens to the rows and steps behind it |

**Not for:** teams with a data warehouse, accounting or tax filing, forecasting, medical decisions.

**Alternatives:** Julius AI and Zoho Analytics already offer AI questions and scheduled reports. Our edge has to be
setup in minutes, a note worth reading, and numbers that can be checked. **[judgment]** No owner has confirmed they want
this yet, which is the largest risk in the plan. The open-source release is how we find out.

## 4. What "acts like a proper analyst" means

1. **Asks before assuming.** After upload: "I think *Visit date* is when it happened, *Fee paid* is your income, and
   *Cancelled* rows should not count. Right?" One screen, with sensible answers already chosen.
2. **Remembers.** Those answers are reused on the next file of the same shape.
3. **Compares fairly.** Last full week against the week before *and* a typical week (average of the previous 8 full weeks).
   Closed days and half weeks are named, not treated as crashes.
4. **Says when nothing happened.** "A normal week" is a valid note. No manufactured drama.
5. **Explains without overclaiming.** "Most of the drop came from root canals" is arithmetic. "Because Dr Rao was away"
   is a cause, and only the owner can supply it. The app asks, saves the reason, and mentions it later.
6. **Admits limits.** "Your file has no costs, so I can't work out profit."

Example note, with made-up numbers:

> **Last week you took ₹84,000, about 12% below a normal week.**
> Bookings were normal. The gap is mostly fewer root canals (3, usually 6).
> Worth checking: 4 bookings have no fee entered.
> *Do you know why root canals were down?*

## 5. Features

| Version 1 | Later, if users ask | Not planned |
|---|---|---|
| CSV and Excel import, messy headers and totals handled | Watched folder that picks up new exports | Hosting anyone's data |
| "Check what this means" screen, remembered for the next file | Direct Google Sheets link (downloading as Excel works today) | Dashboard builder |
| Reversible choices: duplicates, rows to leave out, columns to use | Mac and Linux releases | Forecasting |
| The latest week's note, shown when the app opens, with copy-as-text | Output in other languages | AI-written SQL |
| Ask box, with AI optional | Boards of pinned answers | Real-time multi-user editing |
| AI by own key, credits with a limit, or local model | Credits sold by us (needs a server, payments and refunds) | Accounting entries |
| Owner's notes ("closed for Diwali") | | |

The weekly email is dropped: it needs a server that holds the data.

## 6. User experience

| Screen | Purpose | Rule |
|---|---|---|
| 1. Add data | Choose or drop a file, or try a sample business | Useful result with no account and no AI |
| 2. Check | Confirm what columns mean and which rows count | One screen, plain words, sensible answers already chosen |
| 3. Latest note (home) | The note, one chart, the breakdown | Words first. Readable in 30 seconds |
| 4. Ask | Question box with suggestions from their own data | Shows how the question was understood, editable |
| 5. AI and privacy | Choose how AI is paid for, see what is sent, see what is left to spend | Off until the user turns it on |

- Keep the Lumen look and the animated chart. Respect reduced-motion.
- Every answer has **How I got this**: rows used, rows left out and why, and the calculation.
- Accessibility: WCAG 2.2 AA, keyboard use, text for every chart, meaning never shown by colour alone.
- Errors say what to do next: "This looks like a PDF. In Tally choose Export, then Excel."

## 7. Desktop, and how AI is paid for

**Desktop costs us:** no weekly email, no phone, and updates the user must install. **It gains:** no customer data held,
no hosting bill, all current code kept.

Windows will warn about an unsigned app. Microsoft's Artifact Signing limits individual developers to the US and Canada;
others are pointed to certificates at roughly $150 to $300 a year.
**[sourced: [Microsoft](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options)]**
First release: unsigned, with published checksums and a plain explanation. Free signing schemes for open source are worth
checking in M3.

### Three ways to use AI, all optional

| Option | For whom | How it works |
|---|---|---|
| **Credits with a limit** | Owners who have never seen an API key | Sign in to OpenRouter from the app and add credits there. The app asks for a key with a monthly limit and shows what is left |
| **Bring your own key** | People who already have one | Paste a key for OpenAI, Anthropic, Gemini, OpenRouter or any compatible address |
| **Local model** | Privacy first, or no budget | Uses Ollama if it is installed |

Why OpenRouter for credits: its sign-in flow works for desktop apps, lets the app propose a dollar limit on the key,
bills the user's own credits, and reports the amount left.
**[sourced: [sign-in](https://openrouter.ai/docs/guides/overview/auth/oauth.md), [limits](https://openrouter.ai/docs/api/reference/limits)]**
The user can change the limit, so the app also keeps its own monthly cap for every paid option.
Selling credits ourselves would need a server, payments, refunds and tax handling. Not now.

### Local models
I asked two local models to turn 14 owner questions into a structured request (not to do any maths). **[tested]**

| Model | Exactly right, plain JSON | Exactly right, schema enforced |
|---|---|---|
| llama3.2 3B | 0 / 14 | 4 / 14 |
| qwen2.5 7B | 8 / 14 | 7 / 14 |

Valid JSON every time, wrong meaning often. The sample is small and the marking strict. It still supports your essay
writer finding: local models are the free, private option, not the recommended one.

**Hosted accuracy is unproven.** Through your router, 4 models returned 401 or 503 errors, and of 12 more I pinged only 1
answered; that one then timed out on 13 of 14 questions. The Ask milestone therefore has a hard gate.

## 8. Architecture

```
 Desktop app (Tauri)
   React UI
      | Tauri commands
   ledger-core (Rust)
      import -> meaning -> note and answers -> number check
      |                         |
   one DuckDB file         ai (optional): question and labels only
   on this computer             -> OpenRouter, own key, or local Ollama
   keys in the Windows credential store
```

| Part | Choice | Why |
|---|---|---|
| Engine | Extend `ledger-core` | Already tested; no UI inside it, so a server could reuse it one day |
| Import | Read every cell as text first, then convert | The only way to count and report cells that could not be read |
| Excel | `calamine` crate | Works offline, no Office needed |
| User's choices | Saved as settings and applied when reading; imported rows are never changed | Every fix is reversible by design |
| AI | One OpenAI-compatible client, plus Anthropic's format | Covers all three options |
| Accounts | None | Nothing to sign in to unless credits are chosen |

### How a question is answered
1. AI receives the question, column meanings and category names. It returns a small request, for example
   `{measure: revenue, split by: treatment, period: last month}`.
2. Code rejects anything not on the allowed list. Unclear requests become a question back to the owner.
3. Code runs the calculation from fixed, tested query templates.
4. Code writes the sentence. AI may reword it, and **every number is compared with the result**. A mismatch means the
   code-written sentence is shown instead.
5. With AI off, down or over the limit, the note still works, because it needs no AI.

This refines your rule: AI explains *and* interprets the question, but never calculates. Showing "I understood this as…"
covers the new risk, a correct number for the wrong question.

## 9. Safety, privacy and governance

### Data rules
| Rule | How |
|---|---|
| Files stay on the computer | No upload, no accounts, no usage tracking |
| AI is off until turned on | The settings screen shows the exact text that would be sent |
| AI sees little | The question, column names and category names. Never rows, never columns marked personal |
| Personal columns are recognised | Names, phones, emails, addresses and birth dates are kept out of breakdowns and AI requests |
| Originals are untouched | The app reads a copy. Removing a dataset deletes that copy |
| No training on requests | Credits requests ask OpenRouter for providers that do not collect data (`data_collection: deny`) **[sourced: [routing](https://openrouter.ai/docs/features/provider-routing.md)]** |

Category names can themselves be sensitive, such as a clinic's treatments. The preview exists so the owner can decide.

### Main threats
| Threat | Control | Proof |
|---|---|---|
| Hostile or huge spreadsheet | Size and cell limits, parsing errors contained | Hostile-file tests |
| Text in a cell instructs the AI | Output limited to allowed values, so the worst case is a misread question | Injection cases in the question set |
| AI key stolen from disk | Windows credential store, never in files or logs | Test that the settings file has no key |
| Key sent to the wrong place | A key is tied to the address it was entered for | Test |
| Runaway AI spend | Limit on the key, and a monthly cap in the app | Test that calls stop at the cap |
| Wrong answer acted on | Number check, working shown, limits stated | Tracked as issues |
| Tampered download | Built by GitHub Actions from public source, checksums published | Release checklist |

### Law
Because we never receive users' data, we do not take on the duties of holding it. Owners keep their own duties for
customer data. With AI on, the request goes from their computer to the provider under their own account. This is a
reading, not legal advice, and needs revisiting if we ever host anything.

### How the project is governed
- **Gates:** a milestone closes only when its "done when" is shown with evidence.
- **Decision log:** one line per decision, in this file.
- **Every change:** branch, tests, then main.
- **Analysis changes** must pass the whole sample-file set. A fixed wrong answer becomes a permanent test.
- **AI changes** (model or prompt) must re-run the question set and record the score.
- **Before the public release:** LICENSE, SECURITY.md, CONTRIBUTING.md, issue templates, third-party licence list, dependency audit.
- **Security reports and wrong numbers** are fixed before features.

## 10. How we know it works

| Measure | Target |
|---|---|
| Sample files read correctly, or the right question asked | All of them |
| Wrong numbers shown | 0 known |
| Questions understood, on a 60-question set | 90% right or sensibly asked back; at most 2% confidently wrong, on the recommended model |
| First file to first useful note | Under 5 minutes, without help |
| After release | Issues and feedback from real owners. No tracking in the app |

### Test data: open datasets only
| Data | Licence | What it tests |
|---|---|---|
| [Online Retail](https://archive.ics.uci.edu/dataset/352/online+retail), 541,909 rows, Excel | CC BY 4.0 | Size, Excel, cancellations and negative quantities |
| [Hotel bookings](https://github.com/rfordatascience/tidytuesday/tree/master/data/2020/2020-02-11), 119,390 rows | Open release; confirm wording before redistributing | Cancelled bookings, rates, dates split across columns |
| [Coffee shop sales](https://www.kaggle.com/datasets/ihelon/coffee-sales) | CC0 | A small shop's till export |
| [Gym check-ins](https://www.kaggle.com/datasets/mexwell/gym-check-ins-and-user-metadata), 300,000 rows | CC0 | Visits with no money column, member IDs, birth dates |
| [Dirty cafe sales](https://www.kaggle.com/datasets/ahmedmohamed2003/cafe-sales-dirty-data-for-cleaning-training) | CC BY-SA 4.0 | ERROR and UNKNOWN cells, missing dates |
| 11 synthetic files from the review | Ours | Tally formats, Indian amounts, closures, title rows |

Downloaded by a script, not committed. None is an Indian business export, so that stays a known gap.

## 11. Milestones

| # | Build | Done when |
|---|---|---|
| **M1 Trustworthy engine** | Excel, header and total rows, Indian dates and amounts, column meanings, rows to leave out, fair weekly note, Check screen | All 11 review files and 5 open datasets read correctly or ask the right question; the built app runs on Windows |
| **M2 Ask, with AI optional** | Question box, allowed requests, number check, own key, credits with a limit, local model, 60-question set | Section 10 question target met by one recommended model; spending stops at the cap; everything else works with AI off |
| **M3 Open-source release** | Sample business, owner's notes, installer test, release files from section 9, README with screenshots | A downloaded installer works on a clean Windows PC; version 1.0 on GitHub |
| **M4 Learn** | Fix what users report | Decide on market, signing, or a hosted edition from evidence |

## 12. Top risks

| Risk | Response |
|---|---|
| Nobody wants it | Release early and free; ask owners directly before adding more |
| Real exports are messier than open datasets | Easy "this file did not work" report that shares column names only |
| Hosted AI misreads questions | M2 gate, with suggested questions as the fallback |
| Unsigned-app warning scares owners off | Checksums and clear instructions now; signing decided in M4 |
| OpenRouter changes terms or fails | Own key and local model are independent of it |

## 13. Housekeeping
- Done 2026-12-20: earlier rebuild commits squashed into main under the owner's name, old branch deleted.
- "Ledgerlight" has not been checked for trademarks or domains.

## 14. Decision log

| Date | Decision | Status |
|---|---|---|
| 2026-12-20 | Desktop and local only; no hosting of users' data | Decided by owner |
| 2026-12-20 | Free open-source release on GitHub; no launch market yet | Decided by owner |
| 2026-12-20 | AI by own key, or credits within a limit | Decided by owner |
| 2026-12-20 | Credits through the user's own OpenRouter account, not sold by us | Proposed |
| 2026-12-20 | Open datasets for testing, no real business exports | Decided by owner |
| 2026-12-20 | No AI-written SQL; AI returns allowed requests only | Proposed |
| 2026-12-20 | Engine fixes before AI; boards and team comments after version 1 | Proposed |
