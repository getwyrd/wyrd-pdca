//! A meter provider's last release must not deadlock `tracing`'s dispatcher registry (#1264).
//!
//! `tracing-core` 0.1.36 holds its dispatcher-list lock while it rebuilds callsite interest,
//! and inside that rebuild it upgrades every registered dispatch to a temporary handle
//! (`callsite.rs`, `register_dispatch` and `Rebuilder::for_each`). If another thread drops its
//! own handle meanwhile, the temporary is the last one, and dropping it drops the
//! `MetricsLayer` and the meter provider it owns — under the lock. The OpenTelemetry SDK logs
//! through `tracing` as a provider goes (`MeterProvider.Drop`, then its shutdown lines), and the
//! first time such a callsite fires in a process it registers itself, which takes the same lock
//! for reading. The thread then waits on itself, and every thread that touches `tracing` queues
//! behind it.
//!
//! A random create/drop loop practically never hits that window, so this test forces it. A
//! `Gate` layer parks the registering thread inside the rebuild, holding the temporary, while a
//! second thread drops the last user-held handle. The gate then lets the rebuild go on, and the
//! temporary goes last, under the lock. A watchdog ends the process if the registration does not
//! come back: a panic would not do, because the deadlocked thread never sees one. Once it is
//! back, the test also waits for the provider's release to finish, and checks that the SDK's
//! drop lines reached the subscriber that was current where the provider was dropped.
//!
//! The test is alone in its binary, and it must stay alone. A provider dropped anywhere else in
//! the process first would register the drop callsites, and then the release under the lock
//! would take no lock and pass for the wrong reason.

#![forbid(unsafe_code)]

use std::io::Write as _;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{mpsc, Arc, Barrier, Mutex};
use std::thread::{self, ThreadId};
use std::time::{Duration, Instant};

use tracing::subscriber::Interest;
use tracing::{Dispatch, Event, Metadata, Subscriber};
use tracing_subscriber::layer::{Context, Layer, SubscriberExt};
use wyrd_telemetry::{DurabilityTelemetry, ExporterConfig};

/// How long the registration may take before the watchdog calls it a deadlock. A healthy
/// registration returns in milliseconds.
const WATCHDOG: Duration = Duration::from_secs(5);

/// How long, after the registration, the provider's release may take to finish.
const RELEASE_DEADLINE: Duration = Duration::from_secs(5);

/// The SDK's first and last line when it drops a provider (`opentelemetry_sdk` 0.33.1,
/// `SdkMeterProviderInner::drop`).
const DROP_STARTED: &str = "MeterProvider.Drop";
const DROP_COMPLETED: &str = "MeterProvider.Drop.ShutdownCompleted";

/// Where the test got to, so the watchdog can say which step hung.
const STAGE_SETUP: u8 = 0;
const STAGE_REGISTERING: u8 = 1;
const STAGE_GATE_ENTERED: u8 = 2;
const STAGE_LAST_HANDLE_DROPPED: u8 = 3;
const STAGE_REGISTERED: u8 = 4;

/// State shared by the gate, the test thread and the dropping thread.
struct Shared {
    /// Set by the test thread just before the registration; the gate parks the first rebuild
    /// call that sees it set, and clears it.
    armed: AtomicBool,
    /// The gate and the dropping thread meet here once the gate holds the rebuild.
    entered: Barrier,
    /// They meet again once the dropping thread has dropped its handle.
    dropped: Barrier,
    /// True while the test thread is inside `Dispatch::new`.
    registering: AtomicBool,
    /// Which thread dropped the gate, and whether that thread was inside `Dispatch::new` then.
    gate_dropped: Mutex<Option<(ThreadId, bool)>>,
    stage: AtomicU8,
}

/// A layer that, once armed, holds the dispatcher rebuild until the last user-held handle to
/// its own dispatch is gone. It sits beside the `MetricsLayer` in one subscriber, so it is
/// dropped in the same final drop, and its `Drop` records where that happened.
struct Gate(Arc<Shared>);

impl<S: Subscriber> Layer<S> for Gate {
    fn register_callsite(&self, _: &'static Metadata<'static>) -> Interest {
        if self.0.armed.swap(false, Ordering::SeqCst) {
            self.0.stage.store(STAGE_GATE_ENTERED, Ordering::SeqCst);
            self.0.entered.wait();
            self.0.dropped.wait();
        }
        Interest::always()
    }
}

impl Drop for Gate {
    fn drop(&mut self) {
        let here = (
            thread::current().id(),
            self.0.registering.load(Ordering::SeqCst),
        );
        if let Ok(mut slot) = self.0.gate_dropped.lock() {
            *slot = Some(here);
        }
    }
}

/// Passes on the names of the OpenTelemetry SDK's own log events.
struct SdkEvents(mpsc::Sender<&'static str>);

impl<S: Subscriber> Layer<S> for SdkEvents {
    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        if event.metadata().target().starts_with("opentelemetry") {
            let _ = self.0.send(event.metadata().name());
        }
    }
}

