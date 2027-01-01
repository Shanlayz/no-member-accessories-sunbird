//! Refresh people Phoenix restored from its cache instead of an incoming event.
//!
//! Phoenix's own edit-users plugin uses this message-author path because it
//! updates the user store and redraws dependent views. Only local, detached
//! copies are changed; no request goes to Discord and message text is omitted.

use std::{
   cell::RefCell,
   collections::{
      BTreeMap,
      BTreeSet,
   },
};

use crate::{
   filter,
   sunbird::plugin::{
      host::{
         current_user,
         defer,
      },
      json::{
         Kind,
         Value,
      },
      log::{
         Level,
         write,
      },
      rewrite::{
         Destination,
         destination_for,
         enqueue_for,
      },
      stores::{
         Cell as Stored,
         find_message,
         sql,
      },
   },
};

const PEOPLE_LIMIT: usize = 4096;
const QUERY_BATCH: usize = 250;
#[derive(Default)]
struct State {
   target:              Option<Destination>,
   epoch:               u64,
   busy:                bool,
   work:                u32,
   again:               bool,
   auto:                bool,
   retries:             u8,
   redraws:             u8,
   /// Set on explicit cycles (init/enable, switch change, manual press) to
   /// deliver local in-place list `UPDATE`s once positions and cache are ready.
   update_pending:      bool,
   sync_followups_left: u8,
   refreshed:           u32,
}

thread_local! {
   static STATE: RefCell<State> = RefCell::new(State::default());
   static LISTS: RefCell<crate::lists::ListTracker> =
      const { RefCell::new(crate::lists::ListTracker::new()) };
}

/// Records list positions from an observed `GUILD_MEMBER_LIST_UPDATE`.
/// Returns true when a real `SYNC` op supplied member items (used to schedule
/// a bounded follow-up once positions are learned; our own `UPDATE`-only
/// frames return false and never trigger follow-ups, so no self-loop exists).
pub(super) fn note_list_event(guild: u64, list_id: String, json: &Value) -> bool {
   let mut saw_member_sync = false;
   LISTS.with_borrow_mut(|lists| {
      let mut touched = false;
      if let Some(ops) = json.get("ops").map(|ops| ops.items()) {
         for op in ops.into_iter().take(128) {
            let kind = op.get("op").and_then(|op| op.text());
            match kind.as_deref() {
               Some("SYNC") => {
                  let start = op
                     .get("range")
                     .map(|range| range.items())
                     .and_then(|range| range.first().and_then(|start| start.unsigned()));
                  let Some(start) = start else {
                     continue;
                  };
                  let raw_items = op
                     .get("items")
                     .map(|items| items.items())
                     .unwrap_or_default();
                  let mut entries = Vec::with_capacity(raw_items.len().min(1000));
                  let mut has_member = false;
                  for item in raw_items.into_iter().take(1000) {
                     let entry = item.get("member").and_then(|member| {
                        let user_id = member
                           .get("user")
                           .and_then(|user| user.get("id"))
                           .and_then(|id| id.unsigned())
                           .or_else(|| member.get("id").and_then(|id| id.unsigned()))?;
                        Some((user_id, member.to_text()))
                     });
                     if entry.is_some() {
                        has_member = true;
                     }
                     entries.push(entry);
                  }
                  if has_member {
                     saw_member_sync = true;
                  }
                  lists.note_sync(guild, list_id.clone(), start, entries);
                  touched = true;
               },
               Some("UPDATE") => {
                  let index = op.get("index").and_then(|index| index.unsigned());
                  let entry = op.get("item").and_then(|item| {
                     let member = item.get("member")?;
                     let user_id = member
                        .get("user")
                        .and_then(|user| user.get("id"))
                        .and_then(|id| id.unsigned())
                        .or_else(|| member.get("id").and_then(|id| id.unsigned()))?;
                     Some((user_id, member.to_text()))
                  });
                  if let (Some(index), Some((user_id, member_json))) = (index, entry) {
                     lists.note_update(guild, list_id.clone(), index, user_id, member_json);
                     touched = true;
                  }
               },
               Some("INSERT" | "DELETE" | "INVALIDATE") => {
                  lists.note(guild, list_id.clone());
                  lists.clear_positions(guild, &list_id);
                  touched = true;
               },
               _ => {},
            }
         }
      }
      if !touched {
         lists.note(guild, list_id);
      }
   });
   saw_member_sync
}

