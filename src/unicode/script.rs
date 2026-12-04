//! Unicode 17.0.0 `Script` / `Script_Extensions` lookups, UAX #24 script-run
//! segmentation, and OpenType script / language-system tag mapping.

use std::ops::Range;

#[path = "script_data.rs"]
mod script_data;

/// Unicode `Script` property value (pinned to Unicode 17.0.0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum UnicodeScript {
    Common,
    Inherited,
    Unknown,
    Latin,
    Greek,
    Cyrillic,
    Armenian,
    Georgian,
    Hebrew,
    Arabic,
    Syriac,
    Ethiopic,
    Tibetan,
    Han,
    Hiragana,
    Katakana,
    Bopomofo,
    Hangul,
    Other([u8; 4]),
}

impl UnicodeScript {
    /// Converts a lowercase 4-byte ISO 15924 script code into [`UnicodeScript`].
    pub const fn from_iso15924(code: [u8; 4]) -> Self {
        match &code {
            b"zyyy" => Self::Common,
            b"zinh" => Self::Inherited,
            b"zzzz" => Self::Unknown,
            b"latn" => Self::Latin,
            b"grek" => Self::Greek,
            b"cyrl" => Self::Cyrillic,
            b"armn" => Self::Armenian,
            b"geor" => Self::Georgian,
            b"hebr" => Self::Hebrew,
            b"arab" => Self::Arabic,
            b"syrc" => Self::Syriac,
            b"ethi" => Self::Ethiopic,
            b"tibt" => Self::Tibetan,
            b"hani" => Self::Han,
            b"hira" => Self::Hiragana,
            b"kana" => Self::Katakana,
            b"bopo" => Self::Bopomofo,
            b"hang" => Self::Hangul,
            _ => Self::Other(code),
        }
    }

    /// Returns the lowercase 4-byte ISO 15924 script code.
    pub const fn iso15924(self) -> [u8; 4] {
        match self {
            Self::Common => *b"zyyy",
            Self::Inherited => *b"zinh",
            Self::Unknown => *b"zzzz",
            Self::Latin => *b"latn",
            Self::Greek => *b"grek",
            Self::Cyrillic => *b"cyrl",
            Self::Armenian => *b"armn",
            Self::Georgian => *b"geor",
            Self::Hebrew => *b"hebr",
            Self::Arabic => *b"arab",
            Self::Syriac => *b"syrc",
            Self::Ethiopic => *b"ethi",
            Self::Tibetan => *b"tibt",
            Self::Han => *b"hani",
            Self::Hiragana => *b"hira",
            Self::Katakana => *b"kana",
            Self::Bopomofo => *b"bopo",
            Self::Hangul => *b"hang",
            Self::Other(code) => code,
        }
    }

    /// Returns `true` for `Common` (`Zyyy`), `Inherited` (`Zinh`), or `Unknown` (`Zzzz`).
    pub const fn is_common_or_inherited(self) -> bool {
        matches!(self, Self::Common | Self::Inherited | Self::Unknown)
    }

    /// Returns the primary OpenType script tag for this Unicode script, if concrete.
    pub const fn primary_opentype_tag(self) -> Option<[u8; 4]> {
        match self {
            Self::Common | Self::Inherited | Self::Unknown => None,
            Self::Hiragana | Self::Katakana => Some(*b"kana"),
            Self::Other([b'l', b'a', b'o', b'o']) => Some(*b"lao "),
            Self::Other([b'm', b'y', b'm', b'r']) => Some(*b"mym2"),
            Self::Other([b'd', b'e', b'v', b'a']) => Some(*b"dev2"),
            Self::Other([b'b', b'e', b'n', b'g']) => Some(*b"bng2"),
            Self::Other([b'g', b'u', b'r', b'u']) => Some(*b"gur2"),
            Self::Other([b'g', b'u', b'j', b'r']) => Some(*b"gjr2"),
            Self::Other([b'o', b'r', b'y', b'a']) => Some(*b"ory2"),
            Self::Other([b't', b'a', b'm', b'l']) => Some(*b"tml2"),
            Self::Other([b't', b'e', b'l', b'u']) => Some(*b"tel2"),
            Self::Other([b'k', b'n', b'd', b'a']) => Some(*b"knd2"),
            Self::Other([b'm', b'l', b'y', b'm']) => Some(*b"mlm2"),
            _ => Some(self.iso15924()),
        }
    }

