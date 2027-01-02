//! The nearest records seen so far, at most as many as were asked for.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

/// A record that was scored: how far it is, less being nearer, and its
/// place in the index, the segment and the record in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scored {
    pub far: f32,
    pub segment: u32,
    pub record: u64,
}

impl Eq for Scored {}

impl Ord for Scored {
    /// The nearer first, and of two that are equally far the earlier in
    /// the index.
    fn cmp(&self, other: &Scored) -> Ordering {
        self.far
            .total_cmp(&other.far)
            .then(self.segment.cmp(&other.segment))
            .then(self.record.cmp(&other.record))
    }
}

impl PartialOrd for Scored {
    fn partial_cmp(&self, other: &Scored) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

pub struct TopK {
    limit: usize,
    heap: BinaryHeap<Scored>,
    pushed: u64,
}

impl TopK {
    pub fn new(limit: usize) -> TopK {
        TopK {
            limit,
            heap: BinaryHeap::new(),
            pushed: 0,
        }
    }

    /// How far the last of the kept records is, once as many are kept
    /// as were asked for: a record that is farther cannot enter.
    pub fn bound(&self) -> Option<f32> {
        (self.heap.len() == self.limit)
            .then(|| self.heap.peek().map(|s| s.far))
            .flatten()
    }

    /// The last of the kept records: another than before, once as many
    /// are kept as were asked for, if a record entered.
    pub fn last(&self) -> Option<&Scored> {
        self.heap.peek()
    }

    /// The kept records, in no order.
    pub fn kept(&self) -> impl Iterator<Item = &Scored> {
        self.heap.iter()
    }

    /// How many records were given to `push`, kept or not.
    pub fn pushed(&self) -> u64 {
        self.pushed
    }

    /// The records that `other` keeps, pushed here with `far` put
    /// through `measure`.
    pub fn absorb(&mut self, other: &TopK, measure: impl Fn(f32) -> f32) {
        for s in &other.heap {
            self.push(Scored {
                far: measure(s.far),
                ..*s
            });
        }
    }

    pub fn push(&mut self, s: Scored) {
        self.pushed += 1;
        if self.heap.len() < self.limit {
            self.heap.push(s);
        } else if self.heap.peek().is_some_and(|worst| s < *worst) {
            self.heap.pop();
            self.heap.push(s);
        }
    }

    /// What another kept, kept here too.
    pub fn merge(&mut self, other: TopK) {
        for s in other.heap {
            self.push(s);
        }
    }

    /// The kept records, nearest first.
    pub fn into_sorted(self) -> Vec<Scored> {
        self.heap.into_sorted_vec()
    }
}
