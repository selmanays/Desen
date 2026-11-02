//! One broadcaster for genuine source graph owners. Every living retainer
//! receives every report; an internal observer cannot consume a frame's report.
use super::Reports;
use super::world::{G, World};
pub(super) fn take_touched(w: &mut World, g: &mut G, reports: &Reports) -> Vec<u32> {
    let mut owners = Vec::new();
    #[cfg(test)]
    let only_cache = g.oracle_cache_reports_only();
    g.take_touched(&mut owners);
    let mut known = false;
    w.reports.retain(|handle| {
        let Some(places) = handle.upgrade() else {
            return false;
        };
        known |= reports.is(&places);
        let mut places = places.borrow_mut();
        for &owner in &owners {
            #[cfg(test)]
            if only_cache {
                places.insert_cache_hint(owner);
                continue;
            }
            places.insert(owner);
        }
        true
    });
    if !known {
        w.reports.push(reports.downgrade());
    }
    reports.take()
}
