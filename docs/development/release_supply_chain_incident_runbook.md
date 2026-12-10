# Draft Xaga release supply chain incident runbook

## Xaga release triage

- Record the affected Xaga versions and platforms, release asset IDs and hashes,
  uploaded manifests, tags, commits, and GitHub Actions run and attempt IDs.
  Include Release Candidate and final Release runs when comparing build inputs.
- The repository administrator pauses Xaga's release workflows when they are in
  scope. The release operator stops publishing suspect drafts. Check the
  repository's immutable release settings when determining what can be withdrawn.
- For a runner incident, review the Xaga repository, version-bump GitHub App,
  signing, and publication access available to the affected jobs. If a future
  release uses an Apple signing identity, include its keys and notarization
  credentials.
- If users launched a suspect Xaga build, determine whether the process could
  access their library and other local files. Keep any investigation of local
  evidence out of public issues.

## macOS recovery

- Identify the affected Xaga build from the application's `Info.plist` without
  launching it.
- Quit Xaga and back up the library before replacing the app. Compare the
  replacement download with a hash from the authenticated advisory channel using
  `shasum -a 256 <download>`. Verify the replacement version and library behavior
  after installation.

## Open ownership decision

Repository administrators can administer Xaga workflows and publication access.
The release operator publishes drafts. The primary and backup owners for
pausing releases and publication, the emergency release reviewer, and the
independent advisory channel still need to be assigned and tested.
