//! What assistive technologies are told of content that scrolls both ways.

use aratu_shell::{Access, AccessAction};

use super::{now, open, table};
use crate::host::{access, testing};

fn scrolls() -> Vec<Access> {
    let read = access::elements().into_iter();
    read.filter(|element| element.scroll.is_some()).collect()
}

#[test]
fn a_reader_turns_pages_each_way() {
    let (mut app, places) = open(table([10, 20]), [0.0, 0.0]);
    let read = scrolls();
    let [down, across] = &read[..] else {
        panic!("one for each way, not {read:?}");
    };
    let is_sideways = |one: &Access| one.scroll.is_some_and(|scroll| scroll.horizontal);
    assert_eq!([is_sideways(down), is_sideways(across)], [false, true]);
    assert_ne!(down.id, across.id);
    assert_eq!([down.scroller, across.scroller], [None, Some(0)]);
    assert_eq!(app.find("1.1").expect("in sight").scroller, Some(1));
    access::perform(across.id, AccessAction::ScrollForward);
    app.settle();
    assert_eq!(now(places), [255.0, 0.0]);
    access::perform(down.id, AccessAction::ScrollForward);
    app.settle();
    assert_eq!(now(places), [255.0, 170.0]);
    access::perform(across.id, AccessAction::ScrollTo(9_999.0));
    app.settle();
    assert_eq!(now(places), [700.0, 170.0]);
    assert!(!scrolls()[1].scroll.expect("it scrolls").can_scroll(true));
    access::perform(across.id, AccessAction::ScrollBackward);
    app.settle();
    assert_eq!(now(places), [445.0, 170.0]);
}

#[test]
fn a_way_with_nowhere_to_go_is_not_told_to_readers() {
    let (_wide, _) = open(table([10, 2]), [0.0, 0.0]);
    let read = scrolls();
    assert_eq!(read.len(), 1, "{read:?}");
    assert!(read[0].scroll.is_some_and(|scroll| scroll.horizontal));
}

#[test]
fn a_reader_that_reads_ahead_gets_what_is_around() {
    testing::set_reads_ahead(true);
    let (app, _) = open(table([10, 20]), [0.0, 0.0]);
    let names = app.read();
    testing::set_reads_ahead(false);
    let is_read = |name: &str| names.iter().any(|read| read == name);
    assert!(is_read("5.0") && is_read("0.9") && is_read("5.9"));
    assert!(!is_read("6.0") && !is_read("0.10"));
}
