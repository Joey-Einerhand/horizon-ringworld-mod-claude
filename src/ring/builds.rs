//! The chunks outside the band that hold blocks: what players built there. Far terrain draws the rest
//! of the outside as void without sampling it, and asks here first.
//!
//! The index starts from the save's list of chunks and follows its change log. A chunk is read once,
//! when far terrain first asks for it, and again only after it was saved again.

use std::collections::HashMap;
use std::sync::Mutex;

/// The level's save, as the index reads it.
pub trait Saved {
    /// Every chunk in the save.
    fn chunks(&self) -> Vec<(i32, i32)>;
    /// The chunks saved since `cursor`, which moves past them; `None` when there were too many to list.
    fn changed(&self, cursor: &mut u64) -> Option<Vec<(i32, i32)>>;
    /// Whether chunk (`x`, `z`) is saved whole and has a block in it.
    fn has_blocks(&self, x: i32, z: i32) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Chunk {
    /// Saved and not read since: which save of it, so a read that was overtaken isn't kept.
    Unread(u64),
    Read(bool),
}

#[derive(Default)]
struct Index {
    started: bool,
    cursor: u64,
    saves: u64,
    chunks: HashMap<(i32, i32), Chunk>,
}

impl Index {
    fn unread(&mut self, chunks: Vec<(i32, i32)>, outside: &dyn Fn(i32) -> bool) {
        for key in chunks.into_iter().filter(|&(_, z)| outside(z)) {
            self.saves += 1;
            self.chunks.insert(key, Chunk::Unread(self.saves));
        }
    }
}

#[derive(Default)]
pub struct Builds(Mutex<Index>);

impl Builds {
    /// Takes in what was saved since the last call. `outside`: whether chunk row Z has columns outside
    /// the band.
    pub fn follow(&self, save: &dyn Saved, outside: &dyn Fn(i32) -> bool) {
        let mut index = self.0.lock().unwrap();
        let mut cursor = index.cursor;
        let changed = save.changed(&mut cursor);
        index.cursor = cursor;
        if !index.started || changed.is_none() {
            index.started = true;
            index.unread(save.chunks(), outside);
        }
        index.unread(changed.unwrap_or_default(), outside);
    }

    /// Whether saved chunk (`x`, `z`) has blocks, as of the last `follow`.
    pub fn has(&self, save: &dyn Saved, x: i32, z: i32) -> bool {
        let read = match self.0.lock().unwrap().chunks.get(&(x, z)) {
            None => return false,
            Some(Chunk::Read(blocks)) => return *blocks,
            Some(Chunk::Unread(save)) => *save,
        };
        // Not under the lock: the other sampling threads go on meanwhile.
        let blocks = save.has_blocks(x, z);
        let mut index = self.0.lock().unwrap();
        if index.chunks.get(&(x, z)) == Some(&Chunk::Unread(read)) {
            index.chunks.insert((x, z), Chunk::Read(blocks));
        }
        blocks
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::HashSet;

    #[derive(Default)]
    struct Fake {
        built: RefCell<HashSet<(i32, i32)>>,
        saved: RefCell<Vec<(i32, i32)>>,
        log: RefCell<Vec<(i32, i32)>>,
        overflow: Cell<bool>,
        reads: Cell<u32>,
    }

    impl Saved for Fake {
        fn chunks(&self) -> Vec<(i32, i32)> {
            self.saved.borrow().clone()
        }
        fn changed(&self, cursor: &mut u64) -> Option<Vec<(i32, i32)>> {
            let log = self.log.borrow();
            let new = log[*cursor as usize..].to_vec();
            *cursor = log.len() as u64;
            (!self.overflow.take()).then_some(new)
        }
        fn has_blocks(&self, x: i32, z: i32) -> bool {
            self.reads.set(self.reads.get() + 1);
            self.built.borrow().contains(&(x, z))
        }
    }

    fn outside(z: i32) -> bool {
        !(-8..8).contains(&z)
    }

    #[test]
    fn only_saved_chunks_outside_the_band_are_read_and_once() {
        let save = Fake::default();
        save.built.borrow_mut().extend([(0, 9), (1, 0), (5, 20)]);
        save.saved.borrow_mut().extend([(0, 9), (0, 10), (1, 0)]);
        let builds = Builds::default();
        builds.follow(&save, &outside);
        for _ in 0..3 {
            assert!(builds.has(&save, 0, 9));
            assert!(!builds.has(&save, 0, 10), "saved, but void");
            assert!(!builds.has(&save, 1, 0), "in the band: not this index's");
            assert!(!builds.has(&save, 5, 20), "never saved");
        }
        assert_eq!(save.reads.get(), 2);
    }

    #[test]
    fn a_chunk_saved_again_is_read_again() {
        let save = Fake::default();
        save.saved.borrow_mut().push((0, 9));
        let builds = Builds::default();
        builds.follow(&save, &outside);
        assert!(!builds.has(&save, 0, 9));
        save.built.borrow_mut().extend([(0, 9), (3, -9)]);
        save.log.borrow_mut().extend([(0, 9), (3, -9)]);
        builds.follow(&save, &outside);
        assert!(builds.has(&save, 0, 9) && builds.has(&save, 3, -9));
        save.built.borrow_mut().clear();
        save.log.borrow_mut().push((0, 9));
        builds.follow(&save, &outside);
        assert!(!builds.has(&save, 0, 9), "taken down");
    }

    #[test]
    fn a_log_that_ran_over_starts_from_the_save_again() {
        let save = Fake::default();
        let builds = Builds::default();
        builds.follow(&save, &outside);
        save.built.borrow_mut().insert((2, 12));
        save.saved.borrow_mut().push((2, 12));
        save.overflow.set(true);
        builds.follow(&save, &outside);
        assert!(builds.has(&save, 2, 12));
    }
}
