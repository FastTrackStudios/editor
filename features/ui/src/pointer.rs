//! The mouse in plain text, on Blitz: a press puts the caret at the character
//! under it, a drag selects, Shift and a press reach the selection there, and
//! a double press selects the word.
//!
//! Without it a press puts the caret at the start of the run pressed (what
//! `tile::render_dx` reports), and a drag selects nothing. It reads places
//! off the text as drawn, so it is for text drawn as it is written: a host
//! asks for it (the editor's `text_mouse`). In a browser the text is the page's own,
//! which does all of this.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use dioxus::html::input_data::MouseButton;
use dioxus::prelude::*;
use editor_state::{EditorState, Range, Selection, TransactionSpec};

use crate::event::{TransactionEvent, WordAt, dispatch_spec};

/// The pointer in one editor's text.
#[derive(Clone)]
pub(crate) struct TextPointer {
    state: Signal<EditorState>,
    sink: Option<Callback<TransactionEvent>>,
    word_at: WordAt,
    /// The editor's root, once it's there.
    root: Rc<RefCell<Option<Rc<MountedData>>>>,
    /// Where the drag held now began.
    from: Rc<Cell<Option<usize>>>,
}

impl TextPointer {
    pub(crate) fn new(
        state: Signal<EditorState>,
        sink: Option<Callback<TransactionEvent>>,
        word_at: WordAt,
        root: Rc<RefCell<Option<Rc<MountedData>>>>,
    ) -> TextPointer {
        TextPointer { state, sink, word_at, root, from: Rc::default() }
    }

    /// Pressed: the caret there, or with Shift the selection reached to it.
    pub(crate) fn down(&self, event: &PointerEvent) {
        self.from.set(None);
        if event.trigger_button() != Some(MouseButton::Primary) {
            return;
        }
        let Some(at) = self.offset(event) else { return };
        let from = if event.modifiers().shift() { self.state.peek().selection.primary().anchor } else { at };
        self.from.set(Some(from));
        // After the press is through: the editor takes it next, and puts the
        // caret at the start of the run pressed.
        let pointer = self.clone();
        spawn(async move { pointer.select(from, at) });
    }

    /// Moved: a drag selects as far as the pointer.
    pub(crate) fn moved(&self, event: &PointerEvent) {
        let Some(from) = self.from.get() else { return };
        if !event.held_buttons().contains(MouseButton::Primary) {
            // Let go somewhere else.
            return self.up();
        }
        if let Some(to) = self.offset(event) {
            self.select(from, to);
        }
    }

    pub(crate) fn up(&self) {
        self.from.set(None);
    }

    /// Pressed twice: the word there, once the second press has put its caret.
    pub(crate) fn twice(&self) {
        let pointer = self.clone();
        spawn(async move {
            let word = {
                let state = pointer.state.peek();
                (pointer.word_at)(&state.doc.to_string(), state.selection.primary().head)
            };
            pointer.select(word.start, word.end);
        });
    }

    fn select(&self, anchor: usize, head: usize) {
        let (anchor, head) = {
            let state = self.state.peek();
            let end = state.doc.len();
            let (anchor, head) = (anchor.min(end), head.min(end));
            let now = state.selection.primary();
            if state.selection.ranges().len() == 1 && (now.anchor, now.head) == (anchor, head) {
                return;
            }
            (anchor, head)
        };
        let spec = TransactionSpec::new().selection(Selection::single(Range::new(anchor, head)));
        dispatch_spec(self.state, spec, self.sink);
    }

    /// The place in the text under the pointer; none off the text (a popup
    /// over it, the pane's edge), or where the text isn't drawn here.
    fn offset(&self, event: &PointerEvent) -> Option<usize> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let root = self.root.borrow().clone()?;
            let document = root.downcast::<dioxus_native_dom::NodeHandle>()?.try_doc()?;
            let at = event.client_coordinates();
            drawn::offset_at(&document, &self.state.peek().doc.to_string(), at.x as f32, at.y as f32)
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = event;
            None
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod drawn {
    use blitz_dom::{BaseDocument, Node, local_name};

    /// The byte of `text` drawn at (`x`, `y`) in `document`'s window.
    pub(crate) fn offset_at(document: &BaseDocument, text: &str, x: f32, y: f32) -> Option<usize> {
        let hit = document.hit(x, y)?;
        let mut node = document.get_node(hit.node_id)?;
        while !is_line(node) {
            if node.attr(local_name!("contenteditable")).is_some() {
                return Some(beside(document, node, text, x, y));
            }
            node = document.get_node(node.parent?)?;
        }
        let start: usize = data(node, "data-tile-pos")?.parse().ok()?;
        let line = text.get(start..)?.split('\n').next()?;
        let along = document.find_text_position(x, y).filter(|(root, _)| *root == node.id).map_or(line.len(), |(_, along)| along);
        let mut along = along.min(line.len());
        while !line.is_char_boundary(along) {
            along -= 1;
        }
        Some(start + along)
    }

    /// The place for a press on the editor's own ground, on no line: beside
    /// a line, the end of it that's nearer; else below the last or above the
    /// first.
    fn beside(document: &BaseDocument, root: &Node, text: &str, x: f32, y: f32) -> usize {
        let lines = root.children.iter().filter_map(|&child| document.get_node(child)).filter(|node| is_line(node));
        let mut below = false;
        for line in lines {
            let (top, height) = (line.absolute_position(0.0, 0.0), line.final_layout().size.height);
            if y < top.y {
                break;
            }
            below = true;
            let Some(start) = data(line, "data-tile-pos").and_then(|start| start.parse::<usize>().ok()) else { continue };
            if y < top.y + height {
                let written = text.get(start..).and_then(|rest| rest.split('\n').next()).map_or(0, str::len);
                return if x < top.x { start } else { start + written };
            }
        }
        if below { text.len() } else { 0 }
    }

    fn is_line(node: &Node) -> bool {
        node.attr(local_name!("class")).is_some_and(|class| class.split(' ').any(|class| class == "cm-line"))
    }

    fn data<'a>(node: &'a Node, name: &str) -> Option<&'a str> {
        let attrs = node.attrs()?;
        attrs.iter().find(|attr| &*attr.name.local == name).map(|attr| &*attr.value)
    }
}
