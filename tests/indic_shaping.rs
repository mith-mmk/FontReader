#![cfg(feature = "layout")]

use std::collections::BTreeMap;

use fontcore::{load_font_from_buffer, FontEngine};

fn push_u16(buf: &mut Vec<u8>, v: u16) {
    buf.extend_from_slice(&v.to_be_bytes());
}

fn push_u32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_be_bytes());
}

enum GsubRule {
    Ligature {
        script: [u8; 4],
        feature: [u8; 4],
        components: Vec<u16>,
        to: u16,
    },
}

fn build_indic_font(chars: &[(char, u16)], rules: &[GsubRule], num_glyphs: u16) -> Vec<u8> {
    let mut sorted_chars = chars.to_vec();
    sorted_chars.sort_by_key(|&(c, _)| c as u32);

    let mut cmap = Vec::new();
    push_u16(&mut cmap, 0);
    push_u16(&mut cmap, 1);
    push_u16(&mut cmap, 3);
    push_u16(&mut cmap, 10);
    push_u32(&mut cmap, 12);
    push_u16(&mut cmap, 12);
    push_u16(&mut cmap, 0);
    let sub_len = 16 + (sorted_chars.len() as u32) * 12;
    push_u32(&mut cmap, sub_len);
    push_u32(&mut cmap, 0);
    push_u32(&mut cmap, sorted_chars.len() as u32);
    for (ch, gid) in sorted_chars {
        push_u32(&mut cmap, ch as u32);
        push_u32(&mut cmap, ch as u32);
        push_u32(&mut cmap, gid as u32);
    }

    let mut script_features: BTreeMap<[u8; 4], Vec<u16>> = BTreeMap::new();
    for (idx, rule) in rules.iter().enumerate() {
        let GsubRule::Ligature { script, .. } = rule;
        script_features.entry(*script).or_default().push(idx as u16);
    }

    let mut script_list = Vec::new();
    push_u16(&mut script_list, script_features.len() as u16);
    let mut script_tables = Vec::new();
    let script_rec_end = 2 + script_features.len() * 6;
    for (script_tag, feat_indices) in &script_features {
        let soff = (script_rec_end + script_tables.len()) as u16;
        script_list.extend_from_slice(script_tag);
        push_u16(&mut script_list, soff);

        push_u16(&mut script_tables, 4);
        push_u16(&mut script_tables, 0);
        push_u16(&mut script_tables, 0);
        push_u16(&mut script_tables, 0xFFFF);
        push_u16(&mut script_tables, feat_indices.len() as u16);
        for &fidx in feat_indices {
            push_u16(&mut script_tables, fidx);
        }
    }
    script_list.extend_from_slice(&script_tables);

    let mut feature_list = Vec::new();
    push_u16(&mut feature_list, rules.len() as u16);
    let feat_rec_end = 2 + rules.len() * 6;
    let mut feat_tables = Vec::new();
    for (idx, rule) in rules.iter().enumerate() {
        let GsubRule::Ligature { feature, .. } = rule;
        let foff = (feat_rec_end + feat_tables.len()) as u16;
        feature_list.extend_from_slice(feature);
        push_u16(&mut feature_list, foff);
        push_u16(&mut feat_tables, 0);
        push_u16(&mut feat_tables, 1);
        push_u16(&mut feat_tables, idx as u16);
    }
    feature_list.extend_from_slice(&feat_tables);

    let mut lookup_list = Vec::new();
    push_u16(&mut lookup_list, rules.len() as u16);
    let lkp_rec_end = 2 + rules.len() * 2;
    let mut lkp_tables = Vec::new();
    for rule in rules {
        let loff = (lkp_rec_end + lkp_tables.len()) as u16;
        push_u16(&mut lookup_list, loff);
        let GsubRule::Ligature { components, to, .. } = rule;
        push_u16(&mut lkp_tables, 4);
        push_u16(&mut lkp_tables, 0);
        push_u16(&mut lkp_tables, 1);
        push_u16(&mut lkp_tables, 8);
        let lig_set_off = 8 + 6;
        push_u16(&mut lkp_tables, 1);
        push_u16(&mut lkp_tables, 8);
        push_u16(&mut lkp_tables, 1);
        push_u16(&mut lkp_tables, lig_set_off);
        push_u16(&mut lkp_tables, 1);
        push_u16(&mut lkp_tables, 1);
        push_u16(&mut lkp_tables, components[0]);
        push_u16(&mut lkp_tables, 1);
        push_u16(&mut lkp_tables, 4);
        push_u16(&mut lkp_tables, *to);
        push_u16(&mut lkp_tables, components.len() as u16);
        for &c in &components[1..] {
            push_u16(&mut lkp_tables, c);
        }
    }
    lookup_list.extend_from_slice(&lkp_tables);

    let script_off = 10u16;
    let feature_off = script_off + script_list.len() as u16;
    let lookup_off = feature_off + feature_list.len() as u16;
    let mut gsub = Vec::new();
    push_u16(&mut gsub, 1);
    push_u16(&mut gsub, 0);
    push_u16(&mut gsub, script_off);
    push_u16(&mut gsub, feature_off);
    push_u16(&mut gsub, lookup_off);
    gsub.extend_from_slice(&script_list);
    gsub.extend_from_slice(&feature_list);
    gsub.extend_from_slice(&lookup_list);

    let mut head = vec![0u8; 54];
    head[0..4].copy_from_slice(&0x00010000u32.to_be_bytes());
    head[12..16].copy_from_slice(&0x5F0F3CF5u32.to_be_bytes());
    head[18..20].copy_from_slice(&1000u16.to_be_bytes());

    let mut hhea = vec![0u8; 36];
    hhea[0..4].copy_from_slice(&0x00010000u32.to_be_bytes());
    hhea[4..6].copy_from_slice(&800i16.to_be_bytes());
    hhea[6..8].copy_from_slice(&(-200i16).to_be_bytes());
    hhea[34..36].copy_from_slice(&num_glyphs.to_be_bytes());

    let mut maxp = vec![0u8; 6];
    maxp[0..4].copy_from_slice(&0x00005000u32.to_be_bytes());
    maxp[4..6].copy_from_slice(&num_glyphs.to_be_bytes());

    let mut hmtx = Vec::new();
    for gid in 0..num_glyphs {
        push_u16(&mut hmtx, 500 + gid * 10);
        push_u16(&mut hmtx, 0);
    }

    let loca = vec![0u8; (num_glyphs as usize + 1) * 2];
    let glyf = vec![0u8; 4];
    let os2 = vec![0u8; 78];
    let mut name = vec![0u8; 6];
    name[4..6].copy_from_slice(&6u16.to_be_bytes());
    let mut post = vec![0u8; 32];
    post[0..4].copy_from_slice(&0x00030000u32.to_be_bytes());

    let tables: [([u8; 4], Vec<u8>); 11] = [
        (*b"GSUB", gsub),
        (*b"OS/2", os2),
        (*b"cmap", cmap),
        (*b"glyf", glyf),
        (*b"head", head),
        (*b"hhea", hhea),
        (*b"hmtx", hmtx),
        (*b"loca", loca),
        (*b"maxp", maxp),
        (*b"name", name),
        (*b"post", post),
    ];

    let num_tables = tables.len() as u16;
    let mut sfnt = Vec::new();
    push_u32(&mut sfnt, 0x00010000);
    push_u16(&mut sfnt, num_tables);
    push_u16(&mut sfnt, 128);
    push_u16(&mut sfnt, 3);
    push_u16(&mut sfnt, 0);

    let mut offset = 12 + usize::from(num_tables) * 16;
    let mut body = Vec::new();
    for (tag, data) in tables {
        let len = data.len();
        sfnt.extend_from_slice(&tag);
        push_u32(&mut sfnt, 0);
        push_u32(&mut sfnt, offset as u32);
        push_u32(&mut sfnt, len as u32);
        body.extend_from_slice(&data);
        while !body.len().is_multiple_of(4) {
            body.push(0);
        }
        offset += (len + 3) & !3;
    }
    sfnt.extend_from_slice(&body);
    sfnt
}

