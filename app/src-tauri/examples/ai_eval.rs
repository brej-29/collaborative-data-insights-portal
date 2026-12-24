//! Score a model on eval/bakery.json: the engine's answer to each question must match the
//! numbers worked out with pandas.
//!
//! LEDGERLIGHT_AI_PROVIDER=ollama LEDGERLIGHT_AI_MODEL=qwen2.5:7b cargo run --example ai_eval
//! For OpenRouter or another service also set LEDGERLIGHT_AI_KEY (and LEDGERLIGHT_AI_BASE_URL for "custom").

use std::time::Instant;

use ledgerlight_lib::ai::{self, Provider, Settings};
use ledger_core::Workspace;
use serde_json::Value;

fn main() {
    let env = |k: &str| std::env::var(k).unwrap_or_default();
    let provider = match env("LEDGERLIGHT_AI_PROVIDER").as_str() {
        "openrouter" => Provider::Openrouter,
        "custom" => Provider::Custom,
        _ => Provider::Ollama,
    };
    let settings = Settings { provider, base_url: env("LEDGERLIGHT_AI_BASE_URL"), model: env("LEDGERLIGHT_AI_MODEL") };
    let key = Some(env("LEDGERLIGHT_AI_KEY")).filter(|k| !k.is_empty());
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let set: Value = serde_json::from_slice(&std::fs::read(root.join("eval/bakery.json")).unwrap()).unwrap();

    let ws = Workspace::open_in_memory().unwrap();
    let name = ws.import_file(&root.join("example/Example bakery.csv")).unwrap().name;
    let context = ws.ask_context(&name).unwrap();

    let (mut right, mut worded, mut cost) = (0, 0, 0.);
    let questions = set["questions"].as_array().unwrap();
    for q in questions {
        let question = q["question"].as_str().unwrap();
        let want = &q["expected"];
        let start = Instant::now();
        let out = ai::ask(&context, question, |s, u| ai::chat(&settings, key.as_deref(), s, u), |r| ws.answer(&name, r).map_err(|e| e.to_string()));
        let close = |got: Option<f64>, want: &Value| match (got, want.as_f64()) {
            (Some(g), Some(w)) => (g - w).abs() < 0.01,
            _ => false,
        };
        let verdict = match &out {
            Err(e) if want["refuse"].as_bool() == Some(true) => format!("ok (error: {e})"),
            Err(e) => format!("error: {e}"),
            Ok(o) => {
                cost += o.cost;
                if o.worded_by_ai && !o.refused {
                    worded += 1;
                }
                match (&o.answer, want["refuse"].as_bool()) {
                    (None, Some(true)) => "ok (refused)".into(),
                    (None, _) => format!("refused: {}", o.text),
                    (Some(_), Some(true)) => "answered a question it should refuse".into(),
                    (Some(a), _) => {
                        let mut good = true;
                        if let Some(t) = want.get("total") {
                            good &= close(a.value, t);
                        }
                        if let Some(p) = want.get("previous") {
                            good &= close(a.previous.as_ref().and_then(|p| p.value), p);
                        }
                        if let Some(split) = want.get("split").and_then(Value::as_object) {
                            good &= a.split.len() == split.len()
                                && a.split.iter().all(|p| split.get(&p.category).is_some_and(|w| close(Some(p.value), w)));
                        }
                        if good { "ok".into() } else { format!("wrong: {:?}", a.request) }
                    }
                }
            }
        };
        if verdict.starts_with("ok") {
            right += 1;
        }
        println!("{:>5.1}s  {question}\n        {verdict}", start.elapsed().as_secs_f32());
    }
    println!("\n{} {}: {right}/{} right, {worded} worded by the model, cost ${cost:.4}", env("LEDGERLIGHT_AI_PROVIDER"), settings.model, questions.len());
}
