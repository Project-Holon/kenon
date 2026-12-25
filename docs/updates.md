# Updates

An installed kenon updates itself (`ui/src/lib/updater.svelte.ts`, the Tauri
updater plugin). On start it reads
`https://github.com/Project-Holon/kenon/releases/latest/download/latest.json`.
When that version is newer, it downloads the installer named there, checks its
signature against the public key in `app/tauri.conf.json`, installs it and
starts again.

- With a project, the game data or a dialog open, kenon asks first. `Later`
  leaves the update for the next start.
- A failed check, download or installer is one line on the start screen, and
  kenon goes on as it is. A version that failed twice is not tried on start
  for a day. `Check now` still tries it.
- `Update automatically` on the start screen turns the check at start off.
- The Linux deb and rpm packages only say that a version is available and link
  to the release page.
- Development builds never update.

## Releases

`.github/workflows/release.yml` signs the installers with the
`TAURI_SIGNING_PRIVATE_KEY` repository secret. The release stays a draft until
Windows, Linux and macOS are built. The `publish` job then writes `latest.json`
(`tools/update-json.mjs`) and publishes the release. If a build fails, run the
failed jobs again: nothing is published before that.

The private key is not in the repository. Every installed kenon refuses an
update signed with another key, so the key must be kept.