fn enabled() -> bool {
   super::FILTER.with_borrow(|fields| !fields.is_empty())
}

/// A settings change or account switch supersedes work already awaiting I/O.
/// Positions learned from `SYNC` are kept across switch toggles and cleared on
/// account switch.
pub(super) fn reset(work: u32, clear_lists: bool) {
   if clear_lists {
      LISTS.with_borrow_mut(|lists| lists.clear());
   }
   STATE.with_borrow_mut(|state| {
      let epoch = state.epoch.wrapping_add(1);
      *state = State {
         epoch,
         work,
         busy: state.busy,
         refreshed: state.refreshed,
         ..State::default()
      };
   });
}

const AUTO_ATTEMPTS: u8 = 6;
const MAX_SYNC_FOLLOWUPS: u8 = 4;

/// Schedule a refresh now and allow bounded retries on member-list events if
/// the account or cache is not ready yet.
pub(super) fn arm(work: u32) {
   if !enabled() {
      return;
   }
   STATE.with_borrow_mut(|state| {
      state.auto = true;
      state.retries = AUTO_ATTEMPTS;
      state.sync_followups_left = MAX_SYNC_FOLLOWUPS;
      state.work = work;
   });
   manual(work);
}

/// A `SYNC` with member items taught us list positions; run at most a few
/// follow-up cycles per arm so newly learned rows also receive in-place
/// updates.
pub(super) fn on_sync_learned(work: u32) {
   let has_new_positions = LISTS.with_borrow(|lists| lists.has_dirty_positions());
   if !has_new_positions {
      return;
   }
   let should_schedule = STATE.with_borrow_mut(|state| {
      if state.busy || state.sync_followups_left == 0 || state.update_pending {
         return false;
      }
      state.sync_followups_left -= 1;
      true
   });
   if should_schedule {
      schedule(work, true);
   }
}

/// Called from a post-handler observer, after Phoenix has applied that event.
pub(super) fn on_event(work: u32) {
   let redraw = STATE.with_borrow_mut(|state| {
      if state.redraws > 0 {
         state.redraws -= 1;
         true
      } else {
         false
      }
   });
   if redraw {
      super::redraw_members();
   }
   let retry = STATE.with_borrow(|state| state.auto && state.retries > 0 && !state.busy);
   if retry {
      let _ = schedule(work, false);
   }
}

pub(super) fn refreshed() -> u32 {
   STATE.with_borrow(|state| state.refreshed)
}

/// Manually inspect cached guild members, users and message authors on this
/// account, and deliver local in-place member-list `UPDATE` frames for known
/// positions without invalidating ranges or re-downloading list chunks.
pub(super) fn manual(work: u32) -> bool {
   schedule(work, true)
}

fn schedule(work: u32, fresh: bool) -> bool {
   if !enabled() {
      return false;
   }
   let Some(target) = destination_for(None) else {
      write(Level::Debug, "Cache refresh has no current account");
      return false;
   };
   write(Level::Debug, "Cache refresh scheduled");
   STATE.with_borrow_mut(|state| {
      state.target = Some(target);
      state.work = work;
      state.again = true;
      state.epoch = state.epoch.wrapping_add(1);
      if fresh {
         state.update_pending = true;
         state.auto = true;
         state.retries = AUTO_ATTEMPTS;
      }
      if !state.busy {
         defer(work, state.epoch);
      }
   });
   true
}

fn active(epoch: u64, target: Destination) -> bool {
   STATE.with_borrow(|state| state.epoch == epoch) && current_user() == Some(target.front)
}

fn text(cell: &Stored) -> Option<String> {
   match cell {
      Stored::Text(text) => Some(text.clone()),
      Stored::Blob(bytes) => String::from_utf8(bytes.clone()).ok(),
      Stored::Integer(id) => Some(id.to_string()),
      _ => None,
   }
}

