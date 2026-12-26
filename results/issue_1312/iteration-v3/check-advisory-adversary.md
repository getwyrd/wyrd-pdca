# Adversarial review: issue 1312

I could not refute the red→green evidence or the fix at the sites the brief and the sign-off name.
I did find one second read of the bucket where the two kinds of store still answer differently, and a
new sentence in the architecture document that is wrong about it.

## Findings

- NEEDS-HUMAN [impl] — `docs/design/architecture/06-runtime-view.md:104`: the new sentence is false for
  two of the four verbs it names. It says a write that had read the bucket's record and creation
  identity *before* the store refused them answers as for any other change, with
  CreateMultipartUpload and CompleteMultipartUpload giving `404 NoSuchBucket`. That holds only after a
  commit made under the pin has lost. I ran two counterexamples on the refusing store:
  - **Complete.** It reads the bucket at `crates/core/src/multipart/complete.rs:991` and discards that
    pin. It then takes its fence and reads the bucket again at `:1041`, through `BucketPin::read`
    (`:1155`). With the bucket record or its creation identity damaged once the fence has landed, the
    answer is `Err(Stopped { fence: Released, cause: Store(ValueCeilingExceeded) })`, which is a 500
    and not a 404.
  - **Create.** An identity collision re-mints before `pinned` is set, so the next read is again
    `BucketPin::read` (`crates/core/src/multipart/create.rs:679`). With the bucket damaged between
    those two reads, the answer is `Err(CreateError::Store(..))`.

  Fix the sentence to say "a write whose commit under them lost". The comments at `create.rs:359` and
  `:665` ("the bucket as this create first read it") are wrong for the collision case too.

- NEEDS-HUMAN [human] — `crates/core/src/multipart/complete.rs:1041`: this second read of the bucket
  still has two outcomes. The sign-off lists three callers, all reading after a commit that *lost*;
  this one reads after the fence commit *won*, so it is not on the list. With 100,001 undecodable bytes
  landing under `bucket:photos` or `bucket-creation:photos` between the two validations, plain redb
  answers `Ok(Published(..))` and the refusing store answers the store error above, with the fence
  released. The Create collision case differs the same way (`Created` against `CreateError::Store`).
  They cannot be made equal without changing what an undecodable value does today, because a refused
  value leaves no bytes to require. The choice is to accept both as covered by the "first read stops"
  rule, or to have `:1041` compare with the pin read at `:991` and answer `NoSuchBucket` on both stores.
  Accepting looks consistent with the sign-off, but it should be a decision and not an oversight.

- Note, no action needed: the patch also changes object DELETE, which the sign-off's list of three does
  not include (`crates/server/src/lib.rs:1142`, `:1163`). A container refused after the pin was read
  now answers `NoSuchContainer` instead of the store's error, as an undecodable one already did. It has
  a test, and that test fails with the old code restored.

- Note on the C4-verify row: "21 test(s) ran red" overstates it. `gate-logs/C4-verify.log` shows 9
  failed and 12 passed on the base. The 9 are the refusing-store leg of every paired case, each failing
  on the store's own `ValueCeilingExceeded`. The plain-redb legs and the three guards are green on the
  base, as the brief intends. The red is genuine.

## Attempted and could not refute

All of this ran in a scratch copy of the target.

- **Server red legs, which the verify gate cannot show.** Each reverted change fails the case written
  for it: the old scan in `is_empty`; the sort alone (`crates/server/src/container_delete.rs:230`); the
  prefix check in `rows_under` (`crates/core/src/metadata/stored_value.rs:175`), which fails only the
  outside-`mpu:` case; the old `container_lost`; the old reads in `delete_pinned`.
- **Staging, one read at a time.** Putting a plain `get` back at each of the five reads in
  `crates/core/src/multipart/stage.rs` (`:1718`, `:1738`, `:2380`, `:2387`, `:2410`) fails at least one
  case every time, so none is covered only by its neighbours.
- **`read_again` (`crates/core/src/metadata.rs:284`).** Ignoring the creation identity, ignoring a held
  fence, or treating a refused record as removed is caught in each case. The gateway's unit tests miss
  the held-fence change, but `crates/server/tests/s3_bucket_delete.rs` and the core cases catch it.
- **Reads the brief puts out of scope** (`crates/core/src/multipart/commit.rs`, `lost_commit`'s slot and
  last session reads; the first entry read and the session read in `stage.rs`). By reading the code,
  refused and damaged values both stop there with the same doubt, as the brief claims.
- **Not checked:** the C5-mutants sweep is deferred to the settled round. I made only the hand
  mutations above and did not run `cargo mutants`.

<!-- pdca:leaf-complete -->
