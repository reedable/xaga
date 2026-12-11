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
