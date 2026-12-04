//! South Asian (Indic) script shaping:
//! Devanagari (`dev2`/`deva`), Bengali (`bng2`/`beng`), Gurmukhi (`gur2`/`guru`),
//! Gujarati (`gjr2`/`gujr`), Oriya (`ory2`/`orya`), Tamil (`tml2`/`taml`),
//! Telugu (`tel2`/`telu`), Kannada (`knd2`/`knda`), Malayalam (`mlm2`/`mlym`),
//! and Sinhala (`sinh`).

use super::{Font, ResolvedGlyph, TextRunMode};
use crate::commands::{resolve_feature_tags, FontFeatureSetting, FontVariant};
use crate::opentype::extentions::gsub::{Gsub, GsubGlyph};
use crate::unicode::indic::{
    indic_positional_category, indic_syllabic_category, IndicPositionalCategory,
    IndicSyllabicCategory,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IndicScript {
    Devanagari,
    Bengali,
    Gurmukhi,
    Gujarati,
    Oriya,
    Tamil,
    Telugu,
    Kannada,
    Malayalam,
    Sinhala,
}

impl IndicScript {
    fn ra_char(self) -> Option<char> {
        match self {
            Self::Devanagari => Some('\u{0930}'),
            Self::Bengali => Some('\u{09B0}'),
            Self::Gurmukhi => None,
            Self::Gujarati => Some('\u{0AB0}'),
            Self::Oriya => Some('\u{0B30}'),
            Self::Tamil => Some('\u{0BB0}'),
            Self::Telugu => Some('\u{0C30}'),
            Self::Kannada => Some('\u{0CB0}'),
            Self::Malayalam => Some('\u{0D30}'),
            Self::Sinhala => Some('\u{0DBB}'),
        }
    }
}

fn classify_indic_char(ch: char) -> Option<IndicScript> {
    match ch {
        '\u{0900}'..='\u{097F}' | '\u{A8E0}'..='\u{A8FF}' | '\u{11B00}'..='\u{11B5F}' => {
            Some(IndicScript::Devanagari)
        }
        '\u{0980}'..='\u{09FF}' => Some(IndicScript::Bengali),
        '\u{0A00}'..='\u{0A7F}' => Some(IndicScript::Gurmukhi),
        '\u{0A80}'..='\u{0AFF}' => Some(IndicScript::Gujarati),
        '\u{0B00}'..='\u{0B7F}' => Some(IndicScript::Oriya),
        '\u{0B80}'..='\u{0BFF}' => Some(IndicScript::Tamil),
        '\u{0C00}'..='\u{0C7F}' => Some(IndicScript::Telugu),
        '\u{0C80}'..='\u{0CFF}' => Some(IndicScript::Kannada),
        '\u{0D00}'..='\u{0D7F}' => Some(IndicScript::Malayalam),
        '\u{0D80}'..='\u{0DFF}' => Some(IndicScript::Sinhala),
        _ => None,
    }
}

fn indic_split_vowel(ch: char) -> Option<&'static [char]> {
    match ch {
        // Bengali
        '\u{09CB}' => Some(&['\u{09C7}', '\u{09BE}']),
        '\u{09CC}' => Some(&['\u{09C7}', '\u{09D7}']),
        // Oriya
        '\u{0B48}' => Some(&['\u{0B47}', '\u{0B56}']),
        '\u{0B4B}' => Some(&['\u{0B47}', '\u{0B3E}']),
        '\u{0B4C}' => Some(&['\u{0B47}', '\u{0B57}']),
        // Tamil
        '\u{0BCA}' => Some(&['\u{0BC6}', '\u{0BBE}']),
        '\u{0BCB}' => Some(&['\u{0BC7}', '\u{0BBE}']),
        '\u{0BCC}' => Some(&['\u{0BC6}', '\u{0BD7}']),
        // Telugu
        '\u{0C48}' => Some(&['\u{0C46}', '\u{0C56}']),
        // Kannada
        '\u{0CC0}' => Some(&['\u{0CBF}', '\u{0CD5}']),
        '\u{0CC7}' => Some(&['\u{0CC6}', '\u{0CD5}']),
        '\u{0CC8}' => Some(&['\u{0CC6}', '\u{0CD6}']),
        '\u{0CCA}' => Some(&['\u{0CC6}', '\u{0CC2}']),
        '\u{0CCB}' => Some(&['\u{0CC6}', '\u{0CC2}', '\u{0CD5}']),
        // Malayalam
        '\u{0D4A}' => Some(&['\u{0D46}', '\u{0D3E}']),
        '\u{0D4B}' => Some(&['\u{0D47}', '\u{0D3E}']),
        '\u{0D4C}' => Some(&['\u{0D46}', '\u{0D57}']),
        // Sinhala
        '\u{0DDA}' => Some(&['\u{0DD9}', '\u{0DCA}']),
        '\u{0DDC}' => Some(&['\u{0DD9}', '\u{0DCF}']),
        '\u{0DDD}' => Some(&['\u{0DD9}', '\u{0DCF}', '\u{0DCA}']),
        '\u{0DDE}' => Some(&['\u{0DD9}', '\u{0DDF}']),
        _ => None,
    }
}

