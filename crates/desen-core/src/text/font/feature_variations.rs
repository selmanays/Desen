//! Shared GSUB/GPOS FeatureVariations selection for one normalized instance.
//! Alternate feature tables retain the original LangSys/tag selection.

use std::collections::BTreeMap;

use super::FontError;
use super::reader::{i16_at, u16_at, u32_at};

fn bad() -> FontError {
    FontError::Malformed("layout FeatureVariations")
}

fn spend(work: &mut usize, count: usize) -> Result<(), FontError> {
    *work = work.checked_sub(count).ok_or(FontError::Limit("layout feature selection"))?;
    Ok(())
}

fn relative(data: &[u8], base: usize, field: usize) -> Result<Option<usize>, FontError> {
    let offset = u32_at(data, field).ok_or_else(bad)?;
    if offset == 0 {
        return Ok(None);
    }
    let at = base.checked_add(usize::try_from(offset).map_err(|_| bad())?).ok_or_else(bad)?;
    if at >= data.len() {
        return Err(bad());
    }
    Ok(Some(at))
}

pub(super) fn present(data: &[u8]) -> bool {
    u16_at(data, 2) == Some(1) && u32_at(data, 10).is_some_and(|offset| offset != 0)
}

/// Feature index to alternate feature-table offset in the original layout table.
/// No bytes or selection survive outside the owning parsed GPOS/GSUB program.
pub(super) fn select(
    data: &[u8],
    coords: &[i16],
    work: &mut usize,
) -> Result<BTreeMap<u16, usize>, FontError> {
    let empty = BTreeMap::new();
    if u16_at(data, 2) == Some(0) {
        return Ok(empty);
    }
    let Some(variations) = relative(data, 0, 10)? else { return Ok(empty) };
    if u16_at(data, variations) != Some(1) || u16_at(data, variations + 2) != Some(0) {
        return Ok(empty);
    }
    let features = usize::from(u16_at(data, 6).ok_or_else(bad)?);
    let feature_count = u16_at(data, features).ok_or_else(bad)?;
    let count = usize::try_from(u32_at(data, variations + 4).ok_or_else(bad)?).map_err(|_| bad())?;
    spend(work, count)?;
    let end =
        variations.checked_add(8).and_then(|at| at.checked_add(count.checked_mul(8)?)).ok_or_else(bad)?;
    if end > data.len() {
        return Err(bad());
    }
    for index in 0..count {
        let record = variations + 8 + index * 8;
        let conditions = relative(data, variations, record)?;
        let matches = match conditions {
            None => true,
            Some(at) => matches_conditions(data, at, coords, work)?,
        };
        if !matches {
            continue;
        }
        let Some(substitutions) = relative(data, variations, record + 4)? else { return Ok(empty) };
        if u16_at(data, substitutions) != Some(1) || u16_at(data, substitutions + 2) != Some(0) {
            // Unsupported substitution versions do not consume precedence.
            continue;
        }
        let count = usize::from(u16_at(data, substitutions + 4).ok_or_else(bad)?);
        spend(work, count)?;
        let mut selected = BTreeMap::new();
        let mut previous = None;
        for index in 0..count {
            let record = substitutions + 6 + index * 6;
            let feature = u16_at(data, record).ok_or_else(bad)?;
            if feature >= feature_count || previous.is_some_and(|old| old >= feature) {
                return Err(bad());
            }
            previous = Some(feature);
            let alternate = relative(data, substitutions, record + 2)?.ok_or_else(bad)?;
            // Both readers validate the selected lookup indices and retain their
            // existing work/subtable limits. Validate the shared table header here.
            let count = usize::from(u16_at(data, alternate + 2).ok_or_else(bad)?);
            let end = alternate
                .checked_add(4)
                .and_then(|at| at.checked_add(count.checked_mul(2)?))
                .ok_or_else(bad)?;
            if end > data.len() {
                return Err(bad());
            }
            selected.insert(feature, alternate);
        }
        return Ok(selected);
    }
    Ok(empty)
}

fn matches_conditions(data: &[u8], at: usize, coords: &[i16], work: &mut usize) -> Result<bool, FontError> {
    let count = usize::from(u16_at(data, at).ok_or_else(bad)?);
    spend(work, count)?;
    let mut matches = true;
    for index in 0..count {
        let condition = relative(data, at, at + 2 + index * 4)?.ok_or_else(bad)?;
        if u16_at(data, condition) != Some(1) {
            matches = false;
            continue;
        }
        let axis = usize::from(u16_at(data, condition + 2).ok_or_else(bad)?);
        let min = i16_at(data, condition + 4).ok_or_else(bad)?;
        let max = i16_at(data, condition + 6).ok_or_else(bad)?;
        if !(-16384..=16384).contains(&min) || !(min..=16384).contains(&max) {
            return Err(bad());
        }
        // Invalid axis indices are a nonmatching record, as for unknown formats.
        matches &= coords.get(axis).is_some_and(|value| min <= *value && *value <= max);
    }
    Ok(matches)
}
