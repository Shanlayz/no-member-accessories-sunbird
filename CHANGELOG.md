# Changelog

## [0.3.3-rc.1] - 2027-01-01

Release candidate replacing the broken `0.3.2` member-list resync approach.

### Fixed

- **Removed `INVALIDATE` completely.** `0.3.2` forced Phoenix to mark member-list ranges unsynced and re-download `SYNC` chunks from Discord, which caused skeleton placeholders, slow chunk-by-chunk loading, and duplicate member rows when overlapping live updates.
- **Position-safe local `UPDATE` ops instead.** Lite learns exact `index -> user_id` positions from observed `SYNC` and `UPDATE` list frames (skipping group header indices and bounds beyond loaded positions) and emits account-scoped local `GUILD_MEMBER_LIST_UPDATE` `UPDATE` ops with matching `index` and cleaned `member` objects built from cached `members`/`users` data. These run entirely locally, merge into user/member stores and emit Phoenix's native per-index member-list update notifications without marking ranges unsynced or requesting network `SYNC`s.
- **Stale position safety.** Position knowledge for a list is cleared whenever Discord sends position-shifting or invalidating ops (`INSERT`, `DELETE`, `INVALIDATE`) until a fresh `SYNC` re-establishes positions, and `groups`, `member_count` and `online_count` are omitted from local frames so group counts and totals are untouched.
- **Bounded, loop-free delivery.** Local list `UPDATE`s run on explicit cycles (init/enable, switch change, manual refresh, account switch) with a bounded follow-up when fresh `SYNC` positions are learned, and never fire while all cosmetic switches are off.

## [0.3.2] - 2027-01-01

> **Superseded — withdrawn from stable catalog.** Can cause skeleton reloads, chunk-by-chunk list loading and duplicate member rows due to `INVALIDATE` resync overlapping live updates. Use `0.3.1` or the `0.3.3-rc.1` release candidate instead.

## [0.3.2] - 2027-01-01

First stable release with restart-free live hiding on Sunbird v0.9.0, confirmed live on Windows.

### Added

- Restart-free live updates: enabling the plugin or changing a cosmetic switch now hides selected cosmetics on already-open member lists and message views without restarting Discord.
- Member-list refresh uses an account-scoped local `GUILD_MEMBER_LIST_UPDATE` `INVALIDATE` (`range: [0, 2000]`) on observed list identifiers to trigger Phoenix's native `SYNC` resync; Lite's `GUILD_MEMBER_LIST_UPDATE` gateway filter cleans those fresh `SYNC` items before member-list rows rebuild.
- Zero-piece `member-name` decorator `invalidate(None)` redraws member rows/DMs after refreshes and across subsequent gateway events following delivery and resync.
- Cache refresh (`GUILD_MEMBER_UPDATE` and detached `MESSAGE_UPDATE` author updates) retries on bounded member events and runs once per explicit enable/switch/manual cycle, with at most one member-list `INVALIDATE` per explicit cycle so the member list reloads once rather than flashing repeatedly. Press **Refresh cached members** to trigger another cycle manually.

### Notes

- The member list briefly shows its native loading placeholders for a moment while Phoenix fetches fresh `SYNC` rows from Discord after `INVALIDATE`.
- Nameplate and clan-tag hiding preserves role colors, APP badges, avatars, presence, unrelated collectibles, and app-wide font choice.

## [0.3.2-rc.4] - 2027-01-01

Live-update candidate. Supersedes RC.3 after live testing showed other cosmetics updated but clan tags remained until a full Discord restart.

### Fixed

- Live clan tags in the open member list: RC.3 updated user/member stores and redrew decorators, which was not enough to rebuild Phoenix's cached member-list rows (`MemberListState` driven by `GUILD_MEMBER_LIST_UPDATE`).
- Observe incoming `GUILD_MEMBER_LIST_UPDATE` events to learn exact `(guild_id, id)` list identifiers for the active member list, then enqueue an account-scoped local `GUILD_MEMBER_LIST_UPDATE` carrying `{"op":"INVALIDATE","range":[0,2000]}` after cache refreshes. Verified against Phoenix's real JSON parser (`range`, not `ranges`) and reducer branch.
- Phoenix's native `member_list_resync` (run from `client/dispatch.rs`) resyncs ranges lacking `SYNC` from Discord; the existing `GUILD_MEMBER_LIST_UPDATE` gateway filter strips clan tags and other selected cosmetics from those fresh `SYNC` items before they rebuild member-list rows.
- Keep decorator invalidation active across more subsequent gateway events (`8` instead of `4`) so member rows also redraw after resync frames apply. Reset tracked list IDs on account switch.

## [0.3.2-rc.3] - 2027-01-01

Live-update candidate. Supersedes RC.2 after user evidence showed thousands of queued member updates without redrawing the open member list until restart.

### Fixed

- Register a zero-piece `member-name` decorator (draws nothing itself) and call `invalidate(None)` after cache refreshes, which Sunbird implements as a member-row/DM redraw. Also invalidate after subsequent gateway events so redraw happens after queued local updates have flushed into Phoenix's store.

