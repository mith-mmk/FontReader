#![cfg(feature = "layout")]

use fontcore::{
    load_font_from_buffer, segment_script_runs, unicode_script, FontEngine, UnicodeScript,
};

fn push_u16(buf: &mut Vec<u8>, v: u16) {
    buf.extend_from_slice(&v.to_be_bytes());
}

fn push_u32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_be_bytes());
}

fn build_synthetic_script_locl_font(
    chars: &[(char, u16)],
    // (script_tag, lang_tag_or_zero, from_gid, to_gid)
    locl_rules: &[([u8; 4], [u8; 4], u16, u16)],
    num_glyphs: u16,
) -> Vec<u8> {
    // Build cmap format 12
    let mut sorted_chars = chars.to_vec();
    sorted_chars.sort_by_key(|&(c, _)| c as u32);
    let mut cmap = Vec::new();
    push_u16(&mut cmap, 0); // version
    push_u16(&mut cmap, 1); // numTables
    push_u16(&mut cmap, 3); // platformID = Windows
    push_u16(&mut cmap, 10); // encodingID = UCS-4
    push_u32(&mut cmap, 12); // offset
                             // Format 12 subtable at offset 12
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

    // Build GSUB: one SingleSubst Format 2 lookup per locl rule, one `locl` feature per rule,
    // and ScriptList grouping LangSys records per script tag.
    let mut scripts_map: std::collections::BTreeMap<[u8; 4], Vec<([u8; 4], u16)>> =
        std::collections::BTreeMap::new();
    for (feat_idx, &(script_tag, lang_tag, _, _)) in locl_rules.iter().enumerate() {
        scripts_map
            .entry(script_tag)
            .or_default()
            .push((lang_tag, feat_idx as u16));
    }

    // GSUB header (10 bytes): version 1.0, scriptListOffset, featureListOffset, lookupListOffset
    let mut script_list = Vec::new();
    push_u16(&mut script_list, scripts_map.len() as u16);
    let mut script_tables = Vec::new();
    let script_records_end = 2 + scripts_map.len() * 6;
    for (script_tag, langs) in &scripts_map {
        let script_off = (script_records_end + script_tables.len()) as u16;
        script_list.extend_from_slice(script_tag);
        push_u16(&mut script_list, script_off);

        let default_feat = langs
            .iter()
            .find(|&&(l, _)| l == [0, 0, 0, 0])
            .map(|&(_, f)| f);
        let named_langs: Vec<([u8; 4], u16)> = langs
            .iter()
            .copied()
            .filter(|&(l, _)| l != [0, 0, 0, 0])
            .collect();

        let mut st = Vec::new();
        let lang_rec_start = 4 + named_langs.len() * 6;
        let mut lang_tables = Vec::new();

        if let Some(fidx) = default_feat {
            let def_off = (lang_rec_start + lang_tables.len()) as u16;
            push_u16(&mut st, def_off);
            // LangSys: lookupOrder=0, reqFeatureIndex=0xFFFF, featureCount=1, featureIndex
            push_u16(&mut lang_tables, 0);
            push_u16(&mut lang_tables, 0xFFFF);
            push_u16(&mut lang_tables, 1);
            push_u16(&mut lang_tables, fidx);
        } else {
            push_u16(&mut st, 0);
        }

        push_u16(&mut st, named_langs.len() as u16);
        for (lang_tag, fidx) in named_langs {
            let loff = (lang_rec_start + lang_tables.len()) as u16;
            st.extend_from_slice(&lang_tag);
            push_u16(&mut st, loff);
            push_u16(&mut lang_tables, 0);
            push_u16(&mut lang_tables, 0xFFFF);
            push_u16(&mut lang_tables, 1);
            push_u16(&mut lang_tables, fidx);
        }
        st.extend_from_slice(&lang_tables);
        script_tables.extend_from_slice(&st);
    }
    script_list.extend_from_slice(&script_tables);

    // FeatureList
    let mut feature_list = Vec::new();
    push_u16(&mut feature_list, locl_rules.len() as u16);
    let feat_rec_end = 2 + locl_rules.len() * 6;
    let mut feat_tables = Vec::new();
    for idx in 0..locl_rules.len() {
        let foff = (feat_rec_end + feat_tables.len()) as u16;
        feature_list.extend_from_slice(b"locl");
        push_u16(&mut feature_list, foff);
        push_u16(&mut feat_tables, 0); // featureParams
        push_u16(&mut feat_tables, 1); // lookupCount
        push_u16(&mut feat_tables, idx as u16); // lookupIndex
    }
    feature_list.extend_from_slice(&feat_tables);

    // LookupList (each lookup is SingleSubst Format 2 with 1 glyph)
    let mut lookup_list = Vec::new();
    push_u16(&mut lookup_list, locl_rules.len() as u16);
    let lkp_rec_end = 2 + locl_rules.len() * 2;
    let mut lkp_tables = Vec::new();
    for &(_, _, from_gid, to_gid) in locl_rules {
        let loff = (lkp_rec_end + lkp_tables.len()) as u16;
        push_u16(&mut lookup_list, loff);
        // Lookup: type=1 (SingleSubst), flag=0, subTableCount=1, subTableOffset=8
        push_u16(&mut lkp_tables, 1);
        push_u16(&mut lkp_tables, 0);
        push_u16(&mut lkp_tables, 1);
        push_u16(&mut lkp_tables, 8);
        // SingleSubst Format 2: format=2, covOffset=8, glyphCount=1, substGid=to_gid
        push_u16(&mut lkp_tables, 2);
        push_u16(&mut lkp_tables, 8);
        push_u16(&mut lkp_tables, 1);
        push_u16(&mut lkp_tables, to_gid);
        // Coverage Format 1: format=1, glyphCount=1, gid=from_gid
        push_u16(&mut lkp_tables, 1);
        push_u16(&mut lkp_tables, 1);
        push_u16(&mut lkp_tables, from_gid);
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

    // Minimal head, hhea, maxp, hmtx, loca, glyf
    let mut head = vec![0u8; 54];
    head[0..4].copy_from_slice(&0x00010000u32.to_be_bytes());
    head[12..16].copy_from_slice(&0x5F0F3CF5u32.to_be_bytes());
    head[18..20].copy_from_slice(&1000u16.to_be_bytes()); // unitsPerEm = 1000
    head[50..52].copy_from_slice(&0i16.to_be_bytes()); // indexToLocFormat = 0 (short)

    let mut hhea = vec![0u8; 36];
    hhea[0..4].copy_from_slice(&0x00010000u32.to_be_bytes());
    hhea[4..6].copy_from_slice(&800i16.to_be_bytes()); // ascender
    hhea[6..8].copy_from_slice(&(-200i16).to_be_bytes()); // descender
    hhea[34..36].copy_from_slice(&num_glyphs.to_be_bytes());

    let mut maxp = vec![0u8; 6];
    maxp[0..4].copy_from_slice(&0x00005000u32.to_be_bytes());
    maxp[4..6].copy_from_slice(&num_glyphs.to_be_bytes());

    // Unique advance width per glyph ID so we can observe exact GSUB substitutions via advance_x!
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

    let mut offset = 12 + tables.len() * 16;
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

#[test]
fn uax24_segments_mixed_scripts_common_inherited_and_paired_punctuation() {
    assert_eq!(unicode_script('A'), UnicodeScript::Latin);
    assert_eq!(unicode_script('Ω'), UnicodeScript::Greek);
    assert_eq!(unicode_script('Б'), UnicodeScript::Cyrillic);
    assert_eq!(unicode_script('Ա'), UnicodeScript::Armenian);
    assert_eq!(unicode_script('ა'), UnicodeScript::Georgian);
    assert_eq!(unicode_script('ሀ'), UnicodeScript::Ethiopic);
    assert_eq!(unicode_script('א'), UnicodeScript::Hebrew);
    assert_eq!(unicode_script('ܐ'), UnicodeScript::Syriac);
    assert_eq!(unicode_script('ཀ'), UnicodeScript::Tibetan);
    assert_eq!(unicode_script('ㄅ'), UnicodeScript::Bopomofo);
    assert_eq!(unicode_script('ㇷ'), UnicodeScript::Katakana);

    // Paired brackets adopt the enclosing script; combining mark (Inherited) stays with base.
    let mixed = "Hello (world) Γειά БГД Աբգ აბგ ሀሁ אב ܐܒ ཀཁ ㄅㄆ ㇷ\u{309A}「あ」";
    let runs = segment_script_runs(mixed);
    let collected: Vec<(UnicodeScript, &str)> = runs
        .iter()
        .map(|r| (r.script, &mixed[r.byte_range.clone()]))
        .collect();

    assert_eq!(
        collected,
        vec![
            (UnicodeScript::Latin, "Hello (world) "),
            (UnicodeScript::Greek, "Γειά "),
            (UnicodeScript::Cyrillic, "БГД "),
            (UnicodeScript::Armenian, "Աբգ "),
            (UnicodeScript::Georgian, "აბგ "),
            (UnicodeScript::Ethiopic, "ሀሁ "),
            (UnicodeScript::Hebrew, "אב "),
            (UnicodeScript::Syriac, "ܐܒ "),
            (UnicodeScript::Tibetan, "ཀཁ "),
            (UnicodeScript::Bopomofo, "ㄅㄆ "),
            (UnicodeScript::Katakana, "ㇷ\u{309A}「"),
            (UnicodeScript::Hiragana, "あ"),
            (UnicodeScript::Katakana, "」"),
        ]
    );
}

#[test]
fn synthetic_script_and_locale_locl_variants_and_ainu_kana() {
    // Glyph IDs 1..=12 are base glyphs, 20..=34 are localized/script-substituted targets.
    let chars = [
        ('Ω', 1),        // Greek
        ('б', 2),        // Cyrillic
        ('字', 3),       // Han
        ('ㄅ', 4),       // Bopomofo
        ('ཀ', 5),        // Tibetan
        ('ㇷ', 6),       // Ainu Katakana Phonetic Extension U+31F7
        ('\u{309A}', 7), // Combining semi-voiced sound mark
        ('Ա', 8),        // Armenian
        ('ა', 9),        // Georgian
        ('ሀ', 10),       // Ethiopic
        ('א', 11),       // Hebrew
        ('ܐ', 12),       // Syriac
    ];
    let rules = [
        (*b"grek", *b"ELL ", 1, 20),
        (*b"cyrl", *b"BGR ", 2, 21),
        (*b"cyrl", *b"SRB ", 2, 22),
        (*b"hani", *b"ZHS ", 3, 23),
        (*b"hani", *b"ZHT ", 3, 24),
        (*b"hani", *b"ZHH ", 3, 25),
        (*b"bopo", [0, 0, 0, 0], 4, 26),
        (*b"tibt", *b"TIB ", 5, 27),
        (*b"tibt", *b"DZN ", 5, 28),
        (*b"kana", *b"JAN ", 6, 29),
        (*b"armn", [0, 0, 0, 0], 8, 30),
        (*b"geor", [0, 0, 0, 0], 9, 31),
        (*b"ethi", [0, 0, 0, 0], 10, 32),
        (*b"hebr", [0, 0, 0, 0], 11, 33),
        (*b"syrc", [0, 0, 0, 0], 12, 34),
    ];
    let font_bytes = build_synthetic_script_locl_font(&chars, &rules, 35);
    let face = load_font_from_buffer(&font_bytes).expect("load synthetic script font");

    let adv = |gid: u16| (500.0 + f32::from(gid) * 10.0) * (20.0 / 1000.0);

    // Greek ELL locl
    let run_el = FontEngine::new(&face)
        .with_font_size(20.0)
        .with_locale("el")
        .shape("Ω")
        .unwrap();
    assert!((run_el.glyphs[0].glyph.metrics.advance_x - adv(20)).abs() < 1e-3);

    // Cyrillic BGR vs SRB locl
    let run_bg = FontEngine::new(&face)
        .with_font_size(20.0)
        .with_locale("bg")
        .shape("б")
        .unwrap();
    let run_sr = FontEngine::new(&face)
        .with_font_size(20.0)
        .with_locale("sr")
        .shape("б")
        .unwrap();
    assert!((run_bg.glyphs[0].glyph.metrics.advance_x - adv(21)).abs() < 1e-3);
    assert!((run_sr.glyphs[0].glyph.metrics.advance_x - adv(22)).abs() < 1e-3);

    // Chinese ZHS / ZHT / ZHH locl
    let run_zhs = FontEngine::new(&face)
        .with_font_size(20.0)
        .with_locale("zh-Hans")
        .shape("字")
        .unwrap();
    let run_zht = FontEngine::new(&face)
        .with_font_size(20.0)
        .with_locale("zh-Hant")
        .shape("字")
        .unwrap();
    let run_zhh = FontEngine::new(&face)
        .with_font_size(20.0)
        .with_locale("zh-HK")
        .shape("字")
        .unwrap();
    assert!((run_zhs.glyphs[0].glyph.metrics.advance_x - adv(23)).abs() < 1e-3);
    assert!((run_zht.glyphs[0].glyph.metrics.advance_x - adv(24)).abs() < 1e-3);
    assert!((run_zhh.glyphs[0].glyph.metrics.advance_x - adv(25)).abs() < 1e-3);

    // Tibetan bo vs dz
    let run_bo = FontEngine::new(&face)
        .with_font_size(20.0)
        .with_locale("bo")
        .shape("ཀ")
        .unwrap();
    let run_dz = FontEngine::new(&face)
        .with_font_size(20.0)
        .with_locale("dz")
        .shape("ཀ")
        .unwrap();
    assert!((run_bo.glyphs[0].glyph.metrics.advance_x - adv(27)).abs() < 1e-3);
    assert!((run_dz.glyphs[0].glyph.metrics.advance_x - adv(28)).abs() < 1e-3);

    // Ainu kana (U+31F7 + U+309A) with ja locale
    let run_ainu = FontEngine::new(&face)
        .with_font_size(20.0)
        .with_locale("ja")
        .shape("ㇷ\u{309A}")
        .unwrap();
    assert!((run_ainu.glyphs[0].glyph.metrics.advance_x - adv(29)).abs() < 1e-3);

    // Mixed-script automatic UAX #24 script selection (locale = None) for
    // Bopomofo, Armenian, Georgian, Ethiopic, Hebrew, Syriac
    let mixed = "ㄅԱაሀאܐ";
    let run_mixed = FontEngine::new(&face)
        .with_font_size(20.0)
        .shape(mixed)
        .unwrap();
    assert_eq!(run_mixed.glyphs.len(), 6);
    let expected_gids = [26u16, 30, 31, 32, 33, 34];
    for (glyph, gid) in run_mixed.glyphs.iter().zip(expected_gids) {
        assert!((glyph.glyph.metrics.advance_x - adv(gid)).abs() < 1e-3);
    }
}
