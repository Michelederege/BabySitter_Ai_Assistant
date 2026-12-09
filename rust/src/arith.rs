//! Everyday arithmetic worked out by BabySitter, handed to the AI as a checked fact: a small model
//! (the uncensored ones especially) gets "15 percent of 80" wrong now and then without thinking.
//! Only a plain sum or percentage that the question states outright; anything else is the AI's.

use once_cell::sync::Lazy;
use regex::Regex;

const NUM: &str = r"(-?\d[\d,]*(?:\.\d+)?)";

fn num(s: &str) -> Option<f64> { s.replace(',', "").parse().ok() }

/// A value as it's said: whole numbers plainly, others to at most 4 decimals without trailing zeros.
fn show(v: f64) -> String {
    if (v - v.round()).abs() < 1e-9 { return format!("{}", v.round() as i64); }
    let s = format!("{v:.4}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

static PERCENT_OF: Lazy<Regex> = Lazy::new(|| Regex::new(&format!(r"(?i)\b{NUM}\s*(?:%|percent|per cent)\s+of\s+\$?{NUM}")).unwrap());
static OFF: Lazy<Regex> = Lazy::new(|| Regex::new(&format!(r"(?i)\b{NUM}\s*(?:%|percent|per cent)\s+(off|discount on|tip on|tax on|more than|less than|on top of|increase on|decrease on)\s+\$?{NUM}")).unwrap());
static WHAT_PERCENT: Lazy<Regex> = Lazy::new(|| Regex::new(&format!(r"(?i)\bwhat (?:percent|percentage) (?:of \$?{NUM} is \$?{NUM}|is \$?{NUM} of \$?{NUM})")).unwrap());
static BINARY: Lazy<Regex> = Lazy::new(|| Regex::new(&format!(
    r"(?i)\b(?:what(?:'s| is)|calculate|compute|work out|how much is)\s+\$?{NUM}\s*(plus|\+|minus|-|times|multiplied by|x|\*|×|divided by|over|/|÷)\s*\$?{NUM}\s*(?:\?|$|\.)"
)).unwrap());

/// The worked-out sum, when the question asks for one ("15 percent of 80 = 12").
pub fn calculation(question: &str) -> Option<String> {
    let q = question.trim();
    if let Some(c) = OFF.captures(q) {
        let (p, base) = (num(&c[1])?, num(&c[3])?);
        let part = base * p / 100.0;
        let (word, total) = match c[2].to_lowercase().as_str() {
            "off" | "discount on" | "less than" | "decrease on" => ("less", base - part),
            _ => ("more", base + part),
        };
        return Some(format!("{} percent of {} = {}, so {} {} is {}.", show(p), show(base), show(part), show(base), if word == "less" { "minus that" } else { "plus that" }, show(total)));
    }
    if let Some(c) = PERCENT_OF.captures(q) {
        let (p, base) = (num(&c[1])?, num(&c[2])?);
        return Some(format!("{} percent of {} = {}.", show(p), show(base), show(base * p / 100.0)));
    }
    if let Some(c) = WHAT_PERCENT.captures(q) {
        // "what percent of 80 is 12" or "what percent is 12 of 80"
        let (part, whole) = match (c.get(1), c.get(2), c.get(3), c.get(4)) {
            (Some(w), Some(p), _, _) => (num(p.as_str())?, num(w.as_str())?),
            (_, _, Some(p), Some(w)) => (num(p.as_str())?, num(w.as_str())?),
            _ => return None,
        };
        if whole == 0.0 { return None; }
        return Some(format!("{} out of {} = {} percent.", show(part), show(whole), show(part / whole * 100.0)));
    }
    if let Some(c) = BINARY.captures(q) {
        let (a, b) = (num(&c[1])?, num(&c[3])?);
        let (word, v) = match c[2].to_lowercase().as_str() {
            "plus" | "+" => ("plus", a + b),
            "minus" | "-" => ("minus", a - b),
            "times" | "multiplied by" | "x" | "*" | "×" => ("times", a * b),
            _ if b == 0.0 => return None,
            _ => ("divided by", a / b),
        };
        return Some(format!("{} {word} {} = {}.", show(a), show(b), show(v)));
    }
    None
}

/// The note for the AI, when there's a sum to hand over.
pub fn note(question: &str) -> String {
    calculation(question).map(|c| format!("Exact arithmetic done by BabySitter for this question (use this result, don't redo it): {c}")).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::calculation as c;

    #[test]
    fn works_out_plain_sums() {
        assert_eq!(c("What's 15 percent of 80?").unwrap(), "15 percent of 80 = 12.");
        assert_eq!(c("what is 20% of $45.50").unwrap(), "20 percent of 45.5 = 9.1.");
        assert_eq!(c("what's a 18 percent tip on 62 dollars").unwrap(), "18 percent of 62 = 11.16, so 62 plus that is 73.16.");
        assert_eq!(c("25% off 80").unwrap(), "25 percent of 80 = 20, so 80 minus that is 60.");
        assert_eq!(c("what percent of 80 is 12?").unwrap(), "12 out of 80 = 15 percent.");
        assert_eq!(c("what percentage is 3 of 8").unwrap(), "3 out of 8 = 37.5 percent.");
        assert_eq!(c("what's 23 times 17?").unwrap(), "23 times 17 = 391.");
        assert_eq!(c("calculate 1,250 divided by 4").unwrap(), "1250 divided by 4 = 312.5.");
        assert_eq!(c("what is 7 minus 12").unwrap(), "7 minus 12 = -5.");
        assert_eq!(c("what's 10 / 3").unwrap(), "10 divided by 3 = 3.3333.");
    }

    #[test]
    fn leaves_the_rest_to_the_ai() {
        for q in ["what's 5 divided by 0", "what's the time", "I'm 3 times as old as my son", "what is 2 times the speed of sound",
                  "what's 15 percent", "how do percentages work", "is 10 plus 5 equal to 15 in base 8 too"] {
            assert!(c(q).is_none(), "{q}: {:?}", c(q));
        }
    }
}