#[test]
fn last_provider_release_inside_dispatcher_rebuild_does_not_deadlock() {
    let shared = Arc::new(Shared {
        armed: AtomicBool::new(false),
        entered: Barrier::new(2),
        dropped: Barrier::new(2),
        registering: AtomicBool::new(false),
        gate_dropped: Mutex::new(None),
        stage: AtomicU8::new(STAGE_SETUP),
    });

    // The watchdog. It exits the process: a deadlocked thread never observes a panic.
    let (done_tx, done_rx) = mpsc::channel::<()>();
    let watched = Arc::clone(&shared);
    let watchdog = thread::spawn(move || {
        if done_rx.recv_timeout(WATCHDOG).is_err() {
            let stage = match watched.stage.load(Ordering::SeqCst) {
                STAGE_SETUP => "setting up",
                STAGE_REGISTERING => "registering, the gate not yet entered",
                STAGE_GATE_ENTERED => "the gate holds the rebuild, the handle not yet dropped",
                STAGE_LAST_HANDLE_DROPPED => {
                    "the last user handle is dropped and the registration never returned: \
                     the meter provider was released under the dispatcher lock and deadlocked"
                }
                _ => "registered, but the test did not finish",
            };
            // Straight to the handle: libtest captures `eprintln!`, and exiting drops the capture.
            let _ = writeln!(
                std::io::stderr(),
                "watchdog: no progress after {WATCHDOG:?} ({stage})"
            );
            std::process::exit(1);
        }
    });

    // 1. A real provider, bridged into a dispatch next to the gate. One metric event under the
    //    dispatch registers a callsite, so the rebuild below has one to visit.
    let telemetry = DurabilityTelemetry::new(ExporterConfig::Prometheus).expect("telemetry");
    let d1 = Dispatch::new(
        tracing_subscriber::registry()
            .with(telemetry.metrics_layer())
            .with(Gate(Arc::clone(&shared))),
    );
    tracing::dispatcher::with_default(&d1, || {
        tracing::info!(monotonic_counter.meter_drop_probe = 1_u64);
    });
    // The dispatch now holds the provider's last reference.
    drop(telemetry);

    // 2. Another thread owns the dispatch. It drops it while the gate holds the rebuild.
    let dropper_shared = Arc::clone(&shared);
    let dropper = thread::spawn(move || {
        dropper_shared.entered.wait();
        drop(d1);
        dropper_shared
            .stage
            .store(STAGE_LAST_HANDLE_DROPPED, Ordering::SeqCst);
        dropper_shared.dropped.wait();
    });

    // A recorder of the SDK's own events, current on this thread while it registers, so that
    // it is the subscriber current where the provider is dropped.
    let (sdk_tx, sdk_rx) = mpsc::channel();
    let recorder = Dispatch::new(tracing_subscriber::registry().with(SdkEvents(sdk_tx)));

    // 3. Register a new dispatch. The rebuild upgrades `d1` to a temporary, the gate parks it,
    //    the other thread drops `d1`, and the temporary is dropped last, under the lock.
    shared.stage.store(STAGE_REGISTERING, Ordering::SeqCst);
    shared.registering.store(true, Ordering::SeqCst);
    shared.armed.store(true, Ordering::SeqCst);
    let _d2 = tracing::dispatcher::with_default(&recorder, || {
        Dispatch::new(tracing_subscriber::registry())
    });
    shared.registering.store(false, Ordering::SeqCst);
    shared.stage.store(STAGE_REGISTERED, Ordering::SeqCst);

    dropper.join().expect("dropping thread");
    let _ = done_tx.send(());
    watchdog.join().expect("watchdog");

    // The forced timing happened: the subscriber holding the provider was dropped by this
    // thread from inside `Dispatch::new`, so its last release began under the dispatcher lock.
    let gate_dropped = *shared.gate_dropped.lock().expect("gate record");
    assert_eq!(
        gate_dropped,
        Some((thread::current().id(), true)),
        "the dispatch was not dropped inside the registration, so the test did not force the race"
    );

    // And the release was not lost: it ran to the end once the lock was free, and the SDK's
    // drop lines reached the recorder, the subscriber current where the provider was dropped.
    let deadline = Instant::now() + RELEASE_DEADLINE;
    let mut seen = Vec::new();
    while !seen.contains(&DROP_COMPLETED) {
        match sdk_rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(name) => seen.push(name),
            Err(_) => break,
        }
    }
    assert!(
        seen.contains(&DROP_STARTED) && seen.contains(&DROP_COMPLETED),
        "the provider's release did not finish within {RELEASE_DEADLINE:?}, or its drop lines \
         did not reach the subscriber current where it was dropped; SDK events seen: {seen:?}"
    );
}
