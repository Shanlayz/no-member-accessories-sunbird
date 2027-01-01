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
      subscribe,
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
      Decorator,
      Rendered,
      copy,
      decorate,
      toast,
   },
};
#[cfg(target_arch = "wasm32")]
use sunbird_sdk::{
   Api,
   Decoration,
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
   Channels,
   Members,
   Observe,
   Work,
   Redraw,
}

// Desktop rewrites READY via the session handler. READY_SUPPLEMENTAL only
// reaches observation hooks, so registering a rewrite there would do nothing.
#[cfg(target_arch = "wasm32")]
const OBSERVED: &[&str] = &[
   "GUILD_MEMBER_UPDATE",
   "GUILD_MEMBER_LIST_UPDATE",
   "GUILD_MEMBERS_CHUNK",
];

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

fn member_candidate_query(fields: &[&str]) -> String {
   let mut clauses = Vec::new();
   for (alias, value) in [("m", "m.v"), ("u", "u.v")] {
      for field in fields {
         clauses.push(format!(
            "json_extract(CAST({value} AS TEXT), '$.{field}') IS NOT NULL"
         ));
         if alias == "m" {
            clauses.push(format!(
               "json_extract(CAST(m.v AS TEXT), '$.user.{field}') IS NOT NULL"
            ));
         }
      }
      if fields.contains(&"nameplate") {
         clauses.push(format!(
            "json_extract(CAST({value} AS TEXT), '$.collectibles.nameplate') IS NOT NULL"
         ));
         if alias == "m" {
            clauses.push(
               "json_extract(CAST(m.v AS TEXT), '$.user.collectibles.nameplate') IS NOT NULL"
                  .to_owned(),
            );
         }
      }
   }
   format!(
      "SELECT m.k, CAST(u.v AS TEXT), CAST(m.v AS TEXT) FROM members m LEFT JOIN users u ON \
       substr(m.k, -20) = u.k WHERE {} LIMIT 10000",
      clauses.join(" OR ")
   )
}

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
#[cfg(any(target_arch = "wasm32", test))] mod lists;
#[cfg(target_arch = "wasm32")] mod refresh;

#[cfg(target_arch = "wasm32")]
thread_local! {
   static FILTER: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
   static SUBSCRIPTIONS: RefCell<Vec<Subscription>> = const { RefCell::new(Vec::new()) };
   static RESPONSES: RefCell<Vec<Interceptor>> = const { RefCell::new(Vec::new()) };
   static REDRAW: RefCell<Option<Decorator>> = const { RefCell::new(None) };
   static GATEWAY_EDITS: Cell<u32> = const { Cell::new(0) };
   static API_EDITS: Cell<u32> = const { Cell::new(0) };
   static CATEGORY_EDITS: [Cell<u32>; 5] = const { [const { Cell::new(0) }; 5] };
}

#[cfg(target_arch = "wasm32")]
fn record(changes: [u32; 5]) {
   CATEGORY_EDITS.with(|counts| {
      for (count, changed) in counts.iter().zip(changes) {
         count.set(count.get().saturating_add(changed));
      }
   });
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
   refresh::reset(Hook::Work.into(), false);
   let fields = selected_fields(options);
   if fields.is_empty() {
      FILTER.set(Vec::new());
      SUBSCRIPTIONS.set(Vec::new());
      RESPONSES.set(Vec::new());
      REDRAW.set(None);
      return Ok(());
   }
   FILTER.set(fields);
   install_redraw();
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
   for &name in OBSERVED {
      match subscribe(Hook::Observe.into(), name, all) {
         Ok(subscription) => hooks.push(subscription),
         Err(_) => {
            write(
               Level::Warn,
               &format!("Refresh observer unavailable: {name}"),
            )
         },
      }
   }
   SUBSCRIPTIONS.set(hooks);
   RESPONSES.set(responses());
   Ok(())
}

#[cfg(target_arch = "wasm32")]
fn install_redraw() {
   if REDRAW.with_borrow(|decorator| decorator.is_some()) {
      return;
   }
   match decorate(Hook::Redraw.into(), Decoration::MemberName.name(), -1) {
      Ok(decorator) => REDRAW.set(Some(decorator)),
      Err(error) => {
         write(
            Level::Warn,
            &format!("Member redraw unavailable: {error:?}"),
         )
      },
   }
}

#[cfg(target_arch = "wasm32")]
fn redraw_members() {
   REDRAW.with_borrow(|decorator| {
      if let Some(decorator) = decorator {
         decorator.invalidate(None);
      }
   });
}

