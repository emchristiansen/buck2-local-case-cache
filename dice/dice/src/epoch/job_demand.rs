/*
 * Copyright (c) Meta Platforms, Inc. and affiliates.
 *
 * This source code is dual-licensed under either the MIT license found in the
 * LICENSE-MIT file in the root directory of this source tree or the Apache
 * License, Version 2.0 found in the LICENSE-APACHE file in the root directory
 * of this source tree. You may select, at your option, one of the
 * above-listed licenses.
 */

//! Live dependency edges for commands that share work in the same version.
//! Keys and cached values never include the requesting command.

use std::collections::BTreeSet;
use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::Arc;

use parking_lot::Mutex;
use tokio::sync::watch;

use crate::key::DiceKey;
use crate::key::ParentKey;

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
enum Source {
    Root(u128),
    Parent(DiceKey),
}

#[derive(Default)]
struct Node {
    parents: HashMap<Source, usize>,
    children: HashSet<DiceKey>,
    listener: Option<watch::Sender<Vec<u128>>>,
}

impl Node {
    fn vacant(&self) -> bool {
        self.parents.is_empty() && self.children.is_empty()
    }
}

#[derive(Default)]
pub(crate) struct Demand(Mutex<HashMap<DiceKey, Node>>);

pub(crate) struct Edge {
    graph: Arc<Demand>,
    target: DiceKey,
    source: Source,
}

fn reachable(nodes: &HashMap<DiceKey, Node>, key: DiceKey) -> Vec<u128> {
    let mut roots = BTreeSet::new();
    let mut pending = vec![key];
    let mut visited = HashSet::new();
    while let Some(child) = pending.pop() {
        if !visited.insert(child) {
            continue;
        }
        if let Some(node) = nodes.get(&child) {
            for source in node.parents.keys() {
                match source {
                    Source::Root(id) => {
                        roots.insert(*id);
                    }
                    Source::Parent(parent) => pending.push(*parent),
                }
            }
        }
    }
    roots.into_iter().collect()
}

fn refresh(nodes: &HashMap<DiceKey, Node>, key: DiceKey) {
    if nodes
        .get(&key)
        .is_none_or(|n| n.listener.is_none() && n.children.is_empty())
    {
        return;
    }
    let mut pending = vec![key];
    let mut visited = HashSet::new();
    while let Some(child) = pending.pop() {
        if !visited.insert(child) {
            continue;
        }
        if let Some(node) = nodes.get(&child) {
            if let Some(sender) = &node.listener
                && sender.receiver_count() > 0
            {
                let roots = reachable(nodes, child);
                sender.send_if_modified(|before| {
                    if *before == roots {
                        return false;
                    }
                    *before = roots;
                    true
                });
            }
            pending.extend(node.children.iter().copied());
        }
    }
}

impl Demand {
    pub(crate) fn attach(self: &Arc<Self>, key: DiceKey, parent: ParentKey, id: u128) -> Edge {
        let source = match parent {
            ParentKey::None => Source::Root(id),
            ParentKey::Some(k) => Source::Parent(k),
        };
        let mut nodes = self.0.lock();
        let count = nodes
            .entry(key)
            .or_default()
            .parents
            .entry(source)
            .or_default();
        *count += 1;
        if *count == 1 {
            if let Source::Parent(k) = source {
                nodes.entry(k).or_default().children.insert(key);
            }
            refresh(&nodes, key);
        }
        Edge {
            graph: self.clone(),
            target: key,
            source,
        }
    }

    pub(crate) fn subscribe(&self, key: DiceKey) -> watch::Receiver<Vec<u128>> {
        let mut nodes = self.0.lock();
        let roots = reachable(&nodes, key);
        let slot = &mut nodes.entry(key).or_default().listener;
        if let Some(sender) = slot {
            sender.send_replace(roots);
            sender.subscribe()
        } else {
            let (sender, receiver) = watch::channel(roots);
            *slot = Some(sender);
            receiver
        }
    }
}

impl Drop for Edge {
    fn drop(&mut self) {
        let mut nodes = self.graph.0.lock();
        let node = nodes.get_mut(&self.target).expect("live child");
        let n = node.parents.get_mut(&self.source).expect("live edge");
        *n -= 1;
        if *n != 0 {
            return;
        }
        node.parents.remove(&self.source);
        if let Source::Parent(k) = self.source {
            let parent = nodes.get_mut(&k).expect("live parent");
            parent.children.remove(&self.target);
            if parent.vacant() && k != self.target {
                nodes.remove(&k);
            }
        }
        refresh(&nodes, self.target);
        if nodes[&self.target].vacant() {
            nodes.remove(&self.target);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn late_ancestor_join_and_parallel_departures() {
        let graph = Arc::new(Demand::default());
        let root = DiceKey { index: 1 };
        let work = DiceKey { index: 2 };
        let a = graph.attach(root, ParentKey::None, 1);
        let path = graph.attach(work, ParentKey::Some(root), 1);
        let second = graph.attach(work, ParentKey::Some(root), 1);
        let listener = graph.subscribe(work);
        assert_eq!(*listener.borrow(), [1]);
        let b = graph.attach(root, ParentKey::None, 2);
        assert_eq!(*listener.borrow(), [1, 2]);
        drop(a);
        drop(path);
        assert_eq!(*listener.borrow(), [2]);
        drop(second);
        assert!(listener.borrow().is_empty());
        drop(b);
        assert!(graph.0.lock().is_empty());
    }
}
