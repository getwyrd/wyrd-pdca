//! A fragment ends where its payload checksum ends (`docs/design/specs/chunk-format/v1.md`,
//! *Field rules*). No checksum covers a byte after that point, so `decode` must reject a
//! buffer that has one instead of returning the fragment as verified.

#![forbid(unsafe_code)]

use wyrd_chunk_format::{decode, encode, FragmentHeader, CORE_HEADER_LEN};

const CHUNK_ID: u128 = 0x0102_0304_0506_0708_090a_0b0c_0d0e_0f10;

// Core-header offsets, from the spec's layout table.
const HEADER_LENGTH: usize = 6;
const HEADER_CHECKSUM: usize = 40;

fn fragment(payload: &[u8]) -> Vec<u8> {
    encode(
        &FragmentHeader::new_v1(CHUNK_ID, payload.len() as u64),
        payload,
    )
}

/// A valid fragment whose header carries `extension`. `encode` writes no extension, so
/// this inserts one after the core header and stamps the header checksum again.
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

/// `valid` decodes to `payload` as it is, and is rejected with any bytes added after it.
fn assert_rejected_only_with_trailing_bytes(valid: &[u8], payload: &[u8]) {
    let decoded = decode(valid).expect("the fragment decodes without extra bytes");
    assert_eq!(decoded.payload, payload);

    // One byte, a second payload checksum, and a second whole fragment.
    let checksum = &valid[valid.len() - 4..];
    for extra in [&[0u8][..], &[0xff], checksum, valid] {
        let err = decode(&[valid, extra].concat()).expect_err("extra bytes must be rejected");
        assert_eq!(
            err.variant_name(),
            "TrailingBytes",
            "{} extra bytes",
            extra.len()
        );
        assert_eq!(
            err.to_string(),
            "buffer continues past the payload checksum"
        );
    }
}

#[test]
fn rejects_bytes_after_an_empty_payload() {
    assert_rejected_only_with_trailing_bytes(&fragment(b""), b"");
}

#[test]
fn rejects_bytes_after_a_payload() {
    assert_rejected_only_with_trailing_bytes(&fragment(b"payload"), b"payload");
}

/// The extension itself is skipped, never counted as trailing bytes.
#[test]
fn rejects_bytes_after_a_fragment_with_a_header_extension() {
    let valid = fragment_with_extension(b"extension", b"payload");
    assert_rejected_only_with_trailing_bytes(&valid, b"payload");
}

/// The new check leaves the errors next to it as they were.
#[test]
fn short_and_corrupt_fragments_keep_their_errors() {
    let valid = fragment(b"payload");

    let short = &valid[..valid.len() - 1];
    assert_eq!(
        decode(short).unwrap_err().variant_name(),
        "TruncatedPayload"
    );

    let mut corrupt = valid.clone();
    corrupt[CORE_HEADER_LEN as usize] ^= 0xff;
    assert_eq!(
        decode(&corrupt).unwrap_err().variant_name(),
        "PayloadChecksumMismatch"
    );
}
