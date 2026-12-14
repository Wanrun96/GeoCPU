//! Exact address map with a reusable, per-frame nearest-neighbour index.
use crate::{
    alu::{same, squared_distance},
    GeoAlu, Point, Res,
};
use std::collections::BTreeMap;

const LEAF: usize = 16;
type Key = [i64; 3];
type Rank = ((u8, u128), Point);

#[derive(Default, Debug)]
struct Frame {
    values: BTreeMap<Key, Point>,
    index: Option<KdTree>,
}

/// The map owns the values. The acceleration structure holds only addresses.
/// Replacing a value keeps its index valid. A new key invalidates one frame.
#[derive(Default, Debug)]
pub struct GeoRam {
    frames: BTreeMap<u32, Frame>,
}

impl GeoRam {
    pub fn store(&mut self, address: Point, value: Point) -> Res<()> {
        same(address.frame, value.frame)?;
        let frame = self.frames.entry(address.frame).or_default();
        if frame.values.insert(address.mm, value).is_none() {
            frame.index = None;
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

    /// Build explicitly when separating setup time from query time.
    pub fn prepare(&mut self, frame: u32) -> Res<()> {
        let data = self.frame(frame)?;
        data.index
            .get_or_insert_with(|| KdTree::new(data.values.keys().copied().collect()));
        Ok(())
    }

    pub fn nearest(&mut self, query: Point) -> Res<Point> {
        let data = self.frame(query.frame)?;
        if data.values.len() <= LEAF {
            return GeoAlu::nearest(
                query,
                data.values.keys().map(|&mm| Point {
                    frame: query.frame,
                    mm,
                }),
            );
        }
        let tree = data
            .index
            .get_or_insert_with(|| KdTree::new(data.values.keys().copied().collect()));
        Ok(tree.nearest(query))
    }

    fn frame(&mut self, id: u32) -> Res<&mut Frame> {
        self.frames
            .get_mut(&id)
            .ok_or_else(|| format!("no stored address in frame {id}"))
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

    fn nearest(&self, query: Point) -> Point {
        let mut best = ((u8::MAX, u128::MAX), query);
        visit(&self.keys, &self.axes, query, &mut best);
        best.1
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

fn consider(mm: Key, query: Point, best: &mut Rank) {
    let candidate = Point {
        frame: query.frame,
        mm,
    };
    *best = (*best).min((squared_distance(candidate, query), candidate));
}

fn visit(keys: &[Key], axes: &[u8], query: Point, best: &mut Rank) {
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
    if (0, d * d) <= best.0 {
        visit(far.0, far.1, query, best);
    }
}
