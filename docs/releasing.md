# Releasing

`scripts/release-macos.sh` builds the universal `Sharpener.app` with `sharpener-mcp` inside, signs
it with a Developer ID certificate, notarizes it and packages `Sharpener.dmg`, plus the zip and
signed `appcast.xml` that installed copies update from. The one-time credential setup is at the
top of the script. Releases go to the repository named in `SUFeedURL`. About shows the version
and, in brackets, the build (`CFBundleVersion` in `packaging/macos/Info.plist`), for example
0.1.2 (0.1.3). Installed copies update only to a higher build, so raise the build for every
release; the version in `Cargo.toml` changes only when you want the visible version to.
Publishing the release starts the `Windows and Linux builds` workflow
(`.github/workflows/desktop.yml`), which builds the Windows and Linux packages and attaches them
to the same release.

To test a release candidate before tagging production, open Actions, choose
`Windows and Linux builds`, click Run workflow, and leave `tag` empty. The workflow builds each
platform package, runs `scripts/smoke-test.sh` against the packaged binaries (CLI checks, demo and
Dashboard screenshots, PNG/SVG/PDF export, and an offline `sharpener-mcp` `tools/list` check), and
uploads the packages and screenshots as workflow artifacts without attaching them to a release.

Without a Developer ID certificate, `SIGN_IDENTITY=- scripts/release-macos.sh` signs ad hoc and
skips notarizing. Gatekeeper blocks that build on other Macs, but on the Mac that built it the
installed copy still updates through Sparkle from each release you publish.
