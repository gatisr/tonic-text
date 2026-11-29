//! Yes/no questions made explicit for a model that ignores "?" intonation ("Tu nāksi?" → "Vai tu
//! nāksi?"), driven by `"questions"` in `src/normalizers.json`. Runs last in the language's rules,
//! so abbreviations and numbers ("piem.", "15.") no longer look like sentence ends.
//!
//! Per question (the part after the last `:`, `;` or still-open quote):
//! - the main clause is the first comma-clause that neither starts with a `subordinators` word
//!   ("Ja būs laiks, …") nor is all `lead` words ("Labi, …"), preferring one of 2+ words over a
//!   lone address ("Jāni, vai tu nāksi?" but "Vai nāksi, Jāni?");
//! - left alone when the last clause is all `lead`/`question_words` (tag: "Tu nāksi, vai ne?"), or
//!   one of the main clause's first two words (prepositions not counted) is a question word
//!   ("Kur tu biji?", "Ar ko runāji?", "Tu kur biji?");
//! - else the prefix goes before the main clause, after its `lead` words ("Bet vai tu nāksi?"),
//!   capitalized like the word it precedes; that word keeps its case (names stay names).
//!
//! When unsure it leaves the text alone: a wrong particle can change the meaning ("Tu kur biji?"
//! → "Vai tu kur biji?" = "were you anywhere?"), a missing one only keeps the flat intonation.
// shortcut: prefix particles only (lv "vai", pl "czy"); suffix/postposition languages (fi -ko, ru ли) need another shape.
use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;
use serde::Deserialize;

/// A letter plus its combining marks (NFKD text).
static WORD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\p{L}[\p{L}\p{M}]*").unwrap_or_else(|_| unreachable!()));
/// Sentence end: terminators, closing quotes/brackets, then whitespace or the end of the text.
static END: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"[.!?…]+["'”“’»)\]]*(?:\s|$)"#).unwrap_or_else(|_| unreachable!())
});
/// Where a quoted or introduced question starts: `:`, `;`, or an opening quote.
static OPEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"[:;„«]|(?:^|\s)["'“]"#).unwrap_or_else(|_| unreachable!())
});
const QUOTES: &[char] = &['"', '\'', '“', '”', '„', '«', '»', '‘', '’'];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)] // a typo in a user-edited rule is an error, not silently ignored
pub struct Questions {
    /// `false`: off, word lists kept (the Studio's switch).
    #[serde(default = "on")]
    enabled: bool,
    /// Lowercase particle put before a yes/no question ("vai").
    prefix: String,
    /// Words that already make a question, the prefix included ("kas", "kur", "vai").
    question_words: HashSet<String>,
    /// Conjunctions and interjections that stay before the prefix ("bet", "nu", "labi").
    #[serde(default)]
    lead: HashSet<String>,
    /// Looked past when finding a question word ("ar" in "Ar ko runāji?").
    #[serde(default)]
    prepositions: HashSet<String>,
    /// Start a clause that is not the main one ("ja", "ka", "lai").
    #[serde(default)]
    subordinators: HashSet<String>,
}

fn on() -> bool {
    true
}

/// A word's byte offset in the question, its lowercase form and whether it is capitalized.
struct Word {
    at: usize,
    lower: String,
    upper: bool,
}

impl Questions {
    pub fn ask(&self, text: &str) -> String {
        if !self.enabled {
            return text.to_owned();
        }
        let mut out = String::with_capacity(text.len() + 16);
        let mut start = 0;
        for m in END.find_iter(text) {
            let s = &text[start..m.end()];
            match m.as_str().contains('?') {
                true => self.sentence(s, &mut out),
                false => out.push_str(s),
            }
            start = m.end();
        }
        out.push_str(&text[start..]);
        out
    }

    fn sentence(&self, s: &str, out: &mut String) {
        let q_end = s.rfind('?').unwrap_or(s.len());
        // A quote closed before the "?" is not where the question starts ("Viņš teica "jā", …").
        let from = OPEN
            .find_iter(&s[..q_end])
            .filter(|m| !s[m.end()..q_end].contains(QUOTES))
            .last()
            .map_or(0, |m| m.end());
        let (head, q) = s.split_at(from);
        out.push_str(head);
        let Some(word) = self.insert_at(q) else {
            return out.push_str(q);
        };
        out.push_str(&q[..word.at]);
        let mut prefix = self.prefix.chars();
        match prefix.next() {
            Some(c) if word.upper => out.extend(c.to_uppercase()),
            Some(c) => out.push(c),
            None => {}
        }
        out.push_str(prefix.as_str());
        out.push(' ');
        out.push_str(&q[word.at..]);
    }

    /// The word the prefix goes before, or `None` to leave the question alone.
    fn insert_at(&self, q: &str) -> Option<Word> {
        let mut clauses: Vec<Vec<Word>> = Vec::new();
        let mut offset = 0;
        for part in q.split(',') {
            let words: Vec<Word> = WORD
                .find_iter(part)
                .map(|m| Word {
                    at: offset + m.start(),
                    lower: m.as_str().to_lowercase(),
                    upper: m.as_str().starts_with(char::is_uppercase),
                })
                .collect();
            if !words.is_empty() {
                clauses.push(words);
            }
            offset += part.len() + 1;
        }
        let lead = |w: &Word| self.lead.contains(&w.lower);
        let asks = |w: &Word| self.question_words.contains(&w.lower);
        if clauses.last()?.iter().all(|w| lead(w) || asks(w)) {
            return None;
        }
        let mut candidates = clauses
            .iter()
            .filter(|c| !self.subordinators.contains(&c[0].lower) && !c.iter().all(lead));
        let main = candidates
            .clone()
            .find(|c| c.len() > 1)
            .or_else(|| candidates.next())
            .unwrap_or(&clauses[0]);
        let words = main.iter().skip_while(|w| lead(w));
        let first = words.clone().next()?;
        let wh = words
            .filter(|w| !self.prepositions.contains(&w.lower))
            .take(2)
            .any(asks);
        (!wh).then(|| Word {
            at: first.at,
            lower: String::new(),
            upper: first.upper,
        })
    }
}