    /// Returns preferred OpenType script tags in priority order.
    pub fn opentype_tags(self) -> Vec<[u8; 4]> {
        match self {
            Self::Common | Self::Inherited | Self::Unknown => Vec::new(),
            Self::Hiragana | Self::Katakana => vec![*b"kana"],
            Self::Bopomofo => vec![*b"bopo", *b"hani"],
            Self::Other([b'l', b'a', b'o', b'o']) => vec![*b"lao "],
            Self::Other([b'm', b'y', b'm', b'r']) => vec![*b"mym2", *b"mymr"],
            Self::Other([b'd', b'e', b'v', b'a']) => vec![*b"dev2", *b"deva"],
            Self::Other([b'b', b'e', b'n', b'g']) => vec![*b"bng2", *b"beng"],
            Self::Other([b'g', b'u', b'r', b'u']) => vec![*b"gur2", *b"guru"],
            Self::Other([b'g', b'u', b'j', b'r']) => vec![*b"gjr2", *b"gujr"],
            Self::Other([b'o', b'r', b'y', b'a']) => vec![*b"ory2", *b"orya"],
            Self::Other([b't', b'a', b'm', b'l']) => vec![*b"tml2", *b"taml"],
            Self::Other([b't', b'e', b'l', b'u']) => vec![*b"tel2", *b"telu"],
            Self::Other([b'k', b'n', b'd', b'a']) => vec![*b"knd2", *b"knda"],
            Self::Other([b'm', b'l', b'y', b'm']) => vec![*b"mlm2", *b"mlym"],
            _ => vec![self.iso15924()],
        }
    }
}

/// One contiguous UTF-8 byte slice assigned a resolved [`UnicodeScript`] per UAX #24.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptRun {
    pub byte_range: Range<usize>,
    pub script: UnicodeScript,
}

/// Returns the Unicode 17.0.0 `Script` property for `ch`.
pub fn unicode_script(ch: char) -> UnicodeScript {
    let cp = ch as u32;
    match script_data::SCRIPT_RANGES.binary_search_by(|&(start, end, _)| {
        if cp < start {
            std::cmp::Ordering::Greater
        } else if cp > end {
            std::cmp::Ordering::Less
        } else {
            std::cmp::Ordering::Equal
        }
    }) {
        Ok(idx) => UnicodeScript::from_iso15924(script_data::SCRIPT_RANGES[idx].2),
        Err(_) => UnicodeScript::Unknown,
    }
}

/// Returns the Unicode 17.0.0 `Script_Extensions` ISO-15924 tags for `ch`, if explicit.
pub fn script_extension_codes(ch: char) -> &'static [[u8; 4]] {
    let cp = ch as u32;
    match script_data::SCRIPT_EXT_RANGES.binary_search_by(|&(start, end, _)| {
        if cp < start {
            std::cmp::Ordering::Greater
        } else if cp > end {
            std::cmp::Ordering::Less
        } else {
            std::cmp::Ordering::Equal
        }
    }) {
        Ok(idx) => script_data::SCRIPT_EXT_RANGES[idx].2,
        Err(_) => &[],
    }
}

/// Returns the Unicode 17.0.0 `Script_Extensions` values for `ch`.
pub fn script_extensions(ch: char) -> Vec<UnicodeScript> {
    let codes = script_extension_codes(ch);
    if codes.is_empty() {
        vec![unicode_script(ch)]
    } else {
        codes
            .iter()
            .copied()
            .map(UnicodeScript::from_iso15924)
            .collect()
    }
}

