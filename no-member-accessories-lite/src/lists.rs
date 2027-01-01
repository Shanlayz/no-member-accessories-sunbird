//! Track observed member-list positions and build in-place `UPDATE` frames.
//!
//! `INVALIDATE` discards list ranges and makes Phoenix re-download `SYNC`
//! chunks from Discord, which shows skeletons and can collide with live
//! updates. Local `UPDATE` ops with the exact `index` and matching `user_id`
//! observed in a `SYNC` never move rows or mark ranges unsynced; they merge
//! cleaned member data and emit Phoenix's native per-index member-list update
//! notifications.

use std::collections::BTreeMap;

const MAX_ENTRIES: usize = 8;
const MAX_PER_GUILD: usize = 4;
const MAX_LIST_ID_LEN: usize = 64;
const MAX_TRACKED_INDEX: u64 = 2_000;
const MAX_POSITIONS_PER_LIST: usize = 1_000;
const MAX_OPS_PER_FRAME: usize = 64;
const MAX_OPS_PER_CYCLE: usize = 512;

struct Position {
   user_id:     u64,
   /// Observed `member` object JSON text from the list item (already passed
   /// through our gateway filter on arrival).
   member_json: String,
   /// True until included in an `UPDATE` payload build.
   dirty:       bool,
}

struct ListEntry {
   guild:     u64,
   list_id:   String,
   /// Exact `index -> position` learned from `SYNC`/`UPDATE` frames.
   positions: BTreeMap<u64, Position>,
}

#[derive(Default)]
pub struct ListTracker {
   entries: Vec<ListEntry>,
}

impl ListTracker {
   pub const fn new() -> Self {
      Self {
         entries: Vec::new(),
      }
   }

   pub fn clear(&mut self) {
      self.entries.clear();
   }

   /// Moves `(guild, list_id)` to the front of recency and returns its entry
   /// index (`0`), keeping per-list and per-guild bounds.
   fn touch(&mut self, guild: u64, list_id: &str) -> Option<usize> {
      if guild == 0 || list_id.is_empty() || list_id.len() > MAX_LIST_ID_LEN {
         return None;
      }
      let existing = self
         .entries
         .iter()
         .position(|entry| entry.guild == guild && entry.list_id == list_id);
      let positions = match existing {
         Some(index) => self.entries.remove(index).positions,
         None => BTreeMap::new(),
      };
      self.entries.insert(0, ListEntry {
         guild,
         list_id: list_id.to_owned(),
         positions,
      });
      let mut per_guild = 0_usize;
      self.entries.retain(|entry| {
         if entry.guild != guild {
            return true;
         }
         per_guild += 1;
         per_guild <= MAX_PER_GUILD
      });
      self.entries.truncate(MAX_ENTRIES);
      Some(0)
   }

   pub fn note(&mut self, guild: u64, list_id: String) {
      self.touch(guild, &list_id);
   }

   /// Records `index -> user_id` positions from one `SYNC` op's `items`.
   /// `items` has one entry per item in `items` (`None` for group headers
   /// or non-member items), so positions always include group offsets.
   pub fn note_sync(
      &mut self,
      guild: u64,
      list_id: String,
      start: u64,
      items: Vec<Option<(u64, String)>>,
   ) {
      let Some(entry_index) = self.touch(guild, &list_id) else {
         return;
      };
      let entry = &mut self.entries[entry_index];
      for (offset, item) in items.into_iter().enumerate() {
         let Ok(offset_u64) = u64::try_from(offset) else {
            break;
         };
         let Some(index) = start.checked_add(offset_u64) else {
            break;
         };
         if index >= MAX_TRACKED_INDEX {
            break;
         }
         match item {
            Some((user_id, member_json)) if user_id != 0 => {
               let dirty = match entry.positions.get(&index) {
                  Some(existing) => existing.user_id != user_id || existing.dirty,
                  None => true,
               };
               entry.positions.insert(index, Position {
                  user_id,
                  member_json,
                  dirty,
               });
            },
            _ => {
               entry.positions.remove(&index);
            },
         }
      }
      while entry.positions.len() > MAX_POSITIONS_PER_LIST {
         let last = entry.positions.keys().next_back().copied();
         match last {
            Some(key) => {
               entry.positions.remove(&key);
            },
            None => break,
         }
      }
   }

   pub fn note_update(
      &mut self,
      guild: u64,
      list_id: String,
      index: u64,
      user_id: u64,
      member_json: String,
   ) {
      if index >= MAX_TRACKED_INDEX || user_id == 0 {
         return;
      }
      let Some(entry_index) = self.touch(guild, &list_id) else {
         return;
      };
      let entry = &mut self.entries[entry_index];
      let dirty = match entry.positions.get(&index) {
         Some(existing) => existing.user_id != user_id || existing.dirty,
         None => true,
      };
      entry.positions.insert(index, Position {
         user_id,
         member_json,
         dirty,
      });
      while entry.positions.len() > MAX_POSITIONS_PER_LIST {
         let last = entry.positions.keys().next_back().copied();
         match last {
            Some(key) => {
               entry.positions.remove(&key);
            },
            None => break,
         }
      }
   }

