//! Compile-to-exe support (PARITY.md §7).
//!
//! Two formats are understood:
//! * **Legacy** (produced by the 2019 Windows build): a byte copy of the
//!   original `tinytask-1-77.exe` with the 5-byte `@@@@@` (loops) and `$$$$$`
//!   (speed) markers replaced by `%05d` values, the PE checksum zeroed and the
//!   raw event blob appended at offset 36352.
//! * **Native** (produced by this port): a byte copy of *our* player binary
//!   with an explicit payload trailer, so nothing depends on a fixed PE
//!   layout. The legacy layout stays readable for compatibility.
//!
//! The original has a real defect here: an unset loops marker (`00000`) means
//! the embedded player never starts playback. We clamp embedded loops to >= 1.

/// Byte size of the original `tinytask-1-77.exe`; also the append offset of
/// the event blob in legacy compiled exes.
pub const ORIGINAL_EXE_SIZE: usize = 36352;

/// Fixed file offsets of the marker globals inside the original image
/// (`.data` RVA 0x406044 / 0x40604c, raw 0x4600).
const LEGACY_LOOPS_OFFSET: usize = 0x4644;
const LEGACY_SPEED_OFFSET: usize = 0x464C;
const LEGACY_CHECKSUM_REL: usize = 0x58;

const LEGACY_LOOPS_MARKER: &[u8; 5] = b"@@@@@";
const LEGACY_SPEED_MARKER: &[u8; 5] = b"$$$$$";

/// Trailer magic for exes produced by this port.
pub const NATIVE_MAGIC: &[u8; 5] = b"TTRS1";
const NATIVE_TRAILER_LEN: usize = 5 + 4 + 4 + 4;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EmbeddedFormat {
    Legacy,
    Native,
}

#[derive(Clone, Debug)]
pub struct CompiledPayload {
    pub format: EmbeddedFormat,
    pub events: Vec<u8>,
    pub speed: u32,
    pub loops: u32,
}

fn find_all(haystack: &[u8], needle: &[u8]) -> Vec<usize> {
    let mut out = Vec::new();
    if needle.is_empty() {
        return out;
    }
    let first = needle[0];
    let mut i = 0;
    while i + needle.len() <= haystack.len() {
        if haystack[i] == first && &haystack[i..i + needle.len()] == needle {
            out.push(i);
            i += 1;
        } else {
            i += 1;
        }
    }
    out
}

fn atoi_ascii(bytes: &[u8]) -> u32 {
    let mut end = bytes.len().min(5);
    while end > 0 && !bytes[end - 1].is_ascii_digit() {
        end -= 1;
    }
    let mut v = 0u32;
    for &b in &bytes[..end] {
        if b.is_ascii_digit() {
            v = v.saturating_mul(10).saturating_add((b - b'0') as u32);
        } else {
            break;
        }
    }
    v
}

/// Look for an appended payload in an arbitrary executable image.
pub fn read_embedded(exe: &[u8]) -> Option<CompiledPayload> {
    // Native trailer first (explicit magic, layout independent).
    if exe.len() >= NATIVE_TRAILER_LEN {
        let t = &exe[exe.len() - NATIVE_TRAILER_LEN..];
        if &t[..5] == NATIVE_MAGIC {
            let speed = u32::from_le_bytes([t[5], t[6], t[7], t[8]]);
            let loops = u32::from_le_bytes([t[9], t[10], t[11], t[12]]);
            let len = u32::from_le_bytes([t[13], t[14], t[15], t[16]]) as usize;
            let start = exe.len().checked_sub(NATIVE_TRAILER_LEN + len)?;
            return Some(CompiledPayload {
                format: EmbeddedFormat::Native,
                events: exe[start..start + len].to_vec(),
                speed,
                loops: loops.max(1),
            });
        }
    }
    // Legacy layout: bigger than the original image, event blob appended.
    if exe.len() > ORIGINAL_EXE_SIZE {
        let events = &exe[ORIGINAL_EXE_SIZE..];
        let speed = atoi_ascii(&exe[LEGACY_SPEED_OFFSET..LEGACY_SPEED_OFFSET + 5]);
        let loops = atoi_ascii(&exe[LEGACY_LOOPS_OFFSET..LEGACY_LOOPS_OFFSET + 5]);
        // Both markers must have been patched to digits for a genuine payload.
        let patched = exe[LEGACY_SPEED_OFFSET..LEGACY_SPEED_OFFSET + 5].iter().all(|b| b.is_ascii_digit())
            && exe[LEGACY_LOOPS_OFFSET..LEGACY_LOOPS_OFFSET + 5].iter().all(|b| b.is_ascii_digit());
        if patched && (events.is_empty() || events.len() % 20 == 0) {
            return Some(CompiledPayload {
                format: EmbeddedFormat::Legacy,
                events: events.to_vec(),
                speed: speed.min(255),
                loops: loops.max(1), // fix the "never plays" defect
            });
        }
    }
    None
}

