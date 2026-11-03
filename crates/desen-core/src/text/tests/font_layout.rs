//! Generated tables use only the pre-existing public Font/Face/shape APIs.
use super::builder::{TestFont, simple_glyph};
use crate::text::{Face, Font, ShapeOptions, shape};
use std::sync::Arc;

fn w(words: &[u16]) -> Vec<u8> {
    words.iter().flat_map(|v| v.to_be_bytes()).collect()
}
fn set16(v: &mut [u8], at: usize, value: usize) {
    v[at..at + 2].copy_from_slice(&(value as u16).to_be_bytes());
}
fn set32(v: &mut [u8], at: usize, value: usize) {
    v[at..at + 4].copy_from_slice(&(value as u32).to_be_bytes());
}
fn coverage(glyphs: &[u16]) -> Vec<u8> {
    let mut v = w(&[1, glyphs.len() as u16]);
    v.extend(w(glyphs));
    v
}
fn class(glyphs: &[(u16, u16)]) -> Vec<u8> {
    let mut v = w(&[2, glyphs.len() as u16]);
    for &(g, c) in glyphs {
        v.extend(w(&[g, g, c]));
    }
    v
}
fn font(tables: Vec<([u8; 4], Vec<u8>)>) -> Vec<u8> {
    let contour = [(0, 0, true), (400, 0, true), (200, 700, true)];
    let base = TestFont {
        units_per_em: 1000,
        cmap: ('A'..='I').enumerate().map(|(i, c)| (c, i as u16 + 1)).collect(),
        advances: vec![500; 12],
        glyphs: (0..12).map(|_| simple_glyph(&[&contour])).collect(),
        kern: vec![],
    }
    .build();
    let n = u16::from_be_bytes(base[4..6].try_into().unwrap()) as usize;
    let mut entries = std::collections::BTreeMap::new();
    for i in 0..n {
        let at = 12 + i * 16;
        let tag: [u8; 4] = base[at..at + 4].try_into().unwrap();
        let start = u32::from_be_bytes(base[at + 8..at + 12].try_into().unwrap()) as usize;
        let len = u32::from_be_bytes(base[at + 12..at + 16].try_into().unwrap()) as usize;
        entries.insert(tag, base[start..start + len].to_vec());
    }
    entries.extend(tables);
    let mut out = vec![0; 12 + entries.len() * 16];
    set32(&mut out, 0, 0x10000);
    set16(&mut out, 4, entries.len());
    for (i, (tag, data)) in entries.into_iter().enumerate() {
        let at = 12 + i * 16;
        out[at..at + 4].copy_from_slice(&tag);
        let start = out.len();
        set32(&mut out, at + 8, start);
        set32(&mut out, at + 12, data.len());
        out.extend(data);
        while !out.len().is_multiple_of(4) {
            out.push(0);
        }
    }
    out
}
fn gsub(lookups: Vec<(u16, u16, Vec<u8>)>, top: &[u16]) -> Vec<u8> {
    let script = w(&[1, 0x6c61, 0x746e, 8, 4, 0, 0, 0xffff, 1, 0]);
    let mut feature = w(&[1, 0x726c, 0x6967, 8, 0, top.len() as u16]);
    feature.extend(w(top));
    let mut list = w(&[lookups.len() as u16]);
    list.resize(2 + lookups.len() * 2, 0);
    for (i, (kind, flags, sub)) in lookups.into_iter().enumerate() {
        let offset = list.len();
        set16(&mut list, 2 + i * 2, offset);
        list.extend(w(&[kind, flags, 1, 8]));
        list.extend(sub);
    }
    let mut out = w(&[1, 0, 10, (10 + script.len()) as u16, (10 + script.len() + feature.len()) as u16]);
    out.extend(script);
    out.extend(feature);
    out.extend(list);
    out
}
fn single(from: u16, to: u16) -> Vec<u8> {
    let mut v = w(&[2, 8, 1, to]);
    v.extend(coverage(&[from]));
    v
}
fn run(table: Vec<u8>, text: &str, extra: Vec<([u8; 4], Vec<u8>)>) -> crate::text::ShapedRun {
    let mut tables = vec![(*b"GSUB", table)];
    tables.extend(extra);
    let face =
        Face::new(Font::from_shared(Arc::from(font(tables))).expect("valid generated font"), &[]).unwrap();
    shape(&face, 1000.0, text, &ShapeOptions::default())
}
fn ids(run: &crate::text::ShapedRun) -> Vec<u16> {
    run.glyphs.iter().map(|g| g.glyph.0).collect()
}

