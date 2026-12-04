# Development, Build, and Release Cycle

## Version lifecycle

The committed application version describes its lifecycle state:

| State             | Version                   | Meaning                                                                                    |
| ----------------- | ------------------------- | ------------------------------------------------------------------------------------------ |
| Development       | `0.8.5-dev`               | Work toward the next release is in progress.                                               |
| Local alpha       | `0.8.5-dev+alpha`         | An invocation-only version identifies an ordinary local build, including work in progress. |
| Local beta        | `0.8.5-rc.1+beta.9c62ffc` | An invocation-only version identifies local validation of an untagged RC or final version. |
| Release candidate | `0.8.5-rc.1`              | A distributable candidate for the final `0.8.5` release.                                   |
| Final             | `0.8.5`                   | The published release version.                                                             |

The normal ordering is:

```text
0.8.4
0.8.5-dev
0.8.5-rc.1
0.8.5-rc.1+beta.<commit>
0.8.5-rc.2
0.8.5
0.8.6-dev
```

`-dev` and `-rc.N` are SemVer prerelease identifiers. `+alpha` and `+beta.<commit>` are build metadata. The alpha suffix identifies an ordinary local build; the beta suffix identifies local validation of an RC without creating another release stage. Alpha and beta versions are local-only and must not be Git tags or GitHub Releases.

`src-tauri/tauri.conf.json` is the application-version source of truth. `scripts/bump-version.mjs` keeps it synchronized with `package.json` and the `[package]` versions in:

- `src-tauri/Cargo.toml`
- `crates/xaga-core/Cargo.toml`
- `crates/xaga-cli/Cargo.toml`

The version commands update the three Xaga workspace package entries in `Cargo.lock` directly alongside the source version files. They do not invoke Cargo, resolve dependencies, access the network, or compile the Rust workspace.

While the major version is 0, minor versions signal significant compatibility
changes. Every library storage-model change requires a minor-version increment.
The 0.10 reading-state format requires the [explicit library upgrade](../library_upgrade.md)
before using a 0.9 library; patch versions do not carry this format transition.
The 0.13 article-color format likewise requires an explicit upgrade and minor
version increment; it removes the old bookmark boolean and tag representation.
The 0.14 tag registry and indexed UUID assignments require the matching CLI
upgrade; rename, merge, and deletion storage is included in that format.
The 0.15 nested pin-group format requires an explicit upgrade; flat pin files
retain their encoding and order.

Library versions use the application's `major.minor` convention. Each library
stores its own completed version in `library.yaml`; it is read at runtime and is
advanced only by an explicit successful upgrade. Patch and prerelease changes do
not alter the library version. Changing the app version does not relabel existing
libraries. See [library version metadata](../architecture/library_version.md).

## Starting development

After publishing a final release, select the kind of next release and enter development immediately:

```sh
npm run version:patch
npm run version:minor
npm run version:major
```

Only one command is used. For example, `patch` changes `0.8.4` to `0.8.5-dev`; `minor` changes it to `0.9.0-dev`; and `major` changes it to `1.0.0-dev`.

