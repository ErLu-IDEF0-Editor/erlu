//! Partial structural inspection of the 0x46 layout with a single default
//! bitmap and repeated page settings. Do not use as a document loader.
use super::read_header;
use crate::{Error, Result, localization::Message};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Serialize)]
pub struct Objects<'a> {
    pub activities: Vec<&'a [u8]>,
    pub(super) activity_types: Vec<u8>,
    pub arrow_names: Vec<&'a [u8]>,
    pub sheets: Vec<Sheet>,
}

#[derive(Debug, Serialize)]
pub struct Sheet {
    pub idef0_layout: bool,
    pub methodology: u8,
    pub(super) process_count: usize,
    pub path: String,
    pub parent_activity: Option<usize>,
    pub boxes: Vec<BoxRecord>,
    pub segments: Vec<Segment>,
}

#[derive(Debug, Serialize)]
pub struct BoxRecord {
    pub activity: usize,
    pub left: i32,
    pub right: i32,
    pub top: i32,
    pub bottom: i32,
}

#[derive(Debug, Serialize)]
pub struct Segment {
    pub horizontal: bool,
    pub boundary: u8,
    pub icom_side: u8,
    pub icom_number: u8,
    pub arrow: usize,
    pub name_slot: usize,
    pub dictionary_name: Option<usize>,
    pub start: [i32; 2],
    pub end: [i32; 2],
    pub from_activity: Option<usize>,
    pub to_activity: Option<usize>,
}

fn unsupported() -> Error {
    Error::localized(
        "unsupported_bp1_structure",
        "BP1 data does not match the verified object-table layout",
    )
}

fn int(b: &[u8], offset: usize) -> Result<i32> {
    let bytes = b
        .get(offset..)
        .and_then(|s| s.get(..4))
        .ok_or_else(unsupported)?;
    Ok(i32::from_le_bytes(bytes.try_into().unwrap()))
}

fn count(b: &[u8], offset: usize) -> Result<usize> {
    int(b, offset)?.try_into().map_err(|_| unsupported())
}

fn take<'a>(src: &mut &'a [u8], size: usize) -> Result<&'a [u8]> {
    let (value, rest) = src.split_at_checked(size).ok_or_else(unsupported)?;
    *src = rest;
    Ok(value)
}

fn string<'a>(src: &mut &'a [u8]) -> Result<&'a [u8]> {
    let len = count(take(src, 4)?, 0)?;
    take(src, len)?
        .strip_suffix(&[0])
        .filter(|s| !s.contains(&0))
        .ok_or_else(unsupported)
}

fn dictionary<'a>(
    src: &mut &'a [u8],
    rows: usize,
    width: usize,
    fields: &[usize],
    mut record: impl FnMut(&[u8]),
) -> Result<Vec<&'a [u8]>> {
    let mut names = Vec::new();
    for _ in 0..rows {
        let row = take(src, width)?;
        record(row);
        let mut name = &[][..];
        for &field in fields {
            // Serialized pointers signal an inline string. Their addresses are not IDs.
            if int(row, field)? != 0 {
                let value = string(src)?;
                if field == fields[0] {
                    name = value;
                }
            }
        }
        names.push(name);
    }
    Ok(names)
}

