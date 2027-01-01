//! Refresh people Phoenix restored from its cache instead of an incoming event.
//!
//! Phoenix's own edit-users plugin uses this message-author path because it
//! updates the user store and redraws dependent views. Only local, detached
//! copies are changed; no request goes to Discord and message text is omitted.

use std::{
   cell::RefCell,
   collections::BTreeSet,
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
   target:             Option<Destination>,
   epoch:              u64,
   busy:               bool,
   work:               u32,
   again:              bool,
   auto:               bool,
   retries:            u8,
   redraws:            u8,
   /// Set on explicit cycles (init/enable, switch change, manual press) so
   /// retries update stores without repeatedly re-triggering skeleton reloads.
   invalidate_pending: bool,
   refreshed:          u32,
}

thread_local! {
   static STATE: RefCell<State> = RefCell::new(State::default());
   static LISTS: RefCell<crate::lists::ListTracker> =
      const { RefCell::new(crate::lists::ListTracker::new()) };
}

pub(super) fn note_list(guild: u64, list_id: String) {
   LISTS.with_borrow_mut(|lists| lists.note(guild, list_id));
}

fn enabled() -> bool {
   super::FILTER.with_borrow(|fields| !fields.is_empty())
}

/// A settings change or account switch supersedes work already awaiting I/O.
pub(super) fn reset(work: u32) {
   LISTS.with_borrow_mut(|lists| lists.clear());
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

/// Schedule a refresh now and allow bounded retries on member-list events if
/// the account or cache is not ready yet.
pub(super) fn arm(work: u32) {
   if !enabled() {
      return;
   }
   STATE.with_borrow_mut(|state| {
      state.auto = true;
      state.retries = AUTO_ATTEMPTS;
      state.work = work;
   });
   manual(work);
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
/// account, including one member-list `INVALIDATE` resync cycle.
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
         state.invalidate_pending = true;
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

/// Rebuild one member update only from this account's cached member and user.
/// Nicknames, roles, timeouts and other member state stay exactly as cached.
fn refresh_member(
   key: &str,
   cached_user: Option<&str>,
   member: &str,
   target: Destination,
   epoch: u64,
) -> bool {
   if !active(epoch, target) {
      return false;
   }
   let Some((guild, key_user)) = key.split_once(':') else {
      return false;
   };
   let (Ok(guild), Ok(key_user)) = (guild.parse::<u64>(), key_user.parse::<u64>()) else {
      return false;
   };
   let Some(member) = Value::parse(member) else {
      return false;
   };
   let embedded_user = member
      .get("user")
      .filter(|value| value.kind() == Kind::Object);
   let has_embedded_user = embedded_user.is_some();
   let user = embedded_user.or_else(|| cached_user.and_then(Value::parse));
   let Some(user) = user else {
      return false;
   };
   let Some(id) = user.get("id").and_then(|id| id.unsigned()) else {
      return false;
   };
   if id != key_user
      || member
         .get("user_id")
         .and_then(|known| known.unsigned())
         .is_some_and(|known| known != id)
   {
      return false;
   }
   if !has_embedded_user {
      member.set("user", &user.to_text());
   }
   member.set("guild_id", &format!("\"{guild}\""));
   member.set("user_id", &format!("\"{id}\""));
   // A member update is not a presence update. Never replay stale presence.
   member.remove("presence");
   let fields = super::FILTER.with_borrow(|fields| fields.clone());
   let Some((update, changes)) = filter::rewrite_counted(&member.to_text(), &fields, true) else {
      return false;
   };
   if !active(epoch, target) {
      return false;
   }
   match enqueue_for(target, "GUILD_MEMBER_UPDATE", &update) {
      Ok(()) => {
         super::record(changes);
         true
      },
      Err(error) => {
         write(
            Level::Debug,
            &format!("Cached guild member refresh skipped: {}", error.name()),
         );
         false
      },
   }
}

async fn refresh_members(target: Destination, epoch: u64) -> u32 {
   let fields = super::FILTER.with_borrow(|fields| fields.clone());
   let rows = sql(super::member_candidate_query(&fields), Vec::new()).await;
   let rows = match rows {
      Ok(rows) => rows,
      Err(error) => {
         write(
            Level::Warn,
            &format!("Reading cached guild members: {error}"),
         );
         return 0;
      },
   };
   let mut changed = 0_u32;
   for row in rows.rows {
      let [key, user, member] = row.as_slice() else {
         continue;
      };
      let (Some(key), Some(member)) = (text(key), text(member)) else {
         continue;
      };
      let cached_user = text(user);
      if refresh_member(&key, cached_user.as_deref(), &member, target, epoch) {
         changed = changed.saturating_add(1);
      }
   }
   changed
}

/// Invalidate the shown guild's observed member-list ranges locally so
/// Phoenix's native member-list resync requests fresh `SYNC` frames from
/// Discord, which the gateway filter then cleans in transit. This rebuilds
/// member-list rows that a plain `GUILD_MEMBER_UPDATE` leaves holding cached
/// clan-tag state until restart.
fn invalidate_member_lists(target: Destination) -> bool {
   if !enabled() {
      return false;
   }
   let targets = LISTS.with_borrow(|lists| lists.targets());
   let mut sent = 0;
   for (guild, list_id) in targets {
      let payload = crate::lists::invalidate_payload(guild, &list_id);
      if let Err(error) = enqueue_for(target, "GUILD_MEMBER_LIST_UPDATE", &payload) {
         write(
            Level::Debug,
            &format!("Member list invalidate skipped: {}", error.name()),
         );
      } else {
         sent += 1;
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
   let mut changed = refresh_members(target, epoch).await;
   for message in messages {
      if !active(epoch, target) {
         break;
      }
      if refresh_one(message, target, epoch).await {
         changed = changed.saturating_add(1);
      }
   }
   let wants_invalidate = STATE.with_borrow(|state| state.invalidate_pending);
   let invalidated = wants_invalidate && invalidate_member_lists(target);
   super::redraw_members();
   STATE.with_borrow_mut(|state| {
      state.busy = false;
      if invalidated {
         state.invalidate_pending = false;
      }
      state.redraws = 8;
      state.refreshed = state.refreshed.saturating_add(changed);
      if state.auto && state.epoch == epoch {
         state.retries = state.retries.saturating_sub(1);
         if state.retries == 0 {
            state.auto = false;
         }
      }
      if state.again {
         defer(state.work, state.epoch);
      }
   });
}