async fn newest(people: &[u64], target: Destination, epoch: u64) -> BTreeSet<u64> {
   let mut wanted = people.iter().copied().collect::<BTreeSet<_>>();
   let mut found = BTreeSet::new();
   for chunk in people.chunks(QUERY_BATCH) {
      if !active(epoch, target) {
         break;
      }
      let marks = vec!["?"; chunk.len()].join(",");
      let query = format!(
         "SELECT substr(k, -20), json_extract(CAST(v AS TEXT), '$.author.id') FROM messages WHERE \
          json_extract(CAST(v AS TEXT), '$.author.id') IN ({marks}) ORDER BY substr(k, -20) DESC \
          LIMIT {PEOPLE_LIMIT}"
      );
      let args = chunk.iter().map(u64::to_string).collect();
      let rows = match sql(query, args).await {
         Ok(rows) => rows,
         Err(error) => {
            write(
               Level::Warn,
               &format!("Reading cached message authors: {error}"),
            );
            break;
         },
      };
      for row in rows.rows {
         let [id, author] = row.as_slice() else {
            continue;
         };
         let (Some(id), Some(author)) = (text(id), text(author)) else {
            continue;
         };
         let (Ok(id), Ok(author)) = (id.parse::<u64>(), author.parse::<u64>()) else {
            continue;
         };
         if wanted.remove(&author) {
            found.insert(id);
         }
      }
   }
   found
}

/// Keep only routing ids and the filtered author. In particular never replay
/// text, embeds, attachments, reactions, member state or a reply's ping flag.
async fn refresh_one(message: u64, target: Destination, epoch: u64) -> bool {
   let Some(copy) = find_message(message)
      .await
      .and_then(|message| message.detach().ok())
   else {
      return false;
   };
   let fields = super::FILTER.with_borrow(|fields| fields.clone());
   let json = copy.json();
   let Some(author) = json.get("author") else {
      return false;
   };
   let Some((filtered, changes)) = filter::rewrite_counted(&author.to_text(), &fields, true) else {
      return false;
   };
   json.set("author", &filtered);
   for (key, _) in json.entries() {
      if !matches!(key.as_str(), "id" | "channel_id" | "guild_id" | "author") {
         json.remove(&key);
      }
   }
   if !active(epoch, target) {
      return false;
   }
   match enqueue_for(target, "MESSAGE_UPDATE", &json.to_text()) {
      Ok(()) => {
         super::record(changes);
         true
      },
      Err(error) => {
         write(
            Level::Debug,
            &format!("Cached member refresh skipped: {}", error.name()),
         );
         false
      },
   }
}

/// Rebuild one member object only from this account's cached member and user.
/// Nicknames, roles, timeouts and other member state stay exactly as cached.
/// Returns `(user_id, filtered member JSON text, category changes)` so the same
/// cleaned member object can feed both `GUILD_MEMBER_UPDATE` and local list
/// `UPDATE` ops.
fn build_filtered_member(
   key: &str,
   cached_user: Option<&str>,
   member: &str,
   target: Destination,
   epoch: u64,
) -> Option<(u64, String, [u32; 5])> {
   if !active(epoch, target) {
      return None;
   }
   let (guild, key_user) = key.split_once(':')?;
   let (Ok(guild), Ok(key_user)) = (guild.parse::<u64>(), key_user.parse::<u64>()) else {
      return None;
   };
   let member = Value::parse(member)?;
   let embedded_user = member
      .get("user")
      .filter(|value| value.kind() == Kind::Object);
   let has_embedded_user = embedded_user.is_some();
   let user = embedded_user.or_else(|| cached_user.and_then(Value::parse))?;
   let id = user.get("id").and_then(|id| id.unsigned())?;
   if id != key_user
      || member
         .get("user_id")
         .and_then(|known| known.unsigned())
         .is_some_and(|known| known != id)
   {
      return None;
   }
   if !has_embedded_user {
      member.set("user", &user.to_text());
   }
   member.set("guild_id", &format!("\"{guild}\""));
   member.set("user_id", &format!("\"{id}\""));
   // A member update is not a presence update. Never replay stale presence.
   member.remove("presence");
   let fields = super::FILTER.with_borrow(|fields| fields.clone());
   let (text, changes) = filter::rewrite_counted(&member.to_text(), &fields, true)?;
   if !active(epoch, target) {
      return None;
   }
   Some((id, text, changes))
}

