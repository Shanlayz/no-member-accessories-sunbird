//! Refresh people Phoenix restored from its cache instead of an incoming event.
//!
//! Phoenix's own edit-users plugin uses this message-author path because it
//! updates the user store and redraws dependent views. Only local, detached
//! copies are changed; no request goes to Discord and message text is omitted.

use std::{
   cell::RefCell,
   collections::{
      BTreeSet,
      VecDeque,
   },
};

use crate::{
   filter,
   sunbird::plugin::{
      host::{
         current_user,
         defer,
         sleep,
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
   target:    Option<Destination>,
   epoch:     u64,
   busy:      bool,
   work:      u32,
   again:     bool,
   refreshed: u32,
}

thread_local! {
   static STATE: RefCell<State> = RefCell::new(State::default());
}

fn enabled() -> bool {
   super::FILTER.with_borrow(|fields| !fields.is_empty())
}

// Pending auto-refresh schedule, superseded by generation on settings/account
// changes.
thread_local! {
   static AUTO: RefCell<AutoRefresh> = RefCell::new(AutoRefresh::default());
}

#[derive(Default)]
struct AutoRefresh {
   ticket:   u64,
   work:     u32,
   auto_tag: u32,
   delays:   VecDeque<u32>,
}

/// A settings change or account switch supersedes work already awaiting I/O.
pub(super) fn reset(work: u32) {
   AUTO.with_borrow_mut(|auto| {
      auto.ticket = next_ticket(auto.ticket);
      auto.delays.clear();
   });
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

pub(super) fn refreshed() -> u32 {
   STATE.with_borrow(|state| state.refreshed)
}

/// Manually inspect cached guild members, users and message authors on this
/// account.
pub(super) fn manual(work: u32) -> bool {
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
   let mut since_yield = 0_usize;
   for row in rows.rows {
      if since_yield >= 64 {
         since_yield = 0;
         // Park briefly so the executor releases this plugin's store between
         // batches and incoming gateway rewrite hooks never wait >20 ms.
         sleep(2).await;
         if !active(epoch, target) {
            break;
         }
      }
      since_yield += 1;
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

fn next_ticket(current: u64) -> u64 {
   let next = current.wrapping_add(1);
   if next == 0 { 1 } else { next }
}

/// Schedules one or more automatic runs of the existing manual cache refresh
/// after `sleep` delays (each sleep parks on the host timer and releases this
/// plugin's store). Later calls supersede earlier pending schedules via
/// `ticket`.
pub(super) fn schedule_auto(work: u32, auto_tag: u32, delays: &[u32]) {
   if !enabled() || delays.is_empty() {
      return;
   }
   let ticket = AUTO.with_borrow_mut(|auto| {
      auto.ticket = next_ticket(auto.ticket);
      auto.work = work;
      auto.auto_tag = auto_tag;
      auto.delays = delays.iter().copied().collect();
      auto.ticket
   });
   defer(auto_tag, ticket);
}

pub(super) async fn startup_step(ticket: u64) {
   let Some((delay_ms, work, auto_tag)) = AUTO.with_borrow_mut(|auto| {
      if auto.ticket != ticket {
         return None;
      }
      auto
         .delays
         .pop_front()
         .map(|ms| (ms, auto.work, auto.auto_tag))
   }) else {
      return;
   };
   sleep(delay_ms).await;
   let current = AUTO.with_borrow(|auto| auto.ticket == ticket) && enabled();
   if !current {
      return;
   }
   manual(work);
   if AUTO.with_borrow(|auto| auto.ticket == ticket && !auto.delays.is_empty()) {
      defer(auto_tag, ticket);
   }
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
   STATE.with_borrow_mut(|state| {
      state.busy = false;
      state.refreshed = state.refreshed.saturating_add(changed);
      if state.again {
         defer(state.work, state.epoch);
      }
   });
}
