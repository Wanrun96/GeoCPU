//! Exact address map with a reusable, per-frame nearest-neighbour index.
use crate::{
    alu::{same, squared_distance},
    Point, Res,
};
use std::collections::{BTreeMap, BinaryHeap};

const LEAF: usize = 16;
// Search short tails directly. Longer runs are indexed on the next query.
const BUFFER_LIMIT: usize = 64;
type Key = [i64; 3];
type Squared = (u8, u128);
type Rank = (Squared, Point);
const UNBOUNDED: Squared = (u8::MAX, u128::MAX);

// One traversal, with a stack-only accumulator for the common GNEAR case.
trait Candidates {
    fn offer(&mut self, candidate: Rank);
    fn cutoff(&self) -> Squared;
}

impl Candidates for Rank {
    fn offer(&mut self, candidate: Rank) {
        *self = (*self).min(candidate);
    }

    fn cutoff(&self) -> Squared {
        self.0
    }
}

struct TopK {
    limit: usize,
    heap: BinaryHeap<Rank>,
}

impl Candidates for TopK {
    fn offer(&mut self, candidate: Rank) {
        if self.heap.len() < self.limit {
            self.heap.push(candidate);
        } else if candidate < *self.heap.peek().unwrap() {
            *self.heap.peek_mut().unwrap() = candidate;
        }
    }

    fn cutoff(&self) -> Squared {
        // Until k distinct keys have been visited no branch can be pruned.
        if self.heap.len() < self.limit {
            UNBOUNDED
        } else {
            self.heap.peek().unwrap().0
        }
    }
}

#[derive(Default, Debug)]
struct Frame {
    values: BTreeMap<Key, Point>,
    // Initially both vectors are empty. Once indexed, every address belongs
    // to exactly one tree or to pending. Values always live in the map.
    trees: Vec<KdTree>,
    pending: Vec<Key>,
}

impl Frame {
    fn add_key(&mut self, key: Key) {
        let Some(largest) = self.trees.first() else {
            return; // A bulk load before the first search needs only the map.
        };
        let n = self.pending.len() + 1;
        if n >= BUFFER_LIMIT && 2 * n > largest.keys.len() {
            // Even the largest tree would be merged. Stop duplicating a
            // long write-only burst and rebuild lazily from the map.
            self.clear_index();
        } else {
            self.pending.push(key);
        }
    }

    fn clear_index(&mut self) {
        self.trees.clear();
        self.pending = Vec::new();
    }

    fn prepare(&mut self) {
        if self.values.len() <= LEAF || (self.trees.len() == 1 && self.pending.is_empty()) {
            return;
        }
        self.clear_index();
        self.trees
            .push(KdTree::new(self.values.keys().copied().collect()));
    }

    fn index_pending(&mut self) {
        let mut keys = std::mem::take(&mut self.pending);
        // Largest tree first. Even after an uneven burst, adjacent trees
        // differ by at least a factor of two, bounding the number of searches.
        while let Some(tree) = self.trees.last() {
            if tree.keys.len() >= 2 * keys.len() {
                break;
            }
            keys.extend(self.trees.pop().unwrap().keys);
        }
        self.trees.push(KdTree::new(keys));
    }

    fn ready(&mut self) {
        if self.trees.is_empty() {
            self.prepare();
        } else if self.pending.len() >= BUFFER_LIMIT {
            self.index_pending();
        }
    }

    fn search(&self, query: Point, best: &mut impl Candidates) {
        if self.values.len() <= LEAF {
            for &mm in self.values.keys() {
                consider(mm, query, best);
            }
            return;
        }
        // All trees and pending keys compete for the same result slots.
        for &mm in &self.pending {
            consider(mm, query, best);
        }
        for tree in self.trees.iter().rev() {
            visit(&tree.keys, &tree.axes, query, best);
        }
    }
}

/// The map owns the values. The acceleration structure holds only addresses.
/// A new address is visible immediately. Replacements never touch the index.
#[derive(Default, Debug)]
pub struct GeoRam {
    frames: BTreeMap<u32, Frame>,
}

