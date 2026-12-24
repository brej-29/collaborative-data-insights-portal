//! Optional AI: turns a question into a request the engine computes, then words the engine's
//! numbers. All network calls are made here, never from the page.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::time::{Duration, Instant};

use base64::Engine;
use ledger_core::{Answer, Context, Request};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    #[default]
    Off,
    Ollama,
    Openrouter,
    Custom,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub provider: Provider,
    /// Only used by [`Provider::Custom`].
    pub base_url: String,
    pub model: String,
}

const OPENROUTER: &str = "https://openrouter.ai/api/v1";
const OLLAMA: &str = "http://localhost:11434";

impl Settings {
    pub fn load(path: &Path) -> Self {
        std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(path, serde_json::to_vec_pretty(self).unwrap()).map_err(|e| e.to_string())
    }

    fn base_url(&self) -> String {
        match self.provider {
            Provider::Ollama => format!("{OLLAMA}/v1"),
            Provider::Openrouter => OPENROUTER.into(),
            _ => self.base_url.trim_end_matches('/').into(),
        }
    }
}

// Keys live in the operating system's credential store. An own key is filed under its service
// address, so it can only ever be sent back to that address.
fn entry(settings: &Settings) -> Result<keyring::Entry, String> {
    let user = match settings.provider {
        Provider::Openrouter => "openrouter".to_string(),
        Provider::Custom => format!("custom {}", settings.base_url()),
        _ => return Err("This provider has no key.".into()),
    };
    keyring::Entry::new("Ledgerlight", &user).map_err(|e| e.to_string())
}

pub fn key(settings: &Settings) -> Option<String> {
    entry(settings).ok()?.get_password().ok()
}

pub fn set_key(settings: &Settings, key: &str) -> Result<(), String> {
    let entry = entry(settings)?;
    if key.is_empty() {
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    } else {
        entry.set_password(key).map_err(|e| e.to_string())
    }
}

/// Keys only travel encrypted, except to this computer.
fn check_address(url: &str, key: Option<&str>) -> Result<(), String> {
    let uri: ureq::http::Uri = url.parse().map_err(|_| "The service address is not valid.".to_string())?;
    if key.is_some() && uri.scheme_str() != Some("https") && !is_local(&uri) {
        return Err("The service address must start with https:// so the key is not sent in the open.".into());
    }
    Ok(())
}

fn is_local(uri: &ureq::http::Uri) -> bool {
    uri.scheme_str() == Some("http") && matches!(uri.host(), Some("localhost" | "127.0.0.1" | "[::1]"))
}

/// Traffic to this computer never goes through a proxy; other traffic follows the system's settings.
fn agent(url: &str) -> ureq::Agent {
    let local = url.parse().is_ok_and(|uri| is_local(&uri));
    let mut config = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(120))).http_status_as_error(false);
    if local {
        config = config.proxy(None);
    }
    config.build().into()
}

fn failure(status: u16, body: &str) -> String {
    let detail = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().map(String::from))
        .unwrap_or_else(|| body.chars().take(200).collect());
    match status {
        401 | 403 => format!("The AI service did not accept the key ({detail})."),
        402 => "The spend limit on this key is used up. Raise it on openrouter.ai, or switch to Ollama.".into(),
        429 => "The AI service is busy or rate-limited. Try again in a minute.".into(),
        _ => format!("The AI service answered with an error {status}: {detail}"),
    }
}

/// One chat call. Returns the reply and its cost in US dollars when the service reports it.
pub fn chat(settings: &Settings, key: Option<&str>, system: &str, user: &str) -> Result<(String, f64), String> {
    let url = format!("{}/chat/completions", settings.base_url());
    check_address(&url, key)?;
    let mut request = agent(&url).post(&url);
    if let Some(key) = key {
        request = request.header("Authorization", &format!("Bearer {key}"));
    }
    if settings.provider == Provider::Openrouter {
        request = request.header("X-Title", "Ledgerlight");
    }
    let body = json!({
        "model": settings.model,
        "temperature": 0,
        "messages": [{"role": "system", "content": system}, {"role": "user", "content": user}],
    });
    let mut response = request.send_json(&body).map_err(|e| format!("Could not reach the AI service: {e}"))?;
    let status = response.status().as_u16();
    let text = response.body_mut().read_to_string().map_err(|e| e.to_string())?;
    if status != 200 {
        return Err(failure(status, &text));
    }
    let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let content = v["choices"][0]["message"]["content"].as_str().ok_or("The AI service sent an empty reply.")?;
    Ok((content.trim().to_string(), v["usage"]["cost"].as_f64().unwrap_or(0.)))
}

