//! The mouse in text drawn as it is written, on the native (Blitz)
//! renderer (`text_mouse`): a press puts the caret at the character under
//! it, a drag selects, and a double press selects the host's word.
#![cfg(feature = "native")]

mod common;
use common::*;
use dioxus::prelude::*;
use dioxus_test::{DocumentTester, render};
use editor_state::{EditorState, Selection};
use editor_view::{Editor, WordAt};

const TEXT: &str = "Verse\nC/E  Gmaj7  Am7\nend";
/// Where the second line starts in [`TEXT`].
const LINE: usize = 6;

/// A word as a chart has it: spaces end it, `/` doesn't.
fn chord_at(text: &str, at: usize) -> std::ops::Range<usize> {
    let start = text[..at].rfind(char::is_whitespace).map_or(0, |space| space + 1);
    let end = text[at..].find(char::is_whitespace).map_or(text.len(), |space| at + space);
    start..end
}

#[component]
fn Plain() -> Element {
    let state = use_signal(|| {
        let mut s = EditorState::new(TEXT);
        s.selection = Selection::caret(0);
        s
    });
    let primary = state.read().selection.primary();
    rsx! {
        style { dangerous_inner_html: EDITOR_CSS }
        Editor { state, text_mouse: chord_at as WordAt }
        div { "data-testid": "anchor", "{primary.anchor}" }
        div { "data-testid": "head", "{primary.head}" }
    }
}

fn selected(t: &DocumentTester) -> (usize, usize) {
    let read = |id: &str| {
        let probe = t.query(dioxus_test::by_testid(id)).immediately().expect("probe");
        probe.inner_html().trim().parse::<usize>().expect("a place in the text")
    };
    (read("anchor"), read("head"))
}

/// The editor, and the height of its second line. A fresh one for each
/// gesture: the tester's hit test reads a stale layout after a re-render.
async fn editor() -> (DocumentTester, f64) {
    let t = render(Plain).build();
    t.query(".editor-root").immediately().expect("editor").focus();
    t.pump().await.ok();
    let line = t.query_all(".cm-line").immediately().into_iter().nth(1).expect("the second line");
    let y = line.center().page().y;
    (t, y)
}

async fn press(x: f64) -> (usize, usize) {
    let (t, y) = editor().await;
    t.click_at(x as f32, y as f32);
    t.pump().await.ok();
    selected(&t)
}

/// The first x along the line whose press lands at `at` in the text.
async fn x_of(at: usize) -> f64 {
    let mut x = 0.0;
    while x < 400.0 {
        if press(x).await == (at, at) {
            return x + 1.0;
        }
        x += 3.0;
    }
    panic!("no press lands at {at}");
}

#[tokio::test]
async fn a_press_puts_the_caret_at_the_character_under_it() {
    // Inside a run, not only at its start, and never backwards along the line.
    let mut heads = Vec::new();
    for step in 0..40 {
        let (anchor, head) = press(f64::from(step) * 6.0).await;
        assert_eq!(anchor, head, "a press selects nothing");
        heads.push(head);
    }
    // The margin's own presses, left of the line, are its start.
    let outside = heads.iter().take_while(|head| **head == 0).count();
    heads.drain(..outside);
    assert!(heads.is_sorted(), "{heads:?}");
    let line = LINE..=LINE + "C/E  Gmaj7  Am7".len();
    assert!(heads.iter().all(|head| line.contains(head)), "{heads:?}");
    heads.dedup();
    assert!(heads.len() > 10, "a press reaches the characters inside a run: {heads:?}");
}

#[tokio::test]
async fn a_drag_selects_and_letting_go_ends_it() {
    let (from, to) = (x_of(LINE + 1).await, x_of(LINE + 7).await);
    let (t, y) = editor().await;
    t.pointer_down(from, y);
    t.pump().await.ok();
    t.pointer_move(to, y, true);
    t.pump().await.ok();
    assert_eq!(selected(&t), (LINE + 1, LINE + 7));
    t.pointer_up(to, y);
    t.pump().await.ok();
    t.pointer_move(from, y, false);
    t.pump().await.ok();
    assert_eq!(selected(&t), (LINE + 1, LINE + 7), "moved after it was let go");
}

#[tokio::test]
async fn a_double_press_selects_the_hosts_word() {
    let x = x_of(LINE + 1).await;
    let (t, y) = editor().await;
    for _ in 0..2 {
        t.pointer_down(x, y);
        t.pointer_up(x, y);
    }
    t.pump().await.ok();
    assert_eq!(selected(&t), (LINE, LINE + "C/E".len()));
}
