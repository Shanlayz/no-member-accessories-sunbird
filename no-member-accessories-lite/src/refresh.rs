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

/// A settings change or account switch supersedes work already awaiting I/O.
pub(super) fn reset(work: u32) {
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

/// Manually inspect the newest cached message authors on the current account.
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
   let Some(filtered) = filter::rewrite(&author.to_text(), &fields, true) else {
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
      Ok(()) => true,
      Err(error) => {
         write(
            Level::Debug,
            &format!("Cached member refresh skipped: {}", error.name()),
         );
         false
      },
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
   let mut changed = 0_u32;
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
