use json_event_parser::{
   JsonEvent,
   JsonSyntaxError,
   LowLevelJsonParser,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
   Envelope,
   Person,
   Collectibles,
   Resolved,
   PeopleMap,
   Clear,
   Clan,
   Ignore,
}

impl Scope {
   // Limit edits to paths containing users, members or profiles. E.g. a
   // guild's own "clan" and the accessibility setting "display_name_styles"
   // are unrelated to the cosmetics on an individual person.
   fn child(self, key: &str, fields: &[&str]) -> Self {
      match (self, key) {
         (Self::Resolved, "users" | "members") => Self::PeopleMap,
         (Self::PeopleMap, _) => Self::Person,
         (Self::Collectibles, "nameplate") if fields.contains(&key) => Self::Clear,
         (Self::Collectibles | Self::Resolved, _) => Self::Ignore,
         (Self::Person, "collectibles") => Self::Collectibles,
         (Self::Person, "primary_guild") if fields.contains(&key) => Self::Clan,
         (Self::Person, _) if fields.contains(&key) => Self::Clear,
         (_, "resolved") => Self::Resolved,
         (
            _,
            "user"
            | "users"
            | "author"
            | "recipients"
            | "user_profile"
            | "guild_member_profile"
            | "guild_member"
            | "member"
            | "members"
            | "merged_members"
            | "added_members"
            | "mentions"
            | "inviter"
            | "presence",
         ) => Self::Person,
         (
            _,
            "guilds"
            | "relationships"
            | "private_channels"
            | "presences"
            | "voice_states"
            | "ops"
            | "item"
            | "items"
            | "message"
            | "messages"
            | "referenced_message"
            | "message_snapshots"
            | "interaction"
            | "interaction_metadata",
         ) => Self::Envelope,
         _ => Self::Ignore,
      }
   }
}

struct Input<'a> {
   bytes:  &'a [u8],
   offset: usize,
   parser: LowLevelJsonParser,
}

impl<'a> Input<'a> {
   fn next(&mut self) -> Option<Result<JsonEvent<'a>, JsonSyntaxError>> {
      let step = self.parser.parse_next(&self.bytes[self.offset..], true);
      self.offset += step.consumed_bytes;
      step.event
   }

   /// Consume one complete JSON value. Report whether it was already null.
   fn skip_value(&mut self) -> Option<bool> {
      let mut depth = 0_usize;
      loop {
         match self.next()?.ok()? {
            JsonEvent::Null if depth == 0 => return Some(true),
            JsonEvent::StartObject | JsonEvent::StartArray => depth += 1,
            JsonEvent::EndObject | JsonEvent::EndArray => depth = depth.checked_sub(1)?,
            _ => {},
         }
         if depth == 0 {
            return Some(false);
         }
      }
   }
}

fn category(key: &str) -> Option<usize> {
   match key {
      "nameplate" | "nameplate_sku_id" => Some(0),
      "primary_guild" | "clan" => Some(1),
      "avatar_decoration_data" | "avatar_decoration_sku_id" => Some(2),
      "display_name_styles"
      | "display_name_font_id"
      | "display_name_effect_id"
      | "display_name_colors" => Some(3),
      "theme_colors" | "profile_effect" => Some(4),
      _ => None,
   }
}

/// One streaming pass avoids a second JSON tree and thousands of host calls
/// on large READY frames. Only copy text when there's an edit. An error
/// anywhere abandons the whole rewrite, including earlier edits.
pub(super) fn rewrite_counted(
   text: &str,
   fields: &[&str],
   person: bool,
) -> Option<(String, [u32; 5])> {
   let mut changed = [0_u32; 5];
   let mut input = Input {
      bytes:  text.as_bytes(),
      offset: 0,
      parser: LowLevelJsonParser::new().with_max_stack_size(128),
   };
   let mut scope = if person {
      Scope::Person
   } else {
      Scope::Envelope
   };
   let mut parents = Vec::new();
   let mut output = String::new();
   let mut copied = 0;
   while let Some(event) = input.next() {
      match event.ok()? {
         JsonEvent::StartObject | JsonEvent::StartArray => parents.push(scope),
         JsonEvent::EndObject | JsonEvent::EndArray => {
            parents.pop()?;
            if let Some(parent) = parents.last() {
               scope = *parent;
            }
         },
         JsonEvent::ObjectKey(key) => {
            scope = parents.last()?.child(&key, fields);
            if matches!(scope, Scope::Clear | Scope::Clan | Scope::Ignore) {
               let end_key = input.offset;
               let value_start = input.offset;
               let already_null = input.skip_value()?;
               if scope == Scope::Clan
                  && text
                     .get(value_start..input.offset)?
                     .trim_start()
                     .strip_prefix(':')?
                     .trim_start()
                     != r#"{"identity_enabled":false}"#
               {
                  // Phoenix treats null as "keep cached identity". An
                  // explicit disabled identity clears the rendered tag.
                  output.push_str(text.get(copied..end_key)?);
                  output.push_str(r#":{"identity_enabled":false}"#);
                  copied = input.offset;
                  if let Some(category) = category(&key) {
                     changed[category] = changed[category].saturating_add(1);
                  }
                  continue;
               }
               if scope == Scope::Clear && !already_null {
                  // A missing property can mean "keep the cached value" in
                  // partial updates. Send an explicit clear only when present.
                  output.push_str(text.get(copied..end_key)?);
                  output.push_str(":null");
                  copied = input.offset;
                  if let Some(category) = category(&key) {
                     changed[category] = changed[category].saturating_add(1);
                  }
               }
            }
         },
         _ => {},
      }
   }
   if copied == 0 {
      return None;
   }
   output.push_str(text.get(copied..)?);
   Some((output, changed))
}

#[cfg(test)]
pub(super) fn rewrite(text: &str, fields: &[&str], person: bool) -> Option<String> {
   rewrite_counted(text, fields, person).map(|(text, _)| text)
}