#[test]
fn gsub_single_delta_and_mapping_use_lookup_order() {
    let mut delta = w(&[1, 6, 1]);
    delta.extend(coverage(&[1]));
    let r = run(gsub(vec![(1, 0, delta), (1, 0, single(2, 4))], &[0, 1]), "A", vec![]);
    assert_eq!(ids(&r), vec![4]);
    assert_eq!(r.glyphs[0].cluster, 0);
}
#[test]
fn gsub_multiple_expands_without_reapplying_its_own_lookup() {
    let mut sub = w(&[1, 8, 1, 14]);
    sub.extend(coverage(&[1]));
    sub.extend(w(&[3, 1, 2, 3]));
    let r = run(gsub(vec![(2, 0, sub)], &[0]), "A", vec![]);
    assert_eq!(ids(&r), vec![1, 2, 3]);
    assert!(r.glyphs.iter().all(|g| g.cluster == 0));
    assert_eq!(r.advance, 1500.0);
}
#[test]
fn gsub_alternate_uses_font_preferred_alternative() {
    let mut sub = w(&[1, 8, 1, 14]);
    sub.extend(coverage(&[1]));
    sub.extend(w(&[2, 4, 5]));
    assert_eq!(ids(&run(gsub(vec![(3, 0, sub)], &[0]), "A", vec![])), vec![4]);
}
#[test]
fn gsub_ligature_keeps_ignored_mark_and_merged_source_cluster() {
    let mut sub = w(&[1, 8, 1, 14]);
    sub.extend(coverage(&[1]));
    sub.extend(w(&[1, 4, 5, 2, 2]));
    let mut gdef = w(&[1, 0, 12, 0, 0, 0]);
    gdef.extend(class(&[(1, 1), (2, 1), (3, 3), (5, 2)]));
    let r = run(gsub(vec![(4, 8, sub)], &[0]), "ACB", vec![(*b"GDEF", gdef)]);
    assert_eq!(ids(&r), vec![5, 3]);
    assert!(r.glyphs.iter().all(|g| g.cluster == 0));
    assert_eq!(r.advance, 500.0);
}
fn context(format: u16) -> Vec<u8> {
    match format {
        1 => {
            let mut v = w(&[1, 8, 1, 14]);
            v.extend(coverage(&[1]));
            v.extend(w(&[1, 4, 2, 1, 2, 1, 1]));
            v
        }
        2 => {
            let mut v = w(&[2, 10, 16, 1, 32]);
            v.extend(coverage(&[1]));
            v.extend(class(&[(1, 0), (2, 1)]));
            v.extend(w(&[1, 4, 2, 1, 1, 1, 1]));
            v
        }
        3 => {
            let mut v = w(&[3, 2, 1, 14, 20, 1, 1]);
            v.extend(coverage(&[1]));
            v.extend(coverage(&[2]));
            v
        }
        _ => unreachable!(),
    }
}
#[test]
fn gsub_context_glyph_rules_apply_to_actual_second_input() {
    assert_eq!(
        ids(&run(gsub(vec![(5, 0, context(1)), (1, 0, single(2, 5))], &[0]), "ABC", vec![])),
        vec![1, 5, 3]
    );
}
#[test]
fn gsub_context_class_rules_apply_to_actual_second_input() {
    assert_eq!(
        ids(&run(gsub(vec![(5, 0, context(2)), (1, 0, single(2, 5))], &[0]), "ABC", vec![])),
        vec![1, 5, 3]
    );
}
#[test]
fn gsub_context_coverage_rules_apply_to_actual_second_input() {
    assert_eq!(
        ids(&run(gsub(vec![(5, 0, context(3)), (1, 0, single(2, 5))], &[0]), "ABC", vec![])),
        vec![1, 5, 3]
    );
}
fn chain(format: u16) -> Vec<u8> {
    match format {
        1 => {
            let mut v = w(&[1, 8, 1, 14]);
            v.extend(coverage(&[2]));
            v.extend(w(&[1, 4, 1, 1, 1, 1, 3, 1, 0, 1]));
            v
        }
        2 => {
            let mut v = w(&[2, 14, 20, 20, 20, 1, 42]);
            v.extend(coverage(&[2]));
            v.extend(class(&[(1, 1), (2, 0), (3, 2)]));
            v.extend(w(&[1, 4, 1, 1, 1, 1, 2, 1, 0, 1]));
            v
        }
        3 => {
            let mut v = w(&[3, 1, 20, 1, 26, 1, 32, 1, 0, 1]);
            v.extend(coverage(&[1]));
            v.extend(coverage(&[2]));
            v.extend(coverage(&[3]));
            v
        }
        _ => unreachable!(),
    }
}
#[test]
fn gsub_chained_glyph_context_requires_both_neighbors() {
    let table = gsub(vec![(6, 0, chain(1)), (1, 0, single(2, 5))], &[0]);
    assert_eq!(ids(&run(table.clone(), "ABC", vec![])), vec![1, 5, 3]);
    assert_eq!(ids(&run(table, "ABD", vec![])), vec![1, 2, 4]);
}
#[test]
fn gsub_chained_class_context_requires_both_neighbors() {
    assert_eq!(
        ids(&run(gsub(vec![(6, 0, chain(2)), (1, 0, single(2, 5))], &[0]), "ABC", vec![])),
        vec![1, 5, 3]
    );
}
#[test]
fn gsub_chained_coverage_context_requires_both_neighbors() {
    assert_eq!(
        ids(&run(gsub(vec![(6, 0, chain(3)), (1, 0, single(2, 5))], &[0]), "ABC", vec![])),
        vec![1, 5, 3]
    );
}
#[test]
fn gsub_extension_dispatches_32_bit_relative_subtable() {
    let mut v = w(&[1, 1, 0, 8]);
    v.extend(single(1, 5));
    assert_eq!(ids(&run(gsub(vec![(7, 0, v)], &[0]), "A", vec![])), vec![5]);
}
#[test]
fn gsub_reverse_chain_uses_already_changed_right_context() {
    let mut v = w(&[1, 14, 0, 1, 20, 1, 5]);
    v.extend(coverage(&[2]));
    v.extend(coverage(&[2, 5]));
    assert_eq!(ids(&run(gsub(vec![(8, 0, v)], &[0]), "BBB", vec![])), vec![5, 5, 2]);
}
#[test]
fn gsub_context_actions_follow_modified_input_sequence_after_expansion() {
    let mut ctx = w(&[3, 2, 2, 18, 24, 0, 1, 1, 2]);
    ctx.extend(coverage(&[1]));
    ctx.extend(coverage(&[2]));
    let mut multi = w(&[1, 8, 1, 14]);
    multi.extend(coverage(&[1]));
    multi.extend(w(&[2, 3, 4]));
    assert_eq!(
        ids(&run(
            gsub(vec![(5, 0, ctx.clone()), (2, 0, multi.clone()), (1, 0, single(2, 5))], &[0]),
            "AB",
            vec![]
        )),
        vec![3, 4, 2]
    );
    assert_eq!(
        ids(&run(gsub(vec![(5, 0, ctx), (2, 0, multi), (1, 0, single(4, 5))], &[0]), "AB", vec![])),
        vec![3, 5, 2]
    );
}
#[test]
fn malformed_gsub_output_glyph_is_rejected_at_font_load() {
    let bytes = font(vec![(*b"GSUB", gsub(vec![(1, 0, single(1, 200))], &[0]))]);
    assert!(Font::from_shared(Arc::from(bytes)).is_err(), "out-of-range GSUB output must be rejected");
}
fn colr() -> Vec<u8> {
    let mut v = w(&[0, 1, 0, 14, 0, 20, 2]);
    v.extend(w(&[1, 0, 2, 2, 0, 3, 0xffff]));
    v
}
fn cpal(index: u16) -> Vec<u8> {
    let mut v = w(&[0, 1, 1, 1, 0, 14, index]);
    v.extend([0, 0, 255, 255]);
    v
}
#[test]
fn malformed_colr_palette_reference_is_rejected_at_font_load() {
    let mut c = colr();
    set16(&mut c, 22, 7);
    assert!(
        Font::from_shared(Arc::from(font(vec![(*b"COLR", c), (*b"CPAL", cpal(0))]))).is_err(),
        "COLR palette index outside CPAL cannot load"
    );
}
#[test]
fn malformed_cpal_palette_start_is_rejected_at_font_load() {
    assert!(
        Font::from_shared(Arc::from(font(vec![(*b"COLR", colr()), (*b"CPAL", cpal(1))]))).is_err(),
        "CPAL palette range outside color records cannot load"
    );
}

#[test]
fn gpos_required_feature_is_not_filtered_by_optional_default_features() {
    // The same ordinary SinglePos lookup is selected only by the LangSys
    // required feature or by an optional feature outside the default set.
    let gpos = |required: bool| {
        let mut script = w(&[
            1,
            0x6c61,
            0x746e,
            8, // ScriptList: latn.
            4,
            0, // Script: default LangSys, no named languages.
            0,
            if required { 0 } else { 0xffff },
            if required { 0 } else { 1 },
        ]);
        if !required {
            script.extend(w(&[0]));
        }
        // FeatureList: a valid custom tag, with no optional default behavior.
        let feature = w(&[1, 0x7878, 0x7878, 8, 0, 1, 0]);
        // LookupList → SinglePos format1 → coverage of actual glyph A (1).
        // Its xAdvance is +100 font units; the generated face's advance is500.
        let lookups = w(&[1, 4, 1, 0, 1, 8, 1, 8, 4, 100, 1, 1, 1]);
        let mut table =
            w(&[1, 0, 10, (10 + script.len()) as u16, (10 + script.len() + feature.len()) as u16]);
        table.extend(script);
        table.extend(feature);
        table.extend(lookups);
        table
    };
    let position = |table| {
        let bytes = font(vec![(*b"GPOS", table)]);
        let face =
            Face::new(Font::from_shared(Arc::from(bytes)).expect("valid generated font"), &[]).unwrap();
        shape(&face, 1000.0, "A", &ShapeOptions::default()).advance
    };
    assert_eq!(position(gpos(false)), 500.0, "an unselected optional custom feature remains disabled");
    assert_eq!(position(gpos(true)), 600.0, "a LangSys required feature must run regardless of its tag");
}

// All fixtures use existing public Font/Face/shape APIs. These are bounded
// general work assertions, not elapsed-time thresholds.
fn many_glyph_font(table: Vec<u8>, count: usize) -> Vec<u8> {
    let original = TestFont {
        units_per_em: 1000,
        cmap: vec![('A', 1)],
        advances: vec![500; count],
        glyphs: vec![Vec::new(); count],
        kern: vec![],
    }
    .build();
    let n = u16::from_be_bytes(original[4..6].try_into().unwrap()) as usize;
    let mut tables = std::collections::BTreeMap::new();
    for i in 0..n {
        let at = 12 + i * 16;
        let tag: [u8; 4] = original[at..at + 4].try_into().unwrap();
        let start = u32::from_be_bytes(original[at + 8..at + 12].try_into().unwrap()) as usize;
        let len = u32::from_be_bytes(original[at + 12..at + 16].try_into().unwrap()) as usize;
        tables.insert(tag, original[start..start + len].to_vec());
    }
    tables.insert(*b"GSUB", table);
    let mut out = vec![0; 12 + tables.len() * 16];
    set32(&mut out, 0, 0x10000);
    set16(&mut out, 4, tables.len());
    for (i, (tag, bytes)) in tables.into_iter().enumerate() {
        let at = 12 + i * 16;
        out[at..at + 4].copy_from_slice(&tag);
        let start = out.len();
        set32(&mut out, at + 8, start);
        set32(&mut out, at + 12, bytes.len());
        out.extend(bytes);
        while !out.len().is_multiple_of(4) {
            out.push(0);
        }
    }
    out
}

