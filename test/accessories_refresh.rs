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
      member_list_refresh_sends_in_place_updates_without_invalidate,
      |app| {
         app.test_clear_taken();
         let guild_str = app.server().id().to_string();
         let user_a = "123456789012345678";
         let user_b = "223456789012345678";
         // Index 0 is a group header; index 1 is user_a and index 2 is user_b.
         let sync = serde_json::json!({
            "id": "all",
            "guild_id": guild_str,
            "member_count": 500,
            "online_count": 100,
            "groups": [{"id": "online", "count": 10}],
            "ops": [{
               "op": "SYNC",
               "range": [0, 2],
               "items": [
                  {"group": {"id": "online", "count": 10}},
                  {
                     "member": {
                        "user": {
                           "id": user_a,
                           "username": "membera",
                           "primary_guild": {"tag": "CLAN", "identity_enabled": true}
                        },
                        "nick": "NickA",
                        "roles": [],
                        "guild_id": guild_str
                     }
                  },
                  {
                     "member": {
                        "user": {
                           "id": user_b,
                           "username": "memberb",
                           "primary_guild": {"tag": "CLAN", "identity_enabled": true}
                        },
                        "nick": "NickB",
                        "roles": [],
                        "guild_id": guild_str
                     }
                  }
               ]
            }]
         });
         assert!(
            app.test_gateway_named("GUILD_MEMBER_LIST_UPDATE", &sync.to_string()),
            "build accepts GUILD_MEMBER_LIST_UPDATE"
         );

         let collect_list_ops =
            |app: &plugin_harness::App, rounds: usize| -> Vec<serde_json::Value> {
               let mut ops_values = Vec::new();
               for _ in 0..rounds {
                  for value in app.test_flush_taken() {
                     if value.get("ops").is_some() {
                        ops_values.push(value);
                     }
                  }
               }
               ops_values
            };

         let update_ops_of = |frames: &[serde_json::Value]| -> Vec<serde_json::Value> {
            frames
               .iter()
               .flat_map(|v| {
                  v.get("ops")
                     .and_then(|ops| ops.as_array())
                     .into_iter()
                     .flatten()
               })
               .filter(|op| op.get("op").and_then(|v| v.as_str()) == Some("UPDATE"))
               .cloned()
               .collect()
         };

         app.test_clear_taken();
         app.setting("refresh").press();
         let after_refresh = collect_list_ops(app, 8);
         let serialized: Vec<String> = after_refresh.iter().map(|v| v.to_string()).collect();
         assert!(
            serialized.iter().all(|s| !s.contains("INVALIDATE")),
            "never emits INVALIDATE (no skeletons or range invalidation): {serialized:?}"
         );

         let update_ops = update_ops_of(&after_refresh);
         assert!(
            !update_ops.is_empty(),
            "local UPDATE frames are delivered after observed SYNC positions: {serialized:?}"
         );
         let mut seen_indices = std::collections::BTreeSet::new();
         for op in &update_ops {
            let index = op
               .get("index")
               .and_then(|v| v.as_u64())
               .expect("index on UPDATE");
            assert!(
               index == 1 || index == 2,
               "UPDATE targets observed member indices 1 or 2 only, got {index}"
            );
            assert!(op.get("range").is_none(), "UPDATE never carries range");
            let member = op
               .get("item")
               .and_then(|item| item.get("member"))
               .expect("member in item");
            let user = member.get("user").expect("user in member");
            let uid = user
               .get("id")
               .and_then(|v| v.as_str())
               .expect("user id string");
            assert!(
               (index == 1 && uid == user_a) || (index == 2 && uid == user_b),
               "user id at index {index} matches observed SYNC position (got {uid})"
            );
            assert_eq!(
               member.get("nick").and_then(|v| v.as_str()),
               if index == 1 {
                  Some("NickA")
               } else {
                  Some("NickB")
               },
               "nickname preserved"
            );
            assert_eq!(
               user
                  .get("primary_guild")
                  .and_then(|pg| pg.get("identity_enabled"))
                  .and_then(|v| v.as_bool()),
               Some(false),
               "clan tag disabled on UPDATE item"
            );
            seen_indices.insert(index);
         }
         assert!(
            seen_indices.contains(&1) && seen_indices.contains(&2),
            "both observed member positions updated: {seen_indices:?}"
         );
         for outer in &after_refresh {
            assert!(
               outer.get("groups").is_none(),
               "groups omitted so group counts stay intact"
            );
            assert!(outer.get("member_count").is_none(), "member_count omitted");
         }

         // Position-shifting INSERT from Discord drops position knowledge until
         // a fresh SYNC.
         let insert_frame = serde_json::json!({
            "id": "all",
            "guild_id": guild_str,
            "ops": [{
               "op": "INSERT",
               "index": 1,
               "item": {"member": {"user": {"id": "323456789012345678", "username": "inserted"}}}
            }]
         });
         assert!(app.test_gateway_named("GUILD_MEMBER_LIST_UPDATE", &insert_frame.to_string()));
         app.test_clear_taken();
         app.setting("refresh").press();
         let after_insert = collect_list_ops(app, 8);
         let insert_updates = update_ops_of(&after_insert);
         assert!(
            insert_updates.is_empty(),
            "no UPDATE from stale positions after INSERT shift: {insert_updates:?}"
         );
         assert!(
            after_insert
               .iter()
               .all(|v| !v.to_string().contains("INVALIDATE"))
         );

         // Fresh SYNC re-establishes positions and updates resume without
         // INVALIDATE.
         assert!(app.test_gateway_named("GUILD_MEMBER_LIST_UPDATE", &sync.to_string()));
         app.test_clear_taken();
         app.setting("refresh").press();
         let after_resync = collect_list_ops(app, 8);
         assert!(
            !update_ops_of(&after_resync).is_empty(),
            "UPDATE resumes after fresh SYNC re-establishes positions"
         );
         assert!(
            after_resync
               .iter()
               .all(|v| !v.to_string().contains("INVALIDATE")),
            "still no INVALIDATE after resync"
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
         let after_off = collect_list_ops(app, 6);
         assert!(
            after_off.is_empty(),
            "no list UPDATE ops once all cosmetic switches are off: {after_off:?}"
         );
      }
   );
}
