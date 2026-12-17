//! Tables about characters: what can be in a name, and what people type or
//! paste when they mean something else.

/// The quotes a string can be written with. Only straight ones are right, but
/// the others are read as strings too, so that they give one clear error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Quote {
    /// `"`
    Straight,
    /// `'`, or a curly version of it.
    Single,
    /// `“`, `”`, `„` and other double quotes.
    Curly,
}

/// The kind of quote a character is.
pub(super) fn quote_of(c: char) -> Option<Quote> {
    match c {
        '"' => Some(Quote::Straight),
        '\'' | '‘' | '’' | '‚' | '‛' | '＇' => Some(Quote::Single),
        '“' | '”' | '„' | '‟' | '«' | '»' | '＂' => Some(Quote::Curly),
        _ => None,
    }
}

impl Quote {
    /// Whether `c` ends a string that started with this kind of quote.
    pub(super) fn is_closed_by(self, c: char) -> bool {
        match quote_of(c) {
            // People often fix only one side of a pair of curly quotes.
            Some(Quote::Straight) => self != Quote::Single,
            other => other == Some(self),
        }
    }
}

/// Letters of any language start a name. Only a to z are allowed, but reading
/// `żółw` as one name gives one good error instead of four confusing ones.
pub(super) fn is_name_start(c: char) -> bool {
    c == '_' || c.is_alphabetic()
}

pub(super) fn is_name_continue(c: char) -> bool {
    c == '_' || c.is_alphanumeric() || is_combining_mark(c)
}

/// Accents stored as a character of their own, after the letter.
fn is_combining_mark(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}')
}

/// A character that was probably meant to be another one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Lookalike {
    /// What to write instead. Empty if the character should just go away.
    pub replacement: &'static str,
    pub reason: Reason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reason {
    /// It looks the same, or almost.
    LooksTheSame,
    /// It is a nice way to write something Nawia writes in plain characters.
    OtherNotation,
    /// The reader can't see it at all.
    Hidden,
}

pub(super) fn lookalike(c: char) -> Option<Lookalike> {
    use Reason::*;
    let (replacement, reason) = match c {
        '‐' | '‑' | '‒' | '–' | '—' | '―' | '−' | '－' => ("-", LooksTheSame),
        '（' => ("(", LooksTheSame),
        '）' => (")", LooksTheSame),
        '［' => ("[", LooksTheSame),
        '］' => ("]", LooksTheSame),
        '｛' => ("{", LooksTheSame),
        '｝' => ("}", LooksTheSame),
        '，' | '‚' => (",", LooksTheSame),
        '：' | '∶' => (":", LooksTheSame),
        '．' => (".", LooksTheSame),
        '！' => ("!", LooksTheSame),
        '？' => ("?", LooksTheSame),
        '＝' => ("=", LooksTheSame),
        '＋' => ("+", LooksTheSame),
        '＊' | '∗' => ("*", LooksTheSame),
        '／' | '⁄' | '∕' => ("/", LooksTheSame),
        '％' => ("%", LooksTheSame),
        '＜' => ("<", LooksTheSame),
        '＞' => (">", LooksTheSame),
        '｜' => ("|", LooksTheSame),

        '×' | '·' | '⋅' => ("*", OtherNotation),
        '÷' => ("/", OtherNotation),
        '≤' => ("<=", OtherNotation),
        '≥' => (">=", OtherNotation),
        '≠' => ("!=", OtherNotation),
        '→' => ("->", OtherNotation),
        '⇒' => ("=>", OtherNotation),
        '…' => ("..", OtherNotation),
        '∧' => ("&&", OtherNotation),
        '∨' => ("||", OtherNotation),
        '¬' => ("!", OtherNotation),

        // Spaces that aren't the normal one.
        '\u{b}' | '\u{c}' | '\u{85}' | '\u{a0}' | '\u{1680}' => (" ", Hidden),
        '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' => (" ", Hidden),
        '\u{202f}' | '\u{205f}' | '\u{3000}' => (" ", Hidden),
        // Characters without any width, and ones that change the direction
        // of the text.
        '\u{ad}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{feff}' => ("", Hidden),
        '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' => ("", Hidden),
        _ => return None,
    };
    Some(Lookalike {
        replacement,
        reason,
    })
}

/// Writes a name with the letters a to z, if every letter has an obvious
/// replacement: `żółw` gives `zolw`.
pub(super) fn spell_in_ascii(name: &str) -> Option<String> {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii() {
            out.push(c);
            continue;
        }
        if is_combining_mark(c) {
            continue;
        }
        let lowercase = c.to_lowercase().next()?;
        let letters = match lowercase {
            'à'..='å' | 'ā' | 'ă' | 'ą' | 'ǎ' => "a",
            'æ' => "ae",
            'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
            'ď' | 'đ' | 'ð' => "d",
            'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
            'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
            'ĥ' | 'ħ' => "h",
            'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => "i",
            'ĵ' => "j",
            'ķ' => "k",
            'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => "l",
            'ñ' | 'ń' | 'ņ' | 'ň' => "n",
            'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => "o",
            'œ' => "oe",
            'ŕ' | 'ŗ' | 'ř' => "r",
            'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => "s",
            'ß' => "ss",
            'ţ' | 'ť' | 'ŧ' | 'ț' => "t",
            'þ' => "th",
            'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => "u",
            'ŵ' => "w",
            'ý' | 'ÿ' | 'ŷ' => "y",
            'ź' | 'ż' | 'ž' => "z",
            'π' => "pi",
            // Cyrillic and Greek letters that look just like a Latin one.
            'а' | 'α' => "a",
            'с' => "c",
            'е' => "e",
            'і' => "i",
            'ј' => "j",
            'о' | 'ο' => "o",
            'р' => "p",
            'ѕ' => "s",
            'х' => "x",
            'у' => "y",
            _ => return None,
        };
        match lowercase == c {
            true => out.push_str(letters),
            false => {
                let (first, rest) = letters.split_at(1);
                out.push_str(&first.to_uppercase());
                out.push_str(rest);
            }
        }
    }
    Some(out)
}