/// Patch a legacy copy of the original image exactly like the 2019 compiler.
pub fn patch_legacy_copy(buf: &mut Vec<u8>, loops: u32, speed: u32) -> bool {
    if buf.len() < ORIGINAL_EXE_SIZE {
        return false;
    }
    for off in find_all(buf, LEGACY_LOOPS_MARKER) {
        let field = format!("{:05}", loops.min(99999));
        buf[off..off + 5].copy_from_slice(field.as_bytes());
    }
    for off in find_all(buf, LEGACY_SPEED_MARKER) {
        let field = format!("{:05}", speed.min(99999));
        buf[off..off + 5].copy_from_slice(field.as_bytes());
    }
    // Zero the 4-byte PE checksum at the first "PE" signature.
    if let Some(pe) = find_all(buf, b"PE").into_iter().next() {
        let cksum = pe + LEGACY_CHECKSUM_REL;
        if cksum + 4 <= buf.len() {
            buf[cksum..cksum + 4].fill(0);
        }
    }
    true
}

/// Append the event blob to a compiled image.
pub fn append_events(buf: &mut Vec<u8>, events: &[u8]) {
    buf.extend_from_slice(events);
}

/// Build a native payload trailer for our own compiled exes.
pub fn append_native_payload(buf: &mut Vec<u8>, events: &[u8], speed: u32, loops: u32) {
    append_events(buf, events);
    buf.extend_from_slice(NATIVE_MAGIC);
    buf.extend_from_slice(&speed.to_le_bytes());
    buf.extend_from_slice(&loops.max(1).to_le_bytes());
    buf.extend_from_slice(&(events.len() as u32).to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_round_trip() {
        let mut exe = vec![0u8; 1024];
        let events = vec![0u8; 60];
        append_native_payload(&mut exe, &events, 2, 3);
        let payload = read_embedded(&exe).expect("payload");
        assert_eq!(payload.format, EmbeddedFormat::Native);
        assert_eq!(payload.events, events);
        assert_eq!(payload.speed, 2);
        assert_eq!(payload.loops, 3);
    }

    #[test]
    fn native_loops_clamped() {
        let mut exe = vec![0u8; 64];
        append_native_payload(&mut exe, &[], 0, 0);
        assert_eq!(read_embedded(&exe).unwrap().loops, 1);
    }

    #[test]
    fn legacy_markers_are_replaced() {
        // synthetic host with markers at the shipped offsets
        let mut host = vec![0u8; ORIGINAL_EXE_SIZE];
        host[LEGACY_LOOPS_OFFSET..LEGACY_LOOPS_OFFSET + 5].copy_from_slice(LEGACY_LOOPS_MARKER);
        host[LEGACY_SPEED_OFFSET..LEGACY_SPEED_OFFSET + 5].copy_from_slice(LEGACY_SPEED_MARKER);
        let marker = host.windows(2).position(|w| w == b"PE").unwrap_or(0);
        assert!(patch_legacy_copy(&mut host, 4, 50));
        assert_eq!(&host[LEGACY_LOOPS_OFFSET..LEGACY_LOOPS_OFFSET + 5], b"00004");
        assert_eq!(&host[LEGACY_SPEED_OFFSET..LEGACY_SPEED_OFFSET + 5], b"00050");
        assert_eq!(
            &host[marker + LEGACY_CHECKSUM_REL..marker + LEGACY_CHECKSUM_REL + 4],
            &[0, 0, 0, 0]
        );
        append_events(&mut host, &[0u8; 20]);
        let p = read_embedded(&host).unwrap();
        assert_eq!(p.format, EmbeddedFormat::Legacy);
        assert_eq!(p.speed, 50);
        assert_eq!(p.loops, 4);
        assert_eq!(p.events.len(), 20);
    }

    #[test]
    fn legacy_zero_loops_gets_clamped() {
        let mut host = vec![0u8; ORIGINAL_EXE_SIZE];
        host[LEGACY_LOOPS_OFFSET..LEGACY_LOOPS_OFFSET + 5].copy_from_slice(b"00000");
        host[LEGACY_SPEED_OFFSET..LEGACY_SPEED_OFFSET + 5].copy_from_slice(b"00000");
        append_events(&mut host, &[0u8; 20]);
        let p = read_embedded(&host).expect("legacy payload");
        assert_eq!(p.loops, 1, "embedded loops must be at least 1");
        assert_eq!(p.speed, 0);
        assert_eq!(p.events.len(), 20);
    }
}