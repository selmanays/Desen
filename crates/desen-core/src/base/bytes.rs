//! Byte counts of the standard containers, as least or as most they hold.
//!
//! An engine fits the drawings it keeps between two counts: the drawings
//! are weighed as most they can hold, the engine's own share as least it
//! holds (08 §9.1). A vector's buffer is exact either way; a B-tree's nodes
//! and a hash table's buckets are not, so their two counts differ.

/// The bytes of a shared text's allocation: its two counts and its
/// bytes, padded to a word as the allocation is.
pub(crate) fn text(len: usize) -> usize {
    let word = std::mem::size_of::<usize>();
    (2 * word + len).next_multiple_of(word)
}

/// Which bound a count gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Count {
    /// Never more than the allocations hold.
    Least,
    /// Never less than the allocations hold.
    Most,
}

/// Entries a node of the standard B-tree holds at most (`2 * B - 1`).
const NODE_ENTRIES: usize = 11;
/// Entries every node but the root holds at least (`B - 1`).
const NODE_MIN: usize = 5;

impl Count {
    /// A B-tree map of `len` entries with keys of `key` and values of
    /// `value` bytes. Its nodes hold keys and values in separate arrays,
    /// so each entry takes at least `key + value`; every node but the root
    /// is at least half full, and the largest node is an internal one.
    pub(crate) fn map(self, len: usize, key: usize, value: usize) -> usize {
        match self {
            Count::Least => len * (key + value),
            Count::Most if len == 0 => 0,
            Count::Most => {
                let word = std::mem::size_of::<usize>();
                // Parent pointer, its index and length, the entry arrays,
                // the edges, and alignment.
                let node = 2 * word + NODE_ENTRIES * (key + value) + (NODE_ENTRIES + 1) * word + word;
                (len / NODE_MIN + 1).saturating_mul(node)
            }
        }
    }

    /// A shared allocation of `bytes` at address `at` with `holders`
    /// holders, or `None` when it is not counted here. As most, it counts
    /// once across the calls that share `seen`; as least, only when nothing
    /// else holds it, for only then is it the holder's own.
    pub(crate) fn shared(
        self,
        at: usize,
        holders: usize,
        bytes: usize,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> Option<usize> {
        let counts = match self {
            Count::Most => seen.insert(at),
            Count::Least => holders == 1 && seen.insert(at),
        };
        counts.then_some(bytes)
    }

    /// A shared text, as `shared` counts it.
    pub(crate) fn text(self, text: &std::rc::Rc<str>, seen: &mut crate::base::hash::WordSet<usize>) -> usize {
        self.shared(text.as_ptr() as usize, std::rc::Rc::strong_count(text), self::text(text.len()), seen)
            .unwrap_or(0)
    }

    /// A B-tree set of `len` entries of `entry` bytes.
    pub(crate) fn set(self, len: usize, entry: usize) -> usize {
        self.map(len, entry, 0)
    }

    /// A hash table whose `capacity()` is `capacity`, with entries of
    /// `entry` bytes. It holds at least that many entries; at most its
    /// buckets, a power of two holding the capacity at a load of 7/8, each
    /// with a control byte, and a group of control bytes past the end.
    /// Removals leave the buckets in place while `capacity()` drops: as
    /// most, `capacity` is the largest the table had.
    pub(crate) fn table(self, capacity: usize, entry: usize) -> usize {
        match self {
            Count::Least => capacity * entry,
            Count::Most if capacity == 0 => 0,
            Count::Most => {
                let buckets = (capacity * 8 / 7 + 1).next_power_of_two();
                buckets * (entry + 1) + 2 * 16
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Count;
    use desen_counting_allocator::held;

    /// The bytes the allocator gives while `make` builds what it returns.
    fn allocated<T>(make: impl FnOnce() -> T) -> (T, usize) {
        let before = held();
        let made = make();
        (made, usize::try_from(held() - before).unwrap())
    }

    /// Each count bounds what the allocator really gives a container, as
    /// least and as most, however the container was filled.
    #[test]
    fn counts_bound_what_containers_hold() {
        type Map = std::collections::BTreeMap<u64, [u64; 3]>;
        type Build<'a> = Box<dyn Fn() -> Map + 'a>;
        let (key, value) = (std::mem::size_of::<u64>(), std::mem::size_of::<[u64; 3]>());
        for len in [0_usize, 1, 5, 11, 12, 23, 100, 1_000, 10_000] {
            let entries = || (0..len as u64).map(|i| (i, [i; 3]));
            let built: [(&str, Build<'_>); 3] = [
                ("collected", Box::new(|| entries().collect())),
                ("inserted", Box::new(|| entries().fold(Map::new(), |mut m, (k, v)| (m.insert(k, v), m).1))),
                (
                    "thinned",
                    Box::new(|| {
                        let mut m: Map = (0..2 * len as u64).map(|i| (i, [i; 3])).collect();
                        m.retain(|k, _| k % 2 == 0);
                        m
                    }),
                ),
            ];
            for (how, build) in built {
                let (map, bytes) = allocated(&*build);
                assert_eq!(map.len(), len);
                assert!(Count::Least.map(len, key, value) <= bytes, "{how} {len}: least over {bytes}");
                assert!(Count::Most.map(len, key, value) >= bytes, "{how} {len}: most under {bytes}");
            }
            let (mut table, bytes) = allocated(|| {
                let mut table = crate::base::hash::WordMap::<u64, u64>::default();
                table.extend((0..len as u64).map(|i| (i, i)));
                table
            });
            let entry = 2 * std::mem::size_of::<u64>();
            let capacity = table.capacity();
            assert!(Count::Least.table(capacity, entry) <= bytes, "{len}: least over {bytes}");
            assert!(Count::Most.table(capacity, entry) >= bytes, "{len}: most under {bytes}");
            // Removals keep the buckets: the largest capacity bounds them.
            let before = held();
            table.retain(|key, _| key % 4 == 0);
            assert_eq!(held(), before, "{len}: removals gave bytes back");
            assert!(
                Count::Least.table(table.capacity(), entry) <= bytes,
                "{len} thinned: least over {bytes}"
            );
            assert!(Count::Most.table(capacity, entry) >= bytes, "{len} thinned: most under {bytes}");
        }
        for len in [0, 1, 7, 8, 9, 100] {
            let (text, bytes) = allocated(|| std::rc::Rc::<str>::from("x".repeat(len).as_str()));
            assert_eq!(super::text(text.len()), bytes, "{len}");
        }
    }
    #[test]
    fn upper_counts_saturate_at_the_platform_address_space() {
        let counted =
            std::panic::catch_unwind(|| Count::Most.map(usize::MAX, std::mem::size_of::<usize>(), 0));
        assert!(counted.is_ok(), "an upper estimate cannot panic on arithmetic overflow");
        assert_eq!(
            counted.unwrap(),
            usize::MAX,
            "an unrepresentable upper estimate is the full address space"
        );
    }
}
