#[cfg(target_arch = "wasm32")]
use std::cell::{
   Cell,
   RefCell,
};

#[cfg(target_arch = "wasm32")]
use exports::sunbird::plugin::rewrite_handler;
#[cfg(target_arch = "wasm32")]
use sunbird::plugin::{
   discord::{
      Endpoint,
      Interceptor,
      Method,
      Pattern,
      Request,
      Response,
      Route,
   },
   discord_write::intercept_responses,
   entities::Body,
   gateway::{
      Filter,
      Payload,
      Subscription,
   },
   log::{
      Level,
      write,
   },
   rewrite::{
      intercept,
      set_raw_json,
   },
   settings::{
      self,
      Spec,
   },
   ui::{
      copy,
      toast,
   },
};
#[cfg(target_arch = "wasm32")] use sunbird_sdk::Api;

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
   Channels,
   Members,
}

// Desktop rewrites READY via the session handler. READY_SUPPLEMENTAL only
// reaches observation hooks, so registering a rewrite there would do nothing.
const EVENTS: &[&str] = &[
   "READY",
   "INITIAL_GUILD",
   "GUILD_CREATE",
   "PASSIVE_UPDATE_V2",
   "GUILD_MEMBER_ADD",
   "GUILD_MEMBER_UPDATE",
   "GUILD_MEMBERS_CHUNK",
   "GUILD_MEMBER_LIST_UPDATE",
   "PRESENCE_UPDATE",
   "PRESENCES_REPLACE",
   "USER_UPDATE",
   "RELATIONSHIP_ADD",
   "RELATIONSHIP_UPDATE",
   "CHANNEL_CREATE",
   "CHANNEL_UPDATE",
   "CHANNEL_RECIPIENT_ADD",
   "MESSAGE_CREATE",
   "MESSAGE_UPDATE",
   "LAST_MESSAGES",
   "MESSAGE_REACTION_ADD",
   "THREAD_MEMBER_UPDATE",
   "THREAD_MEMBERS_UPDATE",
   "THREAD_MEMBER_LIST_UPDATE",
   "VOICE_STATE_UPDATE",
   "VOICE_STATE_UPDATE_BATCH",
   "CALL_CREATE",
];

fn selected_fields(options: &Options) -> Vec<&'static str> {
   let mut fields = Vec::with_capacity(7);
   if options.nameplates {
      fields.push("nameplate");
   }
   if options.clan_tags {
      fields.push("primary_guild");
      fields.push("clan");
   }
   if options.avatar_decorations {
      fields.push("avatar_decoration_data");
   }
   if options.name_styles {
      fields.push("display_name_styles");
   }
   if options.profile_themes {
      fields.push("theme_colors");
      fields.push("profile_effect");
   }
   fields
}

mod filter;

#[cfg(target_arch = "wasm32")]
thread_local! {
   static FILTER: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
   static SUBSCRIPTIONS: RefCell<Vec<Subscription>> = const { RefCell::new(Vec::new()) };
   static RESPONSES: RefCell<Vec<Interceptor>> = const { RefCell::new(Vec::new()) };
   static GATEWAY_EDITS: Cell<u32> = const { Cell::new(0) };
   static API_EDITS: Cell<u32> = const { Cell::new(0) };
}

#[cfg(target_arch = "wasm32")]
fn responses() -> Vec<Interceptor> {
   let watch = |hook: Hook, endpoint| {
      intercept_responses(hook.into(), &Route {
         method: Some(Method::Get),
         endpoint,
      })
   };
   let mut subscriptions: Vec<_> = [
      Api::Profile,
      Api::Messages,
      Api::Message,
      Api::Pins,
      Api::Search,
      Api::Relationships,
   ]
   .into_iter()
   .map(|api| watch(Hook::Rewrite, api.into()))
   .collect();
   for (hook, prefix, suffix) in [
      (Hook::Channels, "/users/@me/channels", "/channels"),
      (Hook::Members, "/guilds/", "/members"),
      (Hook::Members, "/guilds/", "/members/search"),
   ] {
      subscriptions.push(watch(
         hook,
         Endpoint::Path(Pattern {
            prefix: prefix.to_owned(),
            suffix: Some(suffix.to_owned()),
         }),
      ));
   }
   subscriptions
}

