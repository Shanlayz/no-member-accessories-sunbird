//! Cached-author refresh runs in its own process, like every harness runtime.
mod no_member_accessories_lite {
   use plugin_harness::{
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
         let from_switch = app.edited().expect("a switch change refreshes cached users");
         assert!(!from_switch.decorated());
         assert_eq!(from_switch.content(), "");
         assert_eq!(from_switch.channel_id(), Some(1));
         app.setting("nameStyles").switch(true);
      }
   );
}
