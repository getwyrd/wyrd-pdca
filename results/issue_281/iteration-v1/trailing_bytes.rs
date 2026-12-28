//! A v1 fragment ends where its payload checksum ends
//! (`docs/design/specs/chunk-format/v1.md`, *Field rules*). No checksum covers
//! bytes past that point, so `decode` must reject them.

#![forbid(unsafe_code)]

use wyrd_chunk_format::{decode, encode, FragmentHeader, CORE_HEADER_LEN};

const CHUNK_ID: u128 = 0x0102_0304_0506_0708_090a_0b0c_0d0e_0f10;

// Byte offsets from the spec's *Fragment structure* table.
const HEADER_LENGTH: usize = 6;
const HEADER_CHECKSUM: usize = 40;

fn fragment(payload: &[u8]) -> Vec<u8> {
    encode(
        &FragmentHeader::new_v1(CHUNK_ID, payload.len() as u64),
        payload,
    )
}

/// The same fragment with a header extension inserted. `encode` never writes
/// one, so splice it in and stamp `header_length` and the header checksum.
fn fragment_with_extension(extension: &[u8], payload: &[u8]) -> Vec<u8> {
    let core = CORE_HEADER_LEN as usize;
    let header_length = core + extension.len();
    let mut buf = fragment(payload);
    buf.splice(core..core, extension.iter().copied());
    buf[HEADER_LENGTH..HEADER_LENGTH + 2].copy_from_slice(&(header_length as u16).to_le_bytes());
    buf[HEADER_CHECKSUM..HEADER_CHECKSUM + 4].fill(0);
    let checksum = crc32c::crc32c(&buf[..header_length]);
    buf[HEADER_CHECKSUM..HEADER_CHECKSUM + 4].copy_from_slice(&checksum.to_le_bytes());
    buf
}

/// `fragment` decodes to `payload` as it stands, and is rejected with
/// `TrailingBytes` once anything follows it.
fn assert_only_exact_length_decodes(fragment: &[u8], payload: &[u8]) {
    let decoded = decode(fragment).expect("the fragment without extra bytes decodes");
    assert_eq!(decoded.payload, payload);

    // One byte, a zero run as long as a checksum, and a whole second fragment.
    for extra in [&[0xff][..], &[0; 4], fragment] {
        let mut extended = fragment.to_vec();
        extended.extend_from_slice(extra);
        let outcome = decode(&extended).map_err(|e| e.variant_name());
        assert_eq!(
            outcome,
            Err("TrailingBytes"),
            "with {} extra byte(s)",
            extra.len()
        );
    }
}

#[test]
fn rejects_bytes_after_an_empty_payload() {
    assert_only_exact_length_decodes(&fragment(b""), b"");
}

#[test]
fn rejects_bytes_after_a_payload() {
    assert_only_exact_length_decodes(&fragment(b"hello wyrd"), b"hello wyrd");
}

/// The extension is skipped, not counted as trailing bytes.
#[test]
fn rejects_bytes_after_a_fragment_with_a_header_extension() {
    assert_only_exact_length_decodes(
        &fragment_with_extension(b"future field", b"hello wyrd"),
        b"hello wyrd",
    );
}
