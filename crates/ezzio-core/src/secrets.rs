//! Finds keys and passwords in text. Pure pattern matching: nothing here
//! stores, prints or sends what it finds.

use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub at: Range<usize>,
    /// What it is, in words: `GitHub token`, `Password`.
    pub kind: &'static str,
    /// The name it was given (`DB_PASSWORD`), when there is one.
    pub name: String,
    /// The start that only says which kind of key it is (`ghp_`), never more.
    pub hint: &'static str,
}

struct Rule {
    kind: &'static str,
    hint: &'static str,
    /// Counts only in what the person wrote: too common in ordinary output.
    own_text_only: bool,
    /// The secret is the first group, or the whole match.
    re: Regex,
}

static RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    let rule = |kind, hint, own_text_only, re: &str| Rule { kind, hint, own_text_only, re: Regex::new(re).expect("rule") };
    vec![
        rule("Private key", "", false, r"-----BEGIN [A-Z ]*PRIVATE KEY(?: BLOCK)?-----[A-Za-z0-9+/=\s:,.\\-]{40,}?-----END [A-Z ]*PRIVATE KEY(?: BLOCK)?-----"),
        rule("Anthropic key", "sk-ant-", false, r"\bsk-ant-[A-Za-z0-9_-]{20,}"),
        rule("OpenAI key", "sk-", false, r"\bsk-(?:proj-|svcacct-|admin-)?[A-Za-z0-9_-]{32,}"),
        rule("GitHub token", "gh", false, r"\b(?:gh[pousr]_[A-Za-z0-9]{36,}|github_pat_[A-Za-z0-9_]{50,})"),
        rule("GitLab token", "glpat-", false, r"\bglpat-[A-Za-z0-9_.-]{20,}"),
        // No boundary before: people glue it to a word ("keyAKIA…").
        rule("AWS key", "A", false, r"(?:AKIA|ASIA)[0-9A-Z]{16}\b"),
        rule("AWS secret key", "", false, r#"(?i)aws_?secret_?(?:access_?)?key["']?\s*(?:=>|[:=])\s*["']?([A-Za-z0-9/+]{40})\b"#),
        rule("Google key", "AIza", false, r"\bAIza[0-9A-Za-z_-]{35}"),
        rule("Google secret", "GOCSPX-", false, r"\bGOCSPX-[A-Za-z0-9_-]{20,}"),
        rule("Slack token", "xox", false, r"\bxox[abeoprs]-[A-Za-z0-9-]{20,}"),
        rule("Slack webhook", "", false, r"https://hooks\.slack\.com/services/(T[A-Za-z0-9]+/B[A-Za-z0-9]+/[A-Za-z0-9]{16,})"),
        rule("Stripe key", "", false, r"\b(?:[sr]k_(?:live|test)|whsec)_[A-Za-z0-9]{16,}"),
        rule("npm token", "npm_", false, r"\bnpm_[A-Za-z0-9]{36}\b"),
        rule("SendGrid key", "SG.", false, r"\bSG\.[A-Za-z0-9_-]{20,}\.[A-Za-z0-9_-]{30,}"),
        rule("Hugging Face token", "hf_", false, r"\bhf_[A-Za-z0-9]{30,}"),
        rule("DigitalOcean token", "do", false, r"\bdo[opr]_v1_[a-f0-9]{64}\b"),
        rule("Atlassian token", "ATATT", false, r"\bATATT3[A-Za-z0-9_=-]{50,}"),
        rule("Shopify token", "shp", false, r"\bshp(?:at|ca|pa|ss)_[a-fA-F0-9]{32}\b"),
        rule("Telegram token", "", false, r"\b[0-9]{8,10}:AA[A-Za-z0-9_-]{33}\b"),
        rule("Azure storage key", "", false, r"AccountKey=([A-Za-z0-9+/]{80,}={0,2})"),
        rule("Login token", "eyJ", true, r"\beyJ[A-Za-z0-9_-]{10,}\.eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}"),
        rule("Password in an address", "", false, r#"\b[A-Za-z][A-Za-z0-9+.-]*://[^\s:/@"'<>\\]*:([^\s/@"'<>\\]{3,})@[A-Za-z0-9\[]"#),
    ]
});

