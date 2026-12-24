//! Reading one field or one element out of a variable copies what is kept and
//! nothing around it (canon `HOT-PATH-ZERO-ALLOC`).

use crate::shelves;
use crate::support::{Fixture, Made, Outcome};
use compiler::{Input, compile};

/// The text of the generated function whose name begins with `name`.
fn method(name: &str) -> Made<String> {
    let mut fixture = Fixture::new(0x1e4d)?;
    shelves::keeper(&mut fixture)?;
    let generated = compile(&Input::capture(&fixture.authoring, |_| None)?)?;
    let head = ["pub fn ", name, "_"].concat();
    for file in &generated.files {
        if let Some(at) = file.text.find(&head) {
            let rest = file.text.get(at..).ok_or("not a boundary")?;
            let end = rest.find("\n}").ok_or("a function without an end")?;
            return Ok(String::from(rest.get(..end).ok_or("not a boundary")?));
        }
    }
    Err(["no function ", name].concat().into())
}

#[test]
fn a_field_of_an_element_of_a_variable_is_read_where_it_is() -> Outcome {
    let text = method("peek")?;
    assert!(text.contains("= &held."), "{text}");
    assert!(text.contains("collections::list_at("), "{text}");
    // Neither the variable, nor the element, nor the name is copied.
    assert!(!text.contains("value.clone()"), "{text}");
    assert!(!text.contains("list_get("), "{text}");
    assert!(!text.contains(".clone()"), "{text}");
    // A Debug build still tells the debugger of each of them.
    assert!(text.contains("crate::shows::value("), "{text}");
    Ok(())
}

#[test]
fn a_turn_of_a_loop_copies_nothing_it_only_reads() -> Outcome {
    let text = method("tick")?;
    assert!(text.contains("collections::map_at("), "{text}");
    assert!(!text.contains("value.clone()"), "{text}");
    assert!(!text.contains("list_get("), "{text}");
    assert!(!text.contains("map_get("), "{text}");
    Ok(())
}

#[test]
fn a_read_after_a_write_borrows_the_variable_anew() -> Outcome {
    let text = method("swapped")?;
    // The write of the variable is the one that replaces the bag.
    let write = "object.bind_mut().m_bag";
    let written = text.find(write).ok_or("no write")?;
    let (before, after) = text.split_at_checked(written).ok_or("not a boundary")?;
    assert!(before.contains("= &held."), "{text}");
    assert!(after.contains("= &held."), "{text}");
    assert!(!text.contains("value.clone()"), "{text}");
    Ok(())
}

#[test]
fn what_a_call_comes_between_is_copied_before_it() -> Outcome {
    let text = method("sought")?;
    // The list is copied as it was when its node was worked out; the item and
    // its name are then borrowed from that copy.
    let copied = text.find(".clone();").ok_or("nothing is copied")?;
    let call = text.find("functions::mark_").ok_or("no call")?;
    assert!(copied < call, "{text}");
    assert!(!text.contains("list_get("), "{text}");
    Ok(())
}

#[test]
fn a_loop_over_a_variable_copies_it_once_and_none_of_its_items() -> Outcome {
    let text = method("each")?;
    // The loop goes over the list as it was when it began, whatever its body
    // writes.
    assert_eq!(text.matches("items_5.clone()").count(), 1, "{text}");
    assert!(text.contains("collections::list_at("), "{text}");
    assert!(!text.contains("list_get("), "{text}");
    Ok(())
}