fn is_indic_virama(ch: char) -> bool {
    matches!(
        indic_syllabic_category(ch),
        IndicSyllabicCategory::Virama | IndicSyllabicCategory::InvisibleStacker
    )
}

fn is_indic_consonant_or_base(ch: char) -> bool {
    matches!(
        indic_syllabic_category(ch),
        IndicSyllabicCategory::Consonant
            | IndicSyllabicCategory::VowelIndependent
            | IndicSyllabicCategory::ConsonantPlaceholder
            | IndicSyllabicCategory::ConsonantDead
            | IndicSyllabicCategory::ConsonantWithStacker
            | IndicSyllabicCategory::ConsonantHeadLetter
    )
}

fn is_indic_consonant(ch: char) -> bool {
    matches!(
        indic_syllabic_category(ch),
        IndicSyllabicCategory::Consonant | IndicSyllabicCategory::ConsonantDead
    )
}

fn is_syllable_modifier(ch: char) -> bool {
    matches!(
        indic_syllabic_category(ch),
        IndicSyllabicCategory::Bindu | IndicSyllabicCategory::Visarga
    )
}

fn is_left_matra(ch: char) -> bool {
    matches!(
        indic_positional_category(ch),
        IndicPositionalCategory::Left | IndicPositionalCategory::VisualOrderLeft
    )
}

fn split_indic_syllables(glyphs: &[ResolvedGlyph]) -> Vec<std::ops::Range<usize>> {
    let mut ranges = Vec::new();
    let mut start = 0;
    for i in 1..glyphs.len() {
        let ch = glyphs[i].shaping_ch;
        if !is_indic_consonant_or_base(ch) {
            continue;
        }
        let prev = glyphs[i - 1].shaping_ch;
        let prev2 = if i >= 2 {
            Some(glyphs[i - 2].shaping_ch)
        } else {
            None
        };
        let joined_by_virama =
            is_indic_virama(prev) || (prev == '\u{200D}' && prev2.is_some_and(is_indic_virama));
        if !joined_by_virama {
            ranges.push(start..i);
            start = i;
        }
    }
    if start < glyphs.len() {
        ranges.push(start..glyphs.len());
    }
    ranges
}

