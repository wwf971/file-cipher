//! Keys made at random, here, of the system's randomness (doc/fcph_core.md#the-key), and how much a
//! key typed is worth at most.

use serde_json::{Value, json};

use crate::error::{Result, invalid};
use crate::util::random_text;

pub struct Kind {
    pub id: &'static str,
    pub label: &'static str,
    /// what it is made of; empty: the characters chosen (`Chosen`)
    pub alphabet: &'static [u8],
    /// characters between two dashes (0: none)
    pub group: usize,
    pub note: &'static str,
}

/// the kinds of key made, in the order they are offered
pub const KIND_LIST: &[Kind] = &[
    Kind { id: "chars", label: "Chosen characters", alphabet: b"", group: 0, note: "Small letters, capitals, digits and symbols, as ticked. Case not counted: letters are capitals alone." },
    Kind { id: "readable", label: "Easy to read out", alphabet: b"abcdefghjkmnpqrstuvwxyz23456789", group: 4, note: "Small letters and digits in groups of four, without the ones mistaken for each other (0 o, 1 l i): for a key said on the phone or typed by hand." },
    Kind { id: "hex", label: "Hexadecimal", alphabet: b"0123456789abcdef", group: 0, note: "0–9, a–f: 64 of them are a key of 256 bits." },
];

pub const KIND_DEFAULT: &str = "chars";

/// a kind of character a key of chosen characters may hold; `chars`: how it is shown (never translated)
pub struct CharSet {
    pub id: &'static str,
    pub chars: &'static str,
    pub alphabet: &'static [u8],
}

pub const CHAR_SET_LIST: &[CharSet] = &[
    CharSet { id: "lower", chars: "a–z", alphabet: b"abcdefghijklmnopqrstuvwxyz" },
    CharSet { id: "upper", chars: "A–Z", alphabet: b"ABCDEFGHIJKLMNOPQRSTUVWXYZ" },
    CharSet { id: "digit", chars: "0–9", alphabet: b"0123456789" },
    CharSet { id: "symbol", chars: "!#$%", alphabet: b"!#$%&()*+-./:;<=>?@[]^_{}~" },
];

/// the characters chosen for a key of the kind `chars`
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Chosen {
    pub lower: bool,
    pub upper: bool,
    pub digit: bool,
    pub symbol: bool,
    /// off: letters of one case alone, the capitals (small letters are not used, whatever `lower` says)
    pub is_case_sensitive: bool,
}

impl Default for Chosen {
    fn default() -> Self {
        Chosen { lower: true, upper: true, digit: true, symbol: false, is_case_sensitive: true }
    }
}

impl Chosen {
    /// whether a set is used: small letters only while case counts
    pub fn is_used(&self, id: &str) -> bool {
        match id {
            "lower" => self.lower && self.is_case_sensitive,
            "upper" => self.upper,
            "digit" => self.digit,
            "symbol" => self.symbol,
            _ => false,
        }
    }

    pub fn alphabet(&self) -> Vec<u8> {
        CHAR_SET_LIST.iter().filter(|one| self.is_used(one.id)).flat_map(|one| one.alphabet.iter().copied()).collect()
    }
}

pub const LENGTH_MIN: usize = 8;
pub const LENGTH_MAX: usize = 256;

/// a key of `length` characters of a kind (the dashes between groups not counted): the key, and how
/// many bits of randomness it holds. `chosen`: the characters of the kind `chars`
pub fn generate(kind_id: &str, length: usize, chosen: &Chosen) -> Result<Value> {
    let kind = KIND_LIST.iter().find(|one| one.id == kind_id).ok_or_else(|| invalid(format!("there is no kind of key named {kind_id}")))?;
    if !(LENGTH_MIN..=LENGTH_MAX).contains(&length) {
        return Err(invalid(format!("a key made has {LENGTH_MIN} to {LENGTH_MAX} characters, not {length}")));
    }
    let alphabet = if kind.alphabet.is_empty() { chosen.alphabet() } else { kind.alphabet.to_vec() };
    if alphabet.len() < 2 {
        return Err(invalid("No kind of character is chosen: tick at least one."));
    }
    let text = random_text(&alphabet, length)?;
    let key = if kind.group == 0 { text } else { text.as_bytes().chunks(kind.group).map(|one| std::str::from_utf8(one).unwrap()).collect::<Vec<&str>>().join("-") };
    let bits = (length as f64 * (alphabet.len() as f64).log2()).floor() as u64;
    Ok(json!({ "key": key, "bits": bits, "kind": kind.id, "length": length }))
}

