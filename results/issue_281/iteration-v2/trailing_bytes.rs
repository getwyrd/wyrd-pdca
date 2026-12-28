//! A fragment is exactly its header, its payload and its payload checksum
//! (`docs/design/specs/chunk-format/v1.md`, *Fragment structure*). No checksum
//! covers a byte after that, so a reader must reject a buffer that carries one.

#![forbid(unsafe_code)]

use wyrd_chunk_format::{decode, encode, FragmentHeader, CORE_HEADER_LEN};

const CHUNK_ID: u128 = 0x0102_0304_0506_0708_090a_0b0c_0d0e_0f10;

// Field offsets from the spec's header table.
const HEADER_LENGTH: usize = 6;
const HEADER_CHECKSUM: usize = 40;

/// A valid fragment of `payload` whose header carries `extension`. `encode` only
/// writes headers without one, so the header is extended and re-stamped here.
fn fragment(extension: &[u8], payload: &[u8]) -> Vec<u8> {
    let core = usize::from(CORE_HEADER_LEN);
    let encoded = encode(
        &FragmentHeader::new_v1(CHUNK_ID, payload.len() as u64),
        payload,
    );

    let mut header = encoded[..core].to_vec();
    header.extend_from_slice(extension);
    let header_length = u16::try_from(header.len()).expect("extension fits a u16 header_length");
    header[HEADER_LENGTH..HEADER_LENGTH + 2].copy_from_slice(&header_length.to_le_bytes());
    header[HEADER_CHECKSUM..HEADER_CHECKSUM + 4].fill(0);
    let checksum = crc32c::crc32c(&header);
    header[HEADER_CHECKSUM..HEADER_CHECKSUM + 4].copy_from_slice(&checksum.to_le_bytes());

    [&header[..], &encoded[core..]].concat()
}

/// The name of the error `decode` rejects `buf` with, or `accepted`.
fn verdict(buf: &[u8]) -> &'static str {
    decode(buf).map_or_else(|e| e.variant_name(), |_| "accepted")
}

/// The fragment decodes at its exact length and at no other: one byte short is
/// truncated, and anything longer has trailing bytes.
fn assert_ends_at_the_payload_checksum(extension: &[u8], payload: &[u8]) {
    let bytes = fragment(extension, payload);

    let decoded = decode(&bytes).expect("the fragment without extra bytes decodes");
    assert_eq!(decoded.payload, payload);
    assert_eq!(decoded.header.chunk_id, CHUNK_ID);

    assert_eq!(verdict(&bytes[..bytes.len() - 1]), "TruncatedPayload");

    // One byte, a run of zero padding, and a second complete fragment.
    for extra in [vec![0xff], vec![0u8; 4096], bytes.clone()] {
        let buf = [&bytes[..], &extra[..]].concat();
        assert_eq!(
            verdict(&buf),
            "TrailingBytes",
            "with {} extra byte(s)",
            extra.len()
        );
    }
}

#[test]
fn a_fragment_with_a_payload_ends_at_its_payload_checksum() {
    assert_ends_at_the_payload_checksum(b"", b"hello wyrd");
}

#[test]
fn a_fragment_with_an_empty_payload_ends_at_its_payload_checksum() {
    assert_ends_at_the_payload_checksum(b"", b"");
}

/// The extension is part of the header, so it is skipped and never counted as
/// trailing bytes.
#[test]
fn a_fragment_with_a_header_extension_ends_at_its_payload_checksum() {
    assert_ends_at_the_payload_checksum(b"extension", b"hello wyrd");
}

#[test]
fn a_corrupt_payload_without_extra_bytes_is_still_a_checksum_mismatch() {
    let mut bytes = fragment(b"", b"hello wyrd");
    bytes[usize::from(CORE_HEADER_LEN)] ^= 0xff;
    assert_eq!(verdict(&bytes), "PayloadChecksumMismatch");
}

#[test]
fn the_message_says_where_the_extra_bytes_are() {
    let mut bytes = fragment(b"", b"hello wyrd");
    bytes.push(0);
    let error = decode(&bytes).expect_err("a trailing byte must be rejected");
    assert_eq!(
        error.to_string(),
        "buffer has bytes after the payload checksum"
    );
}