/// Models to offer: the installed ones for Ollama, the provider's list otherwise.
pub fn models(settings: &Settings, key: Option<&str>) -> Result<Vec<String>, String> {
    let (url, list, field) = match settings.provider {
        Provider::Ollama => (format!("{OLLAMA}/api/tags"), "models", "name"),
        Provider::Off => return Ok(Vec::new()),
        _ => (format!("{}/models", settings.base_url()), "data", "id"),
    };
    check_address(&url, key)?;
    let mut request = agent(&url).get(&url);
    if let Some(key) = key {
        request = request.header("Authorization", &format!("Bearer {key}"));
    }
    let mut response = request.call().map_err(|e| match settings.provider {
        Provider::Ollama => "Ollama is not running on this computer. Start it, then try again.".to_string(),
        _ => format!("Could not reach the AI service: {e}"),
    })?;
    let status = response.status().as_u16();
    let text = response.body_mut().read_to_string().map_err(|e| e.to_string())?;
    if status != 200 {
        return Err(failure(status, &text));
    }
    let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let mut names: Vec<String> =
        v[list].as_array().into_iter().flatten().filter_map(|m| m[field].as_str().map(String::from)).collect();
    names.sort();
    Ok(names)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub limit: Option<f64>,
    pub remaining: Option<f64>,
    pub used_this_month: Option<f64>,
}

pub fn openrouter_usage(key: &str) -> Result<Usage, String> {
    let mut response = agent(OPENROUTER)
        .get(&format!("{OPENROUTER}/key"))
        .header("Authorization", &format!("Bearer {key}"))
        .call()
        .map_err(|e| format!("Could not reach OpenRouter: {e}"))?;
    let status = response.status().as_u16();
    let text = response.body_mut().read_to_string().map_err(|e| e.to_string())?;
    if status != 200 {
        return Err(failure(status, &text));
    }
    let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let d = &v["data"];
    Ok(Usage { limit: d["limit"].as_f64(), remaining: d["limit_remaining"].as_f64(), used_this_month: d["usage_monthly"].as_f64() })
}

fn random_text() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes))
}

fn open_in_browser(url: &str) -> Result<(), String> {
    #[cfg(windows)]
    let mut command = {
        let mut c = std::process::Command::new("rundll32");
        c.args(["url.dll,FileProtocolHandler", url]);
        c
    };
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut c = std::process::Command::new("open");
        c.arg(url);
        c
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(url);
        c
    };
    command.spawn().map(|_| ()).map_err(|e| format!("Could not open the browser: {e}"))
}

fn query_value(query: &str, name: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=')?;
        (k == name).then(|| v.to_string())
    })
}

