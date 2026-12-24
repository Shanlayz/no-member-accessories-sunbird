# No Member Accessories for Sunbird Phoenix

**Windows x86-64** · Rust and WebAssembly · Sunbird for Discord Phoenix

Choose which cosmetic fields to filter from Discord member updates. The Lite edition has five independent switches and leaves messages and profile requests alone.

[Install Lite](#install-the-rustwasm-edition) · [Download v0.1.0](https://github.com/Shanlayz/no-member-accessories-sunbird/releases/tag/v0.1.0) · [Report an issue](https://github.com/Shanlayz/no-member-accessories-sunbird/issues) · [Changelog](CHANGELOG.md) · [More Sunbird projects](https://github.com/Shanlayz/sunbird#projects-by-shanlayz)

> [!NOTE]
> Cosmetics can still appear in chat, DMs and profile cards. For a visual change, see the [QuickCSS rules for avatar decorations and DM nameplates](https://github.com/Shanlayz/sunbird/blob/main/docs/quickcss.md#hide-avatar-decorations-and-dm-nameplates).

## Install the Rust/WASM edition

1. Open **Settings → Sunbird → Plugins → + URL**.
2. Paste:

   ```text
   https://raw.githubusercontent.com/Shanlayz/no-member-accessories-sunbird/refs/tags/v0.1.0/no-member-accessories-lite/dist/no-member-accessories-lite.wasm
   ```

3. Enable **No Member Accessories Lite** and restart Discord when prompted.

You can also download `no-member-accessories-lite.wasm` from the release and install it through **+ File**. All five category switches are enabled by default. Restart after changing them so existing data is refreshed.

## What it removes

| Setting | Target | Fields removed from matching updates |
| --- | --- | --- |
| Remove nameplates | Animated and coloured nameplate backgrounds | `collectibles`, `nameplate` |
| Remove clan tags | Clan/guild tag text and badges beside names | `primary_guild` |
| Remove avatar decorations | Animated avatar frames and accessories | `avatar_decoration_data` |
| Remove display-name styles | Custom name fonts, colours, and effects | `display_name_styles` |
| Remove profile-theme effects | Profile theme colours and animated effects | `theme_colors`, `profile_effect` |

Usernames, nicknames, roles, role icons, online status, platform indicators, message content, and ordinary profile information are preserved.

## Performance-focused scope

The primary component is approximately **31 KB**, requests only the `rewrite` grant, and limits processing to **10 member-related gateway events**:

- Initial and guild member data.
- Member additions and updates.
- Member chunks and list updates.
- Presence and thread-member updates.

It has no REST response interceptors and does not process message-create, message-update, voice, call, channel, or relationship traffic. Field removal uses Sunbird's native `remove_deep` host operation rather than a JavaScript object walk.

Removing animated accessories can reduce rendering work, but **no FPS, memory, or battery improvement is guaranteed or benchmarked yet**. Lite intentionally leaves accessories in unrelated message, profile, DM, and API payloads when those paths are outside its member-focused scope.

## Optional JavaScript edition

`no-member-accessories.js` remains available for users who prefer broader cleanup over lower processing overhead. It covers 18 gateway event types and four read-only REST response prefixes, requiring `gateway` and `discord-read` permissions.

Do not run both editions together. They remove the same fields and would duplicate work. The JavaScript edition also overlaps with Sunbird's **No Profile Themes** plugin, so running all three is unnecessary.

## Permissions and privacy

The primary Rust/WASM component requests only `rewrite`. It does not request Discord API access, native-code, HTTP, or other permissions. Neither edition makes external network requests or logs message/profile content.

## Development

Run the JavaScript tests:

```sh
npm test
```

Run the Rust tests:

```sh
cargo test --workspace
```

Rebuild the primary component with the pinned Rust nightly, Binaryen, and a Sunbird checkout:

```sh
SUNBIRD_ROOT=/path/to/sunbird WASM_OPT=/path/to/wasm-opt sh build-lite.sh
```

The build script runs the Rust tests, invokes Sunbird's official `plugin-pack`, writes the optimized component to `no-member-accessories-lite/dist/`, and records its SHA-256.

See [the Lite guide](no-member-accessories-lite/README.md) for more implementation details. Live Discord rendering and actual performance still need verification against the current Phoenix build.

## License

[GPL-3.0-or-later](LICENSE).
