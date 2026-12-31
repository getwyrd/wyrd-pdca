**Would:** rebuild — 2 IMPL P0-P2 finding\(s\); 2 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P2 | The architecture doc still says the role is not kept up on an empty fleet 'because it never dials a server again after startup'. This contradicts the paragraph the patch adds at :47, and the bounded-pass paragraph omits the one connect timeout for re-dials. | docs/design/architecture/06-runtime-view.md:130 | check-advisory-adversary |
| IMPL | P2 | The redial\_absent unit test awaits with no bound of its own, so removing the dial timeout makes it hang under the paused clock instead of failing. | crates/server/src/custodian.rs:1157 | check-advisory-adversary |
| IMPL | P3 | The DServerConnector::connect doc still says an Err is a startup-unreachable peer, though run-loop re-dials now get that Err too. | crates/server/src/custodian.rs:232-234 | check-advisory-adversary |
| IMPL | P3 | The ReconstructionContext::unreachable doc still says the set comes from the probe alone, but it now also includes absent configured servers. | crates/custodian/src/reconstruction.rs:108-120 | build-notes \(for sign-off\) |
| IMPL | P3 | A queued EcScheme::None chunk is always reported as lost, even when its server is only unreachable. This is pre-existing behaviour and the patch does not change it. | crates/custodian/src/reconstruction.rs | build-notes \(for sign-off\) |
| HUMAN | P3 | Prior-art disposition for the affected paths against closed or rejected PRs is unconfirmed; the builder's GitHub search hit a rate limit and the snapshot has no remote history. | brief.md:76 | check-review \(T4 Contribution NEEDS-HUMAN\) |
| HUMAN | P3 | The patch edits six existing test files across crates, which the brief's 'shares no file with another bundle' ordering note may not have counted. | — | build-notes \(for sign-off\) |

Proposed follow-up issues (IMPL P3):

* Update DServerConnector::connect doc: Err also returned by run-loop re-dials
* Update ReconstructionContext::unreachable doc to include absent configured D servers
* Report unreachable \(not lost\) for EcScheme::None chunks whose server is only down

Notes: All gating gates pass. The real-binary red→green was reproduced independently: 4 of 6 legs fail on the base and all pass with the fix, and leg \(d\) guards the non-additive retry bound. C5-mutants is pending for the settled round; the adversary's hand mutants were all caught. The §6 HUMAN row on the multi-peer timeout scope was resolved by the brief's plan-review revision \(the bound covers retry dials only; leg \(d\) tests three saturated peers\), so it is not relisted, and the human can tick it. The brief invites the human to file an issue for concurrent health probes if that matters. Build notes disclose that the first repair pass can start up to one connect timeout later when a peer never answers, as the brief asked them to.