fn paired_punctuation_partner(ch: char) -> Option<(char, bool)> {
    match ch {
        '(' => Some((')', true)),
        ')' => Some(('(', false)),
        '[' => Some((']', true)),
        ']' => Some(('[', false)),
        '{' => Some(('}', true)),
        '}' => Some(('{', false)),
        '<' => Some(('>', true)),
        '>' => Some(('<', false)),
        '「' => Some(('」', true)),
        '」' => Some(('「', false)),
        '『' => Some(('』', true)),
        '』' => Some(('『', false)),
        '（' => Some(('）', true)),
        '）' => Some(('（', false)),
        '【' => Some(('】', true)),
        '】' => Some(('【', false)),
        '《' => Some(('》', true)),
        '》' => Some(('《', false)),
        '〈' => Some(('〉', true)),
        '〉' => Some(('〈', false)),
        '“' => Some(('”', true)),
        '”' => Some(('“', false)),
        '‘' => Some(('’', true)),
        '’' => Some(('‘', false)),
        _ => None,
    }
}

fn script_compatible_with_char(active: UnicodeScript, ch: char, raw: UnicodeScript) -> bool {
    if raw == active || raw.is_common_or_inherited() {
        let exts = script_extension_codes(ch);
        if exts.is_empty() {
            return true;
        }
        let active_code = active.iso15924();
        return exts.contains(&active_code);
    }
    false
}

/// Segments `text` into contiguous UAX #24 script runs, resolving `Common` and
/// `Inherited` characters (including `Script_Extensions` and paired punctuation).
pub fn segment_script_runs(text: &str) -> Vec<ScriptRun> {
    if text.is_empty() {
        return Vec::new();
    }

    let chars: Vec<(usize, char, UnicodeScript)> = text
        .char_indices()
        .map(|(idx, ch)| (idx, ch, unicode_script(ch)))
        .collect();
    let mut resolved: Vec<UnicodeScript> = Vec::with_capacity(chars.len());
    let mut bracket_stack: Vec<(char, UnicodeScript)> = Vec::new();

    let first_concrete = chars
        .iter()
        .find(|(_, _, s)| !s.is_common_or_inherited())
        .map(|(_, _, s)| *s)
        .unwrap_or(UnicodeScript::Common);

    let mut current = first_concrete;

    for &(idx, ch, raw) in &chars {
        let chosen = if !raw.is_common_or_inherited() {
            current = raw;
            raw
        } else if let Some((partner, is_open)) = paired_punctuation_partner(ch) {
            if is_open {
                let open_script = if !current.is_common_or_inherited() {
                    current
                } else {
                    chars[resolved.len()..]
                        .iter()
                        .find(|(_, _, s)| !s.is_common_or_inherited())
                        .map(|(_, _, s)| *s)
                        .unwrap_or(UnicodeScript::Common)
                };
                if bracket_stack.len() < 64 {
                    bracket_stack.push((partner, open_script));
                }
                open_script
            } else if let Some(pos) = bracket_stack
                .iter()
                .rposition(|&(close_ch, _)| close_ch == ch)
            {
                let (_, open_script) = bracket_stack.remove(pos);
                bracket_stack.truncate(pos);
                if !open_script.is_common_or_inherited() {
                    current = open_script;
                    open_script
                } else {
                    current
                }
            } else {
                current
            }
        } else if script_compatible_with_char(current, ch, raw) {
            current
        } else {
            // Common char with Script_Extensions not matching `current`: look ahead
            // for a concrete script in its Script_Extensions, otherwise keep `current`.
            let exts = script_extension_codes(ch);
            let lookahead = chars
                .iter()
                .skip_while(|&&(c_idx, _, _)| c_idx <= idx)
                .find(|(_, _, s)| !s.is_common_or_inherited())
                .map(|(_, _, s)| *s);
            if let Some(next_s) = lookahead {
                if exts.contains(&next_s.iso15924()) {
                    current = next_s;
                    next_s
                } else {
                    current
                }
            } else if let Some(&first_ext) = exts.first() {
                let ext_script = UnicodeScript::from_iso15924(first_ext);
                current = ext_script;
                ext_script
            } else {
                current
            }
        };
        resolved.push(chosen);
    }

    let mut runs: Vec<ScriptRun> = Vec::new();
    for (i, &(start, ch, _)) in chars.iter().enumerate() {
        let end = start + ch.len_utf8();
        let script = resolved[i];
        if let Some(last) = runs.last_mut() {
            if last.script == script {
                last.byte_range.end = end;
                continue;
            }
        }
        runs.push(ScriptRun {
            byte_range: start..end,
            script,
        });
    }
    runs
}