   /// Drops position knowledge for a list after `INSERT`/`DELETE`/`INVALIDATE`
   /// shifts or invalidates indices, until a fresh `SYNC` re-establishes them.
   pub fn clear_positions(&mut self, guild: u64, list_id: &str) {
      if let Some(entry) = self
         .entries
         .iter_mut()
         .find(|entry| entry.guild == guild && entry.list_id == list_id)
      {
         entry.positions.clear();
      }
   }

   #[cfg(target_arch = "wasm32")]
   pub fn has_dirty_positions(&self) -> bool {
      self
         .entries
         .iter()
         .any(|entry| entry.positions.values().any(|position| position.dirty))
   }

   /// Builds local `GUILD_MEMBER_LIST_UPDATE` payloads with `UPDATE` ops only
   /// for positions not yet delivered (`dirty`), and consumes their `dirty`
   /// marker so subsequent drains do not resend identical updates. Only the
   /// most recently active guild with undelivered positions is updated.
   pub fn update_payloads(
      &mut self,
      members: &BTreeMap<u64, String>,
      fields: &[&str],
   ) -> Vec<String> {
      let Some(first) = self
         .entries
         .iter()
         .find(|entry| entry.positions.values().any(|position| position.dirty))
      else {
         return Vec::new();
      };
      let guild = first.guild;
      let mut payloads = Vec::new();
      let mut ops_total = 0_usize;

      for entry in self.entries.iter_mut().filter(|entry| entry.guild == guild) {
         if ops_total >= MAX_OPS_PER_CYCLE {
            break;
         }
         let mut ops: Vec<String> = Vec::new();
         let mut sent_indices = Vec::new();
         for (&index, position) in &entry.positions {
            if !position.dirty {
               continue;
            }
            if ops_total >= MAX_OPS_PER_CYCLE {
               break;
            }
            let member_json = match members.get(&position.user_id) {
               Some(sqlite_member) => sqlite_member.clone(),
               None => {
                  crate::filter::rewrite_counted(&position.member_json, fields, false)
                     .map_or_else(|| position.member_json.clone(), |(text, _)| text)
               },
            };
            ops.push(format!(
               "{{\"op\":\"UPDATE\",\"index\":{index},\"item\":{{\"member\":{member_json}}}}}"
            ));
            ops_total += 1;
            sent_indices.push(index);
            if ops.len() == MAX_OPS_PER_FRAME {
               payloads.push(build_outer(guild, &entry.list_id, &ops));
               ops.clear();
            }
         }
         if !ops.is_empty() && ops_total <= MAX_OPS_PER_CYCLE {
            payloads.push(build_outer(guild, &entry.list_id, &ops));
         }
         for index in sent_indices {
            if let Some(position) = entry.positions.get_mut(&index) {
               position.dirty = false;
            }
         }
      }
      payloads
   }
}

fn build_outer(guild: u64, list_id: &str, ops: &[String]) -> String {
   format!(
      "{{\"id\":{},\"guild_id\":\"{guild}\",\"ops\":[{}]}}",
      json_quote(list_id),
      ops.join(",")
   )
}

fn json_quote(text: &str) -> String {
   let mut out = String::with_capacity(text.len() + 2);
   out.push('"');
   for ch in text.chars() {
      match ch {
         '"' => out.push_str("\\\""),
         '\\' => out.push_str("\\\\"),
         '\n' => out.push_str("\\n"),
         '\r' => out.push_str("\\r"),
         '\t' => out.push_str("\\t"),
         c if (c as u32) < 0x20 => {
            out.push_str(&format!("\\u{:04x}", c as u32));
         },
         c => out.push(c),
      }
   }
   out.push('"');
   out
}

#[cfg(test)]
mod tests {
   use super::*;

   fn item(user_id: u64) -> Option<(u64, String)> {
      Some((
         user_id,
         format!("{{\"user\":{{\"id\":\"{user_id}\"}},\"nick\":\"N\",\"roles\":[]}}"),
      ))
   }

   fn member_map(pairs: &[(u64, &str)]) -> BTreeMap<u64, String> {
      pairs
         .iter()
         .map(|(id, user_json)| {
            (
               *id,
               format!("{{\"user\":{user_json},\"nick\":\"N\",\"roles\":[]}}"),
            )
         })
         .collect()
   }

   fn count_occurrences(haystack: &str, needle: &str) -> usize {
      haystack.matches(needle).count()
   }

