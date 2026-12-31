# Changelog

## [0.2.0] - 2026-12-31

### Changed

- Rebuilt Lite for [Sunbird v0.9.0](https://github.com/sunbird-tools/sunbird/releases/tag/v0.9.0) on Windows x86-64. The plugin ID and all five switch keys are unchanged.
- Filter startup, member lists, messages, DMs, relationships, voice, calls and threads across 26 gateway events. Also filter selected successful GET responses, including profiles, member searches, history and pins.
- Clear selected cosmetic values explicitly on users, members and profiles. Preserve unrelated collectibles, server metadata, settings and message content.
- Stop listening to gateway events and API responses when all five switches are off.

### Added

- **Show filter activity** displays session counts. **Copy theme CSS** copies optional rules for avatar decorations and DM nameplates. A standalone [theme](no-member-accessories-lite/accessories.theme.css) is also available.
- Packaged WASM tests in Sunbird's runtime harness, large startup fixtures, all 32 switch combinations and a light/dark theme import check.

### Upgrading

- Sunbird asks for **Discord API reads** and **Discord API writes** to filter incoming responses. Lite sends no requests. Review the permissions, choose **Allow and Update** to proceed and restart Phoenix.
- Desktop Sunbird skips rewrites for `READY` over 2 MiB and `READY_SUPPLEMENTAL`. Cached or separately loaded cosmetics may still appear. Live rendering on v0.9.0 remains unverified.

## [0.1.0] - 2026-12-21

### Added

- Initial Rust/WebAssembly release for Windows x86-64 Sunbird Phoenix.
- Independent switches for nameplates, clan tags, avatar decorations, display-name styles, and profile-theme effects.
- Performance-focused coverage of 10 member-related gateway events with no REST interceptors.
- Native `remove_deep` field cleanup using only the `rewrite` grant.
- Optional full-coverage JavaScript edition.
- Rust and JavaScript test suites plus reproducible `plugin-pack` build.