#[cfg(target_arch = "wasm32")]
fn configure(options: &Options) -> Result<(), String> {
   let fields = selected_fields(options);
   if fields.is_empty() {
      FILTER.set(Vec::new());
      SUBSCRIPTIONS.set(Vec::new());
      RESPONSES.set(Vec::new());
      return Ok(());
   }
   FILTER.set(fields);
   if SUBSCRIPTIONS.with_borrow(|current| !current.is_empty()) {
      return Ok(());
   }
   let all = Filter {
      channel: None,
      guild:   None,
      author:  None,
   };
   let mut hooks = Vec::new();
   for &name in EVENTS {
      match intercept(Hook::Rewrite.into(), name, all) {
         Ok(subscription) => hooks.push(subscription),
         Err(_) => write(Level::Warn, &format!("Gateway event unavailable: {name}")),
      }
   }
   if hooks.is_empty() {
      return Err("No supported member events on this Discord build".to_owned());
   }
   SUBSCRIPTIONS.set(hooks);
   RESPONSES.set(responses());
   Ok(())
}

#[cfg(target_arch = "wasm32")]
fn strip(text: &str, person: bool) -> Option<String> {
   FILTER.with_borrow(|fields| filter::rewrite(text, fields, person))
}

#[cfg(target_arch = "wasm32")]
fn copy_css() {
   // appearance.theme_css takes ownership of the active desktop theme and
   // clears the saved selection. Leave installing these two rules to the user.
   let options = Options::load();
   let mut css = String::new();
   if options.avatar_decorations {
      css.push_str("#decoration { opacity: 0; width: 0px; height: 0px; }\n");
   }
   if options.nameplates {
      css.push_str("#dm-plate { opacity: 0; display: none; }\n");
   }
   if css.is_empty() {
      toast("Turn on Remove avatar decorations or Remove nameplates first.");
      return;
   }
   copy(&css);
   toast("CSS copied. Append it to your theme and reload the theme.");
}

#[cfg(target_arch = "wasm32")]
struct NoMemberAccessoriesLite;

#[cfg(target_arch = "wasm32")]
#[sunbird_sdk::plugin(
   platform: "windows-x86_64",
   grants: [rewrite, discord_write],
   restart: true,
   description: "Hide selected nameplates, clan tags, avatar decorations, name styles and profile effects locally",
   version: "0.2.0",
   min_sunbird: "2026.12.31.0135",
   author: "Shanlayz",
   tags: Hook,
)]
impl Plugin for NoMemberAccessoriesLite {
   async fn init() -> Result<(), String> {
      let mut specs = Options::specs().to_vec();
      for (key, title, description) in [
         (
            "copyCss",
            "Copy theme CSS",
            "Optional rules for avatar decorations and DM nameplates. Paste into your theme \
             manually.",
         ),
         (
            "activity",
            "Show filter activity",
            "See how many updates changed since the plugin started.",
         ),
      ] {
         specs.push(Spec {
            key:         key.to_owned(),
            title:       title.to_owned(),
            description: Some(description.to_owned()),
            kind:        settings::Kind::Button(None),
         });
      }
      settings::define(&specs);
      configure(&Options::load())
   }

   async fn setting_changed(_key: String, _value: settings::Value) {
      if let Err(error) = configure(&Options::load()) {
         toast(&error);
      }
   }

   async fn setting_pressed(key: String) {
      match key.as_str() {
         "copyCss" => copy_css(),
         "activity" => {
            toast(&format!(
               "Filtered this session: {} gateway updates, {} API responses.",
               GATEWAY_EDITS.get(),
               API_EDITS.get()
            ))
         },
         _ => {},
      }
   }

   fn rewrite(_tag: Hook, payload: &Payload) -> rewrite_handler::Verdict {
      let person = matches!(
         payload.event().as_str(),
         "USER_UPDATE" | "GUILD_MEMBER_ADD" | "GUILD_MEMBER_UPDATE"
      );
      if let Some(text) = strip(&payload.json().to_text(), person)
         && set_raw_json(payload, &text).is_ok()
      {
         GATEWAY_EDITS.set(GATEWAY_EDITS.get().saturating_add(1));
      }
      rewrite_handler::Verdict::Keep
   }

