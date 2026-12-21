const assert = require("node:assert/strict");
const { readFileSync } = require("node:fs");
const { test } = require("node:test");
const vm = require("node:vm");

const pluginPath = new URL("../no-member-accessories.js", `file://${__filename}`);

function harness() {
   const hooks = new Map();
   const responseHooks = [];
   const values = {};
   const logs = [];

   const phoenix = {
      settings: {
         define(schema) {
            for (const [key, spec] of Object.entries(schema)) {
               if ("default" in spec) values[key] = spec.default;
            }
            return values;
         },
         requestRestart() {},
      },
      gateway: {},
      hook(signal, handlers) {
         hooks.set(signal, handlers);
      },
      discord: {
         onResponse(filter, handler) {
            responseHooks.push({ filter, handler });
         },
      },
      log: {
         debug(...args) { logs.push(["debug", ...args]); },
         info(...args) { logs.push(["info", ...args]); },
         warn(...args) { logs.push(["warn", ...args]); },
         error(...args) { logs.push(["error", ...args]); },
      },
   };

   for (const name of [
      "ready", "readySupplemental", "initialGuild", "guildCreate",
      "messageCreate", "messageUpdate", "guildMemberAdd", "guildMemberUpdate",
      "guildMembersChunk", "guildMemberListUpdate", "presenceUpdate",
      "presencesReplace", "threadMembersUpdate", "channelCreate",
      "relationshipAdd", "relationshipUpdate", "voiceStateUpdate", "callCreate",
   ]) {
      phoenix.gateway[name] = { name };
   }

   const context = vm.createContext({ phoenix });
   vm.runInContext(`${pluginSource()}\nglobalThis.__test = { strip: typeof strip === "function" ? strip : null, ACCESSORIES: typeof ACCESSORIES === "undefined" ? null : ACCESSORIES };`, context);

   function before(name, payload) {
      const signal = phoenix.gateway[name];
      const handlers = hooks.get(signal);
      assert.ok(handlers?.before, `Missing before hook for ${name}`);
      assert.equal(handlers.after, undefined);
      return handlers.before(payload);
   }

   return { api: context.__test, settings: values, before, responseHooks, logs, hooks };
}

function pluginSource() {
   return readFileSync(pluginPath, "utf8");
}

function decoratedUser() {
   return {
      id: "1",
      username: "Plain Name",
      avatar_decoration_data: { asset: "animated-frame" },
      collectibles: { nameplate: { asset: "animated-nameplate" } },
      display_name_styles: { font_id: 2, effect_id: 3, colors: [1, 2] },
      primary_guild: { identity_enabled: true, tag: "CLAN", badge: "badge" },
      theme_colors: [10, 20],
      profile_effect: { effect: "sparkles" },
      public_flags: 64,
   };
}

test("every accessory category is enabled by default", () => {
   const app = harness();
   for (const key of ["nameplates", "clanTags", "avatarDecorations", "nameStyles", "profileThemes"]) {
      assert.equal(app.settings[key], true, key);
   }
});

test("removes all personalization while preserving identity and normal user data", () => {
   const app = harness();
   const user = decoratedUser();
   app.api.strip(user);
   assert.deepEqual(Object.keys(user).sort(), ["id", "public_flags", "username"].sort());
});

test("cleans nested guild members without removing roles, presence or platform indicators", () => {
   const app = harness();
   const payload = {
      guild_id: "guild",
      members: [{
         user: decoratedUser(),
         roles: ["moderator"],
         avatar_decoration_data: { asset: "member-frame" },
         collectibles: { nameplate: { asset: "member-nameplate" } },
         display_name_styles: { font_id: 4 },
      }],
      presence: { status: "dnd", client_status: { desktop: "online", mobile: "dnd" } },
   };
   app.api.strip(payload);
   assert.deepEqual(Object.keys(payload.members[0].user).sort(), ["id", "public_flags", "username"].sort());
   assert.deepEqual(Object.keys(payload.members[0]).sort(), ["roles", "user"].sort());
   assert.deepEqual(payload.presence, {
      status: "dnd",
      client_status: { desktop: "online", mobile: "dnd" },
   });
});

test("each category can be retained independently", () => {
   const app = harness();
   app.settings.nameplates = false;
   app.settings.clanTags = false;
   const user = decoratedUser();
   app.api.strip(user);
   assert.deepEqual(user.collectibles, { nameplate: { asset: "animated-nameplate" } });
   assert.equal(user.primary_guild.tag, "CLAN");
   assert.equal(user.avatar_decoration_data, undefined);
   assert.equal(user.display_name_styles, undefined);
   assert.equal(user.theme_colors, undefined);
   assert.equal(user.profile_effect, undefined);
});

test("gateway hooks mutate events before Phoenix handles them", () => {
   const app = harness();
   const payload = { author: decoratedUser(), content: "ordinary message text" };
   const result = app.before("messageCreate", payload);
   assert.equal(result, undefined, "Mutation should pass the original payload through");
   assert.equal(payload.author.primary_guild, undefined);
   assert.equal(payload.author.collectibles, undefined);
   assert.equal(payload.content, "ordinary message text");
});

test("REST response hooks clean cached profile and message data", () => {
   const app = harness();
   assert.ok(app.responseHooks.length >= 3);
   const payload = { user: decoratedUser() };
   const result = app.responseHooks[0].handler({
      body: JSON.stringify(payload),
      json() { return payload; },
   });
   assert.equal(result.body.user.avatar_decoration_data, undefined);
   assert.equal(result.body.user.primary_guild, undefined);
});

test("invalid REST JSON is passed through unchanged", () => {
   const app = harness();
   const response = { body: "not-json", json() { return null; } };
   assert.equal(app.responseHooks[0].handler(response), undefined);
});