/// A read-only view over the live index. Concurrent searches borrow the
/// same trees and pending keys. Rust excludes STORE until the view expires.
#[derive(Clone, Copy, Debug)]
pub struct ReadFrame<'a> {
    id: u32,
    frame: &'a Frame,
}

impl GeoRam {
    pub fn store(&mut self, address: Point, value: Point) -> Res<()> {
        same(address.frame, value.frame)?;
        let frame = self.frames.entry(address.frame).or_default();
        if frame.values.insert(address.mm, value).is_none() {
            frame.add_key(address.mm);
        }
        Ok(())
    }

    pub fn lookup(&self, address: Point) -> Option<Point> {
        self.frames
            .get(&address.frame)?
            .values
            .get(&address.mm)
            .copied()
    }

    /// Consolidate a frame into one tree before a read-heavy phase.
    /// Small frames use a scan. Preparing an unchanged frame is a no-op.
    pub fn prepare(&mut self, frame: u32) -> Res<()> {
        self.frame(frame)?.prepare();
        Ok(())
    }

    /// Return the nearest stored address, including any newly inserted keys.
    pub fn nearest(&mut self, query: Point) -> Res<Point> {
        self.read_frame(query.frame)?.nearest(query)
    }

    /// Return up to `k` distinct addresses in the query frame, including an
    /// exact match. Order by squared distance and then ascending X, Y, Z.
    /// A zero count or an empty frame is an error. Replacing a value never
    /// duplicates an address.
    pub fn nearest_k(&mut self, query: Point, k: usize) -> Res<Vec<Point>> {
        if k == 0 {
            return Err("k must be positive".into());
        }
        self.read_frame(query.frame)?.nearest_k(query, k)
    }

    pub fn read_frame(&mut self, id: u32) -> Res<ReadFrame<'_>> {
        let frame = self.frame(id)?;
        frame.ready();
        Ok(ReadFrame { id, frame })
    }

    fn frame(&mut self, id: u32) -> Res<&mut Frame> {
        self.frames
            .get_mut(&id)
            .ok_or_else(|| format!("no stored address in frame {id}"))
    }
}

impl ReadFrame<'_> {
    pub fn nearest(&self, query: Point) -> Res<Point> {
        same(self.id, query.frame)?;
        let mut best = (UNBOUNDED, query);
        self.frame.search(query, &mut best);
        Ok(best.1)
    }

    pub fn lookup(&self, address: Point) -> Option<Point> {
        if address.frame != self.id {
            return None;
        }
        self.frame.values.get(&address.mm).copied()
    }

    pub fn nearest_k(&self, query: Point, k: usize) -> Res<Vec<Point>> {
        same(self.id, query.frame)?;
        if k == 0 {
            return Err("k must be positive".into());
        }
        if k == 1 {
            return Ok(vec![self.nearest(query)?]);
        }
        let frame = self.frame;
        let limit = k.min(frame.values.len());
        let mut best = TopK {
            limit,
            heap: BinaryHeap::with_capacity(limit),
        };
        frame.search(query, &mut best);
        Ok(best
            .heap
            .into_sorted_vec()
            .into_iter()
            .map(|(_, p)| p)
            .collect())
    }
}

// Implicit balanced k-d tree. Each median splits the widest coordinate axis.
// Child slices and leaf buckets require no pointers or allocations per node.
#[derive(Debug)]
struct KdTree {
    keys: Vec<Key>,
    axes: Vec<u8>,
}

impl KdTree {
    fn new(mut keys: Vec<Key>) -> Self {
        let mut axes = vec![0; keys.len()];
        partition(&mut keys, &mut axes);
        Self { keys, axes }
    }
}

