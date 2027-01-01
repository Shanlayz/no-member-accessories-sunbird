//! Track recently active member-list identifiers from observed gateway updates
//! and build local `INVALIDATE` frames that trigger Phoenix's native
//! member-list `SYNC` resync, which the gateway filter then cleans in transit.

/// Upper bound of the range to invalidate. Phoenix's member-list reducer walks
/// each integer index in the range, so keep this modest.
pub const INVALIDATE_RANGE_END: u64 = 2_000;

const MAX_ENTRIES: usize = 24;
const MAX_PER_GUILD: usize = 4;
const MAX_LIST_ID_LEN: usize = 64;

#[derive(Default)]
pub struct ListTracker {
   entries: Vec<(u64, String)>,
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

   pub fn note(&mut self, guild: u64, list_id: String) {
      if guild == 0 || list_id.is_empty() || list_id.len() > MAX_LIST_ID_LEN {
         return;
      }
      self.entries.retain(|(g, id)| *g != guild || id != &list_id);
      let mut seen_for_guild = 0;
      self.entries.retain(|(g, _)| {
         if *g != guild {
            return true;
         }
         seen_for_guild += 1;
         seen_for_guild < MAX_PER_GUILD
      });
      self.entries.insert(0, (guild, list_id));
      self.entries.truncate(MAX_ENTRIES);
   }

   /// Up to `MAX_PER_GUILD` most recently observed list IDs for the guild whose
   /// member list most recently produced a `GUILD_MEMBER_LIST_UPDATE`.
   pub fn targets(&self) -> Vec<(u64, String)> {
      let Some((guild, _)) = self.entries.first() else {
         return Vec::new();
      };
      self
         .entries
         .iter()
         .filter(|(g, _)| g == guild)
         .cloned()
         .collect()
   }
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

pub fn invalidate_payload(guild: u64, list_id: &str) -> String {
   format!(
      "{{\"id\":{},\"guild_id\":\"{guild}\",\"ops\":[{{\"op\":\"INVALIDATE\",\"range\":[0,\
       {INVALIDATE_RANGE_END}]}}]}}",
      json_quote(list_id)
   )
}

#[cfg(test)]
mod tests {
   use super::*;

   #[test]
   fn tracker_keeps_recency_dedup_and_bounds() {
      let mut tracker = ListTracker::new();
      tracker.note(10, "all".to_owned());
      tracker.note(10, "role:1".to_owned());
      tracker.note(20, "all".to_owned());
      assert_eq!(
         tracker.targets(),
         vec![(20, "all".to_owned())],
         "most recent guild's lists only"
      );

      // Re-observing an existing list moves its guild and list to the front.
      tracker.note(10, "all".to_owned());
      assert_eq!(tracker.targets(), vec![
         (10, "all".to_owned()),
         (10, "role:1".to_owned())
      ]);

      // Per-guild cap and dedup on repeat observations.
      for i in 0..10 {
         tracker.note(30, format!("list-{i}"));
         tracker.note(30, format!("list-{i}"));
      }
      assert_eq!(tracker.targets().len(), 4);
      assert_eq!(tracker.targets()[0].1, "list-9");

      // Invalid ids are ignored and clear works.
      tracker.clear();
      tracker.note(0, "all".to_owned());
      tracker.note(30, String::new());
      tracker.note(30, "x".repeat(65));
      assert!(tracker.targets().is_empty());
   }

   #[test]
   fn invalidate_payload_is_exact_and_filter_passes_it_unmodified() {
      let payload = invalidate_payload(987654321098765432, "all");
      assert_eq!(
         payload,
         r#"{"id":"all","guild_id":"987654321098765432","ops":[{"op":"INVALIDATE","range":[0,2000]}]}"#
      );
      let fields = [
         "nameplate",
         "primary_guild",
         "clan",
         "avatar_decoration_data",
         "display_name_styles",
      ];
      assert_eq!(crate::filter::rewrite(&payload, &fields, false), None);

      let escaped = invalidate_payload(42, "li\"st\\\"\n\u{1}");
      assert_eq!(
         escaped,
         "{\"id\":\"li\\\"st\\\\\\\"\\n\\u0001\",\"guild_id\":\"42\",\"ops\":[{\"op\":\"\
          INVALIDATE\",\"range\":[0,2000]}]}"
      );
   }

   #[test]
   fn gateway_filter_cleans_sync_member_items_for_list_rebuild() {
      let sync = r#"{"id":"all","guild_id":"9","ops":[{"op":"SYNC","range":[0,1],"items":[{"group":{"id":"g1"}},{"member":{"user":{"id":"1","primary_guild":{"tag":"TAG","badge":"b","identity_guild_id":"7"}},"primary_guild":{"tag":"TAG"},"nick":"keep","roles":["r1"]}}]}]}"#;
      let fields = [
         "nameplate",
         "primary_guild",
         "clan",
         "avatar_decoration_data",
      ];
      let (rewritten, changes) =
         crate::filter::rewrite_counted(sync, &fields, false).expect("clan tag is rewritten");
      assert!(changes[1] >= 1);
      assert!(!rewritten.contains("\"TAG\""));
      assert!(rewritten.contains(r#""primary_guild":{"identity_enabled":false}"#));
      assert!(rewritten.contains(r#""nick":"keep""#));
      assert!(rewritten.contains(r#""roles":["r1"]"#));
      assert!(rewritten.contains(r#""group":{"id":"g1"}"#));
   }
}