#[test]
fn gsub_context_coverage_scans_obey_the_real_shared_work_bound() {
    let count = 4096;
    let cov_at = 6 + 2 * count;
    let mut context = w(&[1, cov_at as u16, count as u16]);
    let cov = coverage(&(1..=count as u16).collect::<Vec<_>>());
    // Distinct valid coverage entries may share a valid empty RuleSet.
    // Resolving each coverage ordinal by scanning its whole prefix performs
    // 8,390,656 actual visits, even though there are no actions to execute.
    let set_at = cov_at + cov.len();
    for _ in 0..count {
        context.extend(w(&[set_at as u16]));
    }
    context.extend(cov);
    context.extend(w(&[0]));
    let bytes = many_glyph_font(gsub(vec![(5, 0, context)], &[0]), count + 1);
    let parsed = Font::from_shared(Arc::from(bytes));
    assert!(
        matches!(parsed, Err(crate::text::FontError::Limit(_))),
        "actual context coverage traversal must obey the same bounded processor work: {:?}",
        parsed.as_ref().err()
    );
}

#[test]
fn gsub_multiple_tail_moves_obey_the_real_shared_work_bound() {
    let mut sub = w(&[1, 8, 1, 14]);
    sub.extend(coverage(&[1]));
    sub.extend(w(&[2, 1, 2]));
    // 4096 short substitutions otherwise shift 8,386,560 existing glyphs.
    let text = "A".repeat(4096);
    let shaped = run(gsub(vec![(2, 0, sub)], &[0]), &text, vec![]);
    assert!(
        matches!(shaped.error, Some(crate::text::FontError::Limit(_))),
        "actual Vec growth and shifted suffix work must be charged before mutation"
    );
    assert!(shaped.glyphs.is_empty() && shaped.clusters.is_empty());
    assert_eq!(shaped.advance, 0.0);
}

#[test]
fn gsub_ligature_tail_moves_obey_the_real_shared_work_bound() {
    let mut sub = w(&[1, 8, 1, 14]);
    sub.extend(coverage(&[1]));
    sub.extend(w(&[1, 4, 2, 2, 1]));
    // Repeated two-to-one ligatures otherwise shift 16,773,120 glyphs.
    let text = "A".repeat(8192);
    let shaped = run(gsub(vec![(4, 0, sub)], &[0]), &text, vec![]);
    assert!(
        matches!(shaped.error, Some(crate::text::FontError::Limit(_))),
        "actual ligature removal suffix work must obey the same bounded processor work"
    );
    assert!(shaped.glyphs.is_empty() && shaped.clusters.is_empty());
    assert_eq!(shaped.advance, 0.0);
}

// Version1.1 substitutes feature tables, not the script's feature selection.
fn variable_layout(mut table: Vec<u8>, regions: &[(i16, i16, u16)]) -> Vec<u8> {
    for at in [4, 6, 8] {
        let offset = u16::from_be_bytes(table[at..at + 2].try_into().unwrap()) as usize;
        set16(&mut table, at, offset + 4);
    }
    set16(&mut table, 2, 1);
    table.splice(10..10, [0; 4]);
    let mut variations = w(&[1, 0]);
    variations.extend((regions.len() as u32).to_be_bytes());
    variations.resize(8 + regions.len() * 8, 0);
    for (i, &(min, max, lookup)) in regions.iter().enumerate() {
        let record = 8 + i * 8;
        let condition = variations.len();
        set32(&mut variations, record, condition);
        // ConditionSet offset is relative to the set; inclusive F2DOT14 range.
        variations.extend(w(&[1, 0, 6, 1, 0, min as u16, max as u16]));
        let substitution = variations.len();
        set32(&mut variations, record + 4, substitution);
        // One FeatureTableSubstitution record; its alternate is relative to it.
        variations.extend(w(&[1, 0, 1, 0, 0, 12, 0, 1, lookup]));
    }
    let at = table.len();
    set32(&mut table, 10, at);
    table.extend(variations);
    table
}