impl Font {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn try_indic_run(
        &self,
        glyphs: &[ResolvedGlyph],
        locale: Option<&str>,
        font_variant: FontVariant,
        orientation: Option<TextRunMode>,
        custom_features: &[FontFeatureSetting],
        variation_coords: &[f32],
    ) -> Option<Vec<ResolvedGlyph>> {
        let script = glyphs
            .iter()
            .find_map(|g| classify_indic_char(g.shaping_ch))?;
        let gsub = self.current_gsub()?;

        let expanded = self.expand_indic_vowels(glyphs);

        let orientation_tag = orientation
            .map(|mode| match mode {
                TextRunMode::SidewaysLtr => *b"vrtr",
                TextRunMode::MixedUpright => gsub.selected_vertical_tag(true),
                TextRunMode::Standard => gsub.selected_vertical_tag(false),
            })
            .filter(|tag| !crate::commands::is_feature_disabled(*tag, custom_features));

        let mut gsub_glyphs = self.to_gsub_glyphs(&expanded);
        if let Some(loc) = locale {
            for glyph in &mut gsub_glyphs {
                gsub.apply_locale_glyph(glyph, loc);
            }
        }

        let syllable_ranges = split_indic_syllables(&expanded);
        let reordered = self.shape_indic_syllables(
            script,
            &expanded,
            &gsub_glyphs,
            &syllable_ranges,
            gsub,
            locale,
            font_variant,
            orientation_tag,
            custom_features,
            variation_coords,
        );

        let mut out = Vec::with_capacity(reordered.len());
        for gg in reordered {
            let mut resolved = expanded[gg.source_index];
            resolved.glyph_id = gg.glyph_id;
            resolved.ligature_components = gg.ligature_components;
            out.push(resolved);
        }
        Some(out)
    }

