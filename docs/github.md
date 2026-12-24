# Reviewing contributions and testing builds

## Before granting access

The owner reviews the latest diff and the **Ready for review** check on every contributor PR. Leave auto-merge off. The check reports CI results only. Review edits to the workflow, scripts, manifests, lockfile and CODEOWNERS as carefully as player changes.

This personal repository initially has one writer. [Personal repository collaborators](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/repository-access-and-collaboration/permission-levels-for-a-personal-account-repository) get write access. Keep the owner as the only writer until [branch protection](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-protected-branches/about-protected-branches) is available and verified. A template or [CODEOWNERS](../.github/CODEOWNERS) file alone cannot enforce approval.

After the first successful workflow run and the owner file lands on main, configure a rule for `main` under **Settings → Rules**.

1. Require a pull request, one approving review and code owner review. The wildcard assigns all paths, including the workflow itself, to @petolofsson.
2. Dismiss stale approvals when new commits arrive. Require resolved conversations and the **Ready for review** status from GitHub Actions on the latest base.
3. Block force pushes and deletion. Keep contributors off the bypass list. Test a harmless contributor PR and check that merge stays blocked until the owner approves. Push another commit and confirm that approval resets.
4. [Authors cannot approve their own PRs](https://docs.github.com/en/pull-requests/how-tos/review-pull-requests/reviewing-proposed-changes-in-a-pull-request). For owner-authored changes, decide whether to allow an administrator bypass restricted to pull requests before activating the rule. Use that exception only after CI passes and the owner inspects the final diff.

## Checks and delivery

The [workflow](../.github/workflows/ci.yml) runs on PRs into main and pushes to main. It uses hosted runners, read-only repository access, pinned action commits and checksum-verified tools. Keep accounts and secrets out of CI. Linux exercises minimal, default and full features, including the synthetic Spotify callback. macOS runs default tests and full-feature Clippy. A required Linux job builds on Ubuntu 22.04. It runs both player configurations through doctor, setup, settings and demo search, then checks the Spotify executable starts in Debian 13, Arch, CachyOS and Ubuntu 22.04, 24.04 and 26.04 containers. Host-only ignored cases, native packaging, playback, signing and live authorization remain separate [release checks](phase-6.md#repeat-the-checks).

The public repository skips the private preview job. In a private repository, after successful main checks, Actions builds two Linux x86_64 previews on Ubuntu 22.04. Each download contains an archive and SHA-256 checksum. The archive includes a commit ID, compiler details and instructions. Artifacts expire after seven days. There is no automatic release, deployment or invitation.

## Public Linux preview

The owner approved manual publication of [v0.1.0-preview.1](https://github.com/petolofsson/vibes/releases/tag/v0.1.0-preview.1). The player comes from `af1fc73`. The [formula](../Formula/vibes.rb) landed on `main` in `09a950e` after the assets were available. The [public tap](../README.md#homebrew-on-linux) uses this repository directly. The archive excludes Spotify, Google credentials and user data.

For a future approved preview, use a new tag. Record the source commit and compiler in the archive, verify both font editions and publish the archive with `SHA256SUMS`. Compare both public downloads with the originals before updating the formula’s URL, version and digest. Repeat the [installation checks](phase-6.md#linux-preview-1) against a clean prefix and check the workflow on the formula commit.

## Invite a Spotify tester

The owner can share an approved Linux x86_64 build privately without granting repository access. Send its SHA-256 through a separate trusted channel. Choose the package that matches the test.

| Goal | Package and guide |
| --- | --- |
| Use the shared terminal player and hear Spotify audio | The [separate source build](../INSTALL_SPOTIFY_STREAM.md) uses Spotify Connect by default. The December 16 `vibes-spotify-tui-linux-x86_64.zip` requires browser audio. Follow the instructions for that build. |
| Simulate playback or verify read access | Manual [read-only ZIP](../INSTALL_SPOTIFY.md) or the [GitHub checker artifact](spotify-tester.md). The checker cannot start audio. |

The tester uses their own Premium account and app for live checks and enters only the public Client ID locally. Ask for the build ID and outcomes, then ask them to revoke the app after testing. Keep credentials, sign-in links, account details and logs private.