#[cfg(feature = "layout")]
pub(crate) fn locale_subtags(locale: &str) -> Vec<String> {
    locale
        .split(['-', '_'])
        .filter(|part| !part.is_empty())
        .map(|part| part.to_ascii_lowercase())
        .collect()
}

#[cfg(feature = "layout")]
fn push_unique_tag(tags: &mut Vec<u32>, tag: [u8; 4]) {
    let tag = u32::from_be_bytes(tag);
    if !tags.contains(&tag) {
        tags.push(tag);
    }
}

/// Maps a BCP-47 / OpenType locale string to OpenType `LanguageSystem` tags in priority order.
#[cfg(feature = "layout")]
pub(crate) fn locale_to_language_system_tags(locale: &str) -> Vec<u32> {
    let subtags = locale_subtags(locale);
    if subtags.is_empty() {
        return Vec::new();
    }

    let mut tags = Vec::new();
    let has_subtag = |needle: &str| subtags.iter().any(|s| s == needle);

    match subtags[0].as_str() {
        "default" => push_unique_tag(&mut tags, [0, 0, 0, 0]),
        "ja" | "jp" | "jpn" => push_unique_tag(&mut tags, *b"JAN "),
        "zh" | "zho" | "chi" => {
            if has_subtag("hk") || has_subtag("mo") || has_subtag("zhh") {
                push_unique_tag(&mut tags, *b"ZHH ");
                push_unique_tag(&mut tags, *b"ZHT ");
            } else if has_subtag("hant") || has_subtag("tw") || has_subtag("zht") {
                push_unique_tag(&mut tags, *b"ZHT ");
            } else {
                push_unique_tag(&mut tags, *b"ZHS ");
            }
        }
        "ko" | "kor" => push_unique_tag(&mut tags, *b"KOR "),
        "bo" | "bod" | "tib" => push_unique_tag(&mut tags, *b"TIB "),
        "dz" | "dzo" => push_unique_tag(&mut tags, *b"DZN "),
        "th" | "tha" => push_unique_tag(&mut tags, *b"THA "),
        "lo" | "lao" => push_unique_tag(&mut tags, *b"LAO "),
        "km" | "khm" => push_unique_tag(&mut tags, *b"KHM "),
        "my" | "mya" | "bur" => push_unique_tag(&mut tags, *b"BRM "),
        "jv" | "jav" => push_unique_tag(&mut tags, *b"JAV "),
        "ban" => push_unique_tag(&mut tags, *b"BAN "),
        "tl" | "tgl" | "fil" => push_unique_tag(&mut tags, *b"TGL "),
        "hi" | "hin" => push_unique_tag(&mut tags, *b"HIN "),
        "mr" | "mar" => push_unique_tag(&mut tags, *b"MAR "),
        "ne" | "nep" => push_unique_tag(&mut tags, *b"NEP "),
        "sa" | "san" => push_unique_tag(&mut tags, *b"SAN "),
        "bn" | "ben" => push_unique_tag(&mut tags, *b"BEN "),
        "as" | "asm" => push_unique_tag(&mut tags, *b"ASM "),
        "pa" | "pan" => push_unique_tag(&mut tags, *b"PAN "),
        "gu" | "guj" => push_unique_tag(&mut tags, *b"GUJ "),
        "or" | "ori" => push_unique_tag(&mut tags, *b"ORI "),
        "ta" | "tam" => push_unique_tag(&mut tags, *b"TAM "),
        "te" | "tel" => push_unique_tag(&mut tags, *b"TEL "),
        "kn" | "kan" => push_unique_tag(&mut tags, *b"KAN "),
        "ml" | "mal" => push_unique_tag(&mut tags, *b"MAL "),
        "si" | "sin" => push_unique_tag(&mut tags, *b"SNH "),
        "el" | "ell" => push_unique_tag(&mut tags, *b"ELL "),
        "bg" | "bul" | "bgr" => push_unique_tag(&mut tags, *b"BGR "),
        "sr" | "srp" | "srb" => push_unique_tag(&mut tags, *b"SRB "),
        "ru" | "rus" => push_unique_tag(&mut tags, *b"RUS "),
        "uk" | "ukr" => push_unique_tag(&mut tags, *b"UKR "),
        "hy" | "hye" | "arm" => push_unique_tag(&mut tags, *b"HYE "),
        "ka" | "kat" | "geo" => push_unique_tag(&mut tags, *b"KAT "),
        "am" | "amh" => push_unique_tag(&mut tags, *b"AMH "),
        "ti" | "tir" => push_unique_tag(&mut tags, *b"TGR "),
        "ar" | "ara" => push_unique_tag(&mut tags, *b"ARA "),
        "fa" | "fas" | "per" => push_unique_tag(&mut tags, *b"FAR "),
        "ur" | "urd" => push_unique_tag(&mut tags, *b"URD "),
        "sd" | "snd" => push_unique_tag(&mut tags, *b"SND "),
        "he" | "heb" => {
            push_unique_tag(&mut tags, *b"IWR ");
            push_unique_tag(&mut tags, *b"HEB ");
        }
        "syr" => push_unique_tag(&mut tags, *b"SYR "),
        "syrj" => push_unique_tag(&mut tags, *b"SYRJ"),
        "syrn" => push_unique_tag(&mut tags, *b"SYRN"),
        _ => {}
    }

    for subtag in &subtags {
        match subtag.as_str() {
            "jp" => push_unique_tag(&mut tags, *b"JAN "),
            "zhs" | "hans" => push_unique_tag(&mut tags, *b"ZHS "),
            "zht" | "hant" => push_unique_tag(&mut tags, *b"ZHT "),
            "zhh" | "hk" | "mo" => push_unique_tag(&mut tags, *b"ZHH "),
            "kor" => push_unique_tag(&mut tags, *b"KOR "),
            "bod" | "tib" => push_unique_tag(&mut tags, *b"TIB "),
            "dzo" | "dzn" => push_unique_tag(&mut tags, *b"DZN "),
            "thai" | "tha" | "th" => push_unique_tag(&mut tags, *b"THA "),
            "laoo" | "lao" | "lo" => push_unique_tag(&mut tags, *b"LAO "),
            "khmr" | "khm" | "km" => push_unique_tag(&mut tags, *b"KHM "),
            "mymr" | "mym2" | "mya" | "bur" | "brm" | "my" => push_unique_tag(&mut tags, *b"BRM "),
            "java" | "jav" | "jv" => push_unique_tag(&mut tags, *b"JAV "),
            "bali" | "ban" => push_unique_tag(&mut tags, *b"BAN "),
            "tglg" | "tgl" | "tl" | "fil" => push_unique_tag(&mut tags, *b"TGL "),
            "hin" | "hi" => push_unique_tag(&mut tags, *b"HIN "),
            "mar" | "mr" => push_unique_tag(&mut tags, *b"MAR "),
            "nep" | "ne" => push_unique_tag(&mut tags, *b"NEP "),
            "san" | "sa" => push_unique_tag(&mut tags, *b"SAN "),
            "ben" | "bn" => push_unique_tag(&mut tags, *b"BEN "),
            "asm" | "as" => push_unique_tag(&mut tags, *b"ASM "),
            "pan" | "pa" => push_unique_tag(&mut tags, *b"PAN "),
            "guj" | "gu" => push_unique_tag(&mut tags, *b"GUJ "),
            "ori" | "or" => push_unique_tag(&mut tags, *b"ORI "),
            "tam" | "ta" => push_unique_tag(&mut tags, *b"TAM "),
            "tel" | "te" => push_unique_tag(&mut tags, *b"TEL "),
            "kan" | "kn" => push_unique_tag(&mut tags, *b"KAN "),
            "mal" | "ml" => push_unique_tag(&mut tags, *b"MAL "),
            "snh" | "sin" | "si" => push_unique_tag(&mut tags, *b"SNH "),
            "ell" | "grek" => push_unique_tag(&mut tags, *b"ELL "),
            "bgr" | "bul" | "bg" => push_unique_tag(&mut tags, *b"BGR "),
            "srb" | "srp" | "sr" => push_unique_tag(&mut tags, *b"SRB "),
            "rus" | "ru" => push_unique_tag(&mut tags, *b"RUS "),
            "ukr" | "uk" => push_unique_tag(&mut tags, *b"UKR "),
            "hye" | "arm" | "hy" => push_unique_tag(&mut tags, *b"HYE "),
            "kat" | "geo" | "ka" => push_unique_tag(&mut tags, *b"KAT "),
            "amh" | "am" => push_unique_tag(&mut tags, *b"AMH "),
            "tgr" | "tir" | "ti" => push_unique_tag(&mut tags, *b"TGR "),
            "arab" | "ar" | "ara" => push_unique_tag(&mut tags, *b"ARA "),
            "urd" | "ur" => push_unique_tag(&mut tags, *b"URD "),
            "far" | "fa" | "fas" | "per" => push_unique_tag(&mut tags, *b"FAR "),
            "snd" | "sd" => push_unique_tag(&mut tags, *b"SND "),
            "heb" | "he" => {
                push_unique_tag(&mut tags, *b"IWR ");
                push_unique_tag(&mut tags, *b"HEB ");
            }
            "syrc" | "syr" => push_unique_tag(&mut tags, *b"SYR "),
            "syrj" => push_unique_tag(&mut tags, *b"SYRJ"),
            "syrn" => push_unique_tag(&mut tags, *b"SYRN"),
            _ if (subtag.len() == 3 || subtag.len() == 4)
                && subtag.bytes().all(|byte| byte.is_ascii_alphabetic()) =>
            {
                let mut tag = [b' '; 4];
                for (i, ch) in subtag.chars().take(4).enumerate() {
                    tag[i] = ch.to_ascii_uppercase() as u8;
                }
                push_unique_tag(&mut tags, tag);
            }
            _ => {}
        }
    }

    tags
}

