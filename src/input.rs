//! Streaming XYZ input for the command-line tools. Frames are assigned by the caller.
use std::io::{self, BufRead, Read, Seek, SeekFrom};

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

/// Uncompressed LAS 1.2-1.4 only. Apply scale and offset in metres. Read just
/// XYZ and the classification code, leaving all other attributes untouched.
pub fn las(
    mut file: impl Read + Seek,
    class: Option<u8>,
    mut add: impl FnMut(u64, [i64; 3]) -> io::Result<()>,
) -> io::Result<u64> {
    let mut header = [0u8; 375];
    file.read_exact(&mut header[..227])?;
    if &header[..4] != b"LASF" || header[24] != 1 || !(2..=4).contains(&header[25]) {
        return Err(invalid("expected an uncompressed LAS 1.2, 1.3 or 1.4 file"));
    }
    let minor = header[25];
    let (min_header, max_format) = match minor {
        2 => (227, 3),
        3 => (235, 5),
        _ => (375, 10),
    };
    let size = u16::from_le_bytes(bytes(&header, 94)) as usize;
    let offset = u64::from(u32::from_le_bytes(bytes(&header, 96)));
    let format = header[104];
    let record_len = u16::from_le_bytes(bytes(&header, 105));
    if size < min_header || offset < size as u64 {
        return Err(invalid("invalid LAS header size or point data offset"));
    }
    if format & 0xc0 != 0 {
        return Err(invalid(
            "compressed or reserved LAS format: decompress LAZ first",
        ));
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
        if legacy != 0 && (format >= 6 || (extended != 0 && legacy != extended)) {
            return Err(invalid("conflicting LAS point counts"));
        }
        extended.max(legacy)
    } else {
        legacy
    };
    let end = file.seek(SeekFrom::End(0))?;
    if offset > end || count > (end - offset) / u64::from(record_len) {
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
    file.seek(SeekFrom::Start(offset))?;
    let mut row = vec![0u8; record_len as usize];
    for index in 0..count {
        file.read_exact(&mut row)?;
        let code = if format < 6 { row[15] & 31 } else { row[16] };
        if class.is_some_and(|wanted| wanted != code) {
            continue;
        }
        let mut xyz = [0; 3];
        for i in 0..3 {
            let raw = i32::from_le_bytes(bytes(&row, 4 * i));
            let mm = ((f64::from(raw) * scale[i] + origin[i]) * 1000.0).round();
            if !((i64::MIN as f64)..-(i64::MIN as f64)).contains(&mm) {
                return Err(invalid(format!(
                    "LAS point {index}: coordinate outside i64 millimetres"
                )));
            }
            xyz[i] = mm as i64;
        }
        add(index, xyz)?;
    }
    Ok(count)
}