fn adv(gid: u16) -> f32 {
    (500.0 + f32::from(gid) * 10.0) * (20.0 / 1000.0)
}

fn assert_shaped_gids(font_bytes: &[u8], text: &str, locale: Option<&str>, expected_gids: &[u16]) {
    let face = load_font_from_buffer(font_bytes).expect("load font");
    let mut engine = FontEngine::new(&face).with_font_size(20.0);
    if let Some(loc) = locale {
        engine = engine.with_locale(loc);
    }
    let shaped = engine.shape(text).expect("shape");
    let actual: Vec<f32> = shaped
        .glyphs
        .iter()
        .map(|g| g.glyph.metrics.advance_x)
        .collect();
    let expected: Vec<f32> = expected_gids.iter().copied().map(adv).collect();
    assert_eq!(
        actual.len(),
        expected.len(),
        "glyph count mismatch for {text:?}: {actual:?} vs {expected:?}"
    );
    for (i, (a, e)) in actual.iter().zip(expected.iter()).enumerate() {
        assert!(
            (a - e).abs() < 1e-3,
            "glyph[{i}] advance mismatch for {text:?}: {a} vs {e}"
        );
    }
}

#[test]
fn devanagari_akhn_rphf_half_and_left_matra() {
    // GIDs:
    // 1: Ka (U+0915), 2: Virama (U+094D), 3: Ssa (U+0937), 4: Ra (U+0930),
    // 5: Sa (U+0938), 6: Ta (U+0924), 7: Matra I (U+093F), 8: Anusvara (U+0902)
    // 9: Kssa ligature (akhn), 10: Reph (rphf), 11: Half-Sa (half)
    let chars = [
        ('\u{0915}', 1),
        ('\u{094D}', 2),
        ('\u{0937}', 3),
        ('\u{0930}', 4),
        ('\u{0938}', 5),
        ('\u{0924}', 6),
        ('\u{093F}', 7),
        ('\u{0902}', 8),
    ];
    let rules = [
        GsubRule::Ligature {
            script: *b"dev2",
            feature: *b"akhn",
            components: vec![1, 2, 3],
            to: 9,
        },
        GsubRule::Ligature {
            script: *b"dev2",
            feature: *b"rphf",
            components: vec![4, 2],
            to: 10,
        },
        GsubRule::Ligature {
            script: *b"dev2",
            feature: *b"half",
            components: vec![5, 2],
            to: 11,
        },
    ];
    let font = build_indic_font(&chars, &rules, 12);

    // 1. Akhand ligature: Ka + Virama + Ssa -> Kssa
    assert_shaped_gids(&font, "\u{0915}\u{094D}\u{0937}", Some("hi"), &[9]);

    // 2. Reph + Left Matra I + Anusvara: Ra + Virama + Ka + Matra I + Anusvara
    // -> [Matra I (7), Ka (1), Reph (10), Anusvara (8)]
    assert_shaped_gids(
        &font,
        "\u{0930}\u{094D}\u{0915}\u{093F}\u{0902}",
        Some("hi"),
        &[7, 1, 10, 8],
    );

    // 3. Half form + Left Matra I: Sa + Virama + Ta + Matra I
    // -> [Matra I (7), Half-Sa (11), Ta (6)]
    assert_shaped_gids(
        &font,
        "\u{0938}\u{094D}\u{0924}\u{093F}",
        Some("hi"),
        &[7, 11, 6],
    );
}