/// Sign in with OpenRouter (OAuth PKCE). The new key gets `limit` US dollars as its spend
/// limit, which the user confirms or changes on OpenRouter's page. Returns the key.
pub fn openrouter_sign_in(limit: Option<f64>) -> Result<String, String> {
    use sha2::Digest;
    let verifier = random_text()?;
    let state = random_text()?;
    let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(sha2::Sha256::digest(verifier.as_bytes()));
    // Browsers may try either loopback address for "localhost", so listen on both.
    let v4 = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = v4.local_addr().map_err(|e| e.to_string())?.port();
    let listeners: Vec<TcpListener> = [Some(v4), TcpListener::bind(("::1", port)).ok()].into_iter().flatten().collect();
    for l in &listeners {
        l.set_nonblocking(true).map_err(|e| e.to_string())?;
    }
    let mut url = format!(
        "https://openrouter.ai/auth?callback_url=http://localhost:{port}/callback&code_challenge={challenge}&code_challenge_method=S256&state={state}&key_label=Ledgerlight"
    );
    if let Some(limit) = limit.filter(|l| *l > 0.) {
        url.push_str(&format!("&limit={:.2}", limit));
    }
    open_in_browser(&url)?;

    let deadline = Instant::now() + Duration::from_secs(300);
    let code = 'wait: loop {
        if Instant::now() > deadline {
            return Err("Sign-in timed out. Try again.".into());
        }
        for l in &listeners {
            let Ok((mut stream, _)) = l.accept() else { continue };
            let _ = stream.set_nonblocking(false);
            let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
            let mut buf = [0u8; 4096];
            let n = stream.read(&mut buf).unwrap_or(0);
            let head = String::from_utf8_lossy(&buf[..n]);
            let target = head.split_whitespace().nth(1).unwrap_or("");
            let Some(query) = target.strip_prefix("/callback?") else {
                let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                continue;
            };
            let ok = query_value(query, "state").as_deref() == Some(state.as_str());
            let page = if ok { "Signed in. You can close this tab and go back to Ledgerlight." } else { "This sign-in link is not the one Ledgerlight opened." };
            let _ = stream.write_all(
                format!("HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}", page.len()).as_bytes(),
            );
            if let (true, Some(code)) = (ok, query_value(query, "code")) {
                break 'wait code;
            }
        }
        std::thread::sleep(Duration::from_millis(150));
    };

    let mut response = agent(OPENROUTER)
        .post(&format!("{OPENROUTER}/auth/keys"))
        .send_json(json!({"code": code, "code_verifier": verifier, "code_challenge_method": "S256"}))
        .map_err(|e| format!("Could not reach OpenRouter: {e}"))?;
    let status = response.status().as_u16();
    let text = response.body_mut().read_to_string().map_err(|e| e.to_string())?;
    if status != 200 {
        return Err(failure(status, &text));
    }
    let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    v["key"].as_str().map(String::from).ok_or_else(|| "OpenRouter did not send a key.".into())
}

const PLAN: &str = r#"You turn a small business owner's question about one of their spreadsheets into a JSON request. Reply with one JSON object and nothing else.

Request shape:
{"from":"YYYY-MM-DD","to":"YYYY-MM-DD","filters":[{"column":"<column>","values":["<value>"]}],"split_by":null,"compare_previous":false}
or, for a question about one week, put any day of that week in "week_of" instead of "from" and "to":
{"week_of":"YYYY-MM-DD","filters":[],"split_by":null,"compare_previous":false}

Rules:
- Use only the columns and values listed in the dataset description, spelled exactly as listed. "split_by" is one of those columns or null; never a date unit like week or month.
- "from" and "to" are always the period the question is about, inclusive.
- A month runs from its first to its last day. A quarter is three months. For "the week of 29 June" use "week_of":"<year>-06-29".
- "Last week" or "this week" means the latest full week given: use "week_of" with its first day. A year "so far" ends on the last date given.
- "By X", "each X", "which X ... most" or "break down by X" means "split_by":"X".
- "Compared with the week (or month) before" means "compare_previous":true, with the later period asked about. The earlier period is added for you.
- A named value goes in "filters" even when the question also splits by another column. For example, "Croissant sales by branch in May 2026" (with a product column holding Croissant and a branch column) is
  {"from":"2026-05-01","to":"2026-05-31","filters":[{"column":"product","values":["Croissant"]}],"split_by":"branch","compare_previous":false}
- If the question needs anything not listed (people's names, costs, columns that are not there) or is not about this data, reply {"refuse":"<one short reason>"}."#;

const WORDS: &str = "Answer the owner's question in one to three short, plain sentences, using only the figures given. \
You may round figures, but do not work out any new numbers: the change and percentage are already given when there is a comparison. \
Name the dates in words. Describe each figure as what the measure says it is (an amount of money is never units or items, and gets no currency sign because the file does not say which currency). No advice, no guesses about causes.";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub text: String,
    /// False when the model's wording was replaced because it held a number not in the answer.
    pub worded_by_ai: bool,
    pub refused: bool,
    pub answer: Option<Answer>,
    /// The two messages sent, exactly, so the owner can see what left the computer.
    pub sent: Vec<String>,
    pub cost: f64,
}

