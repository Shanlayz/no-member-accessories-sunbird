// @description Removes nameplates, clan tags, avatar decorations, name styles and profile effects
// @version 0.1.0
// @author Shanlayz
// @platform windows-x86_64
// @permissions gateway discord-read
// @restart true

const ACCESSORIES = {
   nameplates: ["collectibles", "nameplate"],
   clanTags: ["primary_guild"],
   avatarDecorations: ["avatar_decoration_data"],
   nameStyles: ["display_name_styles"],
   profileThemes: ["theme_colors", "profile_effect"],
};

const EVENTS = [
   "ready",
   "readySupplemental",
   "initialGuild",
   "guildCreate",
   "messageCreate",
   "messageUpdate",
   "guildMemberAdd",
   "guildMemberUpdate",
   "guildMembersChunk",
   "guildMemberListUpdate",
   "presenceUpdate",
   "presencesReplace",
   "threadMembersUpdate",
   "channelCreate",
   "relationshipAdd",
   "relationshipUpdate",
   "voiceStateUpdate",
   "callCreate",
];

const settings = phoenix.settings.define({
   notice: {
      type: "notice",
      title: "Remove personalisation, not identity",
      description: "Names, roles, presence and platform indicators stay. Restart after changing these settings so existing data is cleaned too.",
   },
   nameplates: {
      type: "switch",
      title: "Remove nameplates",
      description: "Animated and coloured nameplate backgrounds",
      default: true,
   },
   clanTags: {
      type: "switch",
      title: "Remove clan tags",
      description: "Guild tag text and badges beside names",
      default: true,
   },
   avatarDecorations: {
      type: "switch",
      title: "Remove avatar decorations",
      description: "Animated frames and other avatar accessories",
      default: true,
   },
   nameStyles: {
      type: "switch",
      title: "Remove display-name styles",
      description: "Custom fonts, colours and animated name effects",
      default: true,
   },
   profileThemes: {
      type: "switch",
      title: "Remove profile-theme effects",
      description: "Profile theme colours and animated profile effects",
      default: true,
   },
});

function strip(root) {
   const pending = [root];
   const seen = new Set();
   while (pending.length) {
      const value = pending.pop();
      if (!value || typeof value !== "object" || seen.has(value)) continue;
      seen.add(value);

      for (const [option, fields] of Object.entries(ACCESSORIES)) {
         if (!settings[option]) continue;
         for (const field of fields) delete value[field];
      }
      for (const key of Object.keys(value)) {
         const child = value[key];
         if (child && typeof child === "object") pending.push(child);
      }
   }
   return root;
}

for (const name of EVENTS) {
   const point = phoenix.gateway[name];
   if (!point) continue;
   try {
      phoenix.hook(point, {
         before(payload) {
            strip(payload);
         },
      });
   } catch (error) {
      phoenix.log.debug(`No Member Accessories could not hook ${name}: ${error instanceof Error ? error.message : String(error)}`);
   }
}

function cleanResponse(response) {
   const body = response.json();
   if (!body || typeof body !== "object") return;
   strip(body);
   return { body };
}

for (const pathPrefix of ["/users/", "/guilds/", "/channels/", "/relationships"]) {
   phoenix.discord.onResponse({ pathPrefix }, cleanResponse);
}
