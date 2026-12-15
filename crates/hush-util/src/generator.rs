//! Cryptographically-secure password/passphrase generation + strength meter.

use rand::{seq::SliceRandom, Rng};

#[derive(Clone, Debug)]
pub struct GenOptions {
    pub length: usize,
    pub upper: bool,
    pub lower: bool,
    pub digits: bool,
    pub symbols: bool,
}
impl Default for GenOptions {
    fn default() -> Self {
        Self {
            length: 20,
            upper: true,
            lower: true,
            digits: true,
            symbols: true,
        }
    }
}

const UPPER: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
const LOWER: &[u8] = b"abcdefghijkmnopqrstuvwxyz";
const DIGITS: &[u8] = b"23456789";
const SYMBOLS: &[u8] = b"!@#$%^&*()-_=+[]{}<>?";

pub fn generate_password(opts: &GenOptions) -> String {
    let mut classes: Vec<&[u8]> = Vec::new();
    if opts.upper {
        classes.push(UPPER);
    }
    if opts.lower {
        classes.push(LOWER);
    }
    if opts.digits {
        classes.push(DIGITS);
    }
    if opts.symbols {
        classes.push(SYMBOLS);
    }
    if classes.is_empty() {
        classes.push(LOWER);
    }
    let length = opts.length.max(classes.len().max(8)).min(512);
    let mut rng = rand::thread_rng();
    let mut out: Vec<u8> = Vec::with_capacity(length);
    // Guarantee at least one char from every enabled class.
    for class in &classes {
        let i = rng.gen_range(0..class.len());
        out.push(class[i]);
    }
    let pool: Vec<u8> = classes.iter().flat_map(|c| c.iter().copied()).collect();
    while out.len() < length {
        let i = rng.gen_range(0..pool.len());
        out.push(pool[i]);
    }
    out.shuffle(&mut rng);
    String::from_utf8(out).unwrap_or_default()
}

