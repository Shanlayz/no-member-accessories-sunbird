//! Cached-author refresh runs in its own process, like every harness runtime.
mod no_member_accessories_lite {
   use plugin_harness::{
      Event,
      Message,
      scenario,
   };

   scenario!(
      cached_authors_are_refreshed_without_replaying_message_content,
      |app| {
         let person = app.user();
         app.cache_message(
            &Message::new(900)
               .by(person.id())
               .decorated()
               .saying("private sentinel text"),
         );
         app.setting("refresh").press();
         let update = app.edited().expect("the cached author is refreshed");
         assert!(
            app.decorations(phoenix_runtime::Decoration::MemberName, person.id())
               .is_empty()
         );
         assert!(!update.decorated());
         assert_eq!(update.content(), "");
         assert_eq!(update.channel_id(), Some(1));

         app.cache_message(
            &Message::new(901)
               .by(person.id())
               .decorated()
               .saying("automatic sentinel"),
         );
         app.setting("refresh").press();
         let repeated = app.edited().expect("a repeated manual refresh works");
         assert!(!repeated.decorated());
         assert_eq!(repeated.content(), "");
         assert_eq!(repeated.channel_id(), Some(1));

         app.cache_message(
            &Message::new(902)
               .by(person.id())
               .decorated()
               .saying("switch-change sentinel"),
         );
         app.setting("nameStyles").switch(false);
         let from_switch = app
            .edited()
            .expect("a switch change refreshes cached users");
         assert!(!from_switch.decorated());
         assert_eq!(from_switch.content(), "");
         assert_eq!(from_switch.channel_id(), Some(1));
         app.setting("nameStyles").switch(true);

         app.cache_message(
            &Message::new(903)
               .by(person.id())
               .decorated()
               .saying("event retry sentinel"),
         );
         app.gateway_json(
            Event::GuildMemberUpdate,
            &serde_json::json!({
               "user":{"id":person.id().to_string(),"username":"someone"}
            })
            .to_string(),
         );
         let from_event = app.edited().expect("a member event retries a refresh");
         assert!(!from_event.decorated());
         assert_eq!(from_event.content(), "");
         assert_eq!(from_event.channel_id(), Some(1));
      }
   );

   scenario!(
      member_list_refresh_invalidates_observed_list_ranges,
      |app| {
         app.test_clear_taken();
         let guild_str = app.server().id().to_string();
         let sync = serde_json::json!({
            "id": "all",
            "guild_id": guild_str,
            "member_count": 500,
            "online_count": 100,
            "groups": [],
            "ops": [{
               "op": "SYNC",
               "range": [0, 0],
               "items": [{
                  "member": {
                     "user": {
                        "id": app.me().to_string(),
                        "username": "cachedperson",
                        "primary_guild": {"tag": "CLAN", "identity_enabled": true}
                     },
                     "nick": "CachedNick",
                     "roles": [],
                     "guild_id": guild_str
                  }
               }]
            }]
         });
         assert!(
            app.test_gateway_named("GUILD_MEMBER_LIST_UPDATE", &sync.to_string()),
            "build accepts GUILD_MEMBER_LIST_UPDATE"
         );
         app.test_clear_taken();

         app.setting("refresh").press();
         let mut seen_invalidate = false;
         for _ in 0..4 {
            for value in app.test_flush_taken() {
               if let Some(ops) = value.get("ops") {
                  assert_eq!(value.get("id").and_then(|v| v.as_str()), Some("all"));
                  assert_eq!(
                     value.get("guild_id").and_then(|v| v.as_str()),
                     Some(guild_str.as_str())
                  );
                  let op = &ops[0];
                  assert_eq!(op.get("op").and_then(|v| v.as_str()), Some("INVALIDATE"));
                  assert_eq!(op.get("range"), Some(&serde_json::json!([0, 2000])));
                  seen_invalidate = true;
               }
            }
            if seen_invalidate {
               break;
            }
         }
         assert!(
            seen_invalidate,
            "local GUILD_MEMBER_LIST_UPDATE INVALIDATE was delivered"
         );

         for key in [
            "nameplates",
            "clanTags",
            "avatarDecorations",
            "nameStyles",
            "profileThemes",
         ] {
            app.setting(key).switch(false);
         }
         app.test_clear_taken();
         app.setting("refresh").press();
         let after_off = app.test_flush_taken();
         assert!(
            after_off.iter().all(|v| v.get("ops").is_none()),
            "no INVALIDATE once all cosmetic switches are off"
         );
      }
   );
}
