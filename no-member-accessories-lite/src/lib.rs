#[cfg(target_arch = "wasm32")] use std::cell::RefCell;

#[cfg(target_arch = "wasm32")]
use exports::sunbird::plugin::rewrite_handler;
#[cfg(target_arch = "wasm32")]
use sunbird::plugin::{
   gateway::{
      Filter,
      Payload,
      Subscription,
   },
   json::Value,
   rewrite::intercept,
};

#[cfg_attr(target_arch = "wasm32", derive(sunbird_sdk::Settings))]
struct Options {
   #[cfg_attr(
      target_arch = "wasm32",
      setting(key = "nameplates", title = "Remove nameplates", default = true)
   )]
   nameplates:         bool,
   #[cfg_attr(
      target_arch = "wasm32",
      setting(key = "clanTags", title = "Remove clan tags", default = true)
   )]
   clan_tags:          bool,
   #[cfg_attr(
      target_arch = "wasm32",
      setting(
         key = "avatarDecorations",
         title = "Remove avatar decorations",
         default = true
      )
   )]
   avatar_decorations: bool,
   #[cfg_attr(
      target_arch = "wasm32",
      setting(
         key = "nameStyles",
         title = "Remove display-name styles",
         default = true
      )
   )]
   name_styles:        bool,
   #[cfg_attr(
      target_arch = "wasm32",
      setting(
         key = "profileThemes",
         title = "Remove profile-theme effects",
         default = true
      )
   )]
   profile_themes:     bool,
}

#[cfg(target_arch = "wasm32")]
#[derive(Clone, Copy, PartialEq, Eq, sunbird_sdk::Tag)]
enum Hook {
   Rewrite,
}

const EVENTS: [&str; 10] = [
   "READY_SUPPLEMENTAL",
   "INITIAL_GUILD",
   "GUILD_CREATE",
   "GUILD_MEMBER_ADD",
   "GUILD_MEMBER_UPDATE",
   "GUILD_MEMBERS_CHUNK",
   "GUILD_MEMBER_LIST_UPDATE",
   "PRESENCE_UPDATE",
   "PRESENCES_REPLACE",
   "THREAD_MEMBERS_UPDATE",
];

#[cfg(target_arch = "wasm32")]
thread_local! {
   static HOOKS: RefCell<Vec<Subscription>> = const { RefCell::new(Vec::new()) };
}

fn selected_fields(options: &Options) -> Vec<String> {
   let mut fields = Vec::with_capacity(7);
   if options.nameplates {
      fields.push("collectibles".to_owned());
      fields.push("nameplate".to_owned());
   }
   if options.clan_tags {
      fields.push("primary_guild".to_owned());
   }
   if options.avatar_decorations {
      fields.push("avatar_decoration_data".to_owned());
   }
   if options.name_styles {
      fields.push("display_name_styles".to_owned());
   }
   if options.profile_themes {
      fields.push("theme_colors".to_owned());
      fields.push("profile_effect".to_owned());
   }
   fields
}

#[cfg(target_arch = "wasm32")]
fn strip(json: &Value) {
   json.remove_deep(&selected_fields(&Options::load()), None);
}

#[cfg(target_arch = "wasm32")]
struct NoMemberAccessoriesLite;

#[cfg(target_arch = "wasm32")]
#[sunbird_sdk::plugin(
   platform: "windows-x86_64",
   grants: [rewrite],
   restart: true,
   description: "Removes member personalization with low-overhead Rust/WebAssembly hooks",
   version: "0.1.0",
   author: "Shanlayz",
   tags: Hook,
   settings: Options,
)]
impl Plugin for NoMemberAccessoriesLite {
   async fn init() -> Result<(), String> {
      let all = Filter {
         channel: None,
         guild:   None,
         author:  None,
      };
      let mut hooks = Vec::new();
      for name in EVENTS {
         hooks.push(intercept(Hook::Rewrite.into(), name, all)?);
      }
      HOOKS.set(hooks);
      Ok(())
   }

   fn rewrite(_tag: Hook, payload: &Payload) -> rewrite_handler::Verdict {
      strip(&payload.json());
      rewrite_handler::Verdict::Keep
   }
}

#[cfg(test)]
mod tests {
   use super::*;

   fn all_options() -> Options {
      Options {
         nameplates:         true,
         clan_tags:          true,
         avatar_decorations: true,
         name_styles:        true,
         profile_themes:     true,
      }
   }

   #[test]
   fn selects_every_accessory_field_once() {
      assert_eq!(selected_fields(&all_options()), [
         "collectibles",
         "nameplate",
         "primary_guild",
         "avatar_decoration_data",
         "display_name_styles",
         "theme_colors",
         "profile_effect",
      ]);
   }

   #[test]
   fn independent_switches_control_only_their_fields() {
      let options = Options {
         nameplates: false,
         clan_tags: false,
         ..all_options()
      };
      assert_eq!(selected_fields(&options), [
         "avatar_decoration_data",
         "display_name_styles",
         "theme_colors",
         "profile_effect",
      ]);
   }

   #[test]
   fn lite_scope_excludes_messages_and_rest_work() {
      assert_eq!(EVENTS.len(), 10);
      assert!(EVENTS.contains(&"READY_SUPPLEMENTAL"));
      assert!(EVENTS.contains(&"INITIAL_GUILD"));
      assert!(EVENTS.contains(&"GUILD_CREATE"));
      assert!(EVENTS.contains(&"GUILD_MEMBERS_CHUNK"));
      assert!(EVENTS.contains(&"GUILD_MEMBER_LIST_UPDATE"));
      assert!(!EVENTS.contains(&"MESSAGE_CREATE"));
      assert!(!EVENTS.contains(&"MESSAGE_UPDATE"));
   }
}