#[cfg(target_arch = "wasm32")]
fn strip(text: &str, person: bool) -> Option<(String, [u32; 5])> {
   FILTER.with_borrow(|fields| filter::rewrite_counted(text, fields, person))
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
   description: "Hide selected nameplates, clan tags, avatar decorations, name styles and profile effects locally",
   version: "0.3.3-rc.1",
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
            "refresh",
            "Refresh cached members",
            "Inspect cached users and guild members on this account and hide their selected \
             cosmetics.",
         ),
         (
            "activity",
            "Show filter activity",
            "See which categories changed and how many cached-user updates were queued.",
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
      let options = Options::load();
      configure(&options)?;
      if !selected_fields(&options).is_empty() {
         refresh::arm(Hook::Work.into());
      }
      Ok(())
   }

   async fn setting_changed(key: String, _value: settings::Value) {
      if let Err(error) = configure(&Options::load()) {
         toast(&error);
         return;
      }
      if matches!(
         key.as_str(),
         "nameplates" | "clanTags" | "avatarDecorations" | "nameStyles" | "profileThemes"
      ) {
         refresh::arm(Hook::Work.into());
      }
   }

   async fn account_switched(_user: u64) {
      refresh::reset(Hook::Work.into(), true);
      refresh::arm(Hook::Work.into());
   }

   async fn gateway_event(tag: Hook, payload: &Payload) {
      if tag == Hook::Observe {
         let mut sync_learned = false;
         if payload.event() == "GUILD_MEMBER_LIST_UPDATE" {
            let json = payload.json();
            if let Some(guild) = payload.guild()
               && let Some(list_id) = json.get("id").and_then(|id| id.text())
            {
               sync_learned = refresh::note_list_event(guild, list_id, &json);
            }
         }
         if sync_learned {
            refresh::on_sync_learned(Hook::Work.into());
         }
         refresh::on_event(Hook::Work.into());
      }
   }

   async fn deferred(tag: Hook, _id: u64) {
      if tag == Hook::Work {
         refresh::drain().await;
      }
   }

   async fn setting_pressed(key: String) {
      match key.as_str() {
         "copyCss" => copy_css(),
         "refresh" => {
            if refresh::manual(Hook::Work.into()) {
               toast("Refreshing cached users and guild members on this account.");
            } else {
               toast("Turn on at least one cosmetic switch and sign in first.");
            }
         },
         "activity" => {
            let [nameplates, clans, decorations, styles, themes] =
               CATEGORY_EDITS.with(|counts| counts.each_ref().map(Cell::get));
            toast(&format!(
               "Changes: {nameplates} nameplates, {clans} clan tags, {decorations} avatar \
                decorations, {styles} name styles, {themes} profile effects. {} gateway updates, \
                {} API responses; {} cached-user updates queued.",
               GATEWAY_EDITS.get(),
               API_EDITS.get(),
               refresh::refreshed()
            ))
         },
         _ => {},
      }
   }

   fn render(_tag: Hook, _id: u64) -> Option<Rendered> {
      // Zero pieces: this decorator exists only to redraw member rows when
      // asked.
      None
   }

   fn rewrite(_tag: Hook, payload: &Payload) -> rewrite_handler::Verdict {
      let person = matches!(
         payload.event().as_str(),
         "USER_UPDATE" | "GUILD_MEMBER_ADD" | "GUILD_MEMBER_UPDATE"
      );
      if let Some((text, changes)) = strip(&payload.json().to_text(), person)
         && set_raw_json(payload, &text).is_ok()
      {
         record(changes);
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
      let (body, changes) = strip(&body.text()?, person)?;
      record(changes);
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
      let output = r#"{ "z":1.2500e+5, "user": { "primary_\u0067uild":{"identity_enabled":false}, "id":18446744073709551615 }, "content":"\"primary_guild\":true" }"#;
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
         r#"{"user":{"primary_guild":{"identity_enabled":false}}}"#,
         r#"{"embeds":[{"author":{"primary_guild":true}}]}"#,
         r#"{"user_settings":{"display_name_styles":true}}"#,
         "",
      ] {
         assert_eq!(filter::rewrite(text, &fields, false), None, "{text}");
      }
   }

   #[test]
   fn phoenix_cache_merge_regressions_use_disabled_clans_and_keep_other_collectibles() {
      let fields = selected_fields(&all_options());
      let input = r#"{"user":{"id":"42","primary_guild":{"tag":"TAG","badge":"badge","identity_guild_id":"123","identity_enabled":true},"collectibles":{"nameplate":{"asset":"plate"},"other":{"id":"56"}}}}"#;
      let output = r#"{"user":{"id":"42","primary_guild":{"identity_enabled":false},"collectibles":{"nameplate":null,"other":{"id":"56"}}}}"#;
      // Executing Phoenix 2.0.102170 and 2.0.101989's own user merge shows
      // `primary_guild:null` restores its old tag; identity_enabled=false
      // clears the rendered identity.
      assert_eq!(
         filter::rewrite(input, &fields, false).as_deref(),
         Some(output)
      );
      assert_eq!(filter::rewrite(output, &fields, false), None);
      assert_eq!(
         filter::rewrite(r#"{"user":{"primary_guild":null}}"#, &fields, false).as_deref(),
         Some(r#"{"user":{"primary_guild":{"identity_enabled":false}}}"#)
      );
      let (_, categories) = filter::rewrite_counted(input, &fields, false).unwrap();
      assert_eq!(categories, [1, 1, 0, 0, 0]);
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
   fn cache_refresh_query_selects_decorated_members_without_arbitrary_first_rows() {
      let fields = selected_fields(&all_options());
      let query = member_candidate_query(&fields);
      assert!(query.contains("LEFT JOIN users u"), "{query}");
      assert!(query.contains("LIMIT 10000"), "{query}");
      assert!(query.contains("'$.collectibles.nameplate'"), "{query}");
      assert!(query.contains("'$.user.collectibles.nameplate'"), "{query}");
      assert!(query.contains("'$.display_name_styles'"), "{query}");
      assert!(!query.contains("LIMIT 4096"), "{query}");
   }

   #[test]
   fn edit_only_flattened_fields_do_not_count_as_model() {
      let fields = selected_fields(&all_options());
      for field in [
         "nameplate_sku_id",
         "avatar_decoration_sku_id",
         "display_name_font_id",
         "display_name_effect_id",
         "display_name_colors",
      ] {
         assert!(
            !fields.contains(&field),
            "{field} is an edit field, not a model field"
         );
      }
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
            let cleared = if key == "primary_guild" {
               r#""primary_guild":{"identity_enabled":false}"#.to_owned()
            } else {
               format!("\"{key}\":null")
            };
            assert_eq!(result.contains(&cleared), mask & bit != 0);
         }
         assert_eq!(filter::rewrite(result, &fields, false), None);
         assert_eq!(fields.is_empty(), mask == 0);
      }
   }
}