   #[test]
   fn sync_positions_account_for_group_headers_and_bounds() {
      let mut tracker = ListTracker::new();
      tracker.note_sync(10, "all".to_owned(), 0, vec![
         None,
         item(101),
         item(102),
         item(103),
      ]);
      tracker.note_sync(10, "all".to_owned(), 2000, vec![item(999)]);

      let members = member_map(&[
         (101, r#"{"id":"101"}"#),
         (102, r#"{"id":"102"}"#),
         (103, r#"{"id":"103"}"#),
         (999, r#"{"id":"999"}"#),
      ]);
      let fields = ["primary_guild"];
      let payloads = tracker.update_payloads(&members, &fields);
      assert_eq!(payloads.len(), 1);
      let text = &payloads[0];
      assert!(text.contains("\"index\":1,"), "{text}");
      assert!(text.contains("\"index\":2,"), "{text}");
      assert!(text.contains("\"index\":3,"), "{text}");
      assert!(
         !text.contains("\"index\":0,"),
         "group header index 0 never emitted: {text}"
      );
      assert!(!text.contains("999"), "index >= 2000 not tracked: {text}");
      assert!(!text.contains("INVALIDATE"));
      assert!(!text.contains("groups"));
      assert!(!text.contains("member_count"));
   }

   #[test]
   fn group_at_old_position_removes_stale_member_position() {
      let mut tracker = ListTracker::new();
      tracker.note_sync(10, "all".to_owned(), 0, vec![item(101), item(102)]);
      tracker.note_sync(10, "all".to_owned(), 0, vec![None, item(102)]);
      let members = member_map(&[(101, r#"{"id":"101"}"#), (102, r#"{"id":"102"}"#)]);
      let text = tracker
         .update_payloads(&members, &["primary_guild"])
         .join(",");
      assert!(!text.contains("\"index\":0"), "{text}");
      assert!(text.contains("\"index\":1"), "{text}");
      assert!(
         !text.contains("\"id\":\"101\""),
         "user 101 not written over group header: {text}"
      );
   }

   #[test]
   fn clear_positions_prevents_updates_after_shift_or_invalidate() {
      let mut tracker = ListTracker::new();
      tracker.note_sync(10, "all".to_owned(), 0, vec![item(101), item(102)]);
      tracker.clear_positions(10, "all");
      let members = member_map(&[(101, r#"{"id":"101"}"#), (102, r#"{"id":"102"}"#)]);
      assert!(
         tracker
            .update_payloads(&members, &["primary_guild"])
            .is_empty(),
         "no UPDATE after position-shifting op until fresh SYNC"
      );
   }

   #[test]
   fn observed_item_fallback_is_used_when_sqlite_lacks_user_and_filters_current_fields() {
      let mut tracker = ListTracker::new();
      let raw_member = r#"{"user":{"id":"201"},"nick":"ObsNick"}"#;
      tracker.note_sync(20, "role:1".to_owned(), 0, vec![Some((
         201,
         raw_member.to_owned(),
      ))]);
      // SQLite members map empty -> fallback to observed member JSON.
      let payloads = tracker.update_payloads(&BTreeMap::new(), &["primary_guild"]);
      assert_eq!(payloads.len(), 1);
      assert!(
         payloads[0].contains("\"nick\":\"ObsNick\""),
         "observed member preserved as fallback: {}",
         payloads[0]
      );

      let dirty_member = r#"{"user":{"id":"202","primary_guild":{"tag":"TAG","identity_enabled":true}},"nick":"KeepNick"}"#;
      tracker.note_sync(20, "role:1".to_owned(), 5, vec![Some((
         202,
         dirty_member.to_owned(),
      ))]);
      let p2 = tracker.update_payloads(&BTreeMap::new(), &["primary_guild"]);
      assert_eq!(p2.len(), 1);
      assert!(
         p2[0].contains(r#""primary_guild":{"identity_enabled":false}"#),
         "fallback member filtered for current switches: {}",
         p2[0]
      );
      assert!(
         p2[0].contains(r#""nick":"KeepNick""#),
         "nickname preserved: {}",
         p2[0]
      );
      assert!(
         p2[0].contains("\"index\":5"),
         "exact observed index 5 preserved: {}",
         p2[0]
      );
   }

   #[test]
   fn payloads_only_target_recent_guild_with_known_positions_and_carry_clean_members() {
      let mut tracker = ListTracker::new();
      tracker.note_sync(10, "all".to_owned(), 0, vec![item(101)]);
      tracker.note_sync(20, "role:1".to_owned(), 0, vec![item(201), None, item(202)]);
      // SQLite map has only user 201 -> index 0 gets SQLite member, index 2
      // falls back to observed item(202).
      let members = member_map(&[(
         201,
         r#"{"id":"201","primary_guild":{"identity_enabled":false}}"#,
      )]);
      let payloads = tracker.update_payloads(&members, &["primary_guild"]);
      assert_eq!(payloads.len(), 1);
      let text = &payloads[0];
      assert!(text.contains("\"guild_id\":\"20\""), "{text}");
      assert!(text.contains("\"id\":\"role:1\""), "{text}");
      assert!(text.contains("\"index\":0"), "{text}");
      assert!(text.contains("\"index\":2"), "{text}");
      assert!(
         !text.contains("\"index\":1"),
         "group header index 1 skipped: {text}"
      );
      assert!(
         text.contains(r#""primary_guild":{"identity_enabled":false}"#),
         "{text}"
      );
      assert_eq!(count_occurrences(text, "\"op\":\"UPDATE\""), 2);
   }

   #[test]
   fn emitted_update_payload_passes_gateway_filter_unchanged_and_escapes_ids() {
      let mut tracker = ListTracker::new();
      tracker.note_sync(42, "li\"st\\\"\n\u{1}".to_owned(), 0, vec![None, item(7)]);
      let members = member_map(&[(
         7,
         r#"{"id":"7","primary_guild":{"identity_enabled":false},"collectibles":{"nameplate":null}}"#,
      )]);
      let fields = [
         "nameplate",
         "primary_guild",
         "clan",
         "avatar_decoration_data",
         "display_name_styles",
      ];
      let payloads = tracker.update_payloads(&members, &fields);
      assert_eq!(payloads.len(), 1);
      let expected = concat!(
         r#"{"id":"li\"st\\\"\n\u0001","guild_id":"42","ops":[{"op":"UPDATE","#,
         r#""index":1,"item":{"member":{"user":{"id":"7","#,
         r#""primary_guild":{"identity_enabled":false},"collectibles":{"nameplate":null}},"#,
         r#""nick":"N","roles":[]}}}]}"#,
      );
      assert_eq!(payloads[0], expected);
      assert_eq!(crate::filter::rewrite(&payloads[0], &fields, false), None);
   }

   #[test]
   fn batches_respect_per_frame_and_per_cycle_caps() {
      let mut tracker = ListTracker::new();
      let ids: Vec<Option<(u64, String)>> = (1..=600).map(item).collect();
      tracker.note_sync(10, "all".to_owned(), 0, ids);
      let members: BTreeMap<u64, String> = (1..=600u64)
         .map(|i| (i, format!("{{\"id\":\"{i}\"}}")))
         .collect();
      let payloads = tracker.update_payloads(&members, &["primary_guild"]);
      assert_eq!(payloads.len(), MAX_OPS_PER_CYCLE / MAX_OPS_PER_FRAME);
      for payload in &payloads {
         assert_eq!(
            count_occurrences(payload, "\"op\":\"UPDATE\""),
            MAX_OPS_PER_FRAME
         );
         assert!(!payload.contains(r#""groups""#));
      }
   }

   #[test]
   fn note_and_server_update_positions_and_clear_work() {
      let mut tracker = ListTracker::new();
      let members = member_map(&[(105, r#"{"id":"105"}"#), (106, r#"{"id":"106"}"#)]);
      let fields = ["primary_guild"];
      tracker.note(10, "all".to_owned());
      assert!(
         tracker.update_payloads(&members, &fields).is_empty(),
         "note alone records recency without inventing positions"
      );
      tracker.note_update(
         10,
         "all".to_owned(),
         5,
         105,
         r#"{"user":{"id":"105"}}"#.to_owned(),
      );
      tracker.note_update(
         10,
         "all".to_owned(),
         2001,
         106,
         r#"{"user":{"id":"106"}}"#.to_owned(),
      );
      tracker.note_update(
         10,
         "all".to_owned(),
         6,
         0,
         r#"{"user":{"id":"0"}}"#.to_owned(),
      );
      let text = tracker.update_payloads(&members, &fields).join(",");
      assert!(text.contains("\"index\":5"), "{text}");
      assert!(!text.contains("\"index\":2001"), "{text}");
      assert!(!text.contains("\"index\":6"), "{text}");
      tracker.clear();
      assert!(
         tracker.update_payloads(&members, &fields).is_empty(),
         "clear drops all tracked positions"
      );
   }

   #[test]
   fn gateway_filter_cleans_update_item_member_user() {
      let frame = r#"{"id":"all","guild_id":"9","ops":[{"op":"UPDATE","index":1,"item":{"member":{"user":{"id":"1","primary_guild":{"tag":"TAG","identity_enabled":true}},"nick":"keep"}}}]}"#;
      let fields = ["primary_guild"];
      let rewritten = crate::filter::rewrite(frame, &fields, false).expect("clan rewritten");
      assert!(rewritten.contains(r#""primary_guild":{"identity_enabled":false}"#));
      assert!(rewritten.contains(r#""nick":"keep""#));
      assert!(rewritten.contains(r#""index":1"#));
   }
}
