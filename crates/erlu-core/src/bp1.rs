//! BPwin header layouts observed in the Process Modeler r7.3 sample corpus.
//! Reading a header does not validate the remainder or identify its notation.
mod convert;
mod dfd;
pub use dfd::{DfdImport, import_dfd};
mod objects;
use crate::{Error, Result, localization::Message};
pub use convert::import_idef0;
pub use objects::{BoxRecord, Objects, Segment, Sheet, inspect_objects};

#[derive(Debug, PartialEq)]
pub struct Header<'a> {
    pub layout: u16,
    /// Original bytes. The header alone does not establish an ANSI code page.
    pub model_name: &'a [u8],
}

pub fn read_header(bytes: &[u8]) -> Result<Header<'_>> {
    let invalid = || Error::localized("invalid_bp1_header", "Incomplete or malformed BPwin header");
    if !bytes.starts_with(b"BPwin\0") {
        return Err(invalid());
    }
    let layout = u16::from_le_bytes(bytes.get(6..8).ok_or_else(invalid)?.try_into().unwrap());
    let (start, len_bytes) = match layout {
        0x3a => (612, 2),
        0x46 => (592, 4),
        0x4d => (572, 4),
        _ => {
            return Err(Error::localized(
                "unsupported_bp1_layout",
                Message::new("Unknown BPwin layout %1", [format!("{layout:#06x}")]),
            ));
        }
    };
    let field = bytes.get(start..start + len_bytes).ok_or_else(invalid)?;
    let mut size = [0; 4];
    size[..len_bytes].copy_from_slice(field);
    let data = bytes.get(start + len_bytes..).ok_or_else(invalid)?;
    let name = data
        .get(..u32::from_le_bytes(size) as usize)
        .and_then(|name| name.strip_suffix(&[0]))
        .ok_or_else(invalid)?;
    if name.contains(&0) {
        return Err(invalid());
    }
    Ok(Header {
        layout,
        model_name: name,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bad_lengths_and_unterminated_names_fail() {
        let mut b = vec![0; 592];
        b[..8].copy_from_slice(b"BPwin\0F\0");
        b.extend_from_slice(&4u32.to_le_bytes());
        b.extend_from_slice(b"abc\0");
        assert_eq!(read_header(&b).unwrap().model_name, b"abc");
        for end in 0..b.len() {
            assert!(read_header(&b[..end]).is_err());
        }
        b[599] = b'x';
        assert!(read_header(&b).is_err());
        b[592..596].fill(255);
        assert!(read_header(&b).is_err());
        b[6] = 0xff;
        assert_eq!(read_header(&b).unwrap_err().code, "unsupported_bp1_layout");
    }
}
