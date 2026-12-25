# CI/CD Pipeline

- `static-check.yml` runs on pull requests and pushes to `main`. The `test`
  job builds and tests the workspace. On Linux it first installs
  `mesa-vulkan-drivers`, the software Vulkan driver that draws the pictures of
  `scene_test.rs`, and on macOS those tests draw with Metal. When the job
  fails, the pictures that those tests refused are in the artifact
  `pictures-<target>` of the run. The `lint` job runs
  `cargo fmt --all -- --check`, the same check of the fuzz workspace with
  `--manifest-path fuzz/Cargo.toml`, and clippy. Both jobs run for
  `aarch64-apple-darwin` on `macos-latest`, for `x86_64-unknown-linux-gnu` on
  `ubuntu-latest`, and for `aarch64-unknown-linux-gnu` on `ubuntu-26.04-arm`.
- `codeql.yml` runs CodeQL on the Rust sources and the workflow files.
- `cflite_pr.yml`, `cflite_batch.yml`, and `cflite_cron.yml` build the fuzz
  targets of `fuzz/` with ClusterFuzzLite and run them. `cflite_pr.yml` runs
  its `PR` job with AddressSanitizer for 600 seconds on a pull request that
  changes a path under `crates/`, `fuzz/`, or `.clusterfuzzlite/`, the root
  `Cargo.toml` or `Cargo.lock`, or one of the three workflows.
  `cflite_batch.yml` fuzzes for an hour every 6 hours, and `cflite_cron.yml`
  prunes the corpus and measures coverage once a day.
  [Fuzzing](../architecture/fuzzing.md) describes the targets and the jobs.
- `pr-body.yml` runs when a pull request to `main` is opened, edited,
  reopened, or pushed to. It removes the lines that match
  `.claude/hooks/attribution.jq` from the body with the token of the
  workflow, because the GitHub proxy of Claude Code appends the Claude Code
  footer to every body it sends, after the PreToolUse hook has run. It is
  not a check that gates merging.
- `bench.yml` runs when the `benchmark` label is put on a pull request to
  `main`, and again on every push while the label stays. Its two jobs run on
  `macos-latest`, so on aarch64. Each checks out the head and the base side by
  side, builds the same program on both sides, and runs the two in turn with
  `.github/bench/compare.py`, which prints the best value of each side and
  their ratio as a table in the log and the job summary. The `remote` job
  copies the program of `.github/bench/remote` from the head into both sides
  with the `Cargo.lock` of each side, builds it against the `dartel-remote` of
  each side, and runs each side nine times. The `terminal` job builds the
  `throughput` benchmark of `dartel-term`, which measures the parser and the
  grid, and the `compose` benchmark of `dartel-render`, which measures
  `Scene::compose`. It runs each side 60 times with short runs, because the
  best of nine longer runs of the same code differed by up to 16 percent. Each
  side builds the benchmark sources of its own checkout, because `compose`
  names the fields of `Overlay` and `Chrome`, so a pull request that changes
  the input of a benchmark compares two different inputs. `bench.yml` is not a
  check that gates merging.
- `release.yml` runs when a tag shaped like `1.2.3` is pushed. It packages
  `Dartel.app` for `aarch64-apple-darwin` and the `dartel` and `dartel-start`
  binaries for `x86_64-unknown-linux-gnu` on `ubuntu-latest` and for
  `aarch64-unknown-linux-gnu` on `ubuntu-26.04-arm`. The `dartel-start` of the
  Linux packages comes from a second build for the musl target of the same
  architecture, because a static executable starts faster. Its `sign` job, in the
  `release` environment, then signs `Dartel.app` with a Developer ID
  certificate and has Apple notarize it, or leaves the ad-hoc signature while
  the environment holds no Apple credentials.
  [Signing and notarization](signing.md) lists the secrets and their setup. The
  `release` job creates a GitHub Release with generated notes and the three
  packages attached. A pull request that touches the workflow or
  `crates/app/dartel/macos/` runs only the packaging jobs, and a run started by
  hand from the Actions tab packages and signs without creating a release.
- `publish.yml` runs when a tag shaped like `1.2.3` is pushed, in the
  `release` environment. It checks that the tag is the version of
  `[workspace.package]` in `Cargo.toml`, takes a token from crates.io through
  Trusted Publishing with `rust-lang/crates-io-auth-action`, and runs
  `cargo publish --workspace --locked`. Cargo leaves out every crate with
  `publish = false` and uploads the other 14 in the order of their
  dependencies: `dartel-mux` and the 13 crates it depends on, `dartel-color`,
  `dartel-gif`, `dartel-image`, `dartel-jpeg`, `dartel-png`, `dartel-pty`,
  `dartel-search`, `dartel-sixel`, `dartel-term`, `dartel-tty`, `dartel-vt`,
  `dartel-webp`, and `dartel-width`. Each of the 14 crates needs a Trusted Publisher in its
  settings on crates.io with the owner `riya-amemiya`, the repository
  `Dartel`, the workflow `publish.yml`, and the environment `release`. A run
  started by hand from the Actions tab passes `--dry-run` unless its
  `dry_run` input is turned off, and then takes no token and uploads nothing.
  It is not a check that gates merging.
- `dependabot.yml` opens weekly grouped updates for cargo and GitHub Actions.
- `.mergify.yml` protects `main` and queues squash merges. Both wait for the
  six `static-check.yml` jobs and the two CodeQL `Analyze` jobs. The queue
  also waits for `PR (address)` of `cflite_pr.yml` when a pull request
  changes a path that starts that workflow. A CI job that should gate merging
  needs its check name added there. A pull request
  that someone other than `riya-amemiya` or Dependabot opened also waits for
  an approving review from `riya-amemiya`. A Dependabot pull request needs no
  review and enters the merge queue once the checks pass, as long as every
  commit is verified, authored by Dependabot or Mergify, and committed by
  `noreply@github.com`. A commit pushed by anyone else puts it back under the
  review rule. `conflict_resolvers` with `auto: true` has Mergify merge `main`
  into a pull request that conflicts with it and push that merge commit to the
  branch of the pull request when its strategies settle every conflicting
  file. It pushes nothing to a draft, a queued pull request, or a Dependabot
  pull request. `batch_size: 20` lets the queue test up to 20 queued pull
  requests in one CI run, so a stack of pull requests up to that length is
  tested in one batch.
