# Reviewing contributions and testing builds

## Before granting access

The owner reviews the latest diff and the **Ready for review** check on every contributor PR. Leave auto-merge off. The check reports CI results only. Review edits to the workflow, scripts, manifests, lockfile and CODEOWNERS as carefully as player changes.

This private personal repository initially has one writer. [Personal repository collaborators](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/repository-access-and-collaboration/permission-levels-for-a-personal-account-repository) get write access. Keep the owner as the only writer until [branch protection](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-protected-branches/about-protected-branches) is available and verified. GitHub requires a supporting plan for private repositories. A template or [CODEOWNERS](../.github/CODEOWNERS) file alone cannot enforce approval.

After the first successful workflow run and the owner file lands on main, configure a rule for `main` under **Settings → Rules**.

1. Require a pull request, one approving review and code owner review. The wildcard assigns all paths, including the workflow itself, to @petolofsson.
2. Dismiss stale approvals when new commits arrive. Require resolved conversations and the **Ready for review** status from GitHub Actions on the latest base.
3. Block force pushes and deletion. Keep contributors off the bypass list. Test a harmless contributor PR and check that merge stays blocked until the owner approves. Push another commit and confirm that approval resets.
4. [Authors cannot approve their own PRs](https://docs.github.com/en/pull-requests/how-tos/review-pull-requests/reviewing-proposed-changes-in-a-pull-request). For owner-authored changes, decide whether to allow an administrator bypass restricted to pull requests before activating the rule. Use that exception only after CI passes and the owner inspects the final diff.

## Checks and delivery

The [workflow](../.github/workflows/ci.yml) runs on PRs into main and pushes to main. It uses hosted runners, read-only repository access, pinned action commits and checksum-verified tools. Keep accounts and secrets out of CI. Linux exercises minimal, default and full features, including the synthetic Spotify callback. macOS runs default tests and full-feature Clippy. A required Linux job builds on Ubuntu 22.04. It runs both player configurations through doctor, setup, settings and demo search, then checks the Spotify executable starts in Debian 13, Arch, CachyOS and Ubuntu 22.04, 24.04 and 26.04 containers. Host-only ignored cases, native packaging, playback, signing and live authorization remain separate [release checks](phase-6.md#repeat-the-checks).

After successful main checks, Actions builds two private Linux x86_64 previews on Ubuntu 22.04. Each download contains an archive and SHA-256 checksum. The archive includes a commit ID, compiler details and instructions. Artifacts expire after seven days. There is no automatic release, deployment or invitation.

## Invite a Spotify tester

1. Confirm the tester uses Linux x86_64. For the simulation, skip Spotify access entirely. For live checks, follow [app setup](spotify.md#live-check-for-the-tester) and add the tester under **User Management** in the [Spotify dashboard](https://developer.spotify.com/dashboard). The [Personal tier](https://developer.spotify.com/personal/documentation/web-api/concepts/access-tiers) allows a Premium owner and up to five additional users.
2. In Actions, open a successful main run. Download the `spotify-check-linux-x86_64` artifact for that commit. Verify the archive and read the [tester instructions](spotify-tester.md). Share the approved test bundle privately with the tester and confirm the digest through a trusted channel. They need no GitHub access. For live checks provide the app name and Client ID only. Keep the client secret private.
3. Ask for the commit and pass or fail outcomes. Remove test access when finished and ask the tester to revoke the app in Spotify. File sanitized bugs on their behalf.
