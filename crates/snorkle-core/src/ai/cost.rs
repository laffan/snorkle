//! What AI requests use and cost: the token counts in a reply, list prices,
//! and an estimate made before anything is sent (2026-12-31, for Site
//! Scripts' chat, which asks before it sends a page).
//!
//! Security assumptions: none beyond `ai`'s. The estimate is made here, from
//! the text alone: the providers' own counters would need the page first,
//! which is what the user is being asked about.

use serde::Serialize;
use serde_json::Value;

use super::Provider;

/// Tokens one request used, as the provider reported them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Usage {
    pub input: u64,
    pub output: u64,
}

/// Reads the token counts from a successful reply (`None` when it has none,
/// e.g. a model list).
pub fn parse_usage(p: Provider, body: &[u8]) -> Option<Usage> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let u = v.get("usage")?;
    let n = |k: &str| u.get(k).and_then(Value::as_u64).unwrap_or(0);
    let input = match p {
        // Cache writes and reads are billed as input too.
        Provider::Anthropic => n("input_tokens") + n("cache_creation_input_tokens") + n("cache_read_input_tokens"),
        Provider::OpenAi => n("input_tokens"),
    };
    Some(Usage { input, output: n("output_tokens") })
}

/// A model's list price in US dollars per million tokens. `long`: from more
/// than so many input tokens on, the whole request costs (input, output).
struct Price {
    provider: Provider,
    model: &'static str,
    input: f64,
    output: f64,
    long: Option<(u64, f64, f64)>,
}

const fn claude(model: &'static str, input: f64, output: f64) -> Price {
    Price { provider: Provider::Anthropic, model, input, output, long: None }
}

const fn gpt(model: &'static str, input: f64, output: f64) -> Price {
    Price { provider: Provider::OpenAi, model, input, output, long: None }
}

/// OpenAI's models with a long rate: twice the input price and one and a
/// half times the output price above 272,000 input tokens.
const fn gpt_long(model: &'static str, input: f64, output: f64) -> Price {
    let long = Some((272_000, 2.0 * input, 1.5 * output));
    Price { provider: Provider::OpenAi, model, input, output, long }
}

/// Published standard prices, for estimates only, as of 2026-12-31:
/// Anthropic's and OpenAI's pricing pages (`gpt-5`, `gpt-5-mini` and
/// `gpt-5-nano`, no longer listed there, as of 2026-11-01).
const PRICES: &[Price] = &[
    claude("claude-fable-5-2", 8.0, 40.0),
    claude("claude-fable-5-1", 10.0, 50.0),
    claude("claude-fable-5", 10.0, 50.0),
    claude("claude-mythos-5-2", 8.0, 40.0),
    claude("claude-mythos-5-1", 10.0, 50.0),
    claude("claude-mythos-5", 10.0, 50.0),
    claude("claude-opus-5-6", 4.0, 20.0),
    claude("claude-opus-5-5", 4.0, 20.0),
    claude("claude-opus-5", 5.0, 25.0),
    claude("claude-opus-4-8", 5.0, 25.0),
    claude("claude-opus-4-7", 5.0, 25.0),
    claude("claude-opus-4-6", 5.0, 25.0),
    claude("claude-opus-4-5", 5.0, 25.0),
    claude("claude-sonnet-5-6", 2.0, 10.0),
    claude("claude-sonnet-5-5", 2.0, 10.0),
    claude("claude-sonnet-5", 2.0, 10.0),
    claude("claude-sonnet-4-6", 3.0, 15.0),
    Price {
        provider: Provider::Anthropic,
        model: "claude-haiku-5-5",
        input: 0.10,
        output: 0.50,
        long: Some((100_000, 0.50, 2.50)),
    },
    claude("claude-haiku-4-5", 1.0, 5.0),
    gpt_long("gpt-6.3-astra", 8.0, 40.0),
    gpt_long("gpt-6.2-astra", 8.0, 40.0),
    gpt_long("gpt-6-astra", 10.0, 50.0),
    gpt_long("gpt-6.2-sol", 2.0, 10.0),
    gpt_long("gpt-6.1-sol", 2.0, 10.0),
    gpt_long("gpt-6-sol", 2.0, 10.0),
    gpt_long("gpt-6.1-terra", 1.0, 5.0),
    gpt_long("gpt-6-luna", 0.10, 0.50),
    gpt_long("gpt-5.6-sol", 5.0, 30.0),
    gpt_long("gpt-5.6-terra", 2.0, 12.0),
    gpt_long("gpt-5.6-luna", 0.20, 1.20),
    gpt_long("gpt-5.5", 5.0, 30.0),
    gpt_long("gpt-5.5-pro", 30.0, 180.0),
    gpt_long("gpt-5.4", 2.50, 15.0),
    gpt_long("gpt-5.4-pro", 30.0, 180.0),
    gpt("gpt-5.4-mini", 0.75, 4.50),
    gpt("gpt-5.4-nano", 0.20, 1.25),
    gpt("gpt-5.2", 1.75, 14.0),
    gpt("gpt-5.2-pro", 21.0, 168.0),
    gpt("gpt-5.1", 1.25, 10.0),
    gpt("gpt-5-mini", 0.25, 2.0),
    gpt("gpt-5-nano", 0.05, 0.40),
    gpt("gpt-5", 1.25, 10.0),
    gpt("gpt-4.1", 2.0, 8.0),
    gpt("gpt-4.1-mini", 0.40, 1.60),
    gpt("gpt-4o", 2.50, 10.0),
    gpt("gpt-4o-mini", 0.15, 0.60),
];