   async fn discord_rewrite_response(
      tag: Hook,
      request: Request,
      status: u16,
      body: &Body,
   ) -> Option<Response> {
      if !(200..300).contains(&status) {
         return None;
      }
      let path = request.path.split('?').next()?;
      match tag {
         Hook::Channels if path != "/users/@me/channels" => return None,
         Hook::Members => {
            let rest = path.strip_prefix("/guilds/")?;
            rest
               .strip_suffix("/search")
               .unwrap_or(rest)
               .strip_suffix("/members")?
               .parse::<u64>()
               .ok()?;
         },
         _ => {},
      }
      let person = tag == Hook::Members || request.endpoint.as_deref() == Some("profile");
      let body = strip(&body.text()?, person)?;
      API_EDITS.set(API_EDITS.get().saturating_add(1));
      Some(Response { status, body })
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
   fn touches_only_cosmetic_values_even_in_escaped_or_formatted_json() {
      let input = r#"{ "z":1.2500e+5, "user": { "primary_\u0067uild": {"tag":"a\\\"}","nested":[{},2]}, "id":18446744073709551615 }, "content":"\"primary_guild\":true" }"#;
      let output = r#"{ "z":1.2500e+5, "user": { "primary_\u0067uild":null, "id":18446744073709551615 }, "content":"\"primary_guild\":true" }"#;
      let fields = selected_fields(&all_options());
      assert_eq!(
         filter::rewrite(input, &fields, false).as_deref(),
         Some(output)
      );
      assert_eq!(filter::rewrite(output, &fields, false), None);
   }

   #[test]
   fn no_partial_edits_on_truncated_input_or_errors() {
      let fields = selected_fields(&all_options());
      for text in [
         r#"{"user":{"primary_guild":{"tag":"X"}},"oops":"#,
         r#"{"user":{"primary_guild":{"tag":"X"}}} trailing"#,
         r#"{"user":{"primary_guild":null}}"#,
         r#"{"embeds":[{"author":{"primary_guild":true}}]}"#,
         r#"{"user_settings":{"display_name_styles":true}}"#,
         "",
      ] {
         assert_eq!(filter::rewrite(text, &fields, false), None, "{text}");
      }
   }

   #[test]
   fn selected_fields_leave_unrelated_collectibles_alone() {
      assert_eq!(selected_fields(&all_options()), [
         "nameplate",
         "primary_guild",
         "clan",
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
   fn hooks_cover_startup_and_later_replacements_once() {
      for required in [
         "READY",
         "INITIAL_GUILD",
         "GUILD_CREATE",
         "GUILD_MEMBERS_CHUNK",
         "GUILD_MEMBER_LIST_UPDATE",
         "USER_UPDATE",
         "MESSAGE_CREATE",
         "MESSAGE_UPDATE",
         "PASSIVE_UPDATE_V2",
         "VOICE_STATE_UPDATE_BATCH",
      ] {
         assert!(EVENTS.contains(&required), "{required}");
      }
      assert!(!EVENTS.contains(&"READY_SUPPLEMENTAL"));
      assert_eq!(
         EVENTS
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
         EVENTS.len()
      );
   }

   #[test]
   fn every_switch_combination_keeps_the_others_independent() {
      let user = r#"{"user":{"primary_guild":{},"clan":{},"avatar_decoration_data":{},"display_name_styles":{},"collectibles":{"nameplate":{},"other":{}},"theme_colors":[1,2],"profile_effect":{}}}"#;
      for mask in 0..32 {
         let options = Options {
            nameplates:         mask & 1 != 0,
            clan_tags:          mask & 2 != 0,
            avatar_decorations: mask & 4 != 0,
            name_styles:        mask & 8 != 0,
            profile_themes:     mask & 16 != 0,
         };
         let fields = selected_fields(&options);
         let changed = filter::rewrite(user, &fields, false);
         assert_eq!(changed.is_some(), mask != 0);
         let result = changed.as_deref().unwrap_or(user);
         assert!(result.contains(r#""other":{}"#));
         for (key, bit) in [
            ("nameplate", 1),
            ("primary_guild", 2),
            ("clan", 2),
            ("avatar_decoration_data", 4),
            ("display_name_styles", 8),
            ("theme_colors", 16),
            ("profile_effect", 16),
         ] {
            assert_eq!(fields.contains(&key), mask & bit != 0);
            assert_eq!(result.contains(&format!("\"{key}\":null")), mask & bit != 0);
         }
         assert_eq!(filter::rewrite(result, &fields, false), None);
         assert_eq!(fields.is_empty(), mask == 0);
      }
   }
}
