# Release Checklist

This document covers the manual and external steps required before publishing
a Comical-RS release. Automated packaging is handled by
`cargo run -p xtask -- release`;
this checklist covers everything that cannot be automated.

## Pre-release verification

- [ ] `cargo run -p xtask -- verify target/release-dist/<version>` passes
- [ ] The `Dependency advisories` CI job is green, or every advisory ignored in
  `.cargo/audit.toml` is still justified
- [ ] The `Release packaging` CI job is green: it builds the artifacts on a
  clean Ubuntu runner with `wixl` and mingw-w64, requires the MSI and runs the
  same `verify` command
- [ ] The `Release` workflow has run for the tag and attached the Windows and
  macOS artifacts (see below)
- [ ] All milestones M0–M12 pass on Windows, macOS and Linux
- [ ] `cargo fmt --all -- --check` passes
- [ ] `cargo clippy --all-targets -- -D warnings` passes with zero warnings
- [ ] `cargo test --all` passes on all three platforms
- [ ] Manual acceptance testing completed on each platform:
  - [ ] Open CBZ, CBR and 7z archives (including password-protected)
  - [ ] One-page, two-page and webtoon view modes render correctly
  - [ ] EXIF orientation applied when setting is enabled
  - [ ] Per-page rotation works via keyboard shortcuts
  - [ ] RTL reading mode swaps pages correctly
  - [ ] Thumbnail browser highlights current page
  - [ ] Settings persist across restart
  - [ ] Memory usage stays within cache budget during rapid page turns
  - [ ] No crashes or hangs on malformed/corrupt archives
- [ ] CHANGELOG.md updated with all changes since last release
- [ ] Version bumped in workspace Cargo.toml

## Binary signing

Nothing is signed by hand. Both platforms sign in the `Release` workflow when
their secrets are present, and publish unsigned binaries that say so when they
are not — that is a normal state before the certificates exist, not a failure.

| Secret | Contents |
|---|---|
| `MACOS_CERT_P12` | base64 of the Developer ID Application `.p12` |
| `MACOS_CERT_PASSWORD` | password of that `.p12` |
| `APPLE_ID` | Apple ID that owns the team |
| `APPLE_TEAM_ID` | ten-character team identifier |
| `APPLE_APP_PASSWORD` | app-specific password for that Apple ID |
| `WINDOWS_CERT_PFX` | base64 of the Authenticode `.pfx`, private key included |
| `WINDOWS_CERT_PASSWORD` | password of that `.pfx` |
| `WINDOWS_TIMESTAMP_URL` | optional RFC 3161 server; defaults to DigiCert's |

`gh secret list` shows which of them exist, and the `Check signing credentials`
job prints whether each platform will sign in that run.

### Windows

The `Sign Windows exe and MSI` job downloads the two files the build job
attached, signs both with `signtool sign /fd sha256 /tr ... /td sha256`,
verifies them with `signtool verify /pa`, and uploads them over the unsigned
ones. It runs on a Windows runner because signtool is the only tool that
produces an MSI signature Windows accepts without argument; the build itself
stays on Linux with mingw-w64 and wixl.

To create the secret:

1. Buy an OV or EV code signing certificate and export it as a password
   protected `.pfx` that includes the private key.
2. Base64 it without line breaks: `base64 -w0 cert.pfx > cert.pfx.b64`, or in
   PowerShell
   `[Convert]::ToBase64String([IO.File]::ReadAllBytes('cert.pfx')) > cert.pfx.b64`.
3. `gh secret set WINDOWS_CERT_PFX < cert.pfx.b64`, then
   `gh secret set WINDOWS_CERT_PASSWORD`.

EV certificates that live on a hardware token cannot be exported, so they need
a cloud signing service (for example Azure Trusted Signing) instead of a
`.pfx`; this workflow does not use one yet.

Never commit the `.pfx` or its password. A certificate that is present but
unusable fails the signing job, and the checksum manifest is only rebuilt after
it succeeds.

### macOS

The workflow imports the `.p12` into a throwaway keychain and exports the
identity as `APPLE_SIGNING_IDENTITY`; `xtask release` then codesigns the bundle
with the hardened runtime and a secure timestamp, submits the zip to
`notarytool --wait`, staples the ticket into the bundle, and writes the
published zip from the stapled copy. An identity without the three notary
values fails the job instead of publishing an app Gatekeeper will reject, and
`xtask verify` reports whether the zipped bundle carries a signature.