fn json_in(reply: &str) -> Option<Value> {
    let start = reply.find('{')?;
    let end = reply.rfind('}')?;
    serde_json::from_str(reply.get(start..=end)?).ok()
}

fn figures(a: &Answer) -> Value {
    let round = |v: f64| (v * 100.).round() / 100.;
    let kind = match a.measure_kind.as_str() {
        "money" => "an amount of money (not a count of items)",
        "count" => "a count of entries",
        _ => "an average",
    };
    let mut f = json!({
        "measure": format!("{}: {kind}", a.measure),
        "from": a.request.from,
        "to": a.request.to,
        "filters": a.request.filters,
        "value": a.value.map(round),
        "rows": a.rows,
    });
    if !a.split.is_empty() {
        f["split_by"] = json!(a.request.split_by);
        f["split"] = json!(a.split.iter().map(|p| json!({"category": p.category, "value": round(p.value)})).collect::<Vec<_>>());
    }
    if let Some(p) = &a.previous {
        f["previous"] = json!({"from": p.from, "to": p.to, "value": p.value.map(round)});
        if let (Some(now), Some(before)) = (a.value, p.value) {
            f["change"] = json!(round(now - before));
            if before != 0. {
                f["change_percent"] = json!((((now - before) / before) * 1000.).round() / 10.);
            }
        }
    }
    f
}

/// Ask a question. `call` sends one system and one user message to the model; `compute` runs
/// the request on the engine. Both are passed in so tests can use a fake model.
pub fn ask(
    context: &Context,
    question: &str,
    mut call: impl FnMut(&str, &str) -> Result<(String, f64), String>,
    compute: impl FnOnce(&Request) -> Result<Answer, String>,
) -> Result<Outcome, String> {
    let question = question.trim();
    if question.is_empty() {
        return Err("Type a question first.".into());
    }
    let described = serde_json::to_string_pretty(context).unwrap();
    let first = format!("Dataset:\n{described}\n\nQuestion: {question}");
    let (reply, mut cost) = call(PLAN, &first)?;
    let plan = json_in(&reply).ok_or("The AI's reply was not a request I could read. Try asking another way.")?;
    if let Some(reason) = plan["refuse"].as_str() {
        // The reason is the model's own text: keep it short and free of numbers and links, or say it plainly.
        let shown = reason.trim();
        let plain = shown.len() <= 200 && !shown.chars().any(|c| c.is_ascii_digit()) && !shown.contains("://") && !shown.contains("www.");
        let text = if plain && !shown.is_empty() { shown.to_string() } else { "This file does not hold what that question needs.".into() };
        return Ok(Outcome { text, worded_by_ai: plain, refused: true, answer: None, sent: vec![first], cost });
    }
    let request: Request = serde_json::from_value(plan).map_err(|_| "The AI's reply was not a request I could read. Try asking another way.")?;
    let answer = compute(&request)?;
    let second = format!("Question: {question}\n\nFigures:\n{}", serde_json::to_string_pretty(&figures(&answer)).unwrap());
    let (text, words_cost) = call(WORDS, &second).unwrap_or_default();
    cost += words_cost;
    let worded_by_ai = !text.is_empty() && answer.supports(&text);
    let text = if worded_by_ai { without_currency(&text) } else { answer.sentence() };
    Ok(Outcome { text, worded_by_ai, refused: false, answer: Some(answer), sent: vec![first, second], cost })
}

