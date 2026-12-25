# Contributing

Xaga is closed development. This repository is not accepting external
contributions — issues, pull requests, and patches from outside contributors
will not be reviewed or merged.

Xaga is proprietary software; see [LICENSE](LICENSE).

## Branching

- `main` is the integration branch. Create branches from `origin/main` and
  merge them into `main` through pull requests.
- Name branches `<category>/<slug>`, for example `feature/branching-strategy-doc`.
  Categories such as `feature`, `bugfix`, and `spike` are defined in the
  [branch naming guide](https://github.com/reedable/reedable/blob/main/docs/development/story-workflow.md#story-branch-and-worktree-names).
  A story branch uses the story's category and slug.
- Release branches and version bumps follow
  [Prepare releases](docs/development/release_cycle.md#prepare-releases-with-github-actions).

## Worktrees

Linked checkouts follow the
[Git worktree conventions](https://github.com/reedable/reedable/blob/main/docs/git/git-worktrees.md).

## Delivering changes

How a change reaches a pull request depends on how the user assigned it. If it
is unclear which applies, ask before starting.

### Rapid iteration

Use this when the user asks directly for a change they want to see before
settling on it, such as a border color or UI copy.

1. Commit the change on its own branch and add it to the local `develop` branch
   with the
   [preview-branches](https://github.com/reedable/reedable/blob/main/skills/preview-branches/SKILL.md)
   skill. Do this _before_ running test suites or the
   [completion gate](docs/development/verification.md#completion-gate). Run at
   most a quick check, such as `npm run typecheck`.
2. Tell the user what to look at. Commit each adjustment on the branch and
   update `develop`, without running the full checks between iterations.
3. After the user settles on a solution, run the completion gate and open the
   pull request from the branch.

### Agentic development

Use this when the user hands over a story to take to completion. Work on the
story's branch, run the completion gate, and open the pull request from that
branch. Do not use `develop`. If the user then asks for adjustments they want to
see, follow [Rapid iteration](#rapid-iteration) on the same branch.

### Runner shortages

Pull request jobs are sometimes cancelled or never start because no runner is
available. Confirm this from the job annotations. A failed check, or a run
cancelled by a newer push, is not a shortage.

- **Agentic development:** keep resubmitting the affected jobs until they run.
- **Rapid iteration:** tell the user and offer to deliver the branches they have
  settled on in one pull request from `develop`. If they agree, confirm that
  `develop` contains only those branches, and run the completion gate there
  before opening it. Agree with the user on which open pull requests to close.
