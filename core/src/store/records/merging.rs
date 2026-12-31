//! A contact changed here and on another Mac before either had the other's: their record is merged
//! field by field, from what both started from (`records.fields`, the server's as last written or
//! read). A field only one changed is as that one has it. One both changed is as the later change
//! has it, but whether they're approved, blocked or a spammer: that's one field, as they're only
//! ever one of those, and blocked wins it. Addresses added and taken off are, from both.

use serde_json::{Map, Value, json};

/// Whether they're approved, blocked or a spammer: one field.
const STANDING: [&str; 3] = ["approved", "blocked", "spam"];

/// A contact's fields merged: `ours` and `theirs`, both changed from `base`. `ours_later`: of what
/// both changed, ours is the later change.
pub(super) fn merge(base: &Value, ours: &Value, theirs: &Value, ours_later: bool) -> Value {
    let picked = |ours: &Value, theirs: &Value, base: &Value| -> Value {
        if ours == base || (theirs != base && !ours_later) {
            theirs.clone()
        } else {
            ours.clone()
        }
    };
    let mut merged = Map::new();
    let names = [ours, theirs].into_iter().filter_map(Value::as_object);
    for name in names.flat_map(Map::keys) {
        let field = picked(&ours[name], &theirs[name], &base[name]);
        merged.insert(name.clone(), field);
    }
    let standing = |fields: &Value| -> Value {
        let flags = STANDING.map(|flag| fields[flag].as_bool().unwrap_or_default());
        json!(flags)
    };
    let (were, are, others) = (standing(base), standing(ours), standing(theirs));
    let both = are != were && others != were;
    let stands = match (&are[1], &others[1]) {
        (Value::Bool(true), _) if both => are,
        (_, Value::Bool(true)) if both => others,
        _ => picked(&are, &others, &were),
    };
    for (index, flag) in STANDING.into_iter().enumerate() {
        merged.insert(flag.to_string(), stands[index].clone());
    }
    let addresses = |fields: &Value| -> Vec<String> {
        let list = fields["addresses"].as_array();
        (list.into_iter().flatten())
            .filter_map(|address| Some(address.as_str()?.trim().to_lowercase()))
            .collect()
    };
    let addresses = merged_addresses(
        &addresses(base),
        &addresses(ours),
        &addresses(theirs),
        ours_later,
    );
    merged.insert("addresses".to_string(), json!(addresses));
    Value::Object(merged)
}

/// The addresses of either, but those one of them took off, in the order of the one that changed
/// them (the later, if both did), what only the other has after them. Never none: the two taking
/// all of them off between them, the later's.
fn merged_addresses(
    base: &[String],
    ours: &[String],
    theirs: &[String],
    ours_later: bool,
) -> Vec<String> {
    let (first, other) = if theirs == base || (ours != base && ours_later) {
        (ours, theirs)
    } else {
        (theirs, ours)
    };
    let mut merged: Vec<String> = Vec::new();
    for address in first.iter().chain(other) {
        let taken_off =
            base.contains(address) && !(ours.contains(address) && theirs.contains(address));
        if !taken_off && !merged.contains(address) {
            merged.push(address.clone());
        }
    }
    match merged.is_empty() {
        true => first.to_vec(),
        false => merged,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jana(changed: Value) -> Value {
        let mut fields = json!({
            "name": "Jana", "company": "", "addresses": ["jana@example.com", "j@example.org"],
            "approved": true, "blocked": false, "spam": false, "news": false, "me": false,
            "face": [1, 2], "picture": null,
        });
        for (name, value) in changed.as_object().unwrap() {
            fields[name] = value.clone();
        }
        fields
    }

    #[test]
    fn what_only_one_changed_is_kept_and_the_later_change_of_what_both_did() {
        let base = jana(json!({}));
        let ours = jana(json!({"name": "Jana Nováková", "news": true, "company": "Example"}));
        let theirs = jana(json!({"picture": "abc", "face": [3, 4], "company": "Example Ltd"}));
        for (ours_later, company) in [(true, "Example"), (false, "Example Ltd")] {
            assert_eq!(
                merge(&base, &ours, &theirs, ours_later),
                jana(
                    json!({"name": "Jana Nováková", "news": true, "company": company,
                            "picture": "abc", "face": [3, 4]})
                )
            );
        }
        // Changed back to as it was, or not at all, it isn't a change.
        assert_eq!(merge(&base, &base, &theirs, true), theirs);
        assert_eq!(merge(&base, &ours, &base, false), ours);
        assert_eq!(merge(&base, &ours, &ours, false), ours);
    }

    #[test]
    fn theyre_one_of_approved_blocked_or_a_spammer_and_blocked_wins() {
        let stands = |approved: bool, blocked: bool, spam: bool| {
            jana(json!({"approved": approved, "blocked": blocked, "spam": spam}))
        };
        let (approved, blocked) = (stands(true, false, false), stands(false, true, false));
        let (new, spammer) = (stands(false, false, false), stands(false, false, true));
        for later in [true, false] {
            // Whoever changed it later.
            assert_eq!(merge(&new, &approved, &blocked, later), blocked);
            assert_eq!(merge(&new, &blocked, &approved, later), blocked);
            assert_eq!(merge(&approved, &blocked, &new, later), blocked);
            // Let in on one, untouched on the other: let in.
            assert_eq!(merge(&blocked, &approved, &blocked, later), approved);
            assert_eq!(merge(&blocked, &blocked, &new, later), new);
        }
        // Never both approved and a spammer.
        assert_eq!(merge(&new, &approved, &spammer, true), approved);
        assert_eq!(merge(&new, &approved, &spammer, false), spammer);
    }

    #[test]
    fn addresses_added_and_taken_off_are_from_both() {
        let merged = |ours: &[&str], theirs: &[&str], ours_later| {
            let merged = merge(
                &jana(json!({"addresses": ["a", "b"]})),
                &jana(json!({"addresses": ours})),
                &jana(json!({"addresses": theirs})),
                ours_later,
            );
            merged["addresses"].clone()
        };
        assert_eq!(
            merged(&["a", "b", "c"], &["b", "a"], true),
            json!(["a", "b", "c"])
        );
        assert_eq!(
            merged(&["a", "b", "c"], &["b", "a"], false),
            json!(["b", "a", "c"])
        );
        assert_eq!(merged(&["b"], &["a", "b", "d"], false), json!(["b", "d"]));
        // Put in another order on one, untouched on the other.
        assert_eq!(merged(&["b", "a"], &["a", "b"], false), json!(["b", "a"]));
        // All taken off, between them: the later's.
        assert_eq!(merged(&["b"], &["a"], true), json!(["b"]));
        assert_eq!(merged(&["b"], &["a"], false), json!(["a"]));
    }
}