/// `name = value`, `"name": "value"`, `name => 'value'`, `password is value`.
static NAMED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)\b([\w.-]*(?:password|passwd|passphrase|pwd|passcode|secret|secret[_-]?key|private[_-]?key|api[_-]?key|access[_-]?key|token|pass))["'`]?\s*(?:=>|[:=]|\sis\s)\s*(?:bearer\s+)?["'`]?([^\s"'`<>,;]{6,})"#,
    )
    .expect("rule")
});

/// Stand-ins people write where a real value goes.
fn placeholder(v: &str) -> bool {
    let low = v.to_lowercase();
    let first = v.chars().next().unwrap_or(' ');
    "$%{}()[]<>*#&/~\\".contains(first)
        || ["example", "xxxx", "your_", "your-", "yourpass", "placeholder", "changeme", "redacted", "****", "••", "...", "…", "env(", "process.env", "://", "->", "::", "()", "${", "{{"].iter().any(|p| low.contains(p))
        || v.chars().all(|c| c == first)
}

/// Whether a value given a secret-sounding name reads like a real secret and
/// not like a word, a variable or a type.
fn plausible(name: &str, v: &str) -> bool {
    if placeholder(v) {
        return false;
    }
    let digit = v.chars().any(|c| c.is_ascii_digit());
    let letter = v.chars().any(char::is_alphabetic);
    let symbol = v.chars().any(|c| "!@#$%^&*+=?~|".contains(c));
    let n = v.chars().count();
    let password = ["password", "passwd", "pwd", "pass", "passphrase", "passcode"].iter().any(|p| name.to_lowercase().ends_with(p));
    match (letter, digit, symbol) {
        (true, true, true) => true,
        (true, true, false) => n >= 8,
        (true, false, true) => n >= 8 && password,
        (false, true, _) => n >= 6 && password,
        _ => false,
    }
}

/// Every secret in `text`, in order, none overlapping. `own` is for text the
/// person typed, pasted, attached or photographed.
pub fn detect(text: &str, own: bool) -> Vec<Found> {
    let mut out: Vec<Found> = Vec::new();
    for r in RULES.iter().filter(|r| own || !r.own_text_only) {
        for c in r.re.captures_iter(text) {
            let Some(m) = c.get(1).or_else(|| c.get(0)) else { continue };
            let v = m.as_str();
            // Long class names and file names can look like a key; keys have digits.
            let real = r.kind == "Private key" || !placeholder(v) && (r.kind == "Password in an address" || v.chars().any(|c| c.is_ascii_digit()));
            if real {
                out.push(Found { at: m.range(), kind: r.kind, name: String::new(), hint: r.hint });
            }
        }
    }
    if own {
        for c in NAMED.captures_iter(text) {
            let (Some(name), Some(v)) = (c.get(1), c.get(2)) else { continue };
            // The end of the sentence or the call isn't part of the value.
            let value = v.as_str().trim_end_matches(['.', ')', ']', '}', ':', '\\']);
            if plausible(name.as_str(), value) {
                let low = name.as_str().to_lowercase();
                let kind = if low.contains("pass") || low.ends_with("pwd") { "Password" } else { "Key or token" };
                out.push(Found { at: v.start()..v.start() + value.len(), kind, name: name.as_str().chars().take(60).collect(), hint: "" });
            }
        }
    }
    keep_apart(out)
}

/// The earliest and longest first; anything overlapping it goes. Rules come
/// before names, so the same text keeps its more exact kind.
pub(crate) fn keep_apart(mut all: Vec<Found>) -> Vec<Found> {
    all.sort_by(|a, b| a.at.start.cmp(&b.at.start).then(b.at.end.cmp(&a.at.end)));
    let mut out: Vec<Found> = Vec::new();
    for f in all {
        match out.last_mut() {
            // Partly overlapping: cover both, so no piece is left in the open.
            Some(last) if f.at.start < last.at.end => last.at.end = last.at.end.max(f.at.end),
            _ => out.push(f),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // Built at run time: no string in this repo looks like a real key.
    fn fake(start: &str, n: usize) -> String {
        start.to_string() + &"a1B2c3D4e5F6g7H8".repeat(8)[..n]
    }

    fn kinds(text: &str, own: bool) -> Vec<(&'static str, String)> {
        detect(text, own).into_iter().map(|f| (f.kind, text[f.at].to_string())).collect()
    }

    #[test]
    fn known_formats_are_found_anywhere() {
        for (kind, key) in [
            ("Anthropic key", fake("sk-ant-", 40)),
            ("OpenAI key", fake("sk-proj-", 40)),
            ("GitHub token", fake("ghp_", 36)),
            ("GitLab token", fake("glpat-", 20)),
            ("AWS key", "AKIA".to_string() + &"Q7".repeat(8)),
            ("Google key", fake("AIza", 35)),
            ("Stripe key", fake("sk_live_", 24)),
            ("npm token", fake("npm_", 36)),
        ] {
            assert_eq!(kinds(&format!("use \"{key}\", thanks"), false), [(kind, key.clone())], "{kind}");
        }
        let aws = "AKIA".to_string() + &"Q7".repeat(8);
        assert_eq!(kinds(&format!("my keyis{aws} ok"), false), [("AWS key", aws)]);
        let pem = format!("-----BEGIN {0}-----\n{1}\n-----END {0}-----", "RSA PRIVATE KEY", fake("MII", 80));
        assert_eq!(kinds(&format!("key:\n{pem}\nend"), false), [("Private key", pem.clone())]);
        assert_eq!(kinds("postgres://shop:hunter22x@db.acme.dev:5432/shop", false), [("Password in an address", "hunter22x".to_string())]);
    }

    #[test]
    fn named_values_count_only_in_the_persons_own_text() {
        for (text, want) in [
            ("DB_PASSWORD=Tr0ub4dor&3", "Tr0ub4dor&3"),
            ("password: 48201973", "48201973"),
            ("the password is hunter22x.", "hunter22x"),
            ("'api_key' => 'c0ffee12beef',", "c0ffee12beef"),
            ("{\"client_secret\":\"c0ffee12beef\"}", "c0ffee12beef"),
            ("Authorization token: Bearer c0ffee12beef", "c0ffee12beef"),
        ] {
            assert_eq!(kinds(text, true).into_iter().map(|k| k.1).collect::<Vec<_>>(), [want], "{text}");
            assert!(kinds(text, false).is_empty(), "{text}");
        }
        assert_eq!(detect("DB_PASSWORD=Tr0ub4dor&3", true)[0].name, "DB_PASSWORD");
    }

    #[test]
    fn ordinary_text_is_left_alone() {
        for text in [
            "password: required", "password=$DB_PASSWORD", "password = request.password", "token: string", "api_key: your_api_key_1",
            "secret = process.env.SECRET1", "password=********", "max_token: 100000", "the token is missing", "forgot password? reset it",
            "http://localhost:3000/a@b", "password: <your password 1>", concat!("AKIA", "IOSFODNN7EXAMPLE"), "token = getToken()", "git commit 3f9a1c2b4d5e",
            "[protected: Password · 3f9a1c2b4d5e]", "password=[protected: Password · 3f9a1c2b4d5e]",
        ] {
            assert!(kinds(text, true).is_empty(), "{text}: {:?}", kinds(text, true));
        }
    }

    #[test]
    fn overlapping_finds_leave_nothing_uncovered() {
        let key = fake("sk_live_", 24);
        let text = format!("token={key}!tail9");
        assert_eq!(kinds(&text, true), [("Stripe key", format!("{key}!tail9"))].map(|(_, v)| ("Key or token", v)));
    }
}
