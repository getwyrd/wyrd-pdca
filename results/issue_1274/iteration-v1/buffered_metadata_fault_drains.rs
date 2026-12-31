//! Issue #1274: when a metadata call fails in the middle of a buffered write's data phase
//! (`write::lease_and_write`), the write answers with that error only once every chunk it had
//! started has finished: each call it made to the chunk store has answered.
//!
//! It used to return at the fault and drop up to eight chunks' writes unanswered. A dropped
//! network write can still land on its D server after the client was told the PUT failed.
//!
//! The chunk store here yields several times inside each fragment write, the first chunk the
//! fewest, and records each write as it starts and as it answers. The metadata store fails on cue:
//! at a renewal's read, at a renewal's commit, or at one chunk's lease. Each case runs with one
//! fragment per chunk and with several (RS(2,1)).
//!
//! BINDING assertions:
//!  * **(a), (b) the fault waits** — started equals answered on return, for each fault;
//!  * **(c) the metadata error is the one returned**, also when a write waited for fails too, and
//!    that failure costs no other chunk its wait. Only the failed chunk's own other fragments
//!    are dropped unanswered, as when any chunk's fragment fails;
//!  * **(d) nothing begins after the fault** — no chunk is leased and no fragment write is made,
//!    not even for a chunk that was leased but whose writes had not begun;
//!  * **(e) unchanged** — a refused renewal answers `Conflict` after the same wait, and a failing
//!    fragment write with no metadata fault is returned at once, the refused renewal's wait
//!    included.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bytes::Bytes;
use wyrd_core::metadata::EcScheme;
use wyrd_core::write;
use wyrd_metadata_redb::RedbMetadataStore;
use wyrd_traits::{
    ChunkId, ChunkStore, CommitOutcome, FragmentId, Health, ManyValues, MetadataStore,
    PlacementChunkStore, Result, ScanPage, WriteBatch,
};

/// The pending-lease lifetime the write stamps.
const TTL: u64 = 30_000;
/// One-byte chunks, three windows of them, with ids `1..=CHUNKS`.
const CHUNKS: usize = 24;
const WINDOW: usize = write::BUFFERED_WRITE_WINDOW;
/// The first chunk to finish, so the progress point every fault here follows.
const FIRST: ChunkId = 1;
/// The chunk whose write fails, in the cases that have one: after [`FIRST`] has finished, and
/// before any other chunk has.
const FAILING: ChunkId = 2;
const RS: EcScheme = EcScheme::ReedSolomon { k: 2, m: 1 };
/// The two shapes every case runs in, each with its fragments per chunk.
const SHAPES: [(EcScheme, usize); 2] = [(EcScheme::None, 1), (RS, 3)];

const METADATA_FAULT: &str = "injected metadata fault";
const FRAGMENT_FAULT: &str = "injected fragment fault";

/// What both stores saw, in one place, so "after the fault" can be told from "before" it.
#[derive(Default)]
struct Seen {
    started: BTreeSet<FragmentId>,
    answered: BTreeSet<FragmentId>,
    /// Chunks leased, the lease that failed not among them.
    leased: usize,
    /// The metadata store has failed a call.
    faulted: bool,
    /// Fragment writes started, and metadata commits asked for, once it had.
    after_fault: usize,
}

/// A chunk store whose writes take several polls. Its first answer moves the write's clock to
/// `first_answer_at`.
struct YieldingChunks {
    seen: Arc<Mutex<Seen>>,
    clock: Arc<AtomicU64>,
    first_answer_at: u64,
    /// Every write answers on its first poll instead.
    instant: bool,
    /// The write of [`FAILING`]'s last fragment fails; its other fragments are slower.
    fails: bool,
    /// That fragment's index.
    last_index: u16,
}

impl YieldingChunks {
    fn yields(&self, id: FragmentId) -> usize {
        match id.chunk {
            _ if self.instant => 0,
            FIRST => 2,
            _ if self.is_failing(id) => 4,
            // Slower than the failure, and not all alike.
            chunk => 8 + chunk as usize % 5 + usize::from(id.index),
        }
    }

    fn is_failing(&self, id: FragmentId) -> bool {
        self.fails && id.chunk == FAILING && id.index == self.last_index
    }
}

#[async_trait]
impl ChunkStore for YieldingChunks {
    async fn put_fragment(&self, id: FragmentId, _: Bytes, _: Option<u64>) -> Result<()> {
        {
            let mut seen = self.seen.lock().unwrap();
            seen.started.insert(id);
            seen.after_fault += usize::from(seen.faulted);
        }
        for _ in 0..self.yields(id) {
            tokio::task::yield_now().await;
        }
        self.seen.lock().unwrap().answered.insert(id);
        self.clock.store(self.first_answer_at, Ordering::SeqCst);
        if self.is_failing(id) {
            return Err(FRAGMENT_FAULT.into());
        }
        Ok(())
    }

