use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum PatternError {
    #[error("empty signature pattern")]
    Empty,
    #[error("invalid hex byte '{0}' in pattern")]
    InvalidByte(String),
}

/// Parses an IDA-style signature (`"48 8D 0D ?? ?? ?? ??"`) into optional bytes.
pub fn parse_ida_pattern(sig: &str) -> Result<Vec<Option<u8>>, PatternError> {
    let mut out = Vec::new();
    for token in sig.split_whitespace() {
        if token == "?" || token == "??" {
            out.push(None);
        } else {
            let byte = u8::from_str_radix(token, 16)
                .map_err(|_| PatternError::InvalidByte(token.to_owned()))?;
            out.push(Some(byte));
        }
    }
    if out.is_empty() {
        return Err(PatternError::Empty);
    }
    Ok(out)
}

/// Scans `haystack` for the first occurrence of `pattern` using Horspool-like bad-character skip.
pub fn scan_bytes(haystack: &[u8], pattern: &[Option<u8>]) -> Option<usize> {
    let len = pattern.len();
    if len == 0 || haystack.len() < len {
        return None;
    }

    // Build shift table using the last wildcard position as default shift.
    let mut last_wildcard = -1isize;
    let mut shifts = [-1isize; 256];
    for (idx, item) in pattern.iter().enumerate() {
        match item {
            Some(b) => shifts[*b as usize] = idx as isize,
            None => last_wildcard = idx as isize,
        }
    }

    let len_i = len as isize;
    let limit = haystack.len() - len;
    let mut i = 0usize;

    while i <= limit {
        let mut matched = true;
        for (k, expected) in pattern.iter().enumerate() {
            if let Some(b) = expected {
                if haystack[i + k] != *b {
                    matched = false;
                    break;
                }
            }
        }
        if matched {
            return Some(i);
        }

        let next_pos = i + len;
        if next_pos >= haystack.len() {
            break;
        }
        let next_byte = haystack[next_pos];
        let pos_in_pat = shifts[next_byte as usize].max(last_wildcard);
        let step = (len_i - pos_in_pat).max(1) as usize;
        i += step;
    }

    None
}

/// Resolves a RIP-relative target offset inside `haystack` (or module base + match_offset).
///
/// For standard x86_64 instructions like `48 8D 0D ?? ?? ?? ??`:
/// `disp_offset = 3`, `instr_len = 7`.
pub fn resolve_rip_relative(
    haystack: &[u8],
    match_offset: usize,
    disp_offset: usize,
    instr_len: usize,
) -> Option<usize> {
    let start = match_offset.checked_add(disp_offset)?;
    let end = start.checked_add(4)?;
    let bytes: [u8; 4] = haystack.get(start..end)?.try_into().ok()?;
    let disp = i32::from_le_bytes(bytes) as isize;
    let target = (match_offset as isize)
        .checked_add(instr_len as isize)?
        .checked_add(disp)?;
    usize::try_from(target).ok()
}

/// Resolves a RIP-relative target as an absolute address using `chunk_base`,
/// properly supporting negative displacements that cross before the start of a scanned chunk.
pub fn resolve_rip_relative_abs(
    chunk_base: usize,
    haystack: &[u8],
    match_offset: usize,
    disp_offset: usize,
    instr_len: usize,
) -> Option<usize> {
    let start = match_offset.checked_add(disp_offset)?;
    let end = start.checked_add(4)?;
    let bytes: [u8; 4] = haystack.get(start..end)?.try_into().ok()?;
    let disp = i32::from_le_bytes(bytes) as i64;
    let next_rip = chunk_base
        .checked_add(match_offset)?
        .checked_add(instr_len)?;
    let abs = (next_rip as i128).checked_add(disp as i128)?;
    usize::try_from(abs).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pattern_parse_and_scan() {
        let pat = parse_ida_pattern("48 8D 0D ?? ?? ?? ?? 48 C1 E0 06").unwrap();
        let buf = [
            0x90, 0x90, 0x48, 0x8D, 0x0D, 0x10, 0x00, 0x00, 0x00, 0x48, 0xC1, 0xE0, 0x06, 0xCC,
        ];
        let idx = scan_bytes(&buf, &pat).expect("pattern must match");
        assert_eq!(idx, 2);

        let resolved = resolve_rip_relative(&buf, idx, 3, 7).expect("valid rip target");
        // match=2, instr_len=7, disp=0x10 => 2 + 7 + 16 = 25
        assert_eq!(resolved, 25);
    }

    #[test]
    fn negative_rip_displacement_across_chunk_boundary() {
        let mut buf = [0u8; 32];
        // At offset 4: 48 8B 05 00 E0 FF FF (-0x2000)
        buf[4] = 0x48;
        buf[5] = 0x8B;
        buf[6] = 0x05;
        buf[7..11].copy_from_slice(&(-0x2000i32).to_le_bytes());

        let pat = parse_ida_pattern("48 8B 05 ?? ?? ?? ??").unwrap();
        let idx = scan_bytes(&buf, &pat).unwrap();
        assert_eq!(idx, 4);
        assert_eq!(resolve_rip_relative(&buf, idx, 3, 7), None);
        assert_eq!(
            resolve_rip_relative_abs(0x10_0000, &buf, idx, 3, 7),
            Some(0x10_0000 + 4 + 7 - 0x2000)
        );
    }

    #[test]
    fn negative_rip_displacement() {
        let mut buf = [0u8; 32];
        // At offset 20: 48 8B 05 F0 FF FF FF (-16)
        buf[20] = 0x48;
        buf[21] = 0x8B;
        buf[22] = 0x05;
        buf[23..27].copy_from_slice(&(-16i32).to_le_bytes());

        let pat = parse_ida_pattern("48 8B 05 ?? ?? ?? ??").unwrap();
        let idx = scan_bytes(&buf, &pat).unwrap();
        assert_eq!(idx, 20);
        // 20 + 7 - 16 = 11
        assert_eq!(resolve_rip_relative(&buf, idx, 3, 7), Some(11));
    }

    #[test]
    fn rejects_invalid_pattern() {
        assert_eq!(parse_ida_pattern("  "), Err(PatternError::Empty));
        assert!(matches!(
            parse_ida_pattern("48 ZZ"),
            Err(PatternError::InvalidByte(_))
        ));
    }
}
