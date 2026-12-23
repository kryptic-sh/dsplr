# Publish secrets in the `release` environment

2026-12-09

`publish-crates` and `aur-bin` read `CARGO_REGISTRY_TOKEN` and `AUR_SSH_KEY` in
`environment: release`, which has a `v*` tag policy, no reviewers and no
secrets. The repository has none of its own either, so the jobs fall back to the
organisation's secrets. Whether the secrets move into the environment or stay on
the organisation is with the owner.

- (a) Move them: the owner, who holds the values, runs
  `gh secret set <NAME> --env release -R kryptic-sh/dsplr` for each, removes
  this repository's access to the organisation's two secrets (while they stay
  visible, a job outside the environment can read them too) and deletes any
  repository-level copy.
- (b) Keep the organisation's: nothing to do here.

No recommendation of its own: the owner is being asked this for all repositories
at once.