fn partition(keys: &mut [Key], axes: &mut [u8]) {
    if keys.len() <= LEAF {
        return;
    }
    let (mut lo, mut hi) = (keys[0], keys[0]);
    for key in keys.iter() {
        for d in 0..3 {
            lo[d] = lo[d].min(key[d]);
            hi[d] = hi[d].max(key[d]);
        }
    }
    let axis = (0..3).max_by_key(|&d| hi[d].abs_diff(lo[d])).unwrap();
    let m = keys.len() / 2;
    let (left, _, right) = keys.select_nth_unstable_by_key(m, |&k| (k[axis], k));
    axes[m] = axis as u8;
    partition(left, &mut axes[..m]);
    partition(right, &mut axes[m + 1..]);
}

fn consider(mm: Key, query: Point, best: &mut impl Candidates) {
    let candidate = Point {
        frame: query.frame,
        mm,
    };
    best.offer((squared_distance(candidate, query), candidate));
}

fn visit(keys: &[Key], axes: &[u8], query: Point, best: &mut impl Candidates) {
    if keys.len() <= LEAF {
        for &mm in keys {
            consider(mm, query, best);
        }
        return;
    }
    let mid = keys.len() / 2;
    let axis = axes[mid] as usize;
    let split = keys[mid][axis];
    consider(keys[mid], query, best);
    let left = (&keys[..mid], &axes[..mid]);
    let right = (&keys[mid + 1..], &axes[mid + 1..]);
    let (near, far) = if query.mm[axis] <= split {
        (left, right)
    } else {
        (right, left)
    };
    visit(near.0, near.1, query, best);
    let d = u128::from(query.mm[axis].abs_diff(split));
    // Equality matters: another address can win the lexicographic tiebreak.
    if (0, d * d) <= best.cutoff() {
        visit(far.0, far.1, query, best);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(x: usize) -> Point {
        Point {
            frame: 1,
            mm: [x as i64, 0, 0],
        }
    }

    #[test]
    fn lazy_build_then_merge_only_the_small_trees() {
        let mut ram = GeoRam::default();
        let base = BUFFER_LIMIT * 8;
        for i in 0..base {
            ram.store(key(i), key(i)).unwrap();
        }
        assert!(ram.frames[&1].trees.is_empty());
        assert!(ram.frames[&1].pending.is_empty());
        ram.nearest(key(0)).unwrap();
        let original = ram.frames[&1].trees[0].keys.as_ptr();
        for i in 0..3 * BUFFER_LIMIT + 1 {
            let added = key(base + i);
            ram.store(added, key(0)).unwrap();
            ram.store(added, key(1)).unwrap();
            ram.store(key(0), added).unwrap();
            assert_eq!(ram.nearest(added).unwrap(), added);
            let frame = &ram.frames[&1];
            assert_eq!(frame.trees[0].keys.as_ptr(), original);
            assert_eq!(frame.pending.len(), (i + 1) % BUFFER_LIMIT);
            assert_eq!(
                frame.trees.len(),
                1 + ((i + 1) / BUFFER_LIMIT).count_ones() as usize
            );
        }
        ram.prepare(1).unwrap();
        let frame = &ram.frames[&1];
        assert!(frame.pending.is_empty());
        assert_eq!(frame.trees.len(), 1);
        assert_eq!(frame.trees[0].keys.len(), frame.values.len());
    }

    #[test]
    fn large_burst_returns_to_map_only_until_the_next_search() {
        let mut ram = GeoRam::default();
        let base = BUFFER_LIMIT * 4;
        for i in 0..base {
            ram.store(key(i), key(i)).unwrap();
        }
        ram.prepare(1).unwrap();
        for i in base..base + base / 2 {
            ram.store(key(i), key(0)).unwrap();
        }
        assert_eq!(ram.frames[&1].pending.len(), base / 2);
        for i in base + base / 2..2 * base {
            ram.store(key(i), key(1)).unwrap();
        }
        assert!(ram.frames[&1].trees.is_empty());
        assert_eq!(ram.frames[&1].pending.capacity(), 0);
        let last = key(2 * base - 1);
        assert_eq!(ram.lookup(last), Some(key(1)));
        assert_eq!(ram.nearest(last).unwrap(), last);
        assert_eq!(ram.frames[&1].trees[0].keys.len(), 2 * base);
    }
}