/// what a key typed is worth **at most**: its bits if every character had been drawn at random among
/// the kinds of character it holds. A word, a date or a phrase is worth far less: the page says "at most"
pub fn measure(key: &str) -> Value {
    let count = key.chars().count();
    let has = |test: fn(char) -> bool| key.chars().any(test);
    let pool = [
        (has(|one| one.is_ascii_lowercase()), 26u32),
        (has(|one| one.is_ascii_uppercase()), 26),
        (has(|one| one.is_ascii_digit()), 10),
        (has(|one| one.is_ascii() && !one.is_ascii_alphanumeric()), 33),
        (has(|one| !one.is_ascii()), 100),
    ]
    .iter()
    .filter(|one| one.0)
    .map(|one| one.1)
    .sum::<u32>();
    // the same character over and over is one character
    let distinct = key.chars().collect::<std::collections::HashSet<char>>().len();
    let bits = if count == 0 { 0.0 } else { count.min(distinct * 4) as f64 * (pool.max(2) as f64).log2() };
    let bits = bits.floor() as u64;
    let level = if count == 0 {
        "none"
    } else if bits < 50 {
        "weak"
    } else if bits < 90 {
        "fair"
    } else {
        "strong"
    };
    json!({ "length": count, "bits": bits, "level": level })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_made_is_of_its_kind_and_length() {
        let chosen = Chosen::default();
        for kind in KIND_LIST {
            let made = generate(kind.id, 32, &chosen).unwrap();
            let key = made["key"].as_str().unwrap();
            let bare: String = key.chars().filter(|one| *one != '-' || kind.group == 0).collect();
            assert_eq!(bare.len(), 32, "{}", kind.id);
            let alphabet = if kind.alphabet.is_empty() { chosen.alphabet() } else { kind.alphabet.to_vec() };
            assert!(bare.bytes().all(|byte| alphabet.contains(&byte)), "{}: {key}", kind.id);
            assert_ne!(made["key"], generate(kind.id, 32, &chosen).unwrap()["key"]);
        }
        // a–z A–Z 0–9: 62 characters
        assert_eq!(generate("chars", 32, &chosen).unwrap()["bits"], 190);
        assert_eq!(generate("hex", 64, &chosen).unwrap()["bits"], 256);
        assert_eq!(generate("readable", 8, &chosen).unwrap()["key"].as_str().unwrap().len(), 9);
        assert!(generate("hex", 7, &chosen).is_err());
        assert!(generate("words", 32, &chosen).is_err());
        assert!(generate("mixed", 32, &chosen).is_err());
    }

    #[test]
    fn the_characters_chosen_are_the_ones_used() {
        let only = |chosen: Chosen| generate("chars", 200, &chosen).unwrap()["key"].as_str().unwrap().to_string();
        let digit = only(Chosen { lower: false, upper: false, digit: true, symbol: false, is_case_sensitive: true });
        assert!(digit.bytes().all(|byte| byte.is_ascii_digit()));
        let symbol = only(Chosen { lower: false, upper: false, digit: false, symbol: true, is_case_sensitive: true });
        assert!(symbol.bytes().all(|byte| CHAR_SET_LIST[3].alphabet.contains(&byte)));
        // case not counted: no small letter, whatever a–z says
        let one_case = only(Chosen { lower: true, upper: true, digit: true, symbol: false, is_case_sensitive: false });
        assert!(one_case.bytes().all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit()));
        assert!(one_case.bytes().any(|byte| byte.is_ascii_uppercase()));
        assert_eq!(generate("chars", 32, &Chosen { is_case_sensitive: false, ..Chosen::default() }).unwrap()["bits"], (32.0 * 36f64.log2()).floor() as u64);
        // nothing chosen, or only small letters while case is not counted: refused, said
        let none = Chosen { lower: false, upper: false, digit: false, symbol: false, is_case_sensitive: true };
        assert!(generate("chars", 32, &none).is_err());
        assert!(generate("chars", 32, &Chosen { lower: true, is_case_sensitive: false, ..none }).is_err());
        // the other kinds take nothing of what is chosen
        assert!(generate("hex", 32, &none).is_ok());
    }

    #[test]
    fn a_key_typed_is_measured() {
        assert_eq!(measure("")["level"], "none");
        assert_eq!(measure("abc")["level"], "weak");
        assert_eq!(measure("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")["level"], "weak");
        assert_eq!(measure(generate("chars", 32, &Chosen::default()).unwrap()["key"].as_str().unwrap())["level"], "strong");
    }
}