async fn refresh_members(target: Destination, epoch: u64) -> (u32, BTreeMap<u64, String>) {
   let fields = super::FILTER.with_borrow(|fields| fields.clone());
   let rows = sql(super::member_candidate_query(&fields), Vec::new()).await;
   let rows = match rows {
      Ok(rows) => rows,
      Err(error) => {
         write(
            Level::Warn,
            &format!("Reading cached guild members: {error}"),
         );
         return (0, BTreeMap::new());
      },
   };
   let mut changed = 0_u32;
   let mut clean_members = BTreeMap::new();
   for row in rows.rows {
      let [key, user, member] = row.as_slice() else {
         continue;
      };
      let (Some(key), Some(member)) = (text(key), text(member)) else {
         continue;
      };
      let cached_user = text(user);
      if let Some((user_id, update, changes)) =
         build_filtered_member(&key, cached_user.as_deref(), &member, target, epoch)
      {
         clean_members.insert(user_id, update.clone());
         match enqueue_for(target, "GUILD_MEMBER_UPDATE", &update) {
            Ok(()) => {
               super::record(changes);
               changed = changed.saturating_add(1);
            },
            Err(error) => {
               write(
                  Level::Debug,
                  &format!("Cached guild member refresh skipped: {}", error.name()),
               );
            },
         }
      }
   }
   (changed, clean_members)
}

/// Deliver local in-place `UPDATE` ops for observed `index` positions whose
/// `user_id` has cleaned cached member data. Never invalidates ranges, never
/// requests `SYNC` chunks from Discord, and never changes list indices.
fn apply_member_list_updates(
   target: Destination,
   epoch: u64,
   clean_members: &BTreeMap<u64, String>,
) -> bool {
   if !enabled() || !active(epoch, target) {
      return false;
   }
   let fields = super::FILTER.with_borrow(|fields| fields.clone());
   let payloads = LISTS.with_borrow_mut(|lists| lists.update_payloads(clean_members, &fields));
   if payloads.is_empty() {
      return false;
   }
   let mut sent = 0_usize;
   for payload in payloads {
      if !active(epoch, target) {
         break;
      }
      match enqueue_for(target, "GUILD_MEMBER_LIST_UPDATE", &payload) {
         Ok(()) => sent += 1,
         Err(error) => {
            write(
               Level::Debug,
               &format!("Member list update skipped: {}", error.name()),
            );
         },
      }
   }
   sent > 0
}

pub(super) async fn drain() {
   write(Level::Debug, "Cache refresh worker started");
   let Some((target, epoch)) = STATE.with_borrow_mut(|state| {
      if state.busy {
         return None;
      }
      let target = state.target?;
      state.busy = true;
      state.again = false;
      Some((target, state.epoch))
   }) else {
      return;
   };
   let people = match sql(
      format!(
         "SELECT DISTINCT json_extract(CAST(v AS TEXT), '$.author.id') FROM messages WHERE \
          json_type(CAST(v AS TEXT), '$.author.id') = 'text' LIMIT {PEOPLE_LIMIT}"
      ),
      Vec::new(),
   )
   .await
   {
      Ok(rows) => {
         rows
            .rows
            .iter()
            .filter_map(|row| text(row.first()?).and_then(|id| id.parse().ok()))
            .collect()
      },
      Err(error) => {
         write(
            Level::Warn,
            &format!("Reading cached message authors: {error}"),
         );
         Vec::new()
      },
   };
   let messages = newest(&people, target, epoch).await;
   let (changed_members, clean_members) = refresh_members(target, epoch).await;
   let mut changed = changed_members;
   for message in messages {
      if !active(epoch, target) {
         break;
      }
      if refresh_one(message, target, epoch).await {
         changed = changed.saturating_add(1);
      }
   }
   let wants_update = STATE.with_borrow(|state| state.update_pending && state.epoch == epoch);
   let updated = wants_update && apply_member_list_updates(target, epoch, &clean_members);
   super::redraw_members();
   STATE.with_borrow_mut(|state| {
      state.busy = false;
      if updated {
         state.update_pending = false;
      }
      state.redraws = 8;
      state.refreshed = state.refreshed.saturating_add(changed);
      if state.auto && state.epoch == epoch {
         state.retries = state.retries.saturating_sub(1);
         if state.retries == 0 {
            state.auto = false;
            state.update_pending = false;
         }
      }
      if state.again {
         defer(state.work, state.epoch);
      }
   });
}
