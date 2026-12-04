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
    Single {
        script: [u8; 4],
        feature: [u8; 4],
        from: u16,
        to: u16,
    },
    Ligature {
        script: [u8; 4],
        feature: [u8; 4],
        components: Vec<u16>,
        to: u16,
    },
}

fn build_sea_font(chars: &[(char, u16)], rules: &[GsubRule], num_glyphs: u16) -> Vec<u8> {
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

    // Group feature indices by script tag
    let mut script_features: BTreeMap<[u8; 4], Vec<u16>> = BTreeMap::new();
    for (idx, rule) in rules.iter().enumerate() {
        let script = match rule {
            GsubRule::Single { script, .. } | GsubRule::Ligature { script, .. } => *script,
        };
        script_features.entry(script).or_default().push(idx as u16);
    }

    let mut script_list = Vec::new();
    push_u16(&mut script_list, script_features.len() as u16);
    let mut script_tables = Vec::new();
    let script_rec_end = 2 + script_features.len() * 6;
    for (script_tag, feat_indices) in &script_features {
        let soff = (script_rec_end + script_tables.len()) as u16;
        script_list.extend_from_slice(script_tag);
        push_u16(&mut script_list, soff);

        // Script table: defaultLangSysOffset = 4, langSysCount = 0
        push_u16(&mut script_tables, 4);
        push_u16(&mut script_tables, 0);
        // DefaultLangSys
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
        let feat = match rule {
            GsubRule::Single { feature, .. } | GsubRule::Ligature { feature, .. } => *feature,
        };
        let foff = (feat_rec_end + feat_tables.len()) as u16;
        feature_list.extend_from_slice(&feat);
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
        match rule {
            GsubRule::Single { from, to, .. } => {
                push_u16(&mut lkp_tables, 1); // LookupType 1
                push_u16(&mut lkp_tables, 0);
                push_u16(&mut lkp_tables, 1);
                push_u16(&mut lkp_tables, 8);
                push_u16(&mut lkp_tables, 2); // Format 2
                push_u16(&mut lkp_tables, 8);
                push_u16(&mut lkp_tables, 1);
                push_u16(&mut lkp_tables, *to);
                push_u16(&mut lkp_tables, 1); // Coverage Format 1
                push_u16(&mut lkp_tables, 1);
                push_u16(&mut lkp_tables, *from);
            }
            GsubRule::Ligature { components, to, .. } => {
                push_u16(&mut lkp_tables, 4); // LookupType 4 (Ligature)
                push_u16(&mut lkp_tables, 0);
                push_u16(&mut lkp_tables, 1);
                push_u16(&mut lkp_tables, 8);
                // LigatureSubst Format 1: format=1, covOff, ligSetCount=1, ligSetOff
                let lig_set_off = 8 + 6; // after Format1 header(8) + Coverage(6)
                push_u16(&mut lkp_tables, 1);
                push_u16(&mut lkp_tables, 8);
                push_u16(&mut lkp_tables, 1);
                push_u16(&mut lkp_tables, lig_set_off);
                // Coverage Format 1 for first component
                push_u16(&mut lkp_tables, 1);
                push_u16(&mut lkp_tables, 1);
                push_u16(&mut lkp_tables, components[0]);
                // LigatureSet: ligatureCount=1, ligatureOffset=4
                push_u16(&mut lkp_tables, 1);
                push_u16(&mut lkp_tables, 4);
                // Ligature: ligGlyph, componentCount, component[1..]
                push_u16(&mut lkp_tables, *to);
                push_u16(&mut lkp_tables, components.len() as u16);
                for &c in &components[1..] {
                    push_u16(&mut lkp_tables, c);
                }
            }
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
        offset = 12 + usize::from(num_tables) * 16 + body.len();
    }
    sfnt.extend_from_slice(&body);
    sfnt
}

fn adv(gid: u16) -> f32 {
    (500.0 + f32::from(gid) * 10.0) * (20.0 / 1000.0)
}

fn assert_glyph_ids_via_advance(glyphs: &[fontcore::PositionedGlyph], expected_gids: &[u16]) {
    let actual: Vec<f32> = glyphs.iter().map(|g| g.glyph.metrics.advance_x).collect();
    let expected: Vec<f32> = expected_gids.iter().copied().map(adv).collect();
    assert_eq!(
        actual.len(),
        expected.len(),
        "glyph count mismatch: {actual:?} vs {expected:?}"
    );
    for (i, (a, e)) in actual.iter().zip(expected.iter()).enumerate() {
        assert!(
            (a - e).abs() < 1e-3,
            "glyph[{i}] advance mismatch: {a} vs {e}"
        );
    }
}

#[test]
fn thai_and_lao_sara_am_decomposition_and_tone_reordering() {
    let chars = [
        // Thai
        ('\u{0E01}', 1), // Ko Kai
        ('\u{0E48}', 2), // Mai Ek
        ('\u{0E33}', 3), // Sara Am
        ('\u{0E4D}', 4), // Nikhahit
        ('\u{0E32}', 5), // Sara Aa
        // Lao
        ('\u{0E81}', 6),  // Ko
        ('\u{0EC8}', 7),  // Mai Ek
        ('\u{0EB3}', 8),  // Am
        ('\u{0ECD}', 9),  // Nikhahit
        ('\u{0EB2}', 10), // Aa
    ];
    let rules = [
        GsubRule::Single {
            script: *b"thai",
            feature: *b"ccmp",
            from: 4,
            to: 11,
        },
        GsubRule::Single {
            script: *b"lao ",
            feature: *b"ccmp",
            from: 9,
            to: 12,
        },
    ];
    let bytes = build_sea_font(&chars, &rules, 15);
    let face = load_font_from_buffer(&bytes).unwrap();
    let engine = FontEngine::new(&face).with_font_size(20.0);

    // Thai: Ko Kai + Mai Ek + Sara Am -> [Ko Kai, Nikhahit(ccmp=11), Mai Ek(2), Sara Aa(5)]
    let thai_run = engine.shape("\u{0E01}\u{0E48}\u{0E33}").unwrap();
    assert_glyph_ids_via_advance(&thai_run.glyphs, &[1, 11, 2, 5]);

    // Lao: Ko + Mai Ek + Am -> [Ko(6), Nikhahit(ccmp=12), Mai Ek(7), Aa(10)]
    let lao_run = engine.shape("\u{0E81}\u{0EC8}\u{0EB3}").unwrap();
    assert_glyph_ids_via_advance(&lao_run.glyphs, &[6, 12, 7, 10]);
}

#[test]
fn khmer_two_part_vowel_split_and_coeng_ro_pref_reordering() {
    let chars = [
        ('\u{1780}', 1), // Ka
        ('\u{17D2}', 2), // Coeng
        ('\u{179A}', 3), // Ro
        ('\u{1781}', 4), // Kha
        ('\u{17BE}', 5), // OE (two-part vowel)
        ('\u{17C1}', 6), // E (left part)
    ];
    let rules = [
        GsubRule::Ligature {
            script: *b"khmr",
            feature: *b"pref",
            components: vec![2, 3],
            to: 10, // Coeng Ro pre-base glyph
        },
        GsubRule::Ligature {
            script: *b"khmr",
            feature: *b"blwf",
            components: vec![2, 4],
            to: 11, // Coeng Kha below-base glyph
        },
    ];
    let bytes = build_sea_font(&chars, &rules, 15);
    let face = load_font_from_buffer(&bytes).unwrap();
    let engine = FontEngine::new(&face).with_font_size(20.0);

    // Ka + Coeng + Ro + OE -> [E(6), CoengRo_pref(10), Ka(1), OE_right(5)]
    let run1 = engine.shape("\u{1780}\u{17D2}\u{179A}\u{17BE}").unwrap();
    assert_glyph_ids_via_advance(&run1.glyphs, &[6, 10, 1, 5]);

    // Ka + Coeng + Kha + OE -> [E(6), Ka(1), CoengKha_blwf(11), OE_right(5)]
    let run2 = engine.shape("\u{1780}\u{17D2}\u{1781}\u{17BE}").unwrap();
    assert_glyph_ids_via_advance(&run2.glyphs, &[6, 1, 11, 5]);
}

#[test]
fn myanmar_kinzi_rphf_e_vowel_and_medial_ra_reordering() {
    let chars = [
        ('\u{1004}', 1), // Nga
        ('\u{103A}', 2), // Asat
        ('\u{1039}', 3), // Virama
        ('\u{1000}', 4), // Ka
        ('\u{103C}', 5), // Medial Ra
        ('\u{1031}', 6), // Vowel Sign E
    ];
    let rules = [
        GsubRule::Ligature {
            script: *b"mym2",
            feature: *b"rphf",
            components: vec![1, 2, 3],
            to: 10, // Kinzi glyph
        },
        GsubRule::Single {
            script: *b"mym2",
            feature: *b"pref",
            from: 5,
            to: 11, // Medial Ra pref glyph
        },
    ];
    let bytes = build_sea_font(&chars, &rules, 15);
    let face = load_font_from_buffer(&bytes).unwrap();
    let engine = FontEngine::new(&face).with_font_size(20.0);

    // Kinzi(Nga+Asat+Virama) + Ka + MedialRa + VowelE ->
    // visual order: [VowelE(6), MedialRa_pref(11), Ka(4), Kinzi_rphf(10)]
    let run = engine
        .shape("\u{1004}\u{103A}\u{1039}\u{1000}\u{103C}\u{1031}")
        .unwrap();
    assert_glyph_ids_via_advance(&run.glyphs, &[6, 11, 4, 10]);
}

#[test]
fn javanese_and_balinese_left_vowel_split_and_pasangan_blwf() {
    let chars = [
        // Javanese: Ka (1), Pangkon (2), Na (3), Taling (4) -> Pasangan Na blwf (11)
        ('\u{A98F}', 1),
        ('\u{A9C0}', 2),
        ('\u{A9A4}', 3),
        ('\u{A9BA}', 4),
        // Balinese: Ka (5), Adeg-adeg (6), Na (7), Taling (8), Tedung (9), Taling Tedung (10) -> Gantungan Na blwf (12)
        ('\u{1B13}', 5),
        ('\u{1B44}', 6),
        ('\u{1B26}', 7),
        ('\u{1B3E}', 8),
        ('\u{1B35}', 9),
        ('\u{1B40}', 10),
    ];
    let rules = [
        GsubRule::Ligature {
            script: *b"java",
            feature: *b"blwf",
            components: vec![2, 3],
            to: 11,
        },
        GsubRule::Ligature {
            script: *b"bali",
            feature: *b"blwf",
            components: vec![6, 7],
            to: 12,
        },
    ];
    let bytes = build_sea_font(&chars, &rules, 15);
    let face = load_font_from_buffer(&bytes).unwrap();
    let engine = FontEngine::new(&face).with_font_size(20.0);

    // Javanese: Ka + Pangkon + Na + Taling -> [Taling(4), Ka(1), Pasangan Na(11)]
    let java_run = engine.shape("\u{A98F}\u{A9C0}\u{A9A4}\u{A9BA}").unwrap();
    assert_glyph_ids_via_advance(&java_run.glyphs, &[4, 1, 11]);

    // Balinese: Ka + Adeg-adeg + Na + Taling Tedung(U+1B40) ->
    // [Taling(8), Ka(5), Gantungan Na(12), Tedung(9)]
    let bali_run = engine.shape("\u{1B13}\u{1B44}\u{1B26}\u{1B40}").unwrap();
    assert_glyph_ids_via_advance(&bali_run.glyphs, &[8, 5, 12, 9]);
}

#[test]
fn philippine_tagalog_kudlit_abvs_shaping() {
    let chars = [
        ('\u{1703}', 1), // Tagalog Ka
        ('\u{1712}', 2), // Tagalog Vowel Sign I
    ];
    let rules = [GsubRule::Ligature {
        script: *b"tglg",
        feature: *b"abvs",
        components: vec![1, 2],
        to: 3,
    }];
    let bytes = build_sea_font(&chars, &rules, 5);
    let face = load_font_from_buffer(&bytes).unwrap();
    let engine = FontEngine::new(&face).with_font_size(20.0);

    let run = engine.shape("\u{1703}\u{1712}").unwrap();
    assert_glyph_ids_via_advance(&run.glyphs, &[3]);
}

#[test]
fn blwf_shrink_followed_by_pref_reordering() {
    let chars = [
        // Khmer: Ka (1), Coeng (2), Kha (3), Ro (4) -> blwf(Coeng+Kha)=11, pref(Coeng+Ro)=12
        ('\u{1780}', 1),
        ('\u{17D2}', 2),
        ('\u{1781}', 3),
        ('\u{179A}', 4),
        // Javanese: Ka (5), Pangkon (6), Na (7), Cakra (8) -> blwf(Pangkon+Na)=13, pref(Cakra)=14
        ('\u{A98F}', 5),
        ('\u{A9C0}', 6),
        ('\u{A9A4}', 7),
        ('\u{A9BF}', 8),
    ];
    let rules = [
        GsubRule::Ligature {
            script: *b"khmr",
            feature: *b"blwf",
            components: vec![2, 3],
            to: 11,
        },
        GsubRule::Ligature {
            script: *b"khmr",
            feature: *b"pref",
            components: vec![2, 4],
            to: 12,
        },
        GsubRule::Ligature {
            script: *b"java",
            feature: *b"blwf",
            components: vec![6, 7],
            to: 13,
        },
        GsubRule::Single {
            script: *b"java",
            feature: *b"pref",
            from: 8,
            to: 14,
        },
    ];
    let bytes = build_sea_font(&chars, &rules, 16);
    let face = load_font_from_buffer(&bytes).unwrap();
    let engine = FontEngine::new(&face).with_font_size(20.0);

    // Khmer: blwf shrinks Coeng+Kha before pref Coeng+Ro is reordered to front
    let khmer_run = engine
        .shape("\u{1780}\u{17D2}\u{1781}\u{17D2}\u{179A}")
        .unwrap();
    assert_glyph_ids_via_advance(&khmer_run.glyphs, &[12, 1, 11]);

    // Javanese: blwf shrinks Pangkon+Na before pref Cakra is reordered to front
    let java_run = engine.shape("\u{A98F}\u{A9C0}\u{A9A4}\u{A9BF}").unwrap();
    assert_glyph_ids_via_advance(&java_run.glyphs, &[14, 5, 13]);
}

#[test]
fn multi_script_font_selects_lao_without_locale() {
    let chars = [
        ('\u{0E01}', 1), // Thai Ko Kai
        ('\u{0E81}', 2), // Lao Ko
        ('\u{0EC8}', 3), // Lao Mai Ek
        ('\u{0EB3}', 4), // Lao Am
        ('\u{0ECD}', 5), // Lao Nikhahit
        ('\u{0EB2}', 6), // Lao Aa
    ];
    let rules = [
        GsubRule::Single {
            script: *b"thai",
            feature: *b"ccmp",
            from: 1,
            to: 10,
        },
        GsubRule::Single {
            script: *b"lao ",
            feature: *b"ccmp",
            from: 5,
            to: 11,
        },
    ];
    let bytes = build_sea_font(&chars, &rules, 12);
    let face = load_font_from_buffer(&bytes).unwrap();
    let engine = FontEngine::new(&face).with_font_size(20.0);

    // Without specifying locale, Lao run must select `lao ` script and apply ccmp to Nikhahit
    let lao_run = engine.shape("\u{0E81}\u{0EC8}\u{0EB3}").unwrap();
    assert_glyph_ids_via_advance(&lao_run.glyphs, &[2, 11, 3, 6]);
}
