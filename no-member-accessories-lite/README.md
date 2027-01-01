# No Member Accessories Lite · Build and test

[Install or update the plugin](../README.md) · [Release files](https://github.com/Shanlayz/no-member-accessories-sunbird/releases/tag/v0.3.3-rc.1)

Lite is a Rust WebAssembly component for Windows x86-64 Phoenix. Version 0.3.3-rc.1 uses the [Sunbird v0.9.0 SDK and runtime](https://github.com/sunbird-tools/sunbird/tree/b0b1c56af6d7c29420aead0377376f0e408c689f) and sets `min-sunbird` to `2026.12.31.0135`.

## How filtering works

The [plugin](src/lib.rs) registers 26 gateway events. These cover startup, guilds, member lists, presences, user and relationship updates, DMs, messages, reactions, threads, voice and calls. Successful GET responses for profiles, messages, pins, search, relationships, DM channels, guild member lists and member searches also pass through the filter. Turning off every category releases both sets of subscriptions.

The [filter](src/filter.rs) follows known paths to users, members and profiles. Most selected values become JSON `null` when present. `primary_guild` instead becomes `{"identity_enabled":false}` because Phoenix's cache merge treats `null` as “keep the cached clan tag.” Existing disabled identities and missing properties are left alone. Nameplate filtering changes only `collectibles.nameplate`, preserving unrelated collectibles.

| Saved setting | Fields cleared |
| --- | --- |
| `nameplates` | `nameplate`, `collectibles.nameplate` |
| `clanTags` | `primary_guild` (disabled identity), `clan` on a person |
| `avatarDecorations` | `avatar_decoration_data` |
| `nameStyles` | `display_name_styles` |
| `profileThemes` | `theme_colors`, `profile_effect` |

`json-event-parser` scans the input once and copies the untouched spans. This preserves the spelling of unrelated numbers and strings and avoids constructing a second JSON tree in the guest. Parse errors discard the entire edit. Only category counters and queued-refresh counts are retained for diagnostics.

The [refresh worker](src/refresh.rs) runs on plugin init, after any of the five cosmetic switch changes, or when **Refresh cached members** is pressed. Enable- and switch-triggered cycles also make up to six bounded retries on subsequent member-update/list events, covering a cache that was not ready during init. It queries cached `members` for selected model fields and `LEFT JOIN`s cached `users`, then queues account-scoped `GUILD_MEMBER_UPDATE` payloads preserving each cached nickname, role list, guild id and embedded user while removing selected cosmetics and omitting stale presence. Edit-only fields such as `nameplate_sku_id` are not treated as stored cosmetics because Phoenix's merge ignores them.

`GUILD_MEMBER_UPDATE` updates `UserStore` without refreshing `MemberList` row snapshots on its own. Lite never uses `INVALIDATE` (which marked ranges unsynced, triggered network `SYNC` resyncs and caused skeletons, chunk loading and duplicate rows in `0.3.2`). Instead, the post-handler observer on `GUILD_MEMBER_LIST_UPDATE` records exact `index -> user_id` positions from real `SYNC` and `UPDATE` ops (accounting for group header positions and skipping non-member slots), and drops position knowledge on `INSERT`/`DELETE`/`INVALIDATE` ops until a fresh `SYNC`. From cleaned cached `member` objects (SQLite `members`/`users` when present, otherwise the already-filtered observed list item re-filtered for current switches), Lite builds batched local `GUILD_MEMBER_LIST_UPDATE` `UPDATE` ops (`{"op":"UPDATE","index":N,"item":{"member":...}}`) only for observed positions, scoped to the most recently active guild with known positions. These run locally through Phoenix's native `UPDATE` path: they merge cleaned `member.user` into stores and emit Phoenix's native per-index member-list update notifications (`0x29`/`0x22`/`0x25`), without setting unsynced-range flags or asking the client to download `SYNC` chunks. Outer `groups`, `member_count` and `online_count` are omitted so group counts and list totals are untouched. Because positions come from observed `SYNC` positions, Lite never guesses which user belongs at an index.

After refresh Lite also calls `invalidate(None)` on a zero-piece `member-name` decorator so Sunbird redraws member rows/DMs, and repeats redraw invalidation after subsequent gateway events. It reads the newest cached message for each author and queues a local `MESSAGE_UPDATE` containing only routing ids and the filtered author: message text, reactions, embeds, attachments, member state and reply-ping flags are omitted. It uses detached copies, never writes the cache directly and stops when settings or the front account change. No profile requests are sent. Continuous background SQL work is not used because unsolicited SQL work can hold Sunbird's single plugin session beyond the 20 ms gateway-rewrite wait and let rapid member events through unfiltered. Rows loaded before enable whose `SYNC` positions Lite has not observed yet update once Discord syncs those positions; post-`SYNC` follow-ups are bounded and only triggered by real `SYNC` member items, never by Lite's own `UPDATE` frames.

The SDK declares `rewrite` and `discord_write`. The packaged component also imports the gateway and Discord interfaces used by those hooks. Sunbird reports four permissions: **Gateway events**, **Event rewrites**, **Discord API reads** and **Discord API writes**. Lite registers no outgoing request hooks.

The desktop theme API takes over the active theme. To preserve the user's selection, Lite only copies CSS on request. The independent [companion theme](accessories.theme.css) targets `#decoration` and `#dm-plate`.

## Rebuild

Use a Linux x86-64 build environment with Git, a C toolchain, Rustup, Node.js 18+ and [Binaryen version_134.a](https://github.com/WebAssembly/binaryen/releases/tag/version_134.a). The repository pins `nightly-2026-11-20`, `rust-src` and `wasm32-unknown-unknown`. For the runtime harness, install Clang and the native dependencies required by Sunbird.

From the repository root:

```sh
git clone --branch v0.9.0 --depth 1 https://github.com/sunbird-tools/sunbird.git ../sunbird-090
export SUNBIRD_ROOT="$(cd ../sunbird-090 && pwd)"
export WASM_OPT="/path/to/binaryen-version_134.a/bin/wasm-opt"
sh build-lite.sh
```

The script runs the locked Rust tests, packages the plugin with Sunbird's `plugin-pack` and writes the component and its SHA-256 to `no-member-accessories-lite/dist/`. The WASM build omits compiler source locations to keep local paths out of the release.

## Test the package

```sh
cargo test --locked --workspace
npm test
npm run test:component
```

The Rust tests include all 32 switch combinations, escaped keys, invalid input and repeat filtering. `npm test` covers the legacy JavaScript edition. `npm run test:component` runs the [WASM scenarios](../test/accessories_lite.rs), [cached-author refresh scenario](../test/accessories_refresh.rs) and [theme import test](../test/theme_import.rs) in the pinned Sunbird checkout. It temporarily adds three integration test files to that checkout, then removes them. Use a writable checkout and the same Rust nightly for both projects.

The harness loads the packaged WASM on Sunbird's Windows stand-in. It checks startup, all 26 event types, selected GET responses, switch changes, disabling and re-enabling, activity counters and CSS copying. Stress cases cover 3,500 decorated users, 24,000 users with sparse data, 12,000 unrelated channels and a 1,000-member chunk. The refresh scenario checks repeated manual cached-user updates and confirms that private message text is not replayed. Theme tests check that both rules import in light and dark modes.

### Phoenix cache-merge probe

[test/phoenix_cache_merge.py](../test/phoenix_cache_merge.py) executes the actual user decoder and cache-merge routines from the two supported Windows executables against synthetic users. It demonstrates that `primary_guild: null` restores a cached clan tag and that `identity_enabled: false` clears it, while nulling the selected nameplate works. It preserves the synthetic username throughout. The probe needs Unicorn 2.1.4 but does not start Discord, use an account or access real profiles.

Install `unicorn==2.1.4` in a Python environment, then run:

```sh
python3 test/phoenix_cache_merge.py \
  --current /path/to/2.0.102170/Discord.exe \
  --previous /path/to/2.0.101989/Discord.exe
```

For a reproducible Linux x86-64 installation, download the `unicorn-2.1.4-cp37-abi3-manylinux_2_17_x86_64.manylinux2014_x86_64.whl` wheel from PyPI, verify SHA-256 `9d6e6dea140560de4ebd8446661f7ef84a357d428c14a3ef09dacd306ec8c239`, and add its extracted directory to `PYTHONPATH`. The binary routine addresses are specific to these two verified builds, not a general locator for future Phoenix releases.

The [181-event fixture](../test/events/windows.events) came from `sigscan <Discord.exe> events` for Phoenix `2.0.102170`. Build `2.0.101989` produced the same list. To test another build, write its event names to `windows.events` in a separate directory and set `SUNBIRD_EVENTS` to that directory. Tests use synthetic payloads and require no Discord account.

## Verify on a live Windows client

1. Disable other cosmetic filters and any companion CSS. Enable all five Lite switches, quit from the tray and reopen Phoenix.
2. Compare decorated members in the server list, chat history, a new message, a DM and a profile card. In the server list confirm that server nameplates and clan badges disappear while usernames, role colors, presence, avatars and APP badges remain.
3. Select **Refresh cached members**, then **Show filter activity**. Confirm the affected category counts and cached-user update count.
4. Turn off one switch, restart and confirm that category returns while the others stay hidden. Repeat for the remaining categories.
5. Turn off all five switches and restart. Check that the original appearance returns, event counters stay at zero and pending refreshes stop. Test optional CSS separately.

The stand-in verifies data sent to the client, and the binary probe verifies local cache semantics. Server member-list nameplates and clan tags were confirmed hidden in a live Windows client; other views, categories, and performance require their own checks. App-wide font choices (such as JetBrains Mono) and role colors are intentionally not removed as display-name styles. Desktop Sunbird passes through `READY` over 2 MiB and only observes `READY_SUPPLEMENTAL`; cached-user refresh cannot cover people who have no cached member/user or message record.