fn layout_axis() -> Vec<u8> {
    let mut fvar = w(&[1, 0, 16, 2, 1, 20, 0, 8]);
    fvar.extend(*b"TEST");
    fvar.extend(0i32.to_be_bytes());
    fvar.extend(0i32.to_be_bytes());
    fvar.extend(65536i32.to_be_bytes());
    fvar.extend(w(&[0, 256]));
    fvar
}

#[test]
fn gsub_feature_variations_select_first_matching_instance_without_leaking_between_faces() {
    let base = gsub(vec![(1, 0, single(1, 2)), (1, 0, single(1, 3)), (1, 0, single(1, 4))], &[0]);
    let table = variable_layout(base, &[(8192, 16384, 1), (12288, 16384, 2)]);
    let font =
        Font::from_shared(Arc::from(font(vec![(*b"GSUB", table), (*b"fvar", layout_axis())]))).unwrap();
    let at = |value| {
        let face = Face::new(font.clone(), &[(crate::text::Tag(*b"TEST"), value)]).unwrap();
        ids(&shape(&face, 1000.0, "A", &ShapeOptions::default()))
    };
    assert_eq!(at(0.0), vec![2], "unmatched instances use the ordinary feature");
    assert_eq!(at(0.5), vec![3], "the lower bound is inclusive");
    assert_eq!(at(1.0), vec![3], "the first matching record wins, including the upper bound");
    assert_eq!(at(0.0), vec![2], "a face cannot mutate another instance's feature selection");
}

#[test]
fn gpos_feature_variations_keep_feature_selection_and_use_normalized_avar_coordinates() {
    let pos = |advance| {
        let mut sub = w(&[1, 8, 4, advance]);
        sub.extend(coverage(&[1]));
        sub
    };
    let mut base = gsub(vec![(1, 0, pos(100)), (1, 0, pos(200))], &[0]);
    let feature = u16::from_be_bytes(base[6..8].try_into().unwrap()) as usize;
    base[feature + 2..feature + 6].copy_from_slice(b"kern");
    let table = variable_layout(base, &[(4096, 4096, 1)]);
    // The real avar maps normalized +0.5 to +0.25 before condition testing.
    let avar = w(&[1, 0, 0, 1, 4, 0xc000, 0xc000, 0, 0, 8192, 4096, 16384, 16384]);
    let advance = |table, value| {
        let font = Font::from_shared(Arc::from(font(vec![
            (*b"GPOS", table),
            (*b"fvar", layout_axis()),
            (*b"avar", avar.clone()),
        ])))
        .unwrap();
        let face = Face::new(font, &[(crate::text::Tag(*b"TEST"), value)]).unwrap();
        shape(&face, 1000.0, "A", &ShapeOptions::default()).advance
    };
    assert_eq!(advance(table.clone(), 0.0), 600.0);
    assert_eq!(advance(table.clone(), 0.5), 700.0, "FeatureVariations uses the mapped instance coordinate");
    assert_eq!(advance(table.clone(), 1.0), 600.0, "outside the exact condition uses the default table");
    let mut optional = table;
    let feature = u16::from_be_bytes(optional[6..8].try_into().unwrap()) as usize;
    optional[feature + 2..feature + 6].copy_from_slice(b"xxxx");
    assert_eq!(advance(optional, 0.5), 500.0, "a variation cannot enable an unselected feature");
}
