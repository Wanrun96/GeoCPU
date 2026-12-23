//! Streaming XYZ input for the command-line tools. Frames are assigned by the caller.
use laz::{LasZipDecompressor, LazItemRecordBuilder, LazVlr};
use std::io::{self, BufRead, Read, Seek, SeekFrom};
mod copc;

#[derive(Clone, Copy)]
pub struct Crop(pub [i64; 6]);
impl Crop {
    pub fn contains(self, point: [i64; 3]) -> bool {
        (0..3).all(|i| (self.0[i]..=self.0[i + 3]).contains(&point[i]))
    }
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

pub fn csv(
    mut input: impl BufRead,
    mut add: impl FnMut(u64, [i64; 3]) -> io::Result<()>,
) -> io::Result<u64> {
    let mut line = String::new();
    if input.read_line(&mut line)? == 0
        || line.trim().trim_start_matches('\u{feff}') != "x_mm,y_mm,z_mm"
    {
        return Err(invalid("expected CSV header x_mm,y_mm,z_mm"));
    }
    let mut records = 0;
    loop {
        line.clear();
        if input.read_line(&mut line)? == 0 {
            break;
        }
        let mut fields = line.trim().split(',');
        let mut p = [0; 3];
        let error = || {
            invalid(format!(
                "CSV line {}: expected three integer millimetre coordinates",
                records + 2
            ))
        };
        for v in &mut p {
            *v = fields
                .next()
                .and_then(|s| s.trim().parse().ok())
                .ok_or_else(error)?;
        }
        if fields.next().is_some() {
            return Err(error());
        }
        add(records, p)?;
        records += 1;
    }
    Ok(records)
}

fn bytes<const N: usize>(data: &[u8], start: usize) -> [u8; N] {
    data[start..start + N].try_into().unwrap()
}

const MIN_RECORD: [u16; 11] = [20, 28, 26, 34, 57, 63, 30, 36, 38, 59, 67];

/// LAS, LAZ and COPC. Apply scale and offset in metres. Read just
/// XYZ and the classification code, leaving all other attributes untouched.
pub fn las(
    mut file: impl Read + Seek + Send + Sync,
    class: Option<u8>,
    crop: Option<Crop>,
    mut add: impl FnMut(u64, [i64; 3]) -> io::Result<()>,
) -> io::Result<u64> {
    let mut header = [0u8; 375];
    file.read_exact(&mut header[..227])?;
    if &header[..4] != b"LASF" || header[24] != 1 || !(2..=4).contains(&header[25]) {
        return Err(invalid("expected a LAS 1.2, 1.3 or 1.4 file"));
    }
    let minor = header[25];
    let (min_header, max_format) = match minor {
        2 => (227, 3),
        3 => (235, 5),
        _ => (375, 10),
    };
    let size = u16::from_le_bytes(bytes(&header, 94)) as usize;
    let offset = u64::from(u32::from_le_bytes(bytes(&header, 96)));
    let compressed = header[104] & 0x80 != 0;
    let format = header[104] & 0x7f;
    let record_len = u16::from_le_bytes(bytes(&header, 105));
    if size < min_header || offset < size as u64 {
        return Err(invalid("invalid LAS header size or point data offset"));
    }
    if format > max_format || record_len < MIN_RECORD[format as usize] {
        return Err(invalid("invalid LAS point format or record length"));
    }
    if format < 6 && class.is_some_and(|c| c > 31) {
        return Err(invalid("LAS point formats 0..5 have class codes 0..31"));
    }
    file.read_exact(&mut header[227..min_header])?;
    let legacy = u64::from(u32::from_le_bytes(bytes(&header, 107)));
    let count = if minor == 4 {
        let extended = u64::from_le_bytes(bytes(&header, 247));
        // Some COPC producers mirror the exact extended count in both slots.
        // Accept this only for compressed records. A disagreement is an error.
        if legacy != 0
            && ((format >= 6 && (!compressed || extended == 0))
                || (extended != 0 && legacy != extended))
        {
            return Err(invalid("conflicting LAS point counts"));
        }
        extended.max(legacy)
    } else {
        legacy
    };
    let end = file.seek(SeekFrom::End(0))?;
    if offset > end || (!compressed && count > (end - offset) / u64::from(record_len)) {
        return Err(invalid("truncated LAS point data"));
    }
    let mut scale = [0.0; 3];
    let mut origin = [0.0; 3];
    for i in 0..3 {
        scale[i] = f64::from_le_bytes(bytes(&header, 131 + 8 * i));
        origin[i] = f64::from_le_bytes(bytes(&header, 155 + 8 * i));
        if scale[i] <= 0.0 || !scale[i].is_finite() || !origin[i].is_finite() {
            return Err(invalid("invalid LAS coordinate scale or offset"));
        }
    }
    let mut process = |index: u64, row: &[u8]| -> io::Result<()> {
        let code = if format < 6 { row[15] & 31 } else { row[16] };
        if class.is_some_and(|wanted| wanted != code) {
            return Ok(());
        }
        let mut xyz = [0; 3];
        for i in 0..3 {
            let raw = i32::from_le_bytes(bytes(row, 4 * i));
            let mm = ((f64::from(raw) * scale[i] + origin[i]) * 1000.0).round();
            if !((i64::MIN as f64)..-(i64::MIN as f64)).contains(&mm) {
                return Err(invalid(format!(
                    "LAS point {index}: coordinate outside i64 millimetres"
                )));
            }
            xyz[i] = mm as i64;
        }
        add(index, xyz)
    };
    let mut row = vec![0u8; usize::from(record_len)];
    if !compressed {
        file.seek(SeekFrom::Start(offset))?;
        for index in 0..count {
            file.read_exact(&mut row)?;
            process(index, &row)?;
        }
        return Ok(count);
    }
    let (vlr, info) = metadata(&mut file, &header, size as u64, offset)?;
    let items = LazItemRecordBuilder::default_for_point_format_id(
        format,
        record_len - MIN_RECORD[format as usize],
    )
    .map_err(io::Error::other)?;
    if vlr.items_size() != record_len.into()
        || vlr.items().len() != items.len()
        || !vlr
            .items()
            .iter()
            .zip(items)
            .all(|(a, b)| a.item_type() == b.item_type() && a.size() == b.size())
    {
        return Err(invalid("LAZ item layout does not match the point format"));
    }
    let ranges = if let Some(info) = info {
        if minor != 4 || !(6..=8).contains(&format) || !vlr.uses_variable_size_chunks() {
            return Err(invalid("invalid COPC format"));
        }
        info.ranges(&mut file, &vlr, offset, end, count, crop)?
    } else {
        std::iter::once(0..count).collect()
    };
    file.seek(SeekFrom::Start(offset))?;
    let mut decoder = LasZipDecompressor::new(file, vlr).map_err(io::Error::other)?;
    let mut next = 0;
    for range in ranges {
        if range.start != next {
            decoder.seek(range.start).map_err(io::Error::other)?;
        }
        next = range.end;
        for index in range {
            decoder.decompress_one(&mut row)?;
            process(index, &row)?;
        }
    }
    Ok(count)
}

fn metadata(
    file: &mut (impl Read + Seek),
    header: &[u8],
    start: u64,
    end: u64,
) -> io::Result<(LazVlr, Option<copc::Info>)> {
    file.seek(SeekFrom::Start(start))?;
    let (mut vlr, mut info) = (None, None);
    let mut pos = start;
    for i in 0..u32::from_le_bytes(bytes(header, 100)) {
        let mut buf = [0; 54];
        if pos + 54 > end {
            return Err(invalid("truncated LAS variable record"));
        }
        file.read_exact(&mut buf)?;
        let user = buf[2..18].split(|&b| b == 0).next().unwrap();
        let id = u16::from_le_bytes(bytes(&buf, 18));
        let len = u16::from_le_bytes(bytes(&buf, 20)) as usize;
        pos += 54 + len as u64;
        if pos > end {
            return Err(invalid("LAS variable record outside header"));
        }
        if user == LazVlr::USER_ID.as_bytes() && id == LazVlr::RECORD_ID {
            if vlr.is_some() {
                return Err(invalid("duplicate LASzip VLR"));
            }
            let mut data = vec![0; len];
            file.read_exact(&mut data)?;
            vlr = Some(LazVlr::from_buffer(data).map_err(io::Error::other)?);
        } else if user == b"copc" && id == 1 {
            if i != 0 || len != 160 {
                return Err(invalid("bad COPC info VLR"));
            }
            let mut data = [0; 160];
            file.read_exact(&mut data)?;
            info = Some(copc::Info::read(&data)?);
        } else {
            file.seek(SeekFrom::Start(pos))?;
        }
    }
    Ok((vlr.ok_or_else(|| invalid("missing LASzip VLR"))?, info))
}
