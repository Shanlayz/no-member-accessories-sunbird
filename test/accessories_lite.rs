//! Runs as an integration test of Sunbird's plugin-harness crate. Each test
//! executable gets one runtime, starting the real packaged component once.
use phoenix_runtime::{
   Chosen,
   PluginState,
   discord,
   gateway,
   press,
   set_setting,
};
use plugin_harness::{
   Host,
   Paths,
   Session,
};
use serde_json::{
   Value,
   json,
};

const PLUGIN: &str = "no-member-accessories-lite";
const PROFILE: &str = "/users/42/profile?guild_id=123&with_mutual_guilds=true";

fn user() -> Value {
   json!({
      "id":"42", "username":"example", "global_name":"Example", "avatar":"face",
      "banner":"banner", "accent_color":123, "public_flags":64,
      "primary_guild":{"tag":"TAG","identity_enabled":true,"identity_guild_id":"123"},
      "clan":{"tag":"TAG"},
      "avatar_decoration_data":{"asset":"a_frame","sku_id":"34","expires_at":null},
      "collectibles":{"nameplate":{"asset":"plate","sku_id":"12"},"other":{"id":"56"}},
      "nameplate_sku_id":"12", "avatar_decoration_sku_id":"34",
      "display_name_styles":{"font_id":1,"effect_id":2,"colors":[11,22]},
      "display_name_font_id":1, "display_name_effect_id":2, "display_name_colors":[11,22]
   })
}

fn clean_user() -> Value {
   json!({
      "id":"42", "username":"example", "global_name":"Example", "avatar":"face",
      "banner":"banner", "accent_color":123, "public_flags":64,
      "primary_guild":{"identity_enabled":false},
      "clan":null, "avatar_decoration_data":null,
      "collectibles":{"nameplate":null,"other":{"id":"56"}},
      "nameplate_sku_id":null, "avatar_decoration_sku_id":null,
      "display_name_styles":null, "display_name_font_id":null,
      "display_name_effect_id":null, "display_name_colors":null
   })
}

fn frame(session: &Session, event: &str, data: &Value) -> Value {
   assert!(
      session
         .receive(&json!({"t":event,"d":data}).to_string())
         .unwrap(),
      "{event}"
   );
   serde_json::from_str(&session.taken().expect("gateway payload")).unwrap()
}

fn reply(path: &str, status: i32, body: &[u8]) -> Vec<u8> {
   let watch = discord::watch_response("GET", &format!("https://discord.com/api/v9{path}"))
      .unwrap_or_else(|| panic!("missing GET response hook for {path}"));
   let (received, body) = discord::run_response_hooks(watch, status, body.to_vec());
   assert_eq!(received, status);
   body
}

fn get(path: &str, body: &Value) -> Value {
   serde_json::from_slice(&reply(path, 200, &serde_json::to_vec(body).unwrap())).unwrap()
}

fn switch(session: &Session, key: &str, on: bool) {
   set_setting(PLUGIN, key, Chosen::Switch(on));
   session.wait().unwrap();
}

