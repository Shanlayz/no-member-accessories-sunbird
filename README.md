# No Member Accessories Lite

Hide nameplates, clan tags, avatar decorations, display-name styles and profile effects in your local view of Discord Phoenix. Choose each category independently. Other people still see your profile as you set it.

**Windows x86-64** · [Sunbird v0.9.0](https://github.com/sunbird-tools/sunbird/releases/tag/v0.9.0) · [Download Lite v0.2.0](https://github.com/Shanlayz/no-member-accessories-sunbird/releases/tag/v0.2.0) · [Changelog](CHANGELOG.md) · [Report an issue](https://github.com/Shanlayz/no-member-accessories-sunbird/issues)

## Update from v0.1.0

If you installed Lite from the [community catalog](https://github.com/Shanlayz/sunbird-plugins), open **Settings → Sunbird**, choose **Check for Updates**, then **Apply Updates**. Review the two new [Discord API permissions](#permissions) and choose **Allow and Update** to proceed. Quit Phoenix from the system tray and reopen it. Your five switches carry over.

If you installed by URL or file, choose **Install** on the community catalog entry to switch to catalog updates, or repeat the [direct installation](#direct-installation) below. Adding the repository alone leaves the update source unchanged.

## Install from the catalog

1. Open **Settings → Sunbird → Plugin Catalog → Add Repository**.
2. Enter `Shanlayz/sunbird-plugins`. Skip this step if the repository is already listed.
3. Find **No Member Accessories Lite** under that repository and select **Install**.
4. Enable it under **Sunbird → Plugins**. Quit Phoenix completely and reopen it so Lite can filter the initial member data.

### Direct installation

Open **Settings → Sunbird → Plugins → Install from URL** and paste:

```text
https://raw.githubusercontent.com/Shanlayz/no-member-accessories-sunbird/v0.2.0/no-member-accessories-lite/dist/no-member-accessories-lite.wasm
```

For offline installation, download [no-member-accessories-lite.wasm](https://github.com/Shanlayz/no-member-accessories-sunbird/releases/download/v0.2.0/no-member-accessories-lite.wasm) and choose **Install from File**. Enable the plugin and restart Phoenix. URL and file installs require manual updates.

## Choose what to hide

Open the gear beside **No Member Accessories Lite**. All five switches start on for a fresh install.

| Switch | What it filters |
| --- | --- |
| Remove nameplates | Nameplate backgrounds, keeping other collectibles |
| Remove clan tags | Server tags and their badges beside usernames |
| Remove avatar decorations | Frames and overlays around avatars |
| Remove display-name styles | Custom fonts, colors and name effects |
| Remove profile-theme effects | Profile theme colors and animated effects |

Changes apply to incoming data. Restart Phoenix to refresh existing views. Turning off all five switches stops Lite from listening to events and responses. The optional CSS below is independent.

## Check that filtering is active

After a restart, open a server member list, a DM and a decorated profile. Select **Show filter activity** in the plugin settings. It counts gateway updates and API responses changed since Lite started. One update can contain many members. A zero count means Lite has yet to change a matching value on that path.

The packaged component passed Sunbird's runtime tests with synthetic data and event lists from two Windows Phoenix builds. **Live rendering on v0.9.0 is still unverified.** Some cached cosmetics can remain visible, especially on large accounts: desktop Sunbird skips startup `READY` rewrites over 2 MiB and passes `READY_SUPPLEMENTAL` through unchanged.

If something still appears, turn off overlapping plugins such as **No Profile Themes** and the [older JavaScript edition](no-member-accessories.js), then restart. When reporting a problem, include your Sunbird and Phoenix versions, the affected view, your switches and the two counts. Leave out private messages and account data.

## Optional visual fallback

Two CSS rules hide **avatar decorations and DM nameplates**. They worked in an earlier Windows test. Lite leaves your theme untouched unless you apply the rules yourself.

- **Already using a custom theme?** Select **Copy theme CSS** in Lite's settings. Under **Sunbird → Themes**, select **Edit** on your active custom theme, append the rules and save. The button copies only the rules for the two corresponding switches that are on.
- **Using the default appearance?** Under **Sunbird → Themes → Install from URL**, paste the link below and enable the imported theme. Sunbird displays one theme at a time. The standalone file contains both rules.

```text
https://raw.githubusercontent.com/Shanlayz/no-member-accessories-sunbird/v0.2.0/no-member-accessories-lite/accessories.theme.css
```

To undo the CSS, remove the pasted rules or disable the standalone theme. If MonoFit keeps an old layout on screen, turn off its **Enable live layout** switch and reload your theme.

## Permissions

Sunbird lists **Gateway events** and **Event rewrites** for filtering updates. Version 0.2.0 adds **Discord API reads** and **Discord API writes** because Sunbird uses those permissions for response interception. These permissions are broad. This build only filters selected successful GET responses already requested by Phoenix. It sends no requests, changes no outgoing messages and logs no message or profile content.

## Development

See the [build and test guide](no-member-accessories-lite/README.md) for the pinned SDK, filtering scope, runtime tests and verification checklist. The [release](https://github.com/Shanlayz/no-member-accessories-sunbird/releases/tag/v0.2.0) includes the WASM, SHA-256 and optional CSS.

[GPL-3.0-or-later](LICENSE)
