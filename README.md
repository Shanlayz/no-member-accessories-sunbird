# No Member Accessories Lite

Hide nameplates, clan tags, avatar decorations, display-name styles and profile effects in your local view of Discord Phoenix. Choose each category independently. Other people still see your profile as you set it.

**Windows x86-64** · [Sunbird v0.9.0](https://github.com/sunbird-tools/sunbird/releases/tag/v0.9.0) · [Download Lite v0.3.3-rc.1 (RC)](https://github.com/Shanlayz/no-member-accessories-sunbird/releases/tag/v0.3.3-rc.1) · [Stable v0.3.1](https://github.com/Shanlayz/no-member-accessories-sunbird/releases/tag/v0.3.1) · [Changelog](CHANGELOG.md) · [Report an issue](https://github.com/Shanlayz/no-member-accessories-sunbird/issues)

## Update from an earlier version

If you installed Lite from the [community catalog](https://github.com/Shanlayz/sunbird-plugins), open **Settings → Sunbird**, choose **Check for Updates**, then **Apply Updates**. When upgrading from v0.1.0, review the two additional [Discord API permissions](#permissions) and choose **Allow and Update**. Your five switches carry over.

Lite now applies updates and switch changes without prompting for a restart. It refreshes cached users automatically when enabled and after each cosmetic switch change, with bounded retries on subsequent member events if the cache was not ready yet. Press **Refresh cached members** manually if an older entry remains. Hiding does not require a restart; restoring a cosmetic that was already stripped from local cache may need new Discord data or a restart. If you installed by URL or file, choose **Install** on the community catalog entry to switch to catalog updates, or repeat the [direct installation](#direct-installation) below.

## Install from the catalog

1. Open **Settings → Sunbird → Plugin Catalog → Add Repository**.
2. Enter `Shanlayz/sunbird-plugins`. Skip this step if the repository is already listed.
3. Find **No Member Accessories Lite** under that repository and select **Install**.
4. Enable it under **Sunbird → Plugins**. Lite starts filtering immediately and refreshes cached users in the background. Restarting Phoenix is optional and not required for hiding.

### Direct installation

Open **Settings → Sunbird → Plugins → Install from URL** and paste:

```text
https://raw.githubusercontent.com/Shanlayz/no-member-accessories-sunbird/refs/tags/v0.3.3-rc.1/no-member-accessories-lite/dist/no-member-accessories-lite.wasm
```

For offline installation, download [no-member-accessories-lite.wasm](https://github.com/Shanlayz/no-member-accessories-sunbird/releases/download/v0.3.3-rc.1/no-member-accessories-lite.wasm) and choose **Install from File**. Enable the plugin; no restart is required for hiding. URL and file installs require manual updates.

## Choose what to hide

Open the gear beside **No Member Accessories Lite**. All five switches start on for a fresh install.

| Switch | What it filters |
| --- | --- |
| Remove nameplates | Nameplate backgrounds, keeping other collectibles |
| Remove clan tags | Server tags and their badges beside usernames |
| Remove avatar decorations | Frames and overlays around avatars |
| Remove display-name styles | Custom fonts, colors and name effects |
| Remove profile-theme effects | Profile theme colors and animated effects |

Incoming data is filtered automatically, and Lite also refreshes cached users/members on init and switch changes (plus **Refresh cached members** on demand). It queues account-scoped local `GUILD_MEMBER_UPDATE` and detached `MESSAGE_UPDATE` updates and, for observed member-list positions (`index -> user_id` learned from `SYNC`/`UPDATE` frames), local `GUILD_MEMBER_LIST_UPDATE` `UPDATE` ops with cleaned cached member objects. Local list updates never use `INVALIDATE`, never mark ranges unsynced and never request `SYNC` chunks from Discord — so there is no skeleton reload or network chunk loading. Position knowledge is dropped if Discord shifts or invalidates positions. It does not fetch profiles, replay message text or apply theme CSS. People without cached member/user records still depend on incoming-event filtering, and rows loaded before enable whose positions Lite has not observed yet update once Discord syncs those positions. Background SQL work runs off the gateway rewrite path so rapid member events are not delayed past Sunbird's short rewrite wait. Turning off all five switches stops event listening and list updates. The optional CSS below is independent.

## Check that filtering is active

Open a server member list and select **Refresh cached members**, then **Show filter activity**. The report separates nameplates, clan tags, avatar decorations, name styles and profile effects, and also counts gateway updates, API responses and queued cached-user updates. One update can contain many fields or members. A zero category count means Lite has not changed that category on an incoming payload.

The packaged component passes Sunbird's runtime tests. Synthetic cache-merge checks also execute the relevant user decoder and merge routines from both supported Windows Phoenix executables. **Server member-list nameplates and clan tags were confirmed hidden live on Windows.** Desktop Sunbird skips startup `READY` rewrites over 2 MiB and passes `READY_SUPPLEMENTAL` through unchanged; the refresh worker covers cached guild members, users and message authors, not every possible cache-only user.

If something still appears, turn off overlapping plugins such as **No Profile Themes** and the [older JavaScript edition](no-member-accessories.js), then restart. When reporting a problem, include your Sunbird and Phoenix versions, the affected view, your switches and the category counts. Leave out private messages and account data.

## Optional visual fallback

Two CSS rules hide **avatar decorations and DM nameplates**. They worked in an earlier Windows test. Lite leaves your theme untouched unless you apply the rules yourself.

- **Already using a custom theme?** Select **Copy theme CSS** in Lite's settings. Under **Sunbird → Themes**, select **Edit** on your active custom theme, append the rules and save. The button copies only the rules for the two corresponding switches that are on.
- **Using the default appearance?** Under **Sunbird → Themes → Install from URL**, paste the link below and enable the imported theme. Sunbird displays one theme at a time. The standalone file contains both rules.

```text
https://raw.githubusercontent.com/Shanlayz/no-member-accessories-sunbird/refs/tags/v0.3.3-rc.1/no-member-accessories-lite/accessories.theme.css
```

To undo the CSS, remove the pasted rules or disable the standalone theme. If MonoFit keeps an old layout on screen, turn off its **Enable live layout** switch and reload your theme.

## Permissions

Sunbird lists **Gateway events** and **Event rewrites** for filtering updates and local cache refreshes. Version 0.2.0 introduced **Discord API reads** and **Discord API writes** for response interception; later builds add no permissions. These permissions are broad. This build filters selected successful GET responses already requested by Phoenix, reads cached users, guild members and message authors, then queues account-scoped local updates. It sends no profile requests (member-list refresh uses Discord's own member-list resync), changes no outgoing messages and logs no message or profile content.

## Development

See the [build and test guide](no-member-accessories-lite/README.md) for the pinned SDK, filtering scope, runtime tests and verification checklist. The [release](https://github.com/Shanlayz/no-member-accessories-sunbird/releases/tag/v0.3.3-rc.1) includes the WASM, SHA-256 and optional CSS.

[GPL-3.0-or-later](LICENSE)