    async fn get_fragment(&self, _: FragmentId) -> Result<Option<Bytes>> {
        unreachable!("the data phase reads no fragment")
    }

    async fn list_fragments(&self) -> Result<Vec<FragmentId>> {
        unreachable!("the data phase lists no fragment")
    }

    async fn delete_fragment(&self, _: FragmentId) -> Result<()> {
        unreachable!("the data phase deletes no fragment")
    }

    async fn health(&self) -> Result<Health> {
        unreachable!("the data phase asks for no health")
    }
}

impl PlacementChunkStore for YieldingChunks {}

/// Which metadata call fails.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fault {
    Never,
    /// A renewal's read of the leases it holds.
    RenewalRead,
    /// A renewal's commit.
    RenewalCommit,
    /// The lease of the chunk after this many.
    LeaseAfter(usize),
}

/// A real store whose `fault` call fails.
struct FaultyMeta {
    inner: RedbMetadataStore,
    seen: Arc<Mutex<Seen>>,
    fault: Fault,
}

impl FaultyMeta {
    fn fail<T>(&self) -> Result<T> {
        self.seen.lock().unwrap().faulted = true;
        Err(METADATA_FAULT.into())
    }
}

#[async_trait]
impl MetadataStore for FaultyMeta {
    async fn get(&self, key: &[u8]) -> Result<Option<Bytes>> {
        if self.fault == Fault::RenewalRead {
            return self.fail();
        }
        self.inner.get(key).await
    }

    async fn get_many(&self, keys: &[&[u8]]) -> Result<ManyValues> {
        if self.fault == Fault::RenewalRead {
            return self.fail();
        }
        self.inner.get_many(keys).await
    }

    async fn scan(&self, prefix: &[u8]) -> Result<Vec<(Vec<u8>, Bytes)>> {
        self.inner.scan(prefix).await
    }

    async fn scan_page(
        &self,
        prefix: &[u8],
        after: Option<&[u8]>,
        limit: usize,
    ) -> Result<ScanPage> {
        self.inner.scan_page(prefix, after, limit).await
    }

    async fn commit(&self, batch: WriteBatch) -> Result<CommitOutcome> {
        // A renewal requires the leases as it read them; a chunk's first lease requires nothing.
        let renewal = !batch.preconditions.is_empty();
        let fails = {
            let mut seen = self.seen.lock().unwrap();
            seen.after_fault += usize::from(seen.faulted);
            let fails = match self.fault {
                Fault::Never | Fault::RenewalRead => false,
                Fault::RenewalCommit => renewal,
                Fault::LeaseAfter(leased) => !renewal && seen.leased == leased,
            };
            seen.leased += usize::from(!renewal && !fails);
            fails
        };
        if fails {
            return self.fail();
        }
        self.inner.commit(batch).await
    }
}

/// One data phase, and what its stores do.
#[derive(Clone, Copy)]
struct Case {
    scheme: EcScheme,
    fragments: usize,
    fault: Fault,
    /// The clock from the first fragment write's answer on; 0 until then.
    first_answer_at: u64,
    instant: bool,
    fails: bool,
}

impl Case {
    /// `fault` on [`CHUNKS`] chunks of `(scheme, fragments)`, over writes that yield and succeed.
    /// The clock stands at half a TTL once a chunk has finished, so a renewal is due there,
    /// unless the fault is a lease's: then no renewal comes due.
    fn new((scheme, fragments): (EcScheme, usize), fault: Fault) -> Self {
        let renews = !matches!(fault, Fault::LeaseAfter(_));
        Self {
            scheme,
            fragments,
            fault,
            first_answer_at: if renews { TTL / 2 } else { 0 },
            instant: false,
            fails: false,
        }
    }

    /// Run it, and return its answer with what the stores had seen by then.
    async fn run(self) -> (std::result::Result<CommitOutcome, String>, Seen) {
        let seen = Arc::new(Mutex::new(Seen::default()));
        let clock = Arc::new(AtomicU64::new(0));
        let chunks = YieldingChunks {
            seen: Arc::clone(&seen),
            clock: Arc::clone(&clock),
            first_answer_at: self.first_answer_at,
            instant: self.instant,
            fails: self.fails,
            last_index: self.fragments as u16 - 1,
        };
        let meta = FaultyMeta {
            inner: RedbMetadataStore::in_memory().unwrap(),
            seen: Arc::clone(&seen),
            fault: self.fault,
        };
        let mut next = 0;
        let plan = write::plan_write(&[7; CHUNKS], 1, self.scheme, || {
            next += 1;
            next
        })
        .unwrap();
        let now = || clock.load(Ordering::SeqCst);
        let answer = write::lease_and_write(&meta, &chunks, &plan, now, TTL)
            .await
            .map_err(|error| error.to_string());
        let seen = std::mem::take(&mut *seen.lock().unwrap());
        (answer, seen)
    }
}