fn startup() {
   // Desktop READY uses gateway::intercept directly, bypassing normal dispatch.
   let event = gateway::event("READY").unwrap();
   let data = |person: Value| {
      json!({
         "user":person, "users":[person], "relationships":[{"user":person}],
         "private_channels":[{"recipients":[person]}],
         "guilds":[{"clan":{"tag":"guild-level"},"members":[{"nick":"nick","user":person,"roles":["5"]}],
                    "roles":[{"name":"special","nameplate":"unrelated"}]}],
         "merged_members":[[{"user":person,"user_id":"42"}]],
         "user_settings":{"display_name_styles":true}
      })
   };
   let text = gateway::intercept(event, &data(user()).to_string()).expect("READY rewrite");
   assert_eq!(
      serde_json::from_str::<Value>(&text).unwrap(),
      data(clean_user())
   );
   assert!(
      gateway::intercept(event, &text).is_none(),
      "a second pass must be a no-op"
   );
   assert!(gateway::intercept(event, r#"{"user":{"id":"1"}}"#).is_none());
}

// A large READY bypasses Session::taken's 64 KiB recording buffer. Use the
// desktop path and a release build of the host for its blocking time budget.
#[cfg(not(debug_assertions))]
fn bulk() {
   for (event, data, last) in [
      (
         "READY",
         json!({"users":vec![user(); 3500]}),
         "/users/3499/primary_guild",
      ),
      (
         "GUILD_MEMBERS_CHUNK",
         json!({"members":vec![json!({"user":user(),"nick":"guild","roles":["1"]});1000]}),
         "/members/999/user/primary_guild",
      ),
      (
         "READY",
         json!({"guilds":vec![json!({"channels":vec![json!({"type":0,"name":"general","id":"1234"});80]});150],
            "users":[user()]}),
         "/users/0/primary_guild",
      ),
      (
         "READY",
         json!({"users":vec![json!({"id":"123456789012345678","username":"user","primary_guild":{"tag":"G"}});24000]}),
         "/users/23999/primary_guild",
      ),
   ] {
      let input = data.to_string();
      assert!(input.len() < 2 * 1024 * 1024);
      let start = std::time::Instant::now();
      let output = gateway::intercept(gateway::event(event).unwrap(), &input)
         .unwrap_or_else(|| panic!("missing {event} rewrite after {:?}", start.elapsed()));
      eprintln!("{event}: {} bytes in {:?}", input.len(), start.elapsed());
      assert_eq!(
         serde_json::from_str::<Value>(&output)
            .unwrap()
            .pointer(last),
         Some(&json!({"identity_enabled":false})),
         "{event}"
      );
   }
}

fn updates(session: &Session) {
   let member = json!({"user":user(),"nick":"member","roles":["5"],"avatar":"guild-face",
      "avatar_decoration_data":{"asset":"guild"},"collectibles":{"nameplate":{"asset":"plate"}},
      "nameplate_sku_id":"12", "avatar_decoration_sku_id":"34",
      "display_name_styles":{"font_id":3}, "display_name_font_id":3,
      "display_name_effect_id":3, "display_name_colors":[3,4]});
   let clean = json!({"user":clean_user(),"nick":"member","roles":["5"],"avatar":"guild-face",
      "avatar_decoration_data":null,"collectibles":{"nameplate":null},
      "nameplate_sku_id":null, "avatar_decoration_sku_id":null,
      "display_name_styles":null, "display_name_font_id":null,
      "display_name_effect_id":null, "display_name_colors":null});
   for event in ["GUILD_MEMBER_ADD", "GUILD_MEMBER_UPDATE"] {
      assert_eq!(frame(session, event, &member), clean, "{event}");
   }
   for event in [
      "GUILD_CREATE",
      "INITIAL_GUILD",
      "GUILD_MEMBERS_CHUNK",
      "THREAD_MEMBER_LIST_UPDATE",
      "PASSIVE_UPDATE_V2",
   ] {
      assert_eq!(
         frame(session, event, &json!({"members":[member]})),
         json!({"members":[clean]}),
         "{event}"
      );
   }
   let list = |member: &Value| {
      json!({"ops":[
         {"op":"SYNC","items":[{"group":{"id":"online"}},{"member":member}]},
         {"op":"UPDATE","item":{"member":member}}
      ]})
   };
   assert_eq!(
      frame(session, "GUILD_MEMBER_LIST_UPDATE", &list(&member)),
      list(&clean)
   );
   let with_presence = |person: &Value, nameplate: Value| {
      json!({"ops":[{"op":"UPDATE","item":{"member":person,"presence":{
         "nameplate_sku_id":nameplate,"avatar_decoration_sku_id":"34",
         "display_name_font_id":3,"display_name_effect_id":3,"display_name_colors":[3,4],
         "status":"online","client_status":{"desktop":"online"}
      }}}]})
   };
   let mut expected_presence = with_presence(&clean, Value::Null);
   for key in [
      "avatar_decoration_sku_id",
      "display_name_font_id",
      "display_name_effect_id",
      "display_name_colors",
   ] {
      expected_presence["ops"][0]["item"]["presence"][key] = Value::Null;
   }
   assert_eq!(
      frame(
         session,
         "GUILD_MEMBER_LIST_UPDATE",
         &with_presence(&member, json!("12"))
      ),
      expected_presence
   );
   for event in [
      "PRESENCE_UPDATE",
      "RELATIONSHIP_ADD",
      "RELATIONSHIP_UPDATE",
      "CHANNEL_RECIPIENT_ADD",
   ] {
      let data = |person: Value| json!({"user":person,"status":"online"});
      assert_eq!(
         frame(session, event, &data(user())),
         data(clean_user()),
         "{event}"
      );
   }
   assert_eq!(frame(session, "USER_UPDATE", &user()), clean_user());
   let presence = |person: Value| json!([{"user":person,"status":"idle"}]);
   assert_eq!(
      frame(session, "PRESENCES_REPLACE", &presence(user())),
      presence(clean_user())
   );
   for event in ["CHANNEL_CREATE", "CHANNEL_UPDATE"] {
      assert_eq!(
         frame(session, event, &json!({"recipients":[user()]})),
         json!({"recipients":[clean_user()]}),
         "{event}"
      );
   }
   for event in [
      "VOICE_STATE_UPDATE",
      "THREAD_MEMBER_UPDATE",
      "MESSAGE_REACTION_ADD",
   ] {
      assert_eq!(
         frame(session, event, &json!({"member":member})),
         json!({"member":clean}),
         "{event}"
      );
   }
   let thread = |member: &Value| json!({"added_members":[{"member":member}]});
   assert_eq!(
      frame(session, "THREAD_MEMBERS_UPDATE", &thread(&member)),
      thread(&clean)
   );
   let batch = |member: &Value| json!({"voice_states":[{"member":member}]});
   assert_eq!(
      frame(session, "CALL_CREATE", &batch(&member)),
      batch(&clean)
   );
   assert_eq!(
      frame(session, "VOICE_STATE_UPDATE_BATCH", &batch(&member)),
      batch(&clean)
   );
   let message = |person: Value| {
      json!({
         "id":"9223372036854775807","channel_id":"123","author":person,"mentions":[person],
      "referenced_message":{"author":person},"message_snapshots":[{"message":{"author":person}}],
      "interaction_metadata":{"user":person},"resolved":{"users":{"42":person},"members":{"42":{"user":person}}},
         "content":"literal \"primary_guild\": {\"tag\":\"OK\"} 😃",
         "embeds":[{"author":{"name":"unchanged"},"nameplate":"not a user"}],
         "attachments":[{"id":"999","filename":"avatar_decoration_data.png"}]
      })
   };
   for event in ["MESSAGE_CREATE", "MESSAGE_UPDATE"] {
      assert_eq!(
         frame(session, event, &message(user())),
         message(clean_user()),
         "{event}"
      );
   }
   assert_eq!(
      frame(
         session,
         "LAST_MESSAGES",
         &json!({"messages":[message(user())]})
      ),
      json!({"messages":[message(clean_user())]})
   );
   let untouched = json!({"id":"5","content":"hi","member":{"avatar_decoration_data":null}});
   assert_eq!(frame(session, "MESSAGE_UPDATE", &untouched), untouched);
}

fn responses() {
   for (path, source, expected) in [
      (
         "/channels/123/messages?limit=50",
         json!([{"author":user()}]),
         json!([{"author":clean_user()}]),
      ),
      (
         "/channels/123/messages/456",
         json!({"author":user()}),
         json!({"author":clean_user()}),
      ),
      (
         "/guilds/123/messages/search?content=test",
         json!({"messages":[[{"author":user()}]]}),
         json!({"messages":[[{"author":clean_user()}]]}),
      ),
      (
         "/channels/123/pins",
         json!([{"author":user()}]),
         json!([{"author":clean_user()}]),
      ),
      (
         "/channels/123/messages/pins",
         json!({"items":[{"message":{"author":user()}}]}),
         json!({"items":[{"message":{"author":clean_user()}}]}),
      ),
      (
         "/users/@me/relationships",
         json!([{"user":user()}]),
         json!([{"user":clean_user()}]),
      ),
      (
         "/users/@me/channels",
         json!([{"recipients":[user()]}]),
         json!([{"recipients":[clean_user()]}]),
      ),
      (
         "/guilds/123/members?limit=5",
         json!([{"user":user()}]),
         json!([{"user":clean_user()}]),
      ),
      (
         "/guilds/123/members/search?query=example",
         json!([{"user":user()}]),
         json!([{"user":clean_user()}]),
      ),
   ] {
      assert_eq!(get(path, &source), expected, "{path}");
   }
   let error = br#"{"user":{"primary_guild":{"tag":"KEEP"}}}"#;
   assert_eq!(reply(PROFILE, 403, error), error);
   for bytes in [b"non-JSON".as_slice(), b"", b"{\"user\": {\"id\": \"17\"}}"] {
      assert_eq!(reply(PROFILE, 200, bytes), bytes);
   }
   let unrelated = br#"{"user":{"primary_guild":{"tag":"KEEP"}}}"#;
   for path in [
      "/channels/123/other",
      "/users/@me/channels/99",
      "/guilds/123/roles",
   ] {
      if discord::watch_response("GET", &format!("https://discord.com/api/v9{path}")).is_some() {
         assert_eq!(reply(path, 200, unrelated), unrelated);
      }
   }
   assert!(discord::matching_request_hooks("GET", PROFILE).is_empty());
   for method in ["POST", "PUT", "PATCH", "DELETE"] {
      assert!(discord::matching_response_hooks(method, PROFILE).is_empty());
      assert!(discord::matching_request_hooks(method, PROFILE).is_empty());
   }
}

fn settings(session: &Session) {
   let source = json!({"user":user(),"user_profile":{"profile_effect":{"id":"1"},"theme_colors":[123,456],"bio":"hi"},
      "guild_member_profile":{"theme_colors":[1,2],"profile_effect":{"id":"2"},"banner":"banner"}});
   let filtered = json!({"user":clean_user(),"user_profile":{"profile_effect":null,"theme_colors":null,"bio":"hi"},
      "guild_member_profile":{"theme_colors":null,"profile_effect":null,"banner":"banner"}});
   assert_eq!(get(PROFILE, &source), filtered);
   let categories: [(&str, &[&str]); 5] = [
      ("clanTags", &["/user/primary_guild", "/user/clan"]),
      ("nameplates", &[
         "/user/collectibles/nameplate",
         "/user/nameplate_sku_id",
      ]),
      ("avatarDecorations", &[
         "/user/avatar_decoration_data",
         "/user/avatar_decoration_sku_id",
      ]),
      ("nameStyles", &[
         "/user/display_name_styles",
         "/user/display_name_font_id",
         "/user/display_name_effect_id",
         "/user/display_name_colors",
      ]),
      ("profileThemes", &[
         "/user_profile/profile_effect",
         "/user_profile/theme_colors",
         "/guild_member_profile/profile_effect",
         "/guild_member_profile/theme_colors",
      ]),
   ];
   for (key, paths) in categories {
      switch(session, key, false);
      let mut expected = filtered.clone();
      for path in paths {
         *expected.pointer_mut(path).unwrap() = source.pointer(path).unwrap().clone();
      }
      assert_eq!(get(PROFILE, &source), expected, "{key}");
      assert_eq!(
         frame(session, "USER_UPDATE", &user()),
         expected["user"],
         "{key}"
      );
      switch(session, key, true);
   }
   press(PLUGIN, "copyCss");
   session.wait().unwrap();
   assert!(session.trace().iter().any(|line| {
      line.starts_with("copy ") && line.contains("#dm-plate") && line.contains("#decoration")
   }));
   switch(session, "nameplates", false);
   press(PLUGIN, "copyCss");
   session.wait().unwrap();
   assert!(session.trace().iter().any(|line| {
      line.starts_with("copy ") && !line.contains("#dm-plate") && line.contains("#decoration")
   }));
   press(PLUGIN, "activity");
   session.wait().unwrap();
   assert!(session.trace().iter().any(|line| {
      line.starts_with("toast ")
         && line.contains("gateway")
         && line.contains("API")
         && !line.contains(": 0 gateway")
         && !line.contains(", 0 API")
         && !line.contains("example")
   }));
   for (key, _) in categories {
      switch(session, key, false);
   }
   assert_eq!(frame(session, "USER_UPDATE", &user()), user());
   assert!(discord::matching_response_hooks("GET", PROFILE).is_empty());
   assert!(!gateway::listened(
      gateway::event("MESSAGE_CREATE").unwrap()
   ));
   switch(session, "clanTags", true);
   assert_eq!(
      get(PROFILE, &source)["user"]["primary_guild"]["identity_enabled"],
      false
   );
   assert_eq!(
      frame(session, "USER_UPDATE", &user())["collectibles"],
      user()["collectibles"]
   );
   session.turn(false).unwrap();
   assert!(discord::matching_response_hooks("GET", PROFILE).is_empty());
   assert_eq!(frame(session, "USER_UPDATE", &user()), user());
   session.turn(true).unwrap();
   let restored = frame(session, "USER_UPDATE", &user());
   assert_eq!(restored["primary_guild"]["identity_enabled"], false);
   assert_eq!(
      restored["avatar_decoration_data"],
      user()["avatar_decoration_data"]
   );
}

#[test]
fn windows_component() {
   let host = Host::Windows;
   let session = Session::start(&Paths::from_env(host).unwrap(), host, PLUGIN).unwrap();
   assert!(matches!(session.state().unwrap(), PluginState::On));
   startup();
   #[cfg(not(debug_assertions))]
   bulk();
   updates(&session);
   responses();
   settings(&session);
   assert!(session.kept().is_empty(), "unexpected platform resources");
}