    fn expand_indic_vowels(&self, glyphs: &[ResolvedGlyph]) -> Vec<ResolvedGlyph> {
        let mut out = Vec::with_capacity(glyphs.len());
        for &g in glyphs {
            if let Some(parts) = indic_split_vowel(g.shaping_ch) {
                let gids: Option<Vec<usize>> = parts
                    .iter()
                    .map(|&part| self.resolve_cmap_glyph(part))
                    .collect();
                if let Some(gids) = gids {
                    for (idx, (&part, gid)) in parts.iter().zip(gids).enumerate() {
                        let mut part_glyph = g;
                        part_glyph.shaping_ch = part;
                        part_glyph.glyph_id = gid;
                        part_glyph.ligature_components =
                            if idx == 0 { g.ligature_components } else { 1 };
                        out.push(part_glyph);
                    }
                    continue;
                }
            }
            out.push(g);
        }
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn would_substitute_feature(
        &self,
        gsub: &Gsub,
        slice: &[GsubGlyph],
        feature: [u8; 4],
        locale: Option<&str>,
        orientation_tag: Option<[u8; 4]>,
        custom_features: &[FontFeatureSetting],
        variation_coords: &[f32],
    ) -> bool {
        let tags = resolve_feature_tags(&[feature], custom_features, false);
        if tags.is_empty() {
            return false;
        }
        let mut probe = slice.to_vec();
        gsub.apply_feature_glyphs_with_options(
            &mut probe,
            locale,
            &tags,
            orientation_tag,
            self.current_gdef(),
            variation_coords,
        );
        probe.len() != slice.len()
            || probe
                .iter()
                .zip(slice.iter())
                .any(|(a, b)| a.substituted || a.glyph_id != b.glyph_id)
    }

    #[allow(clippy::too_many_arguments)]
    fn shape_indic_syllables(
        &self,
        script: IndicScript,
        expanded: &[ResolvedGlyph],
        gsub_glyphs: &[GsubGlyph],
        syllable_ranges: &[std::ops::Range<usize>],
        gsub: &Gsub,
        locale: Option<&str>,
        font_variant: FontVariant,
        orientation_tag: Option<[u8; 4]>,
        custom_features: &[FontFeatureSetting],
        variation_coords: &[f32],
    ) -> Vec<GsubGlyph> {
        let ccmp_nukt_akhn = resolve_feature_tags(
            &[*b"ccmp", *b"nukt", *b"akhn", *b"rkrf"],
            custom_features,
            false,
        );
        let rphf_tags = resolve_feature_tags(&[*b"rphf"], custom_features, false);
        let pref_tags = resolve_feature_tags(&[*b"pref"], custom_features, false);
        let half_tags = resolve_feature_tags(&[*b"half"], custom_features, false);
        let post_base_tags = resolve_feature_tags(
            &[*b"blwf", *b"pstf", *b"vatu", *b"cjct"],
            custom_features,
            false,
        );
        let mut variant_tags_raw = Vec::new();
        variant_tags_raw.extend_from_slice(font_variant.gsub_feature_tags());
        let variant_tags = resolve_feature_tags(&variant_tags_raw, custom_features, false);

        let mut reordered = Vec::with_capacity(gsub_glyphs.len());

        for range in syllable_ranges {
            let mut syl = gsub_glyphs[range.clone()].to_vec();

            // 1. Apply ccmp, nukt, akhn, rkrf and font-variant features.
            gsub.apply_feature_glyphs_with_options(
                &mut syl,
                locale,
                &ccmp_nukt_akhn,
                orientation_tag,
                self.current_gdef(),
                variation_coords,
            );
            if !variant_tags.is_empty() {
                gsub.apply_feature_glyphs_with_options(
                    &mut syl,
                    locale,
                    &variant_tags,
                    orientation_tag,
                    self.current_gdef(),
                    variation_coords,
                );
            }

            // 2. Detect leading Repha (Ra + Virama [+ ZWJ for Sinhala]).
            let mut reph_glyphs: Vec<GsubGlyph> = Vec::new();
            if let Some(ra) = script.ra_char() {
                let reph_len = if script == IndicScript::Sinhala {
                    if syl.len() >= 4
                        && expanded[syl[0].source_index].shaping_ch == ra
                        && is_indic_virama(expanded[syl[1].source_index].shaping_ch)
                        && expanded[syl[2].source_index].shaping_ch == '\u{200D}'
                    {
                        3
                    } else {
                        0
                    }
                } else if syl.len() >= 3
                    && expanded[syl[0].source_index].shaping_ch == ra
                    && is_indic_virama(expanded[syl[1].source_index].shaping_ch)
                    && expanded[syl[2].source_index].shaping_ch != '\u{200D}'
                    && is_indic_consonant_or_base(expanded[syl[2].source_index].shaping_ch)
                {
                    2
                } else {
                    0
                };

                if reph_len > 0 && !rphf_tags.is_empty() {
                    let mut candidate = syl[..reph_len].to_vec();
                    gsub.apply_feature_glyphs_with_options(
                        &mut candidate,
                        locale,
                        &rphf_tags,
                        orientation_tag,
                        self.current_gdef(),
                        variation_coords,
                    );
                    if candidate.len() < reph_len || candidate.iter().any(|g| g.substituted) {
                        reph_glyphs = candidate;
                        syl.drain(..reph_len);
                    }
                }
            }

            // 3. Find base consonant among remaining glyphs.
            let consonant_indices: Vec<usize> = syl
                .iter()
                .enumerate()
                .filter_map(|(idx, g)| {
                    if is_indic_consonant(expanded[g.source_index].shaping_ch) {
                        Some(idx)
                    } else {
                        None
                    }
                })
                .collect();

            let mut base_pos = consonant_indices.last().copied().unwrap_or(0);
            if consonant_indices.len() > 1 {
                for &c_idx in consonant_indices.iter().rev() {
                    if c_idx == consonant_indices[0] {
                        base_pos = c_idx;
                        break;
                    }
                    if c_idx >= 1
                        && is_indic_virama(expanded[syl[c_idx - 1].source_index].shaping_ch)
                    {
                        let pair = &syl[c_idx - 1..=c_idx];
                        let is_post_or_below = self.would_substitute_feature(
                            gsub,
                            pair,
                            *b"blwf",
                            locale,
                            orientation_tag,
                            custom_features,
                            variation_coords,
                        ) || self.would_substitute_feature(
                            gsub,
                            pair,
                            *b"pstf",
                            locale,
                            orientation_tag,
                            custom_features,
                            variation_coords,
                        ) || self.would_substitute_feature(
                            gsub,
                            pair,
                            *b"pref",
                            locale,
                            orientation_tag,
                            custom_features,
                            variation_coords,
                        );
                        if !is_post_or_below {
                            base_pos = c_idx;
                            break;
                        }
                    } else {
                        base_pos = c_idx;
                        break;
                    }
                }
            }

            // 4. Apply `half` on pre-base slice, and `pref` / `blwf` / `pstf` / `vatu` / `cjct` on post-base.
            let mut pre_base = syl[..base_pos].to_vec();
            let base_and_post = &mut syl[base_pos..];

            if !pre_base.is_empty() && !half_tags.is_empty() {
                gsub.apply_feature_glyphs_with_options(
                    &mut pre_base,
                    locale,
                    &half_tags,
                    orientation_tag,
                    self.current_gdef(),
                    variation_coords,
                );
            }

            let mut pref_glyphs: Vec<GsubGlyph> = Vec::new();
            let mut post_tail: Vec<GsubGlyph> = Vec::new();
            if base_and_post.len() > 1 {
                let mut post = base_and_post[1..].to_vec();
                if !pref_tags.is_empty() {
                    let before_len = post.len();
                    let before_ids: Vec<usize> = post.iter().map(|g| g.glyph_id).collect();
                    gsub.apply_feature_glyphs_with_options(
                        &mut post,
                        locale,
                        &pref_tags,
                        orientation_tag,
                        self.current_gdef(),
                        variation_coords,
                    );
                    if post.len() != before_len
                        || post
                            .iter()
                            .zip(before_ids.iter())
                            .any(|(g, &id)| g.substituted && g.glyph_id != id)
                    {
                        let mut kept = Vec::with_capacity(post.len());
                        for g in post {
                            if g.substituted {
                                pref_glyphs.push(g);
                            } else {
                                kept.push(g);
                            }
                        }
                        post = kept;
                    }
                }
                if !post_base_tags.is_empty() && !post.is_empty() {
                    gsub.apply_feature_glyphs_with_options(
                        &mut post,
                        locale,
                        &post_base_tags,
                        orientation_tag,
                        self.current_gdef(),
                        variation_coords,
                    );
                }
                post_tail = post;
            }

            let mut assembled = Vec::with_capacity(
                pre_base.len() + 1 + post_tail.len() + pref_glyphs.len() + reph_glyphs.len(),
            );
            assembled.extend(pre_base);
            if !base_and_post.is_empty() {
                assembled.push(base_and_post[0]);
            }
            assembled.extend(post_tail);

            // 5. Reorder Left matras -> pref -> base/pre-base/post-base -> Reph -> Bindu/Visarga.
            let mut left_matras = Vec::new();
            let mut middle = Vec::new();
            let mut modifiers = Vec::new();
            for g in assembled {
                let ch = expanded[g.source_index].shaping_ch;
                if is_left_matra(ch) {
                    left_matras.push(g);
                } else if is_syllable_modifier(ch) {
                    modifiers.push(g);
                } else {
                    middle.push(g);
                }
            }

            reordered.extend(left_matras);
            reordered.extend(pref_glyphs);
            reordered.extend(middle);
            reordered.extend(reph_glyphs);
            reordered.extend(modifiers);
        }

        // Stage 2: presentation features across the reordered run.
        let stage2 = resolve_feature_tags(
            &[
                *b"pres", *b"abvs", *b"blws", *b"psts", *b"haln", *b"rlig", *b"rclt", *b"calt",
                *b"clig", *b"liga",
            ],
            custom_features,
            true,
        );
        gsub.apply_feature_glyphs_with_options(
            &mut reordered,
            locale,
            &stage2,
            orientation_tag,
            self.current_gdef(),
            variation_coords,
        );

        reordered
    }
}