When entering `x.y.0-dev`, follow the
[maintenance review trigger](../maintenance/index.md#review-trigger) and remind
the user to select recurring maintenance work for the new development cycle.

Commit the synchronized version files and refreshed `Cargo.lock` as the start of the new development cycle. A major, minor, or patch command may retarget an existing `-dev` version. It is rejected for an `-rc.N` version because a release candidate must be finalized before the next cycle begins.

### Start development with GitHub Actions

The manually executable **Bump major version**, **Bump minor version**, and
**Bump patch version** workflows prepare a development-version PR into `main`.
In GitHub **Actions**, select the appropriate workflow, choose **Run workflow**,
select `main`, and run it. Choose the increment explicitly: library storage-model
changes require a minor increment while the major version is 0; major increments
remain a product decision.

These wrappers call `.github/workflows/version-bump.yml` with a `bump` input of
`major`, `minor`, or `patch`. Other workflows can call that reusable workflow
with the same input and `contents: write` and `pull-requests: write` permissions.
The selected source must be the current remote `main` commit with synchronized
versions. A stale run fails rather than silently using newer source. Runs share
a concurrency group and do not cancel an in-progress bump.

The workflow runs the existing `npm run version:<increment>` command, commits
the synchronized version files and `Cargo.lock` on `version/<new-version>`, and
opens a PR into `main`. It supports final and development versions, including
retargeting a development version, and rejects RC versions according to the same
CLI lifecycle rules. It does not push to `main`, merge PRs, create tags, or build
packages. First RC publication also uses the patch-bump script after pushing
the release branch.

The workflows and scripts must be on the default branch before manual execution
is available. Configure the [version-bump GitHub App](#version-bump-github-app)
before running a manual bump or preparing a release. Branch rules
must permit the App to create and update `version/*`.

The App opens the PR and GitHub starts **Pull request verification**
automatically. Review the PR and confirm that GitHub marks the commit
**Verified**. An exact generated bump receives a **Skipped** result for
**Verification**. When entering `x.y.0-dev`, the run summary reminds you to review
and select recurring maintenance work.

If publication stops after branch creation or after commit creation, rerun the
workflow. If the branch still points to its source commit, a fresh run on
`main` can resume it when that commit is an ancestor of current `main` and both
have the same application version. A retry reuses an exact existing bump
commit, including an unsigned commit from the previous workflow, and reuses an
open PR. Existing PRs retain their original author and check history. The
workflow refuses to overwrite other branch work.

#### Version-bump GitHub App

1. Register a GitHub App owned by the repository owner. Disable webhooks and
   grant **Contents** and **Pull requests** read and write repository permissions.
2. Install the App on the repository. Keep the existing branch protections in
   effect. Permit the App to create and update `version/*` and to create,
   update, and delete `release-preparation/*`.
3. In the repository's Actions settings, create the variable
   `VERSION_BUMP_APP_CLIENT_ID` with the App's client ID and the variable
   `VERSION_BUMP_APP_BOT` with its bot login, such as
   `xaga-version-bump[bot]`. Generate a private key for the App and store the
   PEM contents in the Actions secret `VERSION_BUMP_APP_PRIVATE_KEY`.

The manual bump and release workflows request short-lived installation tokens for
the current repository. GitHub signs new bump and release preparation commits through
[`createCommitOnBranch`](https://docs.github.com/en/graphql/reference/commits#createcommitonbranch).
Release preparation requests Contents write for signing. The first-RC
publication job uses its regular workflow token for release refs and
drafts and passes the installation token to the development bump script.

Local tests use temporary Git repositories and simulated GitHub responses. They
verify version synchronization, branch isolation, rejection paths, and PR
recovery, but do not establish live dispatch, permissions, or required-check
triggering. Verify those when installing the workflows.

## Development and local builds

### Start a story

Before creating the implementation branch, follow the
[story claiming workflow](https://github.com/reedable/xaga-stories#claim-a-story)
in `xaga-stories`.

Before starting work on a story, switch to `main` and pull its latest changes.
Once the pull succeeds, create and switch to a new branch from the updated
`main`. Use the story Markdown filename exactly as written, dropping only the
`.md` extension and retaining the category and separators.

For `enhancement__pdfs--whole-document-color-bookmarks.md`, run:

```sh
git switch main &&
  git pull --ff-only &&
  git switch -c enhancement__pdfs--whole-document-color-bookmarks
```

### Deliver a story

After verifying the story changes, deliver them in this order:

1. Commit the changes on the story branch. Every commit for the story must
   be signed. Use `git commit -S` and verify the signatures before pushing.
2. Push the story branch to the remote.
3. Open a pull request from the story branch into `main` and confirm it is open.
   If the repository allows auto-merge and the story branch requires neither
   a major nor a minor version bump, enable auto-merge immediately after
   opening the pull request. In Xaga, use `gh pr merge <number> --auto --merge`.

If the GPG signing key is locked or the session cannot access `gh`,
`github.com`, or both, the AI assistant must ask the human operator for help.
State which step is blocked and what access or action is needed. Resume from
that step once the operator resolves the blocker. Keep the story open while
delivery is blocked. Never disable signing, create an unsigned commit, or
bypass the push, pull request, or applicable auto-merge requirement.

### Run the application locally

Use the normal development command while changing the application:

```sh
npm run dev
```

The short `dev` and `build` commands operate on the Xaga desktop application. Vite-only commands live under the `ui:` namespace:

```sh
npm run ui:dev
npm run ui:build
npm run ui:preview
```

Run all tests with `npm test`: script and UI tests, Rust unit and ACL integration
tests, Rust documentation tests, Playwright browser tests, and the native WebKit suite. The command stops
on the first failure. The full suite requires macOS with a logged-in desktop
session; the fingerprint probe opens a local page in Safari. Native download
tests run every supported scenario, and the SVG wrapper builds its fixture.

Install Chromium once with `npx playwright install chromium` before running browser
tests. Use `npm run test:ci` for all suites that do not require a desktop session.
Use `npm run test:headless` for script, UI, and Rust tests without Playwright, or
`npm run test:gui` for native WebKit tests only. Individual suites remain
available as `npm run test:scripts`, `npm run test:ui`, `npm run test:rust`, and
`npm run test:browser`.
Pass Vitest file filters through `npm run test:ui -- <files>`.

The ordinary production build is:

```sh
npm run build
```

It runs the advisory Rust dependency audit and then `npm run build:alpha`. The audit report does not stop the build; compilation or bundling failures do.

Alpha builds add exactly `+alpha` to the configured application version for this invocation, such as `0.14.3-dev+alpha`, `0.14.3-rc.1+alpha`, or `0.14.3+alpha`. They allow a dirty working tree and tagged versions, require no Git commit ID, and do not edit version files or lockfiles. Running `build:alpha` directly skips the advisory audit.

Both alpha and beta builds use the Alpha application icon, as does `npm run dev`. Automated releases retain the standard icon. Additional Tauri build flags remain available, for example:

```sh
npm run build:alpha -- --no-bundle
```

Rust compilation requires the Protocol Buffers compiler because Lance generates
code during its build, and CMake to build the bundled libavif and AOM image
validator. On macOS, install them with `brew install protobuf cmake` and
verify them with `protoc --version` and `cmake --version`. The shared release
pipeline installs these prerequisites before verification and building.

## Prepare releases with GitHub Actions

All development targets `main` through pull requests. Release workflows push
`release/x.y.z`, release tags, and the first RC's `version/*` bump branch.
Branch protection governs both PRs.

### Release Candidate

Choose the branch for **Release Candidate** (`.github/workflows/prepare-rc.yml`)
using the version on `main` and the target release branch.

| Version on `main` | Target release branch                      | Valid action                                                  |
| ----------------- | ------------------------------------------ | ------------------------------------------------------------- |
| `x.y.z-dev`       | `release/x.y.z` is missing                 | Run on `main` to prepare `x.y.z-rc.1`.                        |
| `x.y.z-dev`       | `release/x.y.z` exists                     | Run on the release branch if it carries an RC version.        |
| `x.y.z-rc.N`      | `release/x.y.z` is missing                 | Run on `main` to recreate the branch with the next candidate. |
| `x.y.z-rc.N`      | `release/x.y.z` exists                     | [Abandon the inconsistent RC](#abandon-an-inconsistent-rc).   |
| Final `x.y.z`     | The next patch's release branch is missing | Run on `main` to prepare the next patch's `rc.1`.             |
| Final `x.y.z`     | The next patch's release branch exists     | Run on that branch if it carries an RC version.               |

A run on a release branch advances that branch's RC version by one. To target
a minor or major release, merge the corresponding development version before dispatch.

The workflow prepares a GitHub-signed RC commit before verification and building.
After a successful build, publication atomically pushes the release branch and
RC tag and uploads the draft prerelease.
Immediately after pushing the first candidate, publication uses the
current `main` to open a separate patch-bump PR. It reuses an existing bump PR
and skips the bump if `main` has a different major, minor, or patch version
from the candidate. This includes a candidate started from the preceding final
version when `main` still has that version.
Later RCs leave the bump PR alone. If opening the bump PR fails, publication
still attempts the draft. Rerun the publication job to retry the bump using the
retained package.

If verification or building fails, use **Re-run failed jobs**. A successful
preparation job retains the exact RC commit for the retry. The failed build
leaves the remote branch and tag untouched. If another run publishes in the meantime, the branch and tag
checks protect the published candidate.

#### Abandon an inconsistent RC

If `main` carries `x.y.z-rc.N` and `release/x.y.z` already exists, abandon
that release cycle and leave its tags intact.

1. Open a corrective PR to replace the RC version on `main` with an unused
   `-dev` version. Synchronize all application version files and `Cargo.lock`.
   The version-bump workflows reject RC versions, so prepare this PR manually.
2. Merge the corrective PR into `main`.
3. Run **Release Candidate** on `main` to prepare `rc.1` for the new version.
   See the [branch and version table](#release-candidate) for other valid runs.

### Release

Run **Release** (`.github/workflows/prepare-release.yml`) only on
`release/x.y.z` at an RC version. GitHub's branch picker still offers `main`.
The **Validate release branch** job accepts only branch refs named
`release/x.y.z` with three numeric version components. Dispatching on `main`,
a tag, or any other branch fails before the release pipeline starts with
“Run Release on a release/x.y.z branch.”

The pipeline checks that the branch matches the RC version, then removes the
RC suffix and prepares a GitHub-signed `x.y.z` commit before verification and
building. After success, it atomically pushes
that commit and the final tag, uploads a final draft release, and opens or reuses
the release-to-main PR. A failure before the atomic push leaves the remote branch
on the RC. A fresh run starts from that same remote RC.
No separate RC build-record or workflow-success gate is required: Release checks
and builds its own final commit.

Merging the PR and publishing the draft remain manual. The release and patch-bump
PRs may merge in either order under normal review and baseline checks.
With a merge commit, the tagged release commits become part of `main`'s history.
Ongoing development may advance `main` while a release builds. Resolve any
merge conflicts through the normal PR process.

### Workflow setup

Both the default branch and selected branch must contain the workflow and its
supporting scripts. The workflows use `GITHUB_TOKEN` with `contents: write` and
`pull-requests: write` and `statuses: write`; enable **Allow GitHub Actions to create and approve pull
requests** in repository Actions settings. The workflows create PRs but do not
approve them. Branch and tag rules must permit the bot to create/update
`release/*` and create release tags. Protect `main` by requiring PRs. No bot
bypass of `main`, auto-merge setting, or administrative-read credential is needed.

### Signed preparation commits

The preparation job creates a unique `release-preparation/*` branch from the
selected source and asks GitHub to commit the synchronized version files as the
configured App bot. It checks GitHub's signature verification and author login,
then fetches the returned commit and compares its sole parent and tree with the
selected source and staged version files. Missing credentials, API errors, or a
mismatch fail preparation. The source artifact carries that exact commit to all
verification and packaging jobs.

The temporary branch can expose its source and prepared commit to anyone with
repository read access before release publication. The preparation script
deletes its temporary branch after success or a handled failure. If the runner
is interrupted or the API cannot complete deletion, use the temporary ref
printed in the preparation log to locate it. After confirming that the owning
run has ended, delete only that ref and retry preparation. Each attempt uses
a fresh ref. GitHub commit signing is independent of the macOS app signature
verified during packaging.

### Release status

The workflows report a commit status named **Release build** on the prepared
RC or final commit. Reporting starts when the release branch or tag points to
the prepared commit after atomic publication.
Success is reported after build, artifact retention, draft upload, and any
applicable PR work succeed. Failure/cancellation cleanup reports failure when the
prepared commit is available remotely. If the runner cannot execute cleanup,
the status can remain missing or pending. Publication retries report pending
and then success on the same prepared commit.

### Required pull request verification

**Pull request verification** (`.github/workflows/development-pr.yml`) runs for
PRs into `main`. For same-repository version PRs opened by the configured GitHub App, an
Ubuntu job runs the existing bump command from the PR base and compares the
resulting Git tree with the proposed merge. If the trees match, the required
**Verification** job is skipped. A mismatch or an unsuccessful comparison
leaves full verification in effect.

For other PRs, including release-branch PRs, GitHub verifies the proposed merge
in three sequential macOS Apple Silicon jobs:

- **Source checks** runs lint, repository formatting, TypeScript, reader CSP,
  and Rust formatting.
- **Rust and headless checks** runs all-target workspace compilation and the
  headless suite with Rust compiler and documentation warnings treated as errors.
- **Browser tests** runs the Playwright suite and uploads its diagnostics.

The required **Verification** result succeeds only when all three jobs pass.
Use **Re-run failed jobs** to retry a failed job and continue with its
dependents. Earlier successful jobs are reused. Browser tests still run as a
single suite. Native WebKit and bundled macOS smoke checks remain separate
desktop verification.

PR verification, Release Candidate, and Release call the
same reusable verification workflow. The browser and headless test steps each
have a 30-minute limit. Releases prepare source in a separate job, then each
verification job and the packaging job restore the same prepared commit. The
preparation artifact retains that commit and its release identity for 14 days.
The packaging job depends on successful verification, and publication depends
on successful packaging. The job uses the committed release icons and gives the
frontend build 10 minutes, Apple Silicon compilation 60 minutes, and packaging
30 minutes. Packaging runs the license-generation hook and enables Tauri's
Finder automation to apply the configured DMG background and icon positions.
After packaging succeeds, the job verifies the app signature and retains the
app archive, disk image, checksums, and Git identity for 14 days.

The PR workflow uses `pull_request` with `contents: read` and
does not persist checkout credentials. It also runs for fork PRs, subject to
GitHub's approval settings. New PR updates cancel obsolete verification runs.

To require verification before merging into `main`:

1. Install the PR workflow and shared action, then run a PR successfully to
   register **Verification**.
2. In repository **Settings → Branches**, edit the protection rule for `main`.
3. Under **Require status checks to pass before merging**, add **Verification**
   and remove **Release build**. Save the changes. Apply the equivalent change
   if required checks are managed through a ruleset.

The former release-build exemption is removed. **Release build** still reports
release verification, packaging, and publication outcomes on prepared release
commits, but must no longer be required for all PRs: feature PRs do not package
releases. Workflow changes do not update repository protection settings.

PRs created by release automation using `GITHUB_TOKEN` do not trigger the PR
workflow. Close and reopen the release PR manually to start verification; a
human-pushed update also triggers it. For ordinary PRs already open when the
workflow is installed, reopen them or push an update. A missing **Verification**
check blocks merging when configured as required.

## Prepare releases locally

Use local preparation to validate an RC or final version before publication.
Use **Release Candidate** or **Release** to create release artifacts and drafts.

### Release candidates

Run `npm run version:rc` from a clean working tree, review and commit the
synchronized version files and `Cargo.lock`, then run `npm run build:beta` for
local validation. The version command advances development to
RC 1 or increments an existing RC; it never commits, tags, pushes, or builds.

### Finalizing a release

Run `npm run version:release` from a clean working tree to remove `-dev` or
`-rc.N`. It rejects an already-final version. Review and commit the synchronized
version files and `Cargo.lock` before building locally.

### Local beta builds

`npm run build:beta` validates an untagged, committed RC or final version locally.
It uses the Alpha icon and invocation-only `+beta.<commit>` metadata. It requires
an entirely clean tree, rejects development versions, and refuses an existing
matching local release tag. It does not fetch remote tags, edit version files,
commit, tag, push, or publish. Published tags remain immutable.

## Release failures and recovery

Failed verification, build, or signature checking does not change the existing
tag. Use **Re-run failed jobs** to retry from the failed verification or
packaging job. If preparation succeeded, subsequent jobs reuse its retained
source. Do not move a release tag to reuse its number after changing source.

For failed draft uploads or PR creation, choose **Re-run failed jobs** on the original run, or
rerun only **Push and create draft**. It reuses the successful build job's
retained package without another build or version bump and refuses to alter a
published release. It also reuses an existing open bump PR for the first RC or
an existing open release PR for the final release. After a successful final
push, use that retained package to recover publication on the now-final branch.
Do not use **Re-run all jobs** for draft recovery. Packages and browser diagnostics
expire after 14 days; save the package first if recovery must be delayed.

`node scripts/publish-release.mjs` can recover a saved package from the original
source checkout with `RELEASE_PACKAGE` set to its absolute directory and
`GITHUB_REPOSITORY` set to `owner/repository`, using authenticated Git and GitHub
CLI access. Without the package, exact-artifact recovery is unavailable.

Local tests use isolated repositories and simulated GitHub responses. They do
not establish live GitHub dispatch, repository permissions, PR
creation, draft uploads, or failed-job recovery. Verify these against the
repository settings when installing the workflows.

## Dependency distribution material

Every release package must pass the [dependency distribution checks](dependency_licenses.md)
before draft creation or asset upload. The retained `compliance.json` binds the
inventory and notice manifest to the exact app archive and DMG hashes. The
verified draft still requires manual publication.

## Distribution boundary

The automated build applies a local ad-hoc signature and verifies the completed application bundle. That signature supplies bundle integrity but no developer identity: GitHub holds no signing key, and Gatekeeper still requires the user to approve the application manually. Public distribution without that override requires a paid Apple Developer ID certificate and Apple notarization; those credentials are not currently part of the workflow.