/// Maps a BCP-47 / OpenType locale string to OpenType `Script` tags in priority order.
#[cfg(feature = "layout")]
pub(crate) fn locale_to_script_tags(locale: &str) -> Vec<u32> {
    let subtags = locale_subtags(locale);
    if subtags.is_empty() {
        return Vec::new();
    }

    let mut tags = Vec::new();
    for subtag in &subtags {
        match subtag.as_str() {
            "arab" | "ar" | "ara" | "urd" | "fas" | "per" | "snd" => {
                push_unique_tag(&mut tags, *b"arab")
            }
            "hebr" | "he" | "heb" => push_unique_tag(&mut tags, *b"hebr"),
            "syrc" | "syr" | "syc" | "syrj" | "syrn" => push_unique_tag(&mut tags, *b"syrc"),
            "kana" | "ja" | "jp" | "jpn" => push_unique_tag(&mut tags, *b"kana"),
            "hani" | "zh" | "zho" | "chi" | "zhs" | "zht" | "zhh" => {
                push_unique_tag(&mut tags, *b"hani")
            }
            "bopo" => {
                push_unique_tag(&mut tags, *b"bopo");
                push_unique_tag(&mut tags, *b"hani");
            }
            "hang" | "ko" | "kor" => push_unique_tag(&mut tags, *b"hang"),
            "tibt" | "bo" | "bod" | "tib" | "dz" | "dzo" => push_unique_tag(&mut tags, *b"tibt"),
            "thai" | "th" | "tha" => push_unique_tag(&mut tags, *b"thai"),
            "laoo" | "lo" | "lao" => push_unique_tag(&mut tags, *b"lao "),
            "khmr" | "km" | "khm" => push_unique_tag(&mut tags, *b"khmr"),
            "mym2" | "mymr" | "my" | "mya" | "bur" => {
                push_unique_tag(&mut tags, *b"mym2");
                push_unique_tag(&mut tags, *b"mymr");
            }
            "java" | "jv" | "jav" => push_unique_tag(&mut tags, *b"java"),
            "bali" | "ban" => push_unique_tag(&mut tags, *b"bali"),
            "tglg" | "tl" | "tgl" | "fil" => push_unique_tag(&mut tags, *b"tglg"),
            "hano" => push_unique_tag(&mut tags, *b"hano"),
            "buhd" => push_unique_tag(&mut tags, *b"buhd"),
            "tagb" => push_unique_tag(&mut tags, *b"tagb"),
            "deva" | "dev2" | "hi" | "hin" | "mr" | "mar" | "ne" | "nep" | "sa" | "san" => {
                push_unique_tag(&mut tags, *b"dev2");
                push_unique_tag(&mut tags, *b"deva");
            }
            "beng" | "bng2" | "bn" | "ben" | "as" | "asm" => {
                push_unique_tag(&mut tags, *b"bng2");
                push_unique_tag(&mut tags, *b"beng");
            }
            "guru" | "gur2" | "pa" | "pan" => {
                push_unique_tag(&mut tags, *b"gur2");
                push_unique_tag(&mut tags, *b"guru");
            }
            "gujr" | "gjr2" | "gu" | "guj" => {
                push_unique_tag(&mut tags, *b"gjr2");
                push_unique_tag(&mut tags, *b"gujr");
            }
            "orya" | "ory2" | "or" | "ori" => {
                push_unique_tag(&mut tags, *b"ory2");
                push_unique_tag(&mut tags, *b"orya");
            }
            "taml" | "tml2" | "ta" | "tam" => {
                push_unique_tag(&mut tags, *b"tml2");
                push_unique_tag(&mut tags, *b"taml");
            }
            "telu" | "tel2" | "te" | "tel" => {
                push_unique_tag(&mut tags, *b"tel2");
                push_unique_tag(&mut tags, *b"telu");
            }
            "knda" | "knd2" | "kn" | "kan" => {
                push_unique_tag(&mut tags, *b"knd2");
                push_unique_tag(&mut tags, *b"knda");
            }
            "mlym" | "mlm2" | "ml" | "mal" => {
                push_unique_tag(&mut tags, *b"mlm2");
                push_unique_tag(&mut tags, *b"mlym");
            }
            "sinh" | "si" | "sin" | "snh" => push_unique_tag(&mut tags, *b"sinh"),
            "grek" | "el" | "ell" => push_unique_tag(&mut tags, *b"grek"),
            "cyrl" | "bg" | "bul" | "bgr" | "sr" | "srp" | "srb" | "ru" | "rus" | "uk" | "ukr" => {
                push_unique_tag(&mut tags, *b"cyrl")
            }
            "armn" | "hy" | "hye" | "arm" => push_unique_tag(&mut tags, *b"armn"),
            "geor" | "ka" | "kat" | "geo" => push_unique_tag(&mut tags, *b"geor"),
            "ethi" | "am" | "amh" | "ti" | "tir" => push_unique_tag(&mut tags, *b"ethi"),
            _ if subtag.len() == 4 && subtag.bytes().all(|byte| byte.is_ascii_alphabetic()) => {
                let mut tag = [b' '; 4];
                for (index, byte) in subtag.bytes().take(4).enumerate() {
                    tag[index] = byte;
                }
                push_unique_tag(&mut tags, tag);
            }
            _ => {}
        }
    }

    tags
}