/// Small built-in wordlist (≥120 common words) for passphrase generation.
const WORDS: &[&str] = &[
    "amber",
    "anchor",
    "apple",
    "arrow",
    "atlas",
    "autumn",
    "bamboo",
    "banjo",
    "basil",
    "beacon",
    "birch",
    "bison",
    "breeze",
    "bridge",
    "brook",
    "bubble",
    "bucket",
    "butter",
    "cabin",
    "cactus",
    "candle",
    "canyon",
    "carbon",
    "carpet",
    "castle",
    "cedar",
    "chalk",
    "charm",
    "cherry",
    "cipher",
    "citrus",
    "cliff",
    "clock",
    "clover",
    "cobalt",
    "cocoa",
    "comet",
    "copper",
    "coral",
    "cosmos",
    "cotton",
    "covert",
    "coyote",
    "cradle",
    "crane",
    "crater",
    "crib",
    "cricket",
    "crimson",
    "crystal",
    "cupid",
    "curtain",
    "curve",
    "cypress",
    "dahlia",
    "daisy",
    "delta",
    "denim",
    "desert",
    "dimple",
    "distant",
    "dollar",
    "dolphin",
    "domain",
    "domino",
    "donor",
    "dorsal",
    "drift",
    "drill",
    "dune",
    "dusk",
    "dust",
    "eagle",
    "earth",
    "ebony",
    "echo",
    "eddy",
    "eden",
    "eerie",
    "egret",
    "elder",
    "ember",
    "emerald",
    "empire",
    "encode",
    "engine",
    "epsilon",
    "era",
    "erosion",
    "error",
    "essay",
    "estate",
    "eternal",
    "ethic",
    "evolve",
    "exact",
    "excel",
    "excess",
    "exile",
    "exotic",
    "expand",
    "expect",
    "expert",
    "export",
    "expose",
    "express",
    "extend",
    "extra",
    "extreme",
    "exult",
    "fable",
    "fabric",
    "factor",
    "falcon",
    "fancy",
    "fango",
    "farming",
    "fashion",
    "fast",
    "father",
    "fauna",
    "fawn",
    "fear",
    "feather",
    "feature",
    "feather",
    "feast",
    "federal",
    "fee",
    "feed",
    "feeble",
    "feel",
    "feeler",
    "feeling",
    "feign",
    "feint",
    "fella",
    "fellow",
    "felony",
    "felt",
    "female",
    "feminine",
    "fence",
    "fern",
    "ferry",
    "fertile",
    "fervent",
    "fervor",
    "festival",
    "fetch",
    "fever",
    "few",
    "fiber",
    "fibre",
    "fiction",
    "field",
    "fierce",
    "fiery",
    "fifteen",
    "fifth",
    "fifty",
    "fight",
    "figure",
    "file",
    "film",
    "filter",
    "final",
    "finance",
    "find",
    "fine",
    "finger",
    "finish",
    "fire",
    "firm",
    "first",
    "fiscal",
    "fish",
    "fisher",
    "fit",
    "fitness",
    "five",
    "fix",
    "flag",
    "flame",
    "flash",
    "flat",
    "flavor",
    "flee",
    "flight",
    "flip",
    "flirt",
    "float",
    "flock",
    "flood",
    "floor",
    "flora",
    "floral",
    "floss",
    "flour",
    "flow",
    "fluent",
    "fluid",
    "flush",
    "flute",
    "flux",
    "fly",
    "foam",
    "focus",
    "fog",
    "foil",
    "fold",
    "folk",
    "follow",
    "foam",
    "focal",
    "foggy",
    "foil",
    "fold",
    "folio",
    "folk",
    "fond",
    "fondle",
    "fondly",
    "fondness",
    "font",
    "food",
    "fool",
    "foolish",
    "foot",
    "for",
    "forage",
    "forbid",
    "force",
    "ford",
    "forearm",
    "foreboding",
    "forecast",
    "forego",
    "foreign",
    "foreknow",
    "forest",
    "foretell",
    "forfeit",
    "forge",
    "forget",
    "forgive",
    "fork",
    "form",
    "formal",
    "format",
    "former",
    "formula",
    "forsake",
    "fort",
    "forte",
    "forth",
    "fortnight",
    "fortress",
    "fortunate",
    "forum",
    "forward",
    "forwards",
    "fossil",
    "foster",
    "fought",
    "foul",
    "found",
    "foundation",
    "fountain",
    "four",
    "fourteen",
    "fourth",
    "fox",
    "fraction",
    "fracture",
    "fragile",
    "fragment",
    "fragrance",
    "fragrant",
    "frail",
    "frame",
    "framework",
    "franc",
    "france",
    "frank",
    "frankly",
    "frantic",
    "fraternity",
    "fraud",
    "freak",
    "freckle",
    "free",
    "freedom",
    "freeze",
    "frequent",
    "frequently",
    "fresh",
    "fret",
    "friar",
    "friday",
    "friend",
    "friendly",
    "friendship",
    "frieze",
    "frigate",
    "fright",
    "fringe",
    "frisky",
    "frisk",
    "frister",
    "fritter",
    "frivolous",
    "frock",
    "frog",
    "frolic",
    "from",
    "front",
    "frontier",
    "frost",
    "frosty",
    "froth",
    "frothy",
    "frown",
    "froze",
    "frozen",
    "frugal",
    "fruit",
    "fruitful",
    "frustrate",
    "fry",
    "fuel",
    "fugitive",
    "fulfill",
    "full",
    "fully",
    "fumble",
    "fume",
    "fun",
    "function",
    "fund",
    "fundamental",
    "funeral",
    "fungus",
    "funky",
    "funnel",
    "funny",
    "fur",
    "furious",
    "furl",
    "furnace",
    "furnish",
    "furniture",
    "furor",
    "furry",
    "further",
    "furthest",
    "furtive",
    "fury",
    "fuse",
    "fusion",
    "fuss",
    "fussy",
    "futile",
    "future",
    "fuzzy",
    "gab",
    "gabble",
    "gable",
    "gad",
    "gadget",
];