/// Files rarely say which currency they hold, so a sign the model added is dropped.
fn without_currency(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if matches!(c, '$' | '€' | '£' | '₹') && chars.peek().is_some_and(|n| n.is_ascii_digit()) {
            continue;
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ledger_core::ask::{Part, Previous};

    fn context() -> Context {
        Context {
            measure: "sales".into(),
            measure_kind: "money".into(),
            first_date: "2026-01-05".into(),
            last_date: "2026-07-08".into(),
            latest_week: Some(("2026-06-29".into(), "2026-07-05".into())),
            columns: vec![("product".into(), vec!["Sourdough".into()])],
        }
    }

    fn answer(r: &Request) -> Result<Answer, String> {
        Ok(Answer {
            request: r.clone(),
            measure: "sales".into(),
            measure_kind: "money".into(),
            value: Some(5239.2),
            rows: 110,
            split: vec![Part { category: "Sourdough".into(), value: 1462.5 }],
            previous: Some(Previous { from: "2026-06-22".into(), to: "2026-06-28".into(), value: Some(6765.25) }),
        })
    }

    fn model(replies: &'static [&'static str]) -> impl FnMut(&str, &str) -> Result<(String, f64), String> {
        let mut i = 0;
        move |_, _| {
            i += 1;
            Ok((replies[i - 1].to_string(), 0.001))
        }
    }

    const REQUEST: &str = "```json\n{\"from\":\"2026-06-29\",\"to\":\"2026-07-05\",\"compare_previous\":true}\n```";

    #[test]
    fn the_models_words_are_kept_when_every_number_is_in_the_answer() {
        let out = ask(&context(), "How did last week go?", model(&[REQUEST, "Sales were 5.2k, down 22.6% on the 6,765.25 the week before."]), answer).unwrap();
        assert!(out.worded_by_ai);
        assert_eq!(out.sent.len(), 2);
        assert!((out.cost - 0.002).abs() < 1e-9);
    }

    #[test]
    fn invented_currency_signs_are_dropped() {
        assert_eq!(without_currency("We sold $8,645 worth, or ₹1,200; $ alone stays."), "We sold 8,645 worth, or 1,200; $ alone stays.");
    }

    #[test]
    fn a_made_up_number_is_replaced_by_the_plain_sentence() {
        let out = ask(&context(), "How did last week go?", model(&[REQUEST, "Sales were 7.1k, a record."]), answer).unwrap();
        assert!(!out.worded_by_ai);
        assert!(out.text.contains("5,239.20"), "{}", out.text);
    }

    #[test]
    fn refusals_and_unreadable_replies_compute_nothing() {
        let out = ask(&context(), "Who are my best customers?", model(&[r#"{"refuse":"There are no customer names in this file."}"#]), |_| unreachable!()).unwrap();
        assert!(out.refused && out.answer.is_none());
        assert!(ask(&context(), "Hmm", model(&["I think sales were fine"]), |_| unreachable!()).is_err());
        let out = ask(&context(), "Who?", model(&[r#"{"refuse":"Call 0800 123 or see http://x.example"}"#]), |_| unreachable!()).unwrap();
        assert_eq!(out.text, "This file does not hold what that question needs.");
    }

    #[test]
    #[ignore = "needs Ollama running"]
    fn ollama_lists_its_models() {
        let names = models(&Settings { provider: Provider::Ollama, ..Default::default() }, None).unwrap();
        assert!(!names.is_empty());
    }

    #[test]
    fn keys_are_not_sent_in_the_open() {
        assert!(check_address("http://example.com/v1/models", Some("k")).is_err());
        assert!(check_address("http://localhost:11434/v1/models", Some("k")).is_ok());
        assert!(check_address("https://example.com/v1/models", Some("k")).is_ok());
        assert!(check_address("http://example.com/v1/models", None).is_ok());
        assert!(check_address("http://[::1]:11434/v1/models", Some("k")).is_ok());
        for sneaky in ["http://localhost.evil.com/v1", "http://127.0.0.1.evil.com/v1", "http://localhost@evil.com/v1"] {
            assert!(check_address(sneaky, Some("k")).is_err(), "{sneaky}");
        }
    }

    #[test]
    fn only_the_description_and_question_are_sent_first() {
        let out = ask(&context(), "Sourdough last week?", model(&[REQUEST, "Sales were 5,239.2."]), answer).unwrap();
        assert!(out.sent[0].contains("Sourdough") && out.sent[0].contains("2026-06-29"));
        assert!(out.sent[1].contains("\"change_percent\": -22.6"), "{}", out.sent[1]);
    }
}