#[test]
fn bengali_oriya_tamil_gurmukhi_vowel_split_and_left_reordering() {
    let chars = [
        // Bengali: Ka (1), E (2), AA (3), O (4)
        ('\u{0995}', 1),
        ('\u{09C7}', 2),
        ('\u{09BE}', 3),
        ('\u{09CB}', 4),
        // Oriya: Ka (5), E (6), AA (7), O (8)
        ('\u{0B15}', 5),
        ('\u{0B47}', 6),
        ('\u{0B3E}', 7),
        ('\u{0B4B}', 8),
        // Tamil: Ka (9), E (10), AA (11), O (12)
        ('\u{0B95}', 9),
        ('\u{0BC6}', 10),
        ('\u{0BBE}', 11),
        ('\u{0BCA}', 12),
        // Gurmukhi: Ka (13), Matra I (14)
        ('\u{0A15}', 13),
        ('\u{0A3F}', 14),
    ];
    let rules = [
        GsubRule::Ligature {
            script: *b"bng2",
            feature: *b"ccmp",
            components: vec![1, 1],
            to: 1,
        },
        GsubRule::Ligature {
            script: *b"ory2",
            feature: *b"ccmp",
            components: vec![5, 5],
            to: 5,
        },
        GsubRule::Ligature {
            script: *b"tml2",
            feature: *b"ccmp",
            components: vec![9, 9],
            to: 9,
        },
        GsubRule::Ligature {
            script: *b"gur2",
            feature: *b"ccmp",
            components: vec![13, 13],
            to: 13,
        },
    ];
    let font = build_indic_font(&chars, &rules, 15);

    // Bengali: Ka + O -> [E (2), Ka (1), AA (3)]
    assert_shaped_gids(&font, "\u{0995}\u{09CB}", Some("bn"), &[2, 1, 3]);
    // Oriya: Ka + O -> [E (6), Ka (5), AA (7)]
    assert_shaped_gids(&font, "\u{0B15}\u{0B4B}", Some("or"), &[6, 5, 7]);
    // Tamil: Ka + O -> [E (10), Ka (9), AA (11)]
    assert_shaped_gids(&font, "\u{0B95}\u{0BCA}", Some("ta"), &[10, 9, 11]);
    // Gurmukhi: Ka + Matra I -> [Matra I (14), Ka (13)]
    assert_shaped_gids(&font, "\u{0A15}\u{0A3F}", Some("pa"), &[14, 13]);
}

