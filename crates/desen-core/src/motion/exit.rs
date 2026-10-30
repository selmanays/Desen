//! A committed source exit plan contains no live thing/state/request handle.
use crate::schema::Leaf;
use crate::value::Value;
use std::rc::Rc;
#[derive(Debug, Clone, PartialEq)]
pub struct Exit {
    pub(crate) watch: Rc<()>,
    pub hidden: bool,
    pub mount: u64,
    pub identity: Rc<str>,
    pub fixed: bool,
    pub targets: Vec<(Leaf, Value)>,
    pub(crate) images: Option<Rc<crate::runtime::native_values::NativeImages>>,
    pub duration: f64,
    pub delay: f64,
    pub easing: Value,
    pub bounce: f64,
    pub reversed: bool,
}
pub(crate) fn supported(leaf: Leaf) -> bool {
    crate::motion::progress::eligible(leaf) && leaf.entry().is_some_and(|entry| !entry.is_static)
}

impl Exit {
    #[cfg(test)]
    pub(crate) fn heap_bytes(
        &self,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        let header = if matches!(count, crate::base::bytes::Count::Most) || Rc::weak_count(&self.watch) == 0 {
            count
                .shared(
                    Rc::as_ptr(&self.watch) as usize,
                    Rc::strong_count(&self.watch),
                    2 * std::mem::size_of::<usize>(),
                    seen,
                )
                .unwrap_or(0)
        } else {
            0
        };
        let mut bytes = self.targets.capacity() * std::mem::size_of::<(Leaf, Value)>()
            + self.easing.bytes(seen, count)
            + count.text(&self.identity, seen)
            + header;

        bytes += self.images.as_ref().map_or(0, |images| {
            crate::runtime::native_values::NativeImages::shared_heap(images, count, seen)
        });
        for (_, value) in &self.targets {
            bytes += value.bytes(seen, count);
        }
        bytes
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    Exit(Exit),
    Navigation {
        exit: Exit,
        kind: Option<crate::motion::navigation::Kind>,
        before: Option<u64>,
        owner: u64,
        members: Vec<(u64, Rc<str>)>,
    },
    Resume {
        mount: u64,
        at: f64,
    },
    Detach(u64),
    Mounted {
        mount: u64,
        identity: Rc<str>,
        at: f64,
    },
}
