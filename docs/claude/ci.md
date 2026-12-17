# CI/CD Pipeline

- `static-check.yml` runs on pull requests and pushes to `main`. The `test`
  job builds and tests the workspace. The `lint` job runs
  `cargo fmt --all -- --check` and clippy. Both jobs run for
  `aarch64-apple-darwin` on `macos-latest` and for `x86_64-unknown-linux-gnu`
  on `ubuntu-latest`.
- `codeql.yml` runs CodeQL on the Rust sources and the workflow files.
- `pr-body.yml` runs when a pull request to `main` is opened, edited,
  reopened, or pushed to. It removes the lines that match
  `.claude/hooks/attribution.jq` from the body with the token of the
  workflow, because the GitHub proxy of Claude Code appends the Claude Code
  footer to every body it sends, after the PreToolUse hook has run. It is
  not a check that gates merging.
- `bench.yml` runs when the `benchmark` label is put on a pull request to
  `main`, and again on every push while the label stays. Its `remote` job runs
  on `macos-latest`, so on aarch64. It checks out the head and the base side by
  side, copies the program of `.github/bench/remote` from the head into both
  with the `Cargo.lock` of each side, builds it against the `dartel-remote` of
  each side, and runs the two in turn nine times with `.github/bench/remote.py`,
  which prints the best value of each side and their ratio as a table in the
  log and the job summary. It is not a check that gates merging.
- `release.yml` runs when a tag shaped like `1.2.3` is pushed. It packages
  `Dartel.app` for `aarch64-apple-darwin` and the `dartel` binary for
  `x86_64-unknown-linux-gnu`, then creates a GitHub Release with generated
  notes and both packages attached. A pull request that touches the workflow
  or `crates/app/dartel/macos/` runs the packaging jobs without creating a
  release.
- `dependabot.yml` opens weekly grouped updates for cargo and GitHub Actions.
- `.mergify.yml` protects `main` and queues squash merges. Both wait for the
  four `static-check.yml` jobs and the two CodeQL `Analyze` jobs. A CI job
  that should gate merging needs its check name added there. A pull request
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