## [0.3.2-rc.2] - 2027-01-01

Live-update candidate. Supersedes RC.1 after an RC.1 user report that enabling the plugin required a restart before cosmetics disappeared.

### Changed

- Replace the single startup cache-refresh attempt with a bounded retry cycle (up to six attempts) driven by post-handler member-list/member events. No timer or restart prompt is used. If the initial refresh runs before the account or cache is ready, a later member event retries it.

## [0.3.2-rc.1] - 2027-01-01

Live-update candidate. The stable catalog remains on `0.3.1` until live restart-free updates are confirmed.

### Changed

- Omit `restart: true`, so enabling Lite or changing cosmetic switches no longer offers a Discord restart.
- Automatically run the cached-user refresh when Lite is enabled and after each of the five cosmetic switch changes. The manual **Refresh cached members** button remains available.

### Note

- Hiding is applied live. Restoring a cosmetic value already removed from local cache still requires new Discord data or an optional restart; Lite cannot reconstruct data it never saved.

## [0.3.1] - 2027-01-01

Promotes the `0.3.1-rc.2` component to stable. The user confirmed live in a server member list on Windows that both remaining nameplates and clan tags disappeared. App-wide fonts (JetBrains Mono) and role colors remain by design.

### Summary

- Disables `primary_guild.identity_enabled` instead of writing `primary_guild: null`, because Phoenix restores cached clan identity from null.
- Refreshes cached `members` selected by real cosmetic model fields with `LEFT JOIN users`, removing the 4,096-member candidate cutoff and handling members without a `users` row.
- Preserves cached guild IDs, nicknames, roles and embedded users, and never replays message text or stale presence.
- Keeps the cache refresh manual so background SQL work cannot displace rapid gateway rewrites.
- Reports real model-field edits per category and ignores edit-only flattened fields that Phoenix's merge does not apply.

## [0.3.1-rc.2] - 2027-01-01

Release candidate. Supersedes `0.3.1-rc.1`; live Windows confirmation is still required before a stable catalog update.

### Fixed

- Select cached members with `LEFT JOIN users` and a cosmetic-field `WHERE` filter, removing the arbitrary first-4,096-rows cutoff and allowing member-only cache records without a `users` row.
- Preserve a member's own embedded `user` object rather than replacing it with a different cached user record.
- Remove `nameplate_sku_id`, `avatar_decoration_sku_id` and flattened `display_name_*` edit fields from selected filters. Direct merge tests on Phoenix show these fields are ignored by the model, so their activity counts were misleading.

### Evidence

- Phoenix's `GUILD_MEMBER_UPDATE` wrapper accepts the synthetic member and its inner merge clears nameplate, decoration, display style and clan tag when they are set in the user/collectibles model. It ignores outer edit-only fields. Actual remaining-nameplate and font rendering on Windows remains unverified.

## [0.3.1-rc.1] - 2027-01-01

Release candidate. Live Windows confirmation is required before a stable catalog update.

### Fixed

- Refresh cached `members` joined with cached `users` through Phoenix's own `GUILD_MEMBER_UPDATE` reducer. The v0.3.0 message-author-only refresh could miss member-list nameplates that never occur in message data.
- Preserve cached guild ids, nicknames, roles and other member state, while omitting stale presence from local member updates.
- Cover flattened member-profile cosmetics: `nameplate_sku_id`, `avatar_decoration_sku_id`, `display_name_font_id`, `display_name_effect_id` and `display_name_colors`.
- Treat member-list `presence` objects as cosmetic-bearing data without changing status or client indicators.
- Count selected fields changed by local cache refreshes in the per-category activity report.

### Verification

- The real Phoenix `GUILD_MEMBER_UPDATE` handler accepts the synthetic cached member and reaches its user merge with a null nameplate and disabled clan identity. Packaged-WASM scenarios cover both nested and flattened cosmetics. Actual window rendering remains unverified.

## [0.3.0] - 2026-12-31

### Fixed

- Disable `primary_guild.identity_enabled` instead of writing `primary_guild: null`. Phoenix's cache merge treats null as “keep the cached identity,” which allowed server clan tags and badges to remain visible.
- Refresh selected cosmetics on cached message authors with the new manual action. Account-scoped local updates contain routing ids and the filtered author only; private message text and other message state are not replayed. Automatic background refresh is avoided because it can displace rapid gateway rewrites.
- Preserve unrelated collectibles when removing nameplates.

### Added

- **Refresh cached members** inspects authors on the current account without fetching profiles. Refreshes cancel on settings or account changes.
- **Show filter activity** now separates all five cosmetic categories and reports queued cached-author refreshes.
- A reproducible Unicorn probe exercises the real user decoder and cache merge in Phoenix `2.0.102170` and `2.0.101989`, alongside new packaged-WASM refresh scenarios.

### Upgrading

- The plugin ID and all five setting keys are unchanged, and v0.3.0 adds no permissions. Install the update, then select **Refresh cached members**. Actual Windows rendering still requires live confirmation.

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