fn read_sheet(path: String, b: &[u8], activity_count: usize, methodology: u8) -> Result<Sheet> {
    // b starts at the used box count, 52 bytes before the page rectangle.
    let process_count = count(b, 0)?;
    let boxes_used = if methodology == 1 {
        count(b, 48)?
    } else {
        process_count
    };
    if boxes_used < process_count {
        return Err(unsupported());
    }
    let mut data = b.get(151..).ok_or_else(unsupported)?;
    let mut boxes = Vec::new();
    let mut members = BTreeMap::new();
    for i in 0..boxes_used {
        let r = take(&mut data, 46)?;
        let activity = count(r, 12)?;
        let block = BoxRecord {
            activity,
            left: int(r, 16)?,
            right: int(r, 20)?,
            top: int(r, 24)?,
            bottom: int(r, 28)?,
        };
        if activity >= activity_count
            || members.insert(activity, i).is_some()
            || block.left >= block.right
            || block.top >= block.bottom
        {
            return Err(unsupported());
        }
        boxes.push(block);
    }
    let mut segments = Vec::new();
    for (field, horizontal) in [(12, true), (20, false)] {
        let used = count(b, field)?;
        let capacity = count(b, field + 4)?;
        if used > capacity {
            return Err(unsupported());
        }
        let table = take(&mut data, capacity.checked_mul(40).ok_or_else(unsupported)?)?;
        for r in table.chunks_exact(40).take(used) {
            let fixed = int(r, 0)?;
            let point = |v| if horizontal { [v, fixed] } else { [fixed, v] };
            let start = point(int(r, 4)?);
            let end = point(int(r, 8)?);
            let endpoint = |offset, [x, y]: [i32; 2]| {
                let id = int(r, offset)?;
                if id == -1 {
                    return Ok(None);
                }
                let id = usize::try_from(id).map_err(|_| unsupported())?;
                let block = &boxes[*members.get(&id).ok_or_else(unsupported)?];
                let attached = if horizontal {
                    (x == block.left || x == block.right) && (block.top..=block.bottom).contains(&y)
                } else {
                    (y == block.top || y == block.bottom) && (block.left..=block.right).contains(&x)
                };
                if !attached {
                    return Err(unsupported());
                }
                Ok(Some(id))
            };
            segments.push(Segment {
                horizontal,
                boundary: r[38],
                icom_side: r[36],
                icom_number: r[37],
                arrow: count(r, 16)?,
                name_slot: 0,
                dictionary_name: None,
                start,
                end,
                from_activity: endpoint(28, start)?,
                to_activity: endpoint(32, end)?,
            });
        }
    }
    let arrows = count(b, 4)?;
    let capacity = count(b, 8)?;
    if arrows > capacity {
        return Err(unsupported());
    }
    let table = take(&mut data, capacity.checked_mul(23).ok_or_else(unsupported)?)?;
    // Deleted arrows can leave holes among occupied slots.
    if methodology == 0 && table.chunks_exact(23).filter(|r| r[21] == 1).count() != arrows {
        return Err(unsupported());
    }
    let label_capacity = count(b, 40)?;
    let labels = take(
        &mut data,
        label_capacity.checked_mul(55).ok_or_else(unsupported)?,
    )?;
    for seg in &mut segments {
        if seg.arrow >= capacity || table[seg.arrow * 23 + 21] != 1 {
            return Err(unsupported());
        }
        seg.name_slot = count(table, seg.arrow * 23 + 12)?;
        if seg.name_slot < label_capacity {
            let label = &labels[seg.name_slot * 55..][..55];
            if label[50] == 1 {
                seg.dictionary_name = usize::try_from(int(label, 40)?).ok();
            }
        }
    }
    Ok(Sheet {
        path,
        idef0_layout: false,
        methodology,
        process_count,
        parent_activity: None,
        boxes,
        segments,
    })
}