#[test]
fn gujarati_telugu_kannada_malayalam_sinhala_shaping() {
    let chars = [
        // Gujarati: Ra (1), Virama (2), Ka (3) -> Reph (18)
        ('\u{0AB0}', 1),
        ('\u{0ACD}', 2),
        ('\u{0A95}', 3),
        // Telugu: Ka (4), Virama (5), Ra (6) -> Below-Ra (19)
        ('\u{0C15}', 4),
        ('\u{0C4D}', 5),
        ('\u{0C30}', 6),
        // Kannada: Ka (7), Virama (8), Ra (9) -> Below-Ra (20)
        ('\u{0C95}', 7),
        ('\u{0CCD}', 8),
        ('\u{0CB0}', 9),
        // Malayalam: Ka (10), Virama (11), Ra (12) -> Pre-Ra (21)
        ('\u{0D15}', 10),
        ('\u{0D4D}', 11),
        ('\u{0D30}', 12),
        // Sinhala: Ra (13), Al-lakuna (14), ZWJ (15), Ka (16), Kombuva (17), Aela-pilla (22), O (23) -> Reph (24)
        ('\u{0DBB}', 13),
        ('\u{0DCA}', 14),
        ('\u{200D}', 15),
        ('\u{0D9A}', 16),
        ('\u{0DD9}', 17),
        ('\u{0DCF}', 22),
        ('\u{0DDC}', 23),
    ];
    let rules = [
        GsubRule::Ligature {
            script: *b"gjr2",
            feature: *b"rphf",
            components: vec![1, 2],
            to: 18,
        },
        GsubRule::Ligature {
            script: *b"tel2",
            feature: *b"blwf",
            components: vec![5, 6],
            to: 19,
        },
        GsubRule::Ligature {
            script: *b"knd2",
            feature: *b"blwf",
            components: vec![8, 9],
            to: 20,
        },
        GsubRule::Ligature {
            script: *b"mlm2",
            feature: *b"pref",
            components: vec![11, 12],
            to: 21,
        },
        GsubRule::Ligature {
            script: *b"sinh",
            feature: *b"rphf",
            components: vec![13, 14, 15],
            to: 24,
        },
    ];
    let font = build_indic_font(&chars, &rules, 25);

    // Gujarati Reph: Ra + Virama + Ka -> [Ka (3), Reph (18)]
    assert_shaped_gids(&font, "\u{0AB0}\u{0ACD}\u{0A95}", Some("gu"), &[3, 18]);
    // Telugu Below-base Ra: Ka + Virama + Ra -> [Ka (4), Below-Ra (19)]
    assert_shaped_gids(&font, "\u{0C15}\u{0C4D}\u{0C30}", Some("te"), &[4, 19]);
    // Kannada Below-base Ra: Ka + Virama + Ra -> [Ka (7), Below-Ra (20)]
    assert_shaped_gids(&font, "\u{0C95}\u{0CCD}\u{0CB0}", Some("kn"), &[7, 20]);
    // Malayalam Pre-base Ra: Ka + Virama + Ra -> [Pre-Ra (21), Ka (10)]
    assert_shaped_gids(&font, "\u{0D15}\u{0D4D}\u{0D30}", Some("ml"), &[21, 10]);
    // Sinhala Reph + two-part O: Ra + Al-lakuna + ZWJ + Ka + O -> [Kombuva (17), Ka (16), Aela-pilla (22), Reph (24)]
    assert_shaped_gids(
        &font,
        "\u{0DBB}\u{0DCA}\u{200D}\u{0D9A}\u{0DDC}",
        Some("si"),
        &[17, 16, 22, 24],
    );
}

#[test]
fn devanagari_ccmp_nukt_and_rphf_in_same_syllable() {
    let chars = [
        ('\u{0930}', 1), // Ra
        ('\u{094D}', 2), // Virama
        ('\u{0915}', 3), // Ka
        ('\u{093C}', 4), // Nukta
    ];
    let rules = [
        GsubRule::Ligature {
            script: *b"dev2",
            feature: *b"nukt",
            components: vec![3, 4],
            to: 5, // Qa
        },
        GsubRule::Ligature {
            script: *b"dev2",
            feature: *b"rphf",
            components: vec![1, 2],
            to: 6, // Reph
        },
    ];
    let font = build_indic_font(&chars, &rules, 8);

    // Ra + Virama + Ka + Nukta -> nukt(Ka+Nukta=Qa(5)), rphf(Ra+Virama=Reph(6)) -> [Qa(5), Reph(6)]
    assert_shaped_gids(
        &font,
        "\u{0930}\u{094D}\u{0915}\u{093C}",
        Some("hi"),
        &[5, 6],
    );
}