/// Whether `id` is `model` itself or a dated snapshot of it (`-20251101`,
/// `-2025-08-07`). Another version number is another model, whose price may
/// differ (Opus 5.5 costs less than Opus 5), so it is not a match.
fn is_model(id: &str, model: &str) -> bool {
    match id.strip_prefix(model) {
        Some("") => true,
        Some(rest) => {
            let digits = rest.chars().filter(char::is_ascii_digit).count();
            rest.starts_with('-') && digits == 8 && rest.chars().all(|c| c == '-' || c.is_ascii_digit())
        }
        None => false,
    }
}

/// Estimated cost in millionths of a dollar, or `None` for a model without
/// a known price.
pub fn estimate_cost_micros(p: Provider, model: &str, usage: Usage) -> Option<u64> {
    let price = PRICES.iter().find(|x| x.provider == p && is_model(model, x.model))?;
    let (input, output) = match price.long {
        Some((over, input, output)) if usage.input > over => (input, output),
        _ => (price.input, price.output),
    };
    // Dollars per million tokens are micro-dollars per token.
    Some((usage.input as f64 * input + usage.output as f64 * output).round() as u64)
}

/// About how many tokens `text` is to `model`. Counted by kinds of
/// characters, with weights fitted (2026-12-31) to OpenAI's `o200k_base` on
/// the HTML of twelve real pages; it was within 14% on those and on seven
/// others. Claude's tokenizers are not public. From published comparisons the same text is
/// about 1.6 times as many tokens to Claude 4.7 and later, 1.25 times to the
/// ones before; those two factors are not measured on pages.
pub fn estimate_tokens(p: Provider, model: &str, text: &str) -> u64 {
    #[derive(PartialEq)]
    enum Kind {
        Letter,
        Digit,
        Space,
        Mark,
        Other,
    }
    let mut sum = 0.0_f64;
    let mut last = Kind::Space;
    for c in text.chars() {
        let kind = match c {
            'a'..='z' | 'A'..='Z' => Kind::Letter,
            '0'..='9' => Kind::Digit,
            c if c <= ' ' => Kind::Space,
            c if c.is_ascii() => Kind::Mark,
            _ => Kind::Other,
        };
        let starts = kind != last;
        sum += match kind {
            Kind::Letter if starts => 0.67 + 0.11,
            Kind::Letter => 0.11,
            Kind::Digit => 0.84,
            Kind::Mark if starts => 0.60,
            Kind::Mark | Kind::Space => 0.0,
            // Chinese, Japanese and Korean, and pictures; other scripts.
            Kind::Other if c >= '\u{2E80}' => 1.3,
            Kind::Other => 0.74,
        };
        last = kind;
    }
    let factor = match p {
        Provider::OpenAi => 1.0,
        Provider::Anthropic if older_claude(model) => 1.25,
        Provider::Anthropic => 1.6,
    };
    (sum * factor).ceil() as u64
}

/// Claude 4.6 and before, by id (`claude-opus-4-6`, `claude-haiku-4-5-…`).
fn older_claude(model: &str) -> bool {
    let mut numbers = model.split('-').filter_map(|part| part.parse::<u32>().ok());
    match (numbers.next(), numbers.next()) {
        (Some(major), minor) => major < 4 || (major == 4 && minor.unwrap_or(0) < 7),
        _ => false,
    }
}

/// What a request will use, said before it is sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Estimate {
    /// Tokens sent.
    pub input: u64,
    /// Tokens the reply is counted as.
    pub output: u64,
    /// Both together, in millionths of a dollar; `None` for a model without
    /// a known price.
    pub cost_micros: Option<u64>,
}

