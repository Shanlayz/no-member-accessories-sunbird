//! Cached-author refresh runs in its own process, like every harness runtime.
mod no_member_accessories_lite {
   use std::time::Duration;

   use plugin_harness::{
      Message,
      scenario,
   };

   fn id_text(value: &serde_json::Value) -> Option<String> {
      value
         .as_str()
         .map(str::to_owned)
         .or_else(|| value.as_u64().map(|n| n.to_string()))
   }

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
      }
   );

   scenario!(
      startup_auto_refreshes_cached_authors_without_manual_press,
      |app| {
         let person = app.user();
         app.cache_message(
            &Message::new(920)
               .by(person.id())
               .decorated()
               .saying("startup auto sentinel"),
         );
         app.test_clear_taken();

         // Never press any button or change any setting: the startup schedule
         // from init() alone must clean this cached author via MESSAGE_UPDATE.
         let person_str = person.id().to_string();
         let mut cleaned = false;
         for _ in 0..40 {
            app.elapse(Duration::from_millis(500));
            let values = app.test_flush_taken();
            for value in &values {
               let text = value.to_string();
               assert!(
                  !text.contains("INVALIDATE"),
                  "startup auto refresh never emits INVALIDATE: {text}"
               );
               assert!(
                  value.get("ops").is_none(),
                  "startup auto refresh never emits member-list ops: {text}"
               );
            }
            for value in &values {
               let is_target = value
                  .get("id")
                  .and_then(id_text)
                  .is_some_and(|id| id == "920");
               let Some(author) = value.get("author") else {
                  continue;
               };
               if !is_target {
                  continue;
               }
               assert_eq!(
                  author.get("id").and_then(id_text).as_deref(),
                  Some(person_str.as_str()),
                  "refreshed author is the cached message author"
               );
               assert!(
                  author
                     .get("avatar_decoration_data")
                     .is_none_or(serde_json::Value::is_null),
                  "cached author's avatar decoration cleared automatically: {author}"
               );
               assert!(
                  value.get("content").is_none_or(|c| c.as_str() == Some("")),
                  "auto refresh never replays message content: {value}"
               );
               cleaned = true;
            }
            if cleaned {
               break;
            }
         }
         assert!(
            cleaned,
            "startup auto refresh cleaned the cached message author without pressing Refresh"
         );
      }
   );
}
