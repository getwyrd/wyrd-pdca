//! A fragment ends where its payload checksum ends
//! (`docs/design/specs/chunk-format/v1.md`, *Field rules*). No checksum covers
//! bytes past that point, so `decode` must reject a buffer that has any.

#![forbid(unsafe_code)]

use wyrd_chunk_format::{decode, encode, FragmentHeader, CORE_HEADER_LEN};

const CHUNK_ID: u128 = 0x0102_0304_0506_0708_090a_0b0c_0d0e_0f10;

// Byte offsets of the header fields the extension case rewrites, from the spec.
const HEADER_LENGTH: usize = 6;
const HEADER_CHECKSUM: usize = 40;

fn fragment(payload: &[u8]) -> Vec<u8> {
    encode(
        &FragmentHeader::new_v1(CHUNK_ID, payload.len() as u64),
        payload,
    )
}

/// A fragment whose header carries `extension`. `encode` never writes one, so
/// this splices it in after the core header, then updates `header_length` and
/// `header_checksum` to match.
fn fragment_with_extension(extension: &[u8], payload: &[u8]) -> Vec<u8> {
    let core = CORE_HEADER_LEN as usize;
    let mut buf = fragment(payload);
    buf.splice(core..core, extension.iter().copied());

    let header_length = core + extension.len();
    buf[HEADER_LENGTH..HEADER_LENGTH + 2].copy_from_slice(&(header_length as u16).to_le_bytes());
    // The checksum is taken with its own four bytes as zero.
    buf[HEADER_CHECKSUM..HEADER_CHECKSUM + 4].fill(0);
    let checksum = crc32c::crc32c(&buf[..header_length]);
    buf[HEADER_CHECKSUM..HEADER_CHECKSUM + 4].copy_from_slice(&checksum.to_le_bytes());
    buf
}

/// Assert that `bytes` decodes to `payload` as it stands, and is rejected as
/// `TrailingBytes` once anything follows it.
fn assert_nothing_may_follow(bytes: &[u8], payload: &[u8]) {
    let decoded = decode(bytes).unwrap_or_else(|e| panic!("the bare fragment must decode: {e}"));
    assert_eq!(decoded.payload, payload);

    let second_fragment = fragment(b"second");
    let tails: [(&str, &[u8]); 4] = [
        ("one zero byte", &[0x00]),
        ("one non-zero byte", &[0xff]),
        ("four zero bytes, the size of a checksum", &[0; 4]),
        ("a whole second fragment", &second_fragment),
    ];
    for (name, tail) in tails {
        let extended = [bytes, tail].concat();
        let Err(err) = decode(&extended) else {
            panic!("followed by {name}: decode accepted it");
        };
        assert_eq!(
            err.variant_name(),
            "TrailingBytes",
            "followed by {name}: {err}"
        );
        assert_eq!(
            err.to_string(),
            "buffer has bytes after the payload checksum"
        );
    }
}

#[test]
fn nothing_may_follow_an_empty_payload() {
    assert_nothing_may_follow(&fragment(b""), b"");
}

#[test]
fn nothing_may_follow_a_non_empty_payload() {
    assert_nothing_may_follow(&fragment(b"payload"), b"payload");
}

/// The extension itself is skipped, never counted as trailing bytes.
#[test]
fn nothing_may_follow_a_fragment_with_a_header_extension() {
    let bytes = fragment_with_extension(b"extension", b"payload");
    assert_nothing_may_follow(&bytes, b"payload");
}