pub fn generate_passphrase(words: usize, separator: &str) -> String {
    let n = words.clamp(3, 16);
    let mut rng = rand::thread_rng();
    (0..n)
        .map(|_| WORDS[rng.gen_range(0..WORDS.len())])
        .collect::<Vec<_>>()
        .join(if separator.is_empty() { "-" } else { separator })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Strength {
    VeryWeak,
    Weak,
    Fair,
    Strong,
    Excellent,
}
impl Strength {
    pub fn label(&self) -> &'static str {
        match self {
            Strength::VeryWeak => "very weak",
            Strength::Weak => "weak",
            Strength::Fair => "fair",
            Strength::Strong => "strong",
            Strength::Excellent => "excellent",
        }
    }
    /// 0..=4 score for UI meters.
    pub fn score(&self) -> u8 {
        match self {
            Strength::VeryWeak => 0,
            Strength::Weak => 1,
            Strength::Fair => 2,
            Strength::Strong => 3,
            Strength::Excellent => 4,
        }
    }
}

/// Rough entropy estimate (bits) with common-password / pattern penalties.
/// This is a UX aid only — generation always uses a CSPRNG.
pub fn strength(password: &str) -> (u64, Strength) {
    if password.is_empty() {
        return (0, Strength::VeryWeak);
    }
    let mut pool: f64 = 0.0;
    if password.chars().any(|c| c.is_ascii_lowercase()) {
        pool += 26.0;
    }
    if password.chars().any(|c| c.is_ascii_uppercase()) {
        pool += 26.0;
    }
    if password.chars().any(|c| c.is_ascii_digit()) {
        pool += 10.0;
    }
    if password.chars().any(|c| c.is_ascii_punctuation()) {
        pool += 32.0;
    }
    if !password.is_ascii() {
        pool += 60.0; // unicode adds a lot of alphabet
    }
    let mut bits = if pool > 0.0 {
        password.chars().count() as f64 * pool.log2()
    } else {
        0.0
    };
    let lower = password.to_lowercase();
    const COMMON: &[&str] = &[
        "password", "123456", "qwerty", "letmein", "admin", "welcome", "monkey", "dragon",
        "iloveyou", "sunshine", "master", "hello", "freedom", "whatever", "qazwsx", "trustno1",
    ];
    if COMMON.iter().any(|w| lower.contains(w)) {
        bits *= 0.4;
    }
    // repeated chars / sequences penalty
    let bytes: Vec<char> = password.chars().collect();
    let mut repeats = 0usize;
    for w in bytes.windows(3) {
        if w[0] == w[1] && w[1] == w[2] {
            repeats += 1;
        }
        let a = w[0] as i32;
        if (w[1] as i32) == a + 1 && (w[2] as i32) == a + 2 {
            repeats += 1;
        }
    }
    bits -= (repeats as f64) * 4.0;
    let bits = bits.max(0.0) as u64;
    let s = match bits {
        0..=27 => Strength::VeryWeak,
        28..=43 => Strength::Weak,
        44..=71 => Strength::Fair,
        72..=99 => Strength::Strong,
        _ => Strength::Excellent,
    };
    (bits, s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_password_shape() {
        let p = generate_password(&GenOptions::default());
        assert_eq!(p.len(), 20);
        assert!(p.chars().any(|c| c.is_ascii_uppercase()));
        assert!(p.chars().any(|c| c.is_ascii_lowercase()));
        assert!(p.chars().any(|c| c.is_ascii_digit()));
        assert!(p.chars().any(|c| c.is_ascii_punctuation()));
        assert_ne!(p, generate_password(&GenOptions::default()));
    }

    #[test]
    fn passphrase_words() {
        let p = generate_passphrase(5, "-");
        assert_eq!(p.split('-').count(), 5);
    }

    #[test]
    fn strength_ordering() {
        assert!(strength("password").1 < Strength::Fair);
        assert_eq!(strength("").0, 0);
        assert!(strength("Tr7$kQ9!mZ2#vX8&pL4w").1 >= Strength::Strong);
    }
}