pub fn inspect_objects(bytes: &[u8]) -> Result<Objects<'_>> {
    let layout = read_header(bytes)?.layout;
    if layout != 0x46 {
        return Err(Error::localized(
            "unsupported_bp1_layout",
            Message::new(
                "BP1 object tables in layout %1 are unsupported. The importer supports verified files of layout 0x46.",
                [format!("{layout:#04x}")],
            ),
        ));
    }
    let mut src = &bytes[592..];
    while count(src, 0)? != 0 {
        string(&mut src)?;
    }
    take(&mut src, 284)?;
    if string(&mut src)? != b"Default Bitmap" || !src.starts_with(b"BM") {
        return Err(unsupported());
    }
    let bitmap_len = count(src, 2)?;
    if bitmap_len < 54 {
        return Err(unsupported());
    }
    take(&mut src, bitmap_len)?;
    take(&mut src, 21)?;
    let markers_source = src;
    let page = &bytes[384..416];
    let mut markers = Vec::new();
    for (pos, window) in src.windows(page.len()).enumerate() {
        if window != page || pos < 131 {
            continue;
        }
        // The last byte of the counted node path is its terminating NUL.
        let end = pos - 124;
        let prefix = &src[..end];
        let digits = prefix.strip_suffix(&[0]).ok_or_else(unsupported)?;
        let start = digits
            .iter()
            .rposition(|c| !(c.is_ascii_digit() || *c == b'.'))
            .map_or(0, |i| i + 1);
        if start < 5 || count(src, start - 4)? != end - start {
            return Err(unsupported());
        }
        let path = std::str::from_utf8(&digits[start..]).map_err(|_| unsupported())?;
        if path.len() > 128
            || !path
                .split('.')
                .all(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()))
        {
            return Err(unsupported());
        }
        markers.push((pos, path, src[start - 5]));
    }
    if markers.len() != count(bytes, 272)? || markers.first().map(|m| m.1) != Some("0") {
        return Err(unsupported());
    }
    let dfd_root = markers[0].2 == 1;
    let mut activity_types = Vec::new();
    let mut aliases = Vec::new();
    let mut activities = dictionary(
        &mut src,
        count(bytes, 256)?,
        86,
        &[29, 33, 37, 41, 45],
        |row| {
            activity_types.push(row[81]);
            aliases.push(int(row, 49).unwrap());
        },
    )?;
    for (i, &alias) in aliases.iter().enumerate() {
        if activities[i].is_empty()
            && matches!(activity_types[i], 4 | 5)
            && let Ok(alias) = usize::try_from(alias)
            && activity_types.get(alias) == Some(&activity_types[i])
        {
            activities[i] = activities[alias];
        }
    }
    let separator = if dfd_root { 2 } else { 4 };
    if take(&mut src, separator)?.iter().any(|&b| b != 0) {
        return Err(unsupported());
    }
    let arrow_names = dictionary(&mut src, count(bytes, 264)?, 35, &[9, 13, 17, 21], |_| {})?;
    let tables_end = bytes.len() - src.len();
    let sheet_offset_base = bytes.len() - markers_source.len();
    if sheet_offset_base + markers[0].0 - 52 < tables_end {
        return Err(unsupported());
    }
    let mut sheets = Vec::new();
    let mut paths = BTreeMap::new();
    for (i, &(pos, path, methodology)) in markers.iter().enumerate() {
        let end = markers
            .get(i + 1)
            .map_or(markers_source.len(), |m| m.0 - 52);
        let mut sheet = read_sheet(
            path.into(),
            &markers_source[pos - 52..end],
            activities.len(),
            methodology,
        )?;
        // Numeric IDEF0 node paths carry a zero decomposition tag in the
        // verified record layout and no extra symbols before the box table.
        sheet.idef0_layout = methodology == 0 && int(markers_source, pos - 124)? == 0;
        if paths.insert(path, i).is_some() {
            return Err(unsupported());
        }
        sheets.push(sheet);
    }
    let mut seen = BTreeSet::new();
    for i in 0..sheets.len() {
        if let Some((parent, number)) = sheets[i].path.rsplit_once('.') {
            let parent_sheet = &sheets[*paths.get(parent).ok_or_else(unsupported)?];
            let ordinal = number.parse::<usize>().map_err(|_| unsupported())?;
            if number.len() > 1 && number.starts_with('0') {
                return Err(unsupported());
            }
            let slot = if parent == "0" {
                if ordinal != 0 || parent_sheet.process_count != 1 {
                    return Err(unsupported());
                }
                0
            } else {
                ordinal.checked_sub(1).ok_or_else(unsupported)?
            };
            let owner = parent_sheet.boxes[..parent_sheet.process_count]
                .get(slot)
                .ok_or_else(unsupported)?
                .activity;
            if !seen.insert(owner) {
                return Err(unsupported());
            }
            sheets[i].parent_activity = Some(owner);
        } else if i != 0 {
            return Err(unsupported());
        }
    }
    Ok(Objects {
        activities,
        activity_types,
        arrow_names,
        sheets,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segment_resolves_only_to_an_occupied_arrow_slot() {
        let mut bytes = vec![0; 151 + 40 + 2 * 23];
        for (offset, value) in [
            (4, 1i32),
            (8, 2),
            (12, 1),
            (16, 1),
            (151 + 16, 1),
            (151 + 28, -1),
            (151 + 32, -1),
        ] {
            bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        let occupied = 151 + 40 + 23 + 21;
        bytes[occupied] = 1;
        assert_eq!(
            read_sheet("0".into(), &bytes, 0, 0).unwrap().segments[0].arrow,
            1
        );
        assert!(read_sheet("0".into(), &bytes[..occupied], 0, 0).is_err());
        bytes.swap(occupied, occupied - 23);
        assert!(read_sheet("0".into(), &bytes, 0, 0).is_err());
    }
}
