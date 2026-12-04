//! Southeast Asian script shaping: Thai (`thai`), Lao (`lao `), Khmer (`khmr`),
//! and Myanmar (`mym2` / `mymr`).

use super::{Font, ResolvedGlyph, TextRunMode};
use crate::commands::{resolve_feature_tags, FontFeatureSetting, FontVariant};
use crate::opentype::extentions::gsub::GsubGlyph;
use crate::unicode::indic::{
    indic_positional_category, indic_syllabic_category, IndicPositionalCategory,
    IndicSyllabicCategory,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SeaScript {
    Thai,
    Lao,
    Khmer,
    Myanmar,
    Javanese,
    Balinese,
    Philippine,
}

fn classify_sea_char(ch: char) -> Option<SeaScript> {
    match ch {
        '\u{0E00}'..='\u{0E7F}' => Some(SeaScript::Thai),
        '\u{0E80}'..='\u{0EFF}' => Some(SeaScript::Lao),
        '\u{1780}'..='\u{17FF}' | '\u{19E0}'..='\u{19FF}' => Some(SeaScript::Khmer),
        '\u{1000}'..='\u{109F}' | '\u{AA60}'..='\u{AA7F}' | '\u{A9E0}'..='\u{A9FF}' => {
            Some(SeaScript::Myanmar)
        }
        '\u{A980}'..='\u{A9DF}' => Some(SeaScript::Javanese),
        '\u{1B00}'..='\u{1B7F}' => Some(SeaScript::Balinese),
        '\u{1700}'..='\u{177F}' => Some(SeaScript::Philippine),
        _ => None,
    }
}

fn is_thai_tone(ch: char) -> bool {
    matches!(ch, '\u{0E48}'..='\u{0E4B}')
}

fn is_lao_tone(ch: char) -> bool {
    matches!(ch, '\u{0EC8}'..='\u{0ECB}')
}

fn khmer_split_vowel(ch: char) -> Option<(char, char)> {
    match ch {
        '\u{17BE}' | '\u{17BF}' | '\u{17C0}' | '\u{17C4}' | '\u{17C5}' => Some(('\u{17C1}', ch)),
        _ => None,
    }
}

fn balinese_split_vowel(ch: char) -> Option<(char, char)> {
    match ch {
        '\u{1B3B}' => Some(('\u{1B3A}', '\u{1B35}')),
        '\u{1B3D}' => Some(('\u{1B3C}', '\u{1B35}')),
        '\u{1B40}' => Some(('\u{1B3E}', '\u{1B35}')),
        '\u{1B41}' => Some(('\u{1B3F}', '\u{1B35}')),
        '\u{1B43}' => Some(('\u{1B42}', '\u{1B35}')),
        _ => None,
    }
}

fn is_syllable_starter(ch: char, prev: Option<char>) -> bool {
    let cat = indic_syllabic_category(ch);
    if matches!(
        cat,
        IndicSyllabicCategory::Consonant
            | IndicSyllabicCategory::VowelIndependent
            | IndicSyllabicCategory::ConsonantPlaceholder
            | IndicSyllabicCategory::ConsonantHeadLetter
    ) {
        // Following an explicit stacker/virama (Coeng U+17D2, Myanmar Virama U+1039,
        // Javanese Pangkon U+A9C0, or Balinese Adeg-adeg U+1B44),
        // a consonant is subjoined and stays in the same syllable.
        !matches!(
            prev,
            Some('\u{17D2}' | '\u{1039}' | '\u{A9C0}' | '\u{1B44}')
        )
    } else {
        false
    }
}

impl Font {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn try_sea_run(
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
            .find_map(|g| classify_sea_char(g.shaping_ch))?;
        let gsub = self.current_gsub()?;

        let mut expanded = match script {
            SeaScript::Thai => self.expand_thai_lao_am(glyphs, false),
            SeaScript::Lao => self.expand_thai_lao_am(glyphs, true),
            SeaScript::Khmer => self.expand_khmer_vowels(glyphs),
            SeaScript::Balinese => self.expand_balinese_vowels(glyphs),
            SeaScript::Myanmar | SeaScript::Javanese | SeaScript::Philippine => glyphs.to_vec(),
        };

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

        match script {
            SeaScript::Thai | SeaScript::Lao | SeaScript::Philippine => {
                let mut stage1 = vec![*b"ccmp"];
                stage1.extend_from_slice(font_variant.gsub_feature_tags());
                stage1.extend_from_slice(&[
                    *b"abvs", *b"blws", *b"psts", *b"rlig", *b"rclt", *b"calt", *b"clig", *b"liga",
                ]);
                let tags = resolve_feature_tags(&stage1, custom_features, true);
                gsub.apply_feature_glyphs_with_options(
                    &mut gsub_glyphs,
                    locale,
                    &tags,
                    orientation_tag,
                    self.current_gdef(),
                    variation_coords,
                );
            }
            SeaScript::Khmer => {
                self.shape_khmer_syllables(
                    &mut expanded,
                    &mut gsub_glyphs,
                    locale,
                    font_variant,
                    orientation_tag,
                    custom_features,
                    variation_coords,
                );
            }
            SeaScript::Myanmar => {
                self.shape_myanmar_syllables(
                    &mut expanded,
                    &mut gsub_glyphs,
                    locale,
                    font_variant,
                    orientation_tag,
                    custom_features,
                    variation_coords,
                );
            }
            SeaScript::Javanese | SeaScript::Balinese => {
                self.shape_javanese_balinese_syllables(
                    &expanded,
                    &mut gsub_glyphs,
                    locale,
                    font_variant,
                    orientation_tag,
                    custom_features,
                    variation_coords,
                );
            }
        }

        let mut out = Vec::with_capacity(gsub_glyphs.len());
        for gg in gsub_glyphs {
            let mut resolved = expanded[gg.source_index];
            resolved.glyph_id = gg.glyph_id;
            resolved.ligature_components = gg.ligature_components;
            out.push(resolved);
        }
        Some(out)
    }

    pub(super) fn to_gsub_glyphs(&self, glyphs: &[ResolvedGlyph]) -> Vec<GsubGlyph> {
        glyphs
            .iter()
            .enumerate()
            .map(|(source_index, glyph)| GsubGlyph {
                byte_start: glyph.byte_start,
                byte_end: glyph.byte_end,
                glyph_id: glyph.glyph_id,
                source_index,
                substituted: false,
                mkmk_source_ambiguous: false,
                ligature_components: glyph.ligature_components,
            })
            .collect()
    }

    pub(super) fn resolve_cmap_glyph(&self, ch: char) -> Option<usize> {
        let cmap = self.current_cmap().ok()?;
        let gid = cmap.get_glyph_position(ch as u32) as usize;
        if gid != 0 {
            Some(gid)
        } else {
            None
        }
    }

    fn expand_thai_lao_am(&self, glyphs: &[ResolvedGlyph], is_lao: bool) -> Vec<ResolvedGlyph> {
        let (am, nikhahit, aa) = if is_lao {
            ('\u{0EB3}', '\u{0ECD}', '\u{0EB2}')
        } else {
            ('\u{0E33}', '\u{0E4D}', '\u{0E32}')
        };
        let (Some(nik_gid), Some(aa_gid)) = (
            self.resolve_cmap_glyph(nikhahit),
            self.resolve_cmap_glyph(aa),
        ) else {
            return glyphs.to_vec();
        };

        let mut out: Vec<ResolvedGlyph> = Vec::with_capacity(glyphs.len() + 4);
        for &g in glyphs {
            if g.shaping_ch == am {
                let mut nik_glyph = g;
                nik_glyph.shaping_ch = nikhahit;
                nik_glyph.glyph_id = nik_gid;
                nik_glyph.ligature_components = 1;

                let mut aa_glyph = g;
                aa_glyph.shaping_ch = aa;
                aa_glyph.glyph_id = aa_gid;
                aa_glyph.ligature_components = 1;

                // Reorder Nikhahit before immediately preceding tone mark(s).
                let mut insert_at = out.len();
                while insert_at > 0 {
                    let prev_ch = out[insert_at - 1].shaping_ch;
                    let is_tone = if is_lao {
                        is_lao_tone(prev_ch)
                    } else {
                        is_thai_tone(prev_ch)
                    };
                    if is_tone {
                        insert_at -= 1;
                    } else {
                        break;
                    }
                }
                out.insert(insert_at, nik_glyph);
                out.push(aa_glyph);
            } else {
                out.push(g);
            }
        }
        out
    }

    fn expand_khmer_vowels(&self, glyphs: &[ResolvedGlyph]) -> Vec<ResolvedGlyph> {
        let Some(e_gid) = self.resolve_cmap_glyph('\u{17C1}') else {
            return glyphs.to_vec();
        };
        let mut out = Vec::with_capacity(glyphs.len() + 4);
        for &g in glyphs {
            if let Some((left_ch, right_ch)) = khmer_split_vowel(g.shaping_ch) {
                if let Some(right_gid) = self.resolve_cmap_glyph(right_ch) {
                    let mut left_g = g;
                    left_g.shaping_ch = left_ch;
                    left_g.glyph_id = e_gid;
                    left_g.ligature_components = 1;

                    let mut right_g = g;
                    right_g.shaping_ch = right_ch;
                    right_g.glyph_id = right_gid;
                    right_g.ligature_components = 1;

                    out.push(left_g);
                    out.push(right_g);
                    continue;
                }
            }
            out.push(g);
        }
        out
    }

    fn split_syllables(glyphs: &[ResolvedGlyph]) -> Vec<std::ops::Range<usize>> {
        let mut ranges = Vec::new();
        let mut start = 0usize;
        for i in 1..glyphs.len() {
            let prev = Some(glyphs[i - 1].shaping_ch);
            if is_syllable_starter(glyphs[i].shaping_ch, prev) {
                ranges.push(start..i);
                start = i;
            }
        }
        if start < glyphs.len() {
            ranges.push(start..glyphs.len());
        }
        ranges
    }

    #[allow(clippy::too_many_arguments)]
    fn shape_khmer_syllables(
        &self,
        expanded: &mut [ResolvedGlyph],
        gsub_glyphs: &mut Vec<GsubGlyph>,
        locale: Option<&str>,
        font_variant: FontVariant,
        orientation_tag: Option<[u8; 4]>,
        custom_features: &[FontFeatureSetting],
        variation_coords: &[f32],
    ) {
        let Some(gsub) = self.current_gsub() else {
            return;
        };
        let syllable_ranges = Self::split_syllables(expanded);
        let mut stage1_tags = vec![*b"ccmp", *b"pref", *b"blwf", *b"abvf", *b"pstf", *b"cfar"];
        stage1_tags.extend_from_slice(font_variant.gsub_feature_tags());
        let stage1 = resolve_feature_tags(&stage1_tags, custom_features, false);

        let mut reordered = Vec::with_capacity(gsub_glyphs.len());
        for range in syllable_ranges {
            let mut syl = gsub_glyphs[range].to_vec();

            // Apply `pref` separately on Coeng Ro (`U+17D2 + U+179A`) to detect pre-base medial.
            let mut pref_positions = Vec::new();
            let mut i = 0;
            while i + 1 < syl.len() {
                if expanded[syl[i].source_index].shaping_ch == '\u{17D2}'
                    && expanded[syl[i + 1].source_index].shaping_ch == '\u{179A}'
                {
                    let mut pair = vec![syl[i], syl[i + 1]];
                    let pref_tag = resolve_feature_tags(&[*b"pref"], custom_features, false);
                    gsub.apply_feature_glyphs_with_options(
                        &mut pair,
                        locale,
                        &pref_tag,
                        orientation_tag,
                        self.current_gdef(),
                        variation_coords,
                    );
                    if pair.len() == 1 && pair[0].substituted {
                        syl.splice(i..i + 2, pair);
                        pref_positions.push(i);
                        continue;
                    }
                }
                i += 1;
            }

            gsub.apply_feature_glyphs_with_options(
                &mut syl,
                locale,
                &stage1,
                orientation_tag,
                self.current_gdef(),
                variation_coords,
            );

            // Reorder pre-base Left/VisualOrderLeft vowels to the start of the syllable,
            // followed by `pref` Coeng Ro if present.
            let mut left_vowels = Vec::new();
            let mut pref_medials = Vec::new();
            let mut rest = Vec::new();
            for (idx, g) in syl.into_iter().enumerate() {
                let ch = expanded[g.source_index].shaping_ch;
                let pos = indic_positional_category(ch);
                if matches!(
                    pos,
                    IndicPositionalCategory::Left | IndicPositionalCategory::VisualOrderLeft
                ) {
                    left_vowels.push(g);
                } else if pref_positions.contains(&idx) {
                    pref_medials.push(g);
                } else {
                    rest.push(g);
                }
            }
            reordered.extend(left_vowels);
            reordered.extend(pref_medials);
            reordered.extend(rest);
        }

        for (idx, g) in reordered.iter_mut().enumerate() {
            let _ = idx;
            g.substituted = false;
        }
        let stage2 = resolve_feature_tags(
            &[
                *b"pres", *b"abvs", *b"blws", *b"psts", *b"rlig", *b"rclt", *b"calt", *b"clig",
                *b"liga",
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
        *gsub_glyphs = reordered;
    }

    #[allow(clippy::too_many_arguments)]
    fn shape_myanmar_syllables(
        &self,
        expanded: &mut [ResolvedGlyph],
        gsub_glyphs: &mut Vec<GsubGlyph>,
        locale: Option<&str>,
        font_variant: FontVariant,
        orientation_tag: Option<[u8; 4]>,
        custom_features: &[FontFeatureSetting],
        variation_coords: &[f32],
    ) {
        let Some(gsub) = self.current_gsub() else {
            return;
        };

        // Group Myanmar syllables, keeping Kinzi (U+1004 U+103A U+1039) attached to the
        // following base consonant rather than starting a separate syllable.
        let mut syllable_ranges = Vec::new();
        let mut start = 0usize;
        let mut i = 0usize;
        while i < expanded.len() {
            let is_kinzi_at_i = i + 3 < expanded.len()
                && expanded[i].shaping_ch == '\u{1004}'
                && expanded[i + 1].shaping_ch == '\u{103A}'
                && expanded[i + 2].shaping_ch == '\u{1039}';
            if i > start {
                let prev = Some(expanded[i - 1].shaping_ch);
                let prev_was_kinzi = i >= start + 3
                    && expanded[start].shaping_ch == '\u{1004}'
                    && expanded[start + 1].shaping_ch == '\u{103A}'
                    && expanded[start + 2].shaping_ch == '\u{1039}'
                    && i == start + 3;
                if !prev_was_kinzi
                    && (is_kinzi_at_i || is_syllable_starter(expanded[i].shaping_ch, prev))
                {
                    syllable_ranges.push(start..i);
                    start = i;
                }
            }
            if is_kinzi_at_i {
                i += 3;
            } else {
                i += 1;
            }
        }
        if start < expanded.len() {
            syllable_ranges.push(start..expanded.len());
        }

        let mut stage1_tags = vec![*b"ccmp", *b"pref", *b"blwf", *b"pstf"];
        stage1_tags.extend_from_slice(font_variant.gsub_feature_tags());
        let stage1 = resolve_feature_tags(&stage1_tags, custom_features, false);
        let rphf_tags = resolve_feature_tags(&[*b"rphf"], custom_features, false);

        let mut reordered = Vec::with_capacity(gsub_glyphs.len());
        for range in syllable_ranges {
            let mut syl = gsub_glyphs[range].to_vec();

            // Check leading Kinzi (U+1004 + U+103A + U+1039)
            let mut kinzi_glyphs: Vec<GsubGlyph> = Vec::new();
            if syl.len() >= 4
                && expanded[syl[0].source_index].shaping_ch == '\u{1004}'
                && expanded[syl[1].source_index].shaping_ch == '\u{103A}'
                && expanded[syl[2].source_index].shaping_ch == '\u{1039}'
            {
                let mut kinzi = syl[..3].to_vec();
                gsub.apply_feature_glyphs_with_options(
                    &mut kinzi,
                    locale,
                    &rphf_tags,
                    orientation_tag,
                    self.current_gdef(),
                    variation_coords,
                );
                if kinzi.iter().any(|g| g.substituted) || kinzi.len() < 3 {
                    kinzi_glyphs = kinzi;
                    syl.drain(..3);
                }
            }

            gsub.apply_feature_glyphs_with_options(
                &mut syl,
                locale,
                &stage1,
                orientation_tag,
                self.current_gdef(),
                variation_coords,
            );

            // Reorder: Left vowel (U+1031) -> pref medial (U+103C) -> base/other -> Kinzi
            let mut left_vowels = Vec::new();
            let mut pref_medials = Vec::new();
            let mut rest = Vec::new();
            for g in syl {
                let ch = expanded[g.source_index].shaping_ch;
                if ch == '\u{1031}'
                    || matches!(
                        indic_positional_category(ch),
                        IndicPositionalCategory::Left | IndicPositionalCategory::VisualOrderLeft
                    )
                {
                    left_vowels.push(g);
                } else if ch == '\u{103C}' {
                    pref_medials.push(g);
                } else {
                    rest.push(g);
                }
            }
            reordered.extend(left_vowels);
            reordered.extend(pref_medials);
            reordered.extend(rest);
            reordered.extend(kinzi_glyphs);
        }

        let stage2 = resolve_feature_tags(
            &[
                *b"pres", *b"abvs", *b"blws", *b"psts", *b"rlig", *b"rclt", *b"calt", *b"clig",
                *b"liga",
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
        *gsub_glyphs = reordered;
    }

    fn expand_balinese_vowels(&self, glyphs: &[ResolvedGlyph]) -> Vec<ResolvedGlyph> {
        let mut out = Vec::with_capacity(glyphs.len());
        for &g in glyphs {
            if let Some((left_ch, right_ch)) = balinese_split_vowel(g.shaping_ch) {
                if let (Some(left_gid), Some(right_gid)) = (
                    self.resolve_cmap_glyph(left_ch),
                    self.resolve_cmap_glyph(right_ch),
                ) {
                    let mut left = g;
                    left.shaping_ch = left_ch;
                    left.glyph_id = left_gid;
                    let mut right = g;
                    right.shaping_ch = right_ch;
                    right.glyph_id = right_gid;
                    right.ligature_components = 1;
                    out.push(left);
                    out.push(right);
                    continue;
                }
            }
            out.push(g);
        }
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn shape_javanese_balinese_syllables(
        &self,
        expanded: &[ResolvedGlyph],
        gsub_glyphs: &mut Vec<GsubGlyph>,
        locale: Option<&str>,
        font_variant: FontVariant,
        orientation_tag: Option<[u8; 4]>,
        custom_features: &[FontFeatureSetting],
        variation_coords: &[f32],
    ) {
        let Some(gsub) = self.current_gsub() else {
            return;
        };

        let mut syllable_ranges = Vec::new();
        let mut start = 0;
        for i in 1..expanded.len() {
            let prev = Some(expanded[i - 1].shaping_ch);
            if is_syllable_starter(expanded[i].shaping_ch, prev) {
                syllable_ranges.push(start..i);
                start = i;
            }
        }
        if start < expanded.len() {
            syllable_ranges.push(start..expanded.len());
        }

        let mut stage1_tags = vec![*b"ccmp", *b"nukt", *b"pref", *b"blwf", *b"pstf", *b"cjct"];
        stage1_tags.extend_from_slice(font_variant.gsub_feature_tags());
        let stage1 = resolve_feature_tags(&stage1_tags, custom_features, false);
        let pref_tags = resolve_feature_tags(&[*b"pref"], custom_features, false);

        let mut reordered = Vec::with_capacity(gsub_glyphs.len());
        for range in syllable_ranges {
            let mut syl = gsub_glyphs[range].to_vec();

            // Detect pref substitutions (e.g., Balinese/Javanese pre-base medials).
            let mut pref_indices = Vec::new();
            if !pref_tags.is_empty() {
                let before: Vec<usize> = syl.iter().map(|g| g.glyph_id).collect();
                let mut probe = syl.clone();
                gsub.apply_feature_glyphs_with_options(
                    &mut probe,
                    locale,
                    &pref_tags,
                    orientation_tag,
                    self.current_gdef(),
                    variation_coords,
                );
                if probe.len() == syl.len() {
                    for (idx, (a, &b)) in probe.iter().zip(before.iter()).enumerate() {
                        if a.substituted && a.glyph_id != b {
                            pref_indices.push(idx);
                        }
                    }
                }
            }

            gsub.apply_feature_glyphs_with_options(
                &mut syl,
                locale,
                &stage1,
                orientation_tag,
                self.current_gdef(),
                variation_coords,
            );

            let mut left_vowels = Vec::new();
            let mut pref_medials = Vec::new();
            let mut middle = Vec::new();
            let mut modifiers = Vec::new();
            for (idx, g) in syl.into_iter().enumerate() {
                let ch = expanded[g.source_index].shaping_ch;
                if matches!(
                    indic_positional_category(ch),
                    IndicPositionalCategory::Left | IndicPositionalCategory::VisualOrderLeft
                ) {
                    left_vowels.push(g);
                } else if pref_indices.contains(&idx) {
                    pref_medials.push(g);
                } else if matches!(
                    indic_syllabic_category(ch),
                    IndicSyllabicCategory::Bindu | IndicSyllabicCategory::Visarga
                ) {
                    modifiers.push(g);
                } else {
                    middle.push(g);
                }
            }
            reordered.extend(left_vowels);
            reordered.extend(pref_medials);
            reordered.extend(middle);
            reordered.extend(modifiers);
        }

        let stage2 = resolve_feature_tags(
            &[
                *b"pres", *b"abvs", *b"blws", *b"psts", *b"rlig", *b"rclt", *b"calt", *b"clig",
                *b"liga",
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
        *gsub_glyphs = reordered;
    }
}