/// The three faults that find a full window, less the chunk that finished, in flight.
const FAULTS: [Fault; 3] = [
    Fault::RenewalRead,
    Fault::RenewalCommit,
    Fault::LeaseAfter(WINDOW),
];

/// (a), (b), (c), (d): the fault is returned, after every write made has answered, and nothing
/// is leased or written past the window that was in flight.
#[tokio::test]
async fn a_metadata_fault_waits_for_every_write_in_flight() {
    for shape in SHAPES {
        for fault in FAULTS {
            let case = Case::new(shape, fault);
            let (answer, seen) = case.run().await;
            let at = format!("{fault:?}, {} fragment(s) per chunk", case.fragments);

            assert_eq!(answer, Err(METADATA_FAULT.to_owned()), "{at}");
            assert_eq!(
                seen.started.len(),
                WINDOW * case.fragments,
                "{at}: a full window was started"
            );
            assert_eq!(
                seen.answered, seen.started,
                "{at}: a fragment write was still open when the write answered"
            );
            assert_eq!(seen.leased, WINDOW, "{at}: chunks leased");
            assert_eq!(seen.after_fault, 0, "{at}: work begun after the fault");
        }
    }
}

/// (c): a write waited for fails too. The metadata error is still the one returned, and every
/// write of every other chunk has still answered.
#[tokio::test]
async fn a_write_failing_in_the_wait_neither_ends_it_nor_replaces_the_error() {
    for shape in SHAPES {
        for fault in FAULTS {
            let mut case = Case::new(shape, fault);
            case.fails = true;
            let (answer, seen) = case.run().await;
            let at = format!("{fault:?}, {} fragment(s) per chunk", case.fragments);

            assert_eq!(answer, Err(METADATA_FAULT.to_owned()), "{at}");
            let failed = FragmentId {
                chunk: FAILING,
                index: case.fragments as u16 - 1,
            };
            assert!(
                seen.answered.contains(&failed),
                "{at}: the failing write was waited for"
            );
            let open: Vec<_> = seen
                .started
                .difference(&seen.answered)
                .filter(|id| id.chunk != FAILING)
                .collect();
            assert!(
                open.is_empty(),
                "{at}: writes of other chunks still open: {open:?}"
            );
            assert_eq!(seen.started.len(), WINDOW * case.fragments, "{at}");
            assert_eq!(seen.after_fault, 0, "{at}: work begun after the fault");
        }
    }
}

/// (d): a chunk leased before the fault, whose fragment writes had not begun, is not begun by
/// the wait. The first lease fault comes while the window is still filling, before any write is
/// made; the renewal faults follow a first chunk whose store answered at once, before any other
/// chunk was polled.
#[tokio::test]
async fn a_chunk_not_yet_begun_is_not_begun_after_the_fault() {
    for shape in SHAPES {
        for (fault, begun) in [
            (Fault::LeaseAfter(3), 0),
            (Fault::RenewalRead, 1),
            (Fault::RenewalCommit, 1),
        ] {
            let mut case = Case::new(shape, fault);
            case.instant = true;
            let (answer, seen) = case.run().await;
            let at = format!("{fault:?}, {} fragment(s) per chunk", case.fragments);

            assert_eq!(answer, Err(METADATA_FAULT.to_owned()), "{at}");
            assert_eq!(seen.started.len(), begun * case.fragments, "{at}");
            assert_eq!(seen.answered, seen.started, "{at}");
            assert_eq!(seen.after_fault, 0, "{at}: work begun after the fault");
        }
    }
}

/// (e): a renewal refused at a lapsed lease still answers `Conflict`, after the same wait.
#[tokio::test]
async fn a_refused_renewal_still_waits_and_answers_conflict() {
    for shape in SHAPES {
        let mut case = Case::new(shape, Fault::Never);
        case.first_answer_at = TTL;
        let (answer, seen) = case.run().await;

        assert_eq!(answer, Ok(CommitOutcome::Conflict));
        assert_eq!(seen.started.len(), WINDOW * case.fragments);
        assert_eq!(seen.answered, seen.started);
        assert_eq!(seen.leased, WINDOW);
    }
}

/// (e): with no metadata fault, a failing fragment write is returned at once, the other writes
/// in flight dropped: while the write goes on, and in the wait after a refused renewal.
#[tokio::test]
async fn a_failing_write_without_a_metadata_fault_is_returned_at_once() {
    for shape in SHAPES {
        for first_answer_at in [0, TTL] {
            let mut case = Case::new(shape, Fault::Never);
            case.first_answer_at = first_answer_at;
            case.fails = true;
            let (answer, seen) = case.run().await;

            assert_eq!(answer, Err(FRAGMENT_FAULT.to_owned()));
            assert!(
                seen.started
                    .difference(&seen.answered)
                    .any(|id| id.chunk != FAILING),
                "the failure was returned without waiting for the other chunks"
            );
        }
    }
}
