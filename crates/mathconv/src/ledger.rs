//! The ledger: in builds with the `ledger` feature, an account of every
//! character of every token and text node of the math tree.
//!
//! Lowering enters each character of each node it creates, and records
//! the characters a lowering step leaves out of a node with the step's
//! name. A rewrite rule that removes a node marks its characters with the
//! rule's name, and a writer marks each character it writes, directly or
//! through a command. A character entered and never marked is
//! unaccounted for: content that disappeared silently.
//!
//! Without the feature the ledger holds nothing and every call does
//! nothing.

#![cfg_attr(
    not(feature = "ledger"),
    allow(
        clippy::unused_self,
        unused_variables,
        reason = "without the feature the ledger does nothing"
    )
)]

use crate::tree::{TextRef, Texts};

#[derive(Debug, Default)]
pub struct Ledger {
    /// Each entered character, as a one-character text reference.
    #[cfg(feature = "ledger")]
    entered: Vec<TextRef>,
    /// The position of each written or removed character.
    #[cfg(feature = "ledger")]
    marked: Vec<u32>,
    /// Characters left out by lowering steps, with the step's name.
    #[cfg(feature = "ledger")]
    left_out: Vec<(&'static str, char)>,
    /// Characters removed from the math tree, with the step's name.
    #[cfg(feature = "ledger")]
    removed: Vec<(&'static str, char)>,
    /// The entered characters that no step marked.
    #[cfg(feature = "ledger")]
    unaccounted: Vec<TextRef>,
}

impl Clone for Ledger {
    fn clone(&self) -> Self {
        let mut copy = Self::default();
        copy.clone_from(self);
        copy
    }

    /// Copies `source` into the buffers already allocated.
    fn clone_from(&mut self, source: &Self) {
        #[cfg(feature = "ledger")]
        {
            self.entered.clone_from(&source.entered);
            self.marked.clone_from(&source.marked);
            self.left_out.clone_from(&source.left_out);
            self.removed.clone_from(&source.removed);
            self.unaccounted.clone_from(&source.unaccounted);
        }
        #[cfg(not(feature = "ledger"))]
        let _ = source;
    }
}

impl Ledger {
    pub fn clear(&mut self) {
        #[cfg(feature = "ledger")]
        {
            self.entered.clear();
            self.marked.clear();
            self.left_out.clear();
            self.removed.clear();
            self.unaccounted.clear();
        }
    }

    /// Enters every character of a node's text.
    pub fn enter(&mut self, text: TextRef, texts: Texts) {
        #[cfg(feature = "ledger")]
        for (offset, character) in texts.get(text).char_indices() {
            self.entered
                .push(text.slice(offset, offset + character.len_utf8()));
        }
    }

    /// Marks the character at byte `offset` of `text` as written.
    pub fn written(&mut self, text: TextRef, offset: usize) {
        #[cfg(feature = "ledger")]
        self.marked.push(text.slice(offset, offset).position());
    }

    /// Marks every character of a node's text as removed by a step.
    pub fn removed(&mut self, step: &'static str, text: TextRef, texts: Texts) {
        #[cfg(feature = "ledger")]
        for (offset, character) in texts.get(text).char_indices() {
            self.marked.push(text.slice(offset, offset).position());
            self.removed.push((step, character));
        }
    }

    /// Records a character that a lowering step leaves out of the node it
    /// creates.
    pub fn left_out(&mut self, step: &'static str, character: char) {
        #[cfg(feature = "ledger")]
        self.left_out.push((step, character));
    }

    /// Finds the entered characters that were never marked.
    pub fn settle(&mut self) {
        #[cfg(feature = "ledger")]
        {
            self.entered.sort_unstable_by_key(|text| text.position());
            self.marked.sort_unstable();
            let mut marked = self.marked.iter().peekable();
            for text in &self.entered {
                while marked
                    .next_if(|&&position| position < text.position())
                    .is_some()
                {}
                if marked
                    .next_if(|&&position| position == text.position())
                    .is_none()
                {
                    self.unaccounted.push(*text);
                }
            }
        }
    }

    /// The characters left unaccounted for by the last conversion.
    #[cfg(feature = "ledger")]
    pub fn unaccounted(&self) -> &[TextRef] {
        &self.unaccounted
    }

    /// The characters lowering steps left out, with the steps' names.
    #[cfg(feature = "ledger")]
    pub fn left_out_characters(&self) -> &[(&'static str, char)] {
        &self.left_out
    }

    /// The characters removed from the math tree, with the steps' names.
    #[cfg(feature = "ledger")]
    pub fn removed_characters(&self) -> &[(&'static str, char)] {
        &self.removed
    }
}
