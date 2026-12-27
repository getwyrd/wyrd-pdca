//! redb refuses to return a value past the seam's value ceiling (getwyrd/wyrd#1282).
//!
//! redb itself stores a value of any size, so one oversized row used to be copied whole into every
//! reader's heap. `get`, `scan` and `scan_page` now answer with [`ValueCeilingExceeded`] instead,
//! naming the row and carrying the healthy ones beside it.
//!
//! The clause every backend shares is in `wyrd-metadata-conformance`. These tests hold redb to the
//! whole error, field by field.

#![forbid(unsafe_code)]

use bytes::Bytes;
use pollster::block_on;
use wyrd_metadata_redb::RedbMetadataStore;
use wyrd_traits::{
    BoxError, CommitOutcome, MetadataStore, OversizedValue, ValueCeilingExceeded, WriteBatch,
};

/// The ceiling, spelled out so that a change to the shipped constant fails here.
const CEILING: usize = 100_000;
const _: () = assert!(CEILING == wyrd_traits::MAX_VALUE_BYTES);

const PREFIX: &[u8] = b"p:";
const KEY: &[u8] = b"p:k";

type Row = (Vec<u8>, Bytes);

/// `len` bytes, no two neighbours alike, so a value cut short or shifted is not equal to it.
fn value(len: usize) -> Bytes {
    (0..len).map(|i| (i % 251) as u8).collect()
}

/// The small rows on either side of [`KEY`].
fn healthy() -> Vec<Row> {
    [("p:a", "before"), ("p:y", "after"), ("p:z", "last")]
        .map(|(key, value)| (key.into(), value.into()))
        .into()
}

/// The healthy rows, and a value of `len` bytes under [`KEY`] between them.
fn store_with(len: usize) -> RedbMetadataStore {
    let store = RedbMetadataStore::in_memory().expect("in-memory redb");
    let mut batch = WriteBatch::new().put(KEY.to_vec(), value(len));
    for (key, value) in healthy() {
        batch = batch.put(key, value);
    }
    let outcome = block_on(store.commit(batch)).expect("redb stores a value of any size");
    assert_eq!(outcome, CommitOutcome::Committed);
    store
}

/// What a read that met only [`KEY`]'s oversized value raises.
fn refusal(admissible: Vec<Row>, next: Option<&[u8]>) -> ValueCeilingExceeded {
    ValueCeilingExceeded {
        ceiling: CEILING,
        oversized: vec![OversizedValue {
            key: KEY.to_vec(),
            bytes: CEILING + 1,
        }],
        admissible,
        next: next.map(<[u8]>::to_vec),
    }
}

/// The refusal `answer` is. What it returned instead is not printed: it may be the value.
fn refused<T>(answer: Result<T, BoxError>, read: &str) -> ValueCeilingExceeded {
    let fault = match answer {
        Ok(_) => panic!("{read} returned a value over the ceiling"),
        Err(fault) => fault,
    };
    match fault.downcast::<ValueCeilingExceeded>() {
        Ok(refusal) => *refusal,
        Err(fault) => panic!("{read} must refuse the value with the typed error, not: {fault}"),
    }
}

#[test]
fn get_refuses_a_value_one_byte_past_the_ceiling() {
    let store = store_with(CEILING + 1);
    assert_eq!(
        refused(block_on(store.get(KEY)), "get"),
        refusal(vec![], None)
    );
    // Only that key: the rows beside it are read as ever.
    for (key, value) in healthy() {
        assert_eq!(
            block_on(store.get(&key)).expect("a healthy row"),
            Some(value)
        );
    }
}

#[test]
fn scan_refuses_it_and_carries_every_healthy_row() {
    let store = store_with(CEILING + 1);
    assert_eq!(
        refused(block_on(store.scan(PREFIX)), "scan"),
        refusal(healthy(), None)
    );
}

#[test]
fn scan_page_refuses_it_and_carries_the_pages_healthy_rows() {
    let store = store_with(CEILING + 1);
    assert_eq!(
        refused(block_on(store.scan_page(PREFIX, None, 64)), "scan_page"),
        refusal(healthy(), None)
    );
}

/// The oversized row takes a slot of the page and the cursor may name it, so a walk resumed from
/// the refusal's cursor meets every healthy row once and the oversized one never again.
#[test]
fn a_page_that_ends_on_the_oversized_row_resumes_after_it() {
    let store = store_with(CEILING + 1);
    let healthy = healthy();
    assert_eq!(
        refused(block_on(store.scan_page(PREFIX, None, 2)), "scan_page"),
        refusal(healthy[..1].to_vec(), Some(KEY))
    );
    let (rows, next) = block_on(store.scan_page(PREFIX, Some(KEY), 64)).expect("only healthy rows");
    assert_eq!(rows, healthy[1..]);
    assert_eq!(next, None);
}

/// The ceiling is inclusive: a value of exactly 100,000 bytes comes back whole from every read.
#[test]
fn a_value_of_exactly_the_ceiling_round_trips() {
    let store = store_with(CEILING);
    let mut rows = healthy();
    rows.insert(1, (KEY.to_vec(), value(CEILING)));

    // Compared outside `assert_eq!`, whose message would print the value.
    let got = block_on(store.get(KEY)).expect("get");
    assert!(got == Some(value(CEILING)), "get returns it byte for byte");
    let scanned = block_on(store.scan(PREFIX)).expect("scan");
    assert!(scanned == rows, "scan returns it byte for byte");
    let (page, next) = block_on(store.scan_page(PREFIX, None, 64)).expect("scan_page");
    assert!(page == rows, "scan_page returns it byte for byte");
    assert_eq!(next, None);
}
