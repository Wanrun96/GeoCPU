//! COPC 1.0 hierarchy traversal. Chunk order is the physical LAZ order.
//! https://copc.io/
use super::{bytes, invalid, Crop};
use laz::{laszip::ChunkTable, LazVlr};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Read, Seek, SeekFrom};
use std::ops::Range;

pub(super) struct Info {
    center: [f64; 3],
    half: f64,
    root: (u64, u64),
}

impl Info {
    pub fn read(data: &[u8; 160]) -> io::Result<Self> {
        let center = std::array::from_fn(|i| f64::from_le_bytes(bytes(data, 8 * i)));
        let half = f64::from_le_bytes(bytes(data, 24));
        let root = (
            u64::from_le_bytes(bytes(data, 40)),
            u64::from_le_bytes(bytes(data, 48)),
        );
        if !half.is_finite() || half <= 0. || !center.iter().all(|x| x.is_finite()) {
            return Err(invalid("invalid COPC cube"));
        }
        Ok(Self { center, half, root })
    }

    fn overlaps(&self, key: [i32; 4], crop: Crop) -> bool {
        let side = 2. * self.half / 2f64.powi(key[0]);
        (0..3).all(|i| {
            let lo = self.center[i] - self.half + side * f64::from(key[i + 1]);
            // Include roundoff at shared faces. Exact membership is tested
            // on the converted record, including half-millimetre rounding.
            let pad = 1. + 32. * f64::EPSILON * (self.center[i].abs() + self.half) * 1000.;
            lo * 1000. - pad <= crop.0[i + 3] as f64
                && (lo + side) * 1000. + pad >= crop.0[i] as f64
        })
    }

    pub fn ranges(
        &self,
        file: &mut (impl Read + Seek),
        vlr: &LazVlr,
        offset: u64,
        end: u64,
        count: u64,
        crop: Option<Crop>,
    ) -> io::Result<Vec<Range<u64>>> {
        let mut pages = vec![self.root];
        let mut seen = BTreeSet::new();
        let mut chunks = BTreeMap::new();
        let mut budget = end / 32;
        while let Some((start, len)) = pages.pop() {
            if len == 0
                || len % 32 != 0
                || len / 32 > budget
                || start > end
                || len > end - start
                || !seen.insert(start)
            {
                return Err(invalid("cyclic or truncated COPC hierarchy page"));
            }
            budget -= len / 32;
            file.seek(SeekFrom::Start(start))?;
            for _ in 0..len / 32 {
                let mut buf = [0; 32];
                file.read_exact(&mut buf)?;
                let key: [i32; 4] = std::array::from_fn(|i| i32::from_le_bytes(bytes(&buf, 4 * i)));
                let at = u64::from_le_bytes(bytes(&buf, 16));
                let size = i32::from_le_bytes(bytes(&buf, 24));
                let n = i32::from_le_bytes(bytes(&buf, 28));
                if !(0..=31).contains(&key[0])
                    || key[1..]
                        .iter()
                        .any(|&v| v < 0 || i64::from(v) >= (1i64 << key[0]))
                    || n < -1
                    || size < 0
                {
                    return Err(invalid("invalid COPC hierarchy entry"));
                }
                if n == 0 {
                    continue;
                }
                if n == -1 {
                    pages.push((at, size as u64));
                    continue;
                }
                let selected = crop.is_none_or(|b| self.overlaps(key, b));
                if chunks
                    .insert(at, (size as u64, n as u64, selected))
                    .is_some()
                {
                    return Err(invalid("duplicate COPC chunk"));
                }
            }
        }
        // Validate metadata against the LAZ table before returning ANY
        // records. Count skipped chunks too, so --box-mm preserves row IDs.
        file.seek(SeekFrom::Start(offset))?;
        let table = ChunkTable::read_from(file, vlr).map_err(io::Error::other)?;
        if table.len() != chunks.len() {
            return Err(invalid("COPC chunk count mismatch"));
        }
        let mut ranges: Vec<Range<u64>> = Vec::new();
        let (mut row, mut pos) = (0u64, offset + 8);
        for ((at, (len, n, take)), entry) in chunks.into_iter().zip(table.as_ref()) {
            if at != pos
                || len != entry.byte_count
                || n != entry.point_count
                || at > end
                || len > end - at
                || n > count - row
            {
                return Err(invalid("inconsistent COPC and LASzip chunks"));
            }
            if take {
                match ranges.last_mut() {
                    Some(r) if r.end == row => r.end += n,
                    _ => ranges.push(row..row + n),
                }
            }
            row += n;
            pos += len;
        }
        if row != count {
            return Err(invalid("COPC point count mismatch"));
        }
        Ok(ranges)
    }
}