impl Estimate {
    pub fn new(p: Provider, model: &str, input: u64, output: u64) -> Self {
        Estimate { input, output, cost_micros: estimate_cost_micros(p, model, Usage { input, output }) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPENAI: Provider = Provider::OpenAi;
    const CLAUDE: Provider = Provider::Anthropic;

    #[test]
    fn usage_and_cost() {
        let a = br#"{"usage":{"input_tokens":1000,"output_tokens":500,"cache_read_input_tokens":200}}"#;
        let u = parse_usage(CLAUDE, a).unwrap();
        assert_eq!(u, Usage { input: 1200, output: 500 });
        // Opus 5.5: $4 / $20 per MTok → 1200*4 + 500*20 micro-dollars.
        assert_eq!(estimate_cost_micros(CLAUDE, "claude-opus-5-5", u), Some(14_800));
        assert_eq!(estimate_cost_micros(CLAUDE, "claude-opus-5", u), Some(1200 * 5 + 500 * 25));
        let o = br#"{"usage":{"input_tokens":100,"output_tokens":10,"total_tokens":110}}"#;
        let u = parse_usage(OPENAI, o).unwrap();
        assert_eq!(estimate_cost_micros(OPENAI, "gpt-5-mini", u), Some(100 / 4 + 10 * 2));
        assert_eq!(estimate_cost_micros(OPENAI, "gpt-5-2025-08-07", u), Some(125 + 100), "dated id");
        assert_eq!(estimate_cost_micros(CLAUDE, "claude-haiku-4-5-20251001", u), Some(150), "dated id");
        assert_eq!(estimate_cost_micros(OPENAI, "gpt-5-pro", u), None, "pro is not gpt-5");
        assert_eq!(estimate_cost_micros(CLAUDE, "claude-opus-5-9", u), None, "nor is a later version");
        assert_eq!(estimate_cost_micros(OPENAI, "o9-unknown", u), None);
        assert!(parse_usage(OPENAI, br#"{"data":[]}"#).is_none());
    }

    #[test]
    fn long_requests_cost_more_throughout() {
        let cost = |p, model, input| estimate_cost_micros(p, model, Usage { input, output: 1000 }).unwrap();
        assert_eq!(cost(CLAUDE, "claude-haiku-5-5", 100_000), 10_000 + 500);
        assert_eq!(cost(CLAUDE, "claude-haiku-5-5", 100_001), 50_001 + 2_500);
        assert_eq!(cost(OPENAI, "gpt-6.2-sol", 272_000), 544_000 + 10_000);
        assert_eq!(cost(OPENAI, "gpt-6.2-sol", 300_000), 1_200_000 + 15_000);
        // The rest have one price at any length.
        assert_eq!(cost(CLAUDE, "claude-opus-5-6", 900_000), 3_600_000 + 20_000);
    }

    #[test]
    fn tokens_are_counted_about_right() {
        // `o200k_base` makes 46 tokens of the first and 19 of the second.
        let html = r#"<div class="Header-styles__HeaderStyled-sc-36071384-0 lkxsBq"><a href="/watch-live-news/" class="link">Watch Live</a><span>12 new</span></div>"#;
        let n = estimate_tokens(OPENAI, "gpt-6.2-sol", html);
        assert!((38..=56).contains(&n), "{n}");
        let words = "Reads the page for the chat in the boxes, and only when the user asks for it.";
        let n = estimate_tokens(OPENAI, "gpt-6.2-sol", words);
        assert!((15..=24).contains(&n), "{n}");
        assert_eq!(estimate_tokens(OPENAI, "x", ""), 0);
        // More to a Claude, and more to a newer one.
        let claude = |m| estimate_tokens(CLAUDE, m, html);
        assert!(claude("claude-opus-5-6") > claude("claude-opus-4-6"));
        assert_eq!(claude("claude-opus-4-7"), claude("claude-haiku-5-5"));
        assert_eq!(claude("claude-haiku-4-5-20251001"), claude("claude-sonnet-4-6"));
        assert_eq!(claude("claude-3-7-sonnet-20250219"), claude("claude-sonnet-4-6"));
    }

    #[test]
    fn an_estimate_adds_the_reply() {
        let e = Estimate::new(CLAUDE, "claude-opus-5-6", 50_000, 2_000);
        assert_eq!(e.cost_micros, Some(200_000 + 40_000));
        assert_eq!(Estimate::new(CLAUDE, "claude-new", 10, 10).cost_micros, None);
    }
}
