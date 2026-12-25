//! Which bytes each connection fetches.
use crate::Part;
use std::collections::HashSet;

/// Splitting off less than this isn't worth another request.
pub(crate) const MIN_PART: u64 = 1 << 20;
/// The end of a file whose size the site doesn't say.
pub(crate) const UNKNOWN: u64 = u64::MAX;

/// Equal parts for a new download, none under `MIN_PART`.
pub(crate) fn plan(size: Option<u64>, connections: u8) -> Vec<Part> {
    let part = |start, end| Part { start, end, done: 0, speed: 0 };
    let Some(size) = size else { return vec![part(0, UNKNOWN)] };
    let n = (size / MIN_PART).clamp(1, u64::from(connections.max(1)));
    let at = |i: u64| (u128::from(size) * u128::from(i) / u128::from(n)) as u64;
    (0..n).map(|i| part(at(i), at(i + 1))).collect()
}

fn left(p: &Part) -> u64 {
    (p.end - p.start).saturating_sub(p.done)
}

/// A part for an idle connection: one nobody has, else the second half of the largest one left.
pub(crate) fn claim(parts: &mut Vec<Part>, owned: &HashSet<usize>, split: bool) -> Option<usize> {
    if let Some(i) = (0..parts.len()).find(|i| !owned.contains(i) && left(&parts[*i]) > 0) {
        return Some(i);
    }
    let i = (0..parts.len()).max_by_key(|&i| left(&parts[i]))?;
    let half = left(&parts[i]) / 2;
    // The owner stays at least `half` behind the cut, so no byte is fetched by both.
    if !split || half < MIN_PART || parts[i].end == UNKNOWN {
        return None;
    }
    let end = parts[i].end;
    parts[i].end = end - half;
    parts.push(Part { start: end - half, end, done: 0, speed: 0 });
    Some(parts.len() - 1)
}

/// Whether the parts cover `0..size` once each, as a saved list must.
pub(crate) fn whole(parts: &[Part], size: Option<u64>) -> bool {
    let mut sorted: Vec<&Part> = parts.iter().collect();
    sorted.sort_by_key(|p| p.start);
    let mut at = 0;
    for p in sorted {
        if p.start != at || p.end < p.start || p.done > p.end - p.start {
            return false;
        }
        at = p.end;
    }
    at == size.unwrap_or(UNKNOWN)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn z04_parts_are_at_least_a_mebibyte_and_cover_the_file() {
        for (size, connections, count) in
            [(0, 8, 1), (100, 8, 1), (3 * MIN_PART + 5, 8, 3), (64 * MIN_PART, 8, 8)]
        {
            let parts = plan(Some(size), connections);
            assert_eq!(parts.len(), count);
            assert!(whole(&parts, Some(size)));
        }
    }

    #[test]
    fn z04_an_idle_connection_takes_half_of_the_largest() {
        let mut parts = plan(Some(8 * MIN_PART), 2);
        parts[0].done = 3 * MIN_PART;
        let owned = HashSet::from([0, 1]);
        assert_eq!(claim(&mut parts, &owned, true), Some(2));
        assert_eq!((parts[1].end, parts[2].start, parts[2].end), (6 * MIN_PART, 6 * MIN_PART, 8 * MIN_PART));
        assert!(whole(&parts, Some(8 * MIN_PART)));
        parts[1].done = parts[1].end - parts[1].start;
        parts[2].done = 1;
        assert_eq!(claim(&mut parts, &HashSet::from([0, 1, 2]), true), None, "too little left");
    }
}