To get the pieces: enrol in the Apple Developer Program, create a *Developer ID
Application* certificate, export it with its private key as a `.p12`, and
create an app-specific password at appleid.apple.com. The team identifier is
the ten-character value on the account page.

### If a build has to be fixed up by hand

- `codesign --force --deep --options runtime --timestamp --sign "Developer ID Application: ..." Comical.app`
- `ditto -c -k --keepParent Comical.app Comical.zip`
- `xcrun notarytool submit Comical.zip --apple-id ... --team-id ... --password ... --wait`
- `xcrun stapler staple Comical.app && xcrun stapler validate Comical.app`
- `signtool sign /f cert.pfx /p PASSWORD /fd sha256 /tr http://timestamp.digicert.com /td sha256 comical.exe`
- `signtool verify /pa comical.exe`

### Linux

- [ ] GPG-sign `.deb` package if distributing via apt repository
  - `dpkg-sig --sign builder comical_*.deb`

## Platform artifacts

Linux is built wherever a Linux machine runs
`cargo run -p xtask -- release <version>`. The other two platforms come from
the `Release` workflow (`gh workflow run release.yml -f tag=v<version>`), which
attaches its output to the existing release:

- **Windows**: `comical-windows-x86_64.exe` and
  `comical-<version>-x86_64.msi`, cross-compiled on Ubuntu with mingw-w64, the
  MSI built by `wixl` from `crates/comical-app/wix/main.wxs`.
- **macOS**: `comical-<version>-macos-universal.zip`, holding `Comical.app` for
  both Apple silicon and Intel, built by `cargo bundle` on a macOS runner. The
  document types come from
  `crates/comical-app/assets/macos-document-types.plist`.

Both jobs run `xtask verify` on what they built before uploading. When a
Windows certificate is configured, a third job then signs the exe and the MSI
in place, and a final job rewrites `SHA256SUMS.txt` from the assets that are
actually on the release — signed ones when signing happened.

## File association verification

- [ ] **Windows**: Install MSI on clean Windows VM; verify .cbz/.cbr/.cb7 open with Comical
  - The MSI is produced when `wixl` (msitools) or `cargo-wix` is installed on
    the machine running `cargo run -p xtask -- release`; the command skips with
    a message otherwise. It packages the executable that run built, MSVC or GNU
    cross, so a Linux release run can produce the installer too.
- [ ] **macOS**: Install .app on clean macOS; verify double-click opens comic files
- [ ] **Linux**: Install .deb on clean Ubuntu/Debian; verify `xdg-open comic.cbz` launches Comical

## GitHub release

- [ ] Create tag: `git tag -a v0.1.0 -m "Release v0.1.0"`
- [ ] Push tag: `git push origin v0.1.0`
- [ ] Create GitHub release with:
  - [ ] Release title and description from CHANGELOG
  - [ ] Upload all platform binaries from `target/release-dist/`
  - [ ] Attach SHA-256 checksums file
  - [ ] Link to full changelog
- [ ] Verify all download links work

## Legal and compliance

- [ ] Independent clean-room reviewer named and review completed
  - Reviewer must not have contributed code to the project
  - Review covers: no copied GPL/LGPL code, no reverse-engineered proprietary codecs
  - Review documented in CLEANROOM.md or separate review report
- [ ] Legal review completed
  - License compatibility audit for all dependencies
  - THIRD_PARTY_LICENSES.md verified accurate and complete
  - Trademark search for product name "Comical"
  - Privacy policy if app collects any user data (currently it does not)
- [ ] PROVENANCE.md reviewed for accuracy

## Post-release

- [ ] Announce release (blog, social media, forums as appropriate)
- [ ] Monitor issue tracker for regression reports
- [ ] Update roadmap status table
- [ ] Begin next milestone planning

## Known blockers for first public release

These items are documented as known gaps and must be resolved before v1.0:

1. **Webtoon renderer**: Data model exists but continuous vertical scroll is not
   implemented. Users selecting Webtoon mode get single-page behavior.
2. **RAR corpus**: No WinRAR/rarcli samples in test corpus. RAR compatibility
   is unverified against real-world archives.
3. **Clean-room reviewer**: No independent reviewer has been named or engaged.
4. **Legal review**: Not started. Required before public distribution.
5. **Binary signing certificates**: Not obtained. Unsigned binaries trigger
   OS security warnings on Windows and macOS, and a purchase is the only way
   to stop that; the pipeline signs and notarizes as soon as the secrets in
   "Binary signing" exist.
6. **App icons**: Placeholder only. Need designed icons for all platforms.