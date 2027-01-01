# No Member Accessories Lite

Hide nameplates, clan tags, avatar decorations, display-name styles and profile effects in your local view of Discord Phoenix. Choose each category independently. Other people still see your profile as you set it.

**Windows x86-64** · [Sunbird v0.9.0](https://github.com/sunbird-tools/sunbird/releases/tag/v0.9.0) · [Test Lite v0.3.4-rc.1](https://github.com/Shanlayz/no-member-accessories-sunbird/releases/tag/v0.3.4-rc.1) · [Stable v0.3.1](https://github.com/Shanlayz/no-member-accessories-sunbird/releases/tag/v0.3.1) · [Changelog](CHANGELOG.md) · [Report an issue](https://github.com/Shanlayz/no-member-accessories-sunbird/issues)

## Candidate build: v0.3.4-rc.1 (automatic startup cache refresh)

`v0.3.4-rc.1` is a release candidate for users hit by the first-restart issue below. It keeps `0.3.1` unchanged in how it hides cosmetics (restart-based, same five switches, same four permissions, **no `INVALIDATE`**, no member-list `UPDATE` ops, no theme CSS changes) and adds one thing: **it automatically runs the existing "Refresh cached members" worker after startup settles** (~6s, ~20s and ~45s after startup, ~4s after switch changes, ~8s after account switches). It also yields briefly every 64 member rows so it does not hold up gateway filtering.

After a plain catalog install → enable → **Restart Now**, give Discord ~15–45 seconds after login to finish its automatic passes. There is no need to uninstall Lite or disable other plugins. Manual **Refresh cached members** still works immediately. The stable catalog continues to serve `0.3.1` until `0.3.4-rc.1` is confirmed live.

Direct install URL for this candidate:

```text
https://raw.githubusercontent.com/Shanlayz/no-member-accessories-sunbird/refs/tags/v0.3.4-rc.1/no-member-accessories-lite/dist/no-member-accessories-lite.wasm
```

SHA-256: `9f060497c0d70667fe71d2db1f721460fdd2acf5136e16013811074c282c517c`

## Before and after (live on Windows, v0.3.1)

Clan tags and nameplates are hidden in the member list, while role colors, APP badges, avatars, presence and group headers stay intact. No skeletons, no chunk reloading, no duplicate rows.

| Plugin off | Plugin on |
| :---: | :---: |
| <img src="https://raw.githubusercontent.com/Shanlayz/no-member-accessories-sunbird/266e1cdb4357bc8e35e59349028a6cf74b60a0a2/docs/images/plugin-off.png" alt="Plugin off: clan tags and nameplates visible" width="260"> | <img src="https://raw.githubusercontent.com/Shanlayz/no-member-accessories-sunbird/266e1cdb4357bc8e35e59349028a6cf74b60a0a2/docs/images/plugin-on.png" alt="Plugin on: clan tags and nameplates hidden" width="262"> |

## Restarting easily (no Task Manager)

Lite declares `restart` in its manifest, so Sunbird can restart Discord for you cleanly through its launcher:

1. Change any Lite switch (or toggle Lite off/on) in its settings.
2. **Click another page in Discord's Settings sidebar** (for example **My Account**) or otherwise leave Sunbird's settings.
3. In the **“Restart Discord?”** dialog, click **Restart Now**. Sunbird's launcher closes Discord and starts it again with Sunbird loaded.

Do not confuse this with **Reload All** (reloads plugin code only; does not restart Discord's process or clear in-memory member rows) or **Restart Without Plugins** (in the system tray right-click menu and **Sunbird → Developer → Safe Mode**, which restarts with plugins off for one start).

### On `0.3.1`: if Lite doesn't take effect on the first restart after a catalog install (`0.3.4-rc.1` automates recovery)

Because Sunbird loads enabled WASM plugins alphabetically and runs each `init()` in the background while Discord is already receiving startup data, a fresh Lite install alongside many other enabled plugins can miss the initial uncached/unrewritten startup payloads (`READY` over 2 MiB and `READY_SUPPLEMENTAL` are not rewritten by Sunbird). Lite `0.3.1` does not run a cache refresh automatically at startup.

1. First try opening Lite's settings and selecting **Refresh cached members** once Discord has finished loading, then restart once via **Restart Now**.
2. If it still doesn't apply (the confirmed workaround on Windows):
   - Remove **No Member Accessories Lite** and **disable all other plugins**.
   - Restart Discord (**Restart Now** or your launcher).
   - With no other plugins enabled, install **No Member Accessories Lite** from the catalog and enable **only** it.
   - Restart Discord again. Confirm clan tags/nameplates are now hidden.
   - Re-enable your other plugins and restart once more. The cleaned member data now persists in Phoenix's local cache.

## Update from an earlier version

If you installed Lite from the [community catalog](https://github.com/Shanlayz/sunbird-plugins), open **Settings → Sunbird**, choose **Check for Updates**, then **Apply Updates**. When upgrading from v0.1.0, review the two additional [Discord API permissions](#permissions) and choose **Allow and Update**. Your five switches carry over.

After updating, open Lite's settings and select **Refresh cached members**. A full Phoenix restart is still recommended if startup cosmetics remain. If you installed by URL or file, choose **Install** on the community catalog entry to switch to catalog updates, or repeat the [direct installation](#direct-installation) below. If you installed withdrawn experimental `0.3.2` or `0.3.3-rc.1`, reinstall **`0.3.1`** and **quit Phoenix completely and reopen it** to clear in-memory list state.

## Install from the catalog

1. Open **Settings → Sunbird → Plugin Catalog → Add Repository**.
2. Enter `Shanlayz/sunbird-plugins`. Skip this step if the repository is already listed.
3. Find **No Member Accessories Lite** under that repository and select **Install**.
4. Enable it under **Sunbird → Plugins**, then leave Sunbird's settings (for example click **My Account**) and click **Restart Now** in Sunbird's **“Restart Discord?”** prompt so Lite filters startup member data.

### Direct installation

Open **Settings → Sunbird → Plugins → Install from URL** and paste:

```text
https://raw.githubusercontent.com/Shanlayz/no-member-accessories-sunbird/v0.3.1/no-member-accessories-lite/dist/no-member-accessories-lite.wasm
```

For offline installation, download [no-member-accessories-lite.wasm](https://github.com/Shanlayz/no-member-accessories-sunbird/releases/download/v0.3.1/no-member-accessories-lite.wasm) and choose **Install from File**. Enable the plugin and restart Discord (click **Restart Now** in Sunbird's prompt when leaving settings, or restart through your launcher). URL and file installs require manual updates.

## Choose what to hide

Open the gear beside **No Member Accessories Lite**. All five switches start on for a fresh install.

| Switch | What it filters |
| --- | --- |
| Remove nameplates | Nameplate backgrounds, keeping other collectibles |
| Remove clan tags | Server tags and their badges beside usernames |
| Remove avatar decorations | Frames and overlays around avatars |
| Remove display-name styles | Custom fonts, colors and name effects |
| Remove profile-theme effects | Profile theme colors and animated effects |

Incoming data is filtered automatically. For people restored from the local cache, select **Refresh cached members**. Lite reads cached guild members and users, plus cached message authors, then queues account-scoped local updates; it does not fetch profiles or replay message text. People without cached member/user or message records still depend on incoming-event filtering. Cache refresh is deliberately manual: background SQL work can exceed Sunbird's short gateway-rewrite wait and let a member event through unfiltered. Turning off all five switches stops event listening and cancels a pending manual refresh. The optional CSS below is independent.

## Check that filtering is active

Open a server member list and select **Refresh cached members**, then **Show filter activity**. The report separates nameplates, clan tags, avatar decorations, name styles and profile effects, and also counts gateway updates, API responses and queued cached-user updates. One update can contain many fields or members. A zero category count means Lite has not changed that category on an incoming payload.

The packaged component passes Sunbird's runtime tests. Synthetic cache-merge checks also execute the relevant user decoder and merge routines from both supported Windows Phoenix executables. **Server member-list nameplates and clan tags were confirmed hidden live on Windows.** Desktop Sunbird skips startup `READY` rewrites over 2 MiB and passes `READY_SUPPLEMENTAL` through unchanged; the refresh worker covers cached guild members, users and message authors, not every possible cache-only user.

If something still appears, turn off overlapping plugins such as **No Profile Themes** and the [older JavaScript edition](no-member-accessories.js), then restart. When reporting a problem, include your Sunbird and Phoenix versions, the affected view, your switches and the category counts. Leave out private messages and account data.

## Optional visual fallback

Two CSS rules hide **avatar decorations and DM nameplates**. They worked in an earlier Windows test. Lite leaves your theme untouched unless you apply the rules yourself.

- **Already using a custom theme?** Select **Copy theme CSS** in Lite's settings. Under **Sunbird → Themes**, select **Edit** on your active custom theme, append the rules and save. The button copies only the rules for the two corresponding switches that are on.
- **Using the default appearance?** Under **Sunbird → Themes → Install from URL**, paste the link below and enable the imported theme. Sunbird displays one theme at a time. The standalone file contains both rules.

```text
https://raw.githubusercontent.com/Shanlayz/no-member-accessories-sunbird/v0.3.1/no-member-accessories-lite/accessories.theme.css
```

To undo the CSS, remove the pasted rules or disable the standalone theme. If MonoFit keeps an old layout on screen, turn off its **Enable live layout** switch and reload your theme.

## Permissions

Sunbird lists **Gateway events** and **Event rewrites** for filtering updates and local cache refreshes. Version 0.2.0 introduced **Discord API reads** and **Discord API writes** for response interception; later builds add no permissions. These permissions are broad. This build filters selected successful GET responses already requested by Phoenix, reads cached users, guild members and message authors, then queues account-scoped local updates. It sends no requests, changes no outgoing messages and logs no message or profile content.

## Development

See the [build and test guide](no-member-accessories-lite/README.md) for the pinned SDK, filtering scope, runtime tests and verification checklist. The [release](https://github.com/Shanlayz/no-member-accessories-sunbird/releases/tag/v0.3.1) includes the WASM, SHA-256 and optional CSS.

[GPL-3.0-or-later](LICENSE)
