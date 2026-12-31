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
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;

use dashmap::DashMap;
use dashmap::mapref::entry::Entry;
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
    // An ancestor stays marked until its last incident edge leaves.
    // A stale mark costs a lookup, while an unmarked subtree has no subscribers.
    observed: bool,
}

impl Node {
    fn vacant(&self) -> bool {
        self.parents.is_empty() && self.children.is_empty()
    }
}

#[derive(Default)]
pub(crate) struct Demand {
    // Before the first remote execution only pending edge counts matter.
    // Keep unrelated keys independent throughout analysis and cache hits.
    pending: DashMap<(DiceKey, Source), usize>,
    observing: AtomicBool,
    graph: Mutex<Graph>,
}

#[derive(Default)]
struct Graph {
    nodes: HashMap<DiceKey, Node>,
    listeners: usize,
}

enum Change {
    Attach,
    Detach,
}

impl Graph {
    fn remove(&mut self, key: DiceKey) {
        if self
            .nodes
            .remove(&key)
            .is_some_and(|node| node.listener.is_some())
        {
            self.listeners -= 1;
        }
    }
    fn observe_ancestors(&mut self, key: DiceKey) {
        if self.nodes[&key].observed {
            return;
        }
        let mut pending = vec![key];
        while let Some(child) = pending.pop() {
            let node = self.nodes.get_mut(&child).expect("live demand path");
            if node.observed {
                continue;
            }
            node.observed = true;
            pending.extend(node.parents.keys().filter_map(|source| match source {
                Source::Root(_) => None,
                Source::Parent(parent) => Some(*parent),
            }));
        }
    }

    // A new route through an existing parent set need not add a command.
    // Check once at the changed key before walking every live child below it.
    fn before_change(&self, key: DiceKey, source: Source, change: Change) -> Option<Vec<u128>> {
        if self.listeners == 0 {
            return None;
        }
        let node = self.nodes.get(&key)?;
        if !node.observed || node.children.is_empty() {
            return None;
        }
        let alternate = match change {
            Change::Attach => !node.parents.is_empty() && !node.parents.contains_key(&source),
            Change::Detach => node.parents.len() > 1 && node.parents.get(&source) == Some(&1),
        };
        alternate.then(|| reachable(&self.nodes, key))
    }

    fn refresh(&self, key: DiceKey, before: Option<Vec<u128>>) {
        if self.listeners == 0 || !self.nodes[&key].observed {
            return;
        }
        let roots = reachable(&self.nodes, key);
        if before.as_ref() == Some(&roots) {
            return;
        }
        refresh(&self.nodes, key, &roots);
    }
}

pub(crate) struct Edge {
    owner: Arc<Demand>,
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

fn refresh(nodes: &HashMap<DiceKey, Node>, key: DiceKey, changed: &[u128]) {
    // A single-parent path inherits exactly the changed key's subscriber set.
    // Beyond a join, recompute from live edges so cycles and other roots remain exact.
    let mut pending = vec![(key, true)];
    let mut visited = HashSet::new();
    while let Some((child, inherits)) = pending.pop() {
        if !visited.insert(child) {
            continue;
        }
        if let Some(node) = nodes.get(&child) {
            if let Some(sender) = &node.listener
                && sender.receiver_count() > 0
            {
                let own;
                let roots = if inherits {
                    changed
                } else {
                    own = reachable(nodes, child);
                    &own
                };
                sender.send_if_modified(|before| {
                    if before.as_slice() == roots {
                        return false;
                    }
                    before.clear();
                    before.extend_from_slice(roots);
                    true
                });
            }
            for next in &node.children {
                let descendant = &nodes[next];
                if descendant.observed {
                    pending.push((*next, inherits && descendant.parents.len() == 1));
                }
            }
        }
    }
}

impl Demand {
    // Hold the graph lock throughout promotion.
    // An update that saw false inside its shard finishes before retain takes that shard.
    // An update that sees true drops its shard before taking the graph lock.
    fn activate(&self, graph: &mut Graph) {
        if self.observing.swap(true, Ordering::AcqRel) {
            return;
        }
        self.pending.retain(|&(key, source), count| {
            graph
                .nodes
                .entry(key)
                .or_default()
                .parents
                .insert(source, *count);
            if let Source::Parent(parent) = source {
                graph.nodes.entry(parent).or_default().children.insert(key);
            }
            false
        });
    }

    pub(crate) fn attach(self: &Arc<Self>, key: DiceKey, parent: ParentKey, id: u128) -> Edge {
        let source = match parent {
            ParentKey::None => Source::Root(id),
            ParentKey::Some(k) => Source::Parent(k),
        };
        let edge = Edge {
            owner: self.clone(),
            target: key,
            source,
        };
        if !self.observing.load(Ordering::Acquire) {
            let entry = self.pending.entry((key, source));
            if !self.observing.load(Ordering::Acquire) {
                *entry.or_default() += 1;
                return edge;
            }
        }
        let mut graph = self.graph.lock();
        let before = graph.before_change(key, source, Change::Attach);
        let nodes = &mut graph.nodes;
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
                if nodes[&key].observed {
                    graph.observe_ancestors(k);
                }
            }
            graph.refresh(key, before);
        }
        edge
    }

    pub(crate) fn subscribe(&self, key: DiceKey) -> watch::Receiver<Vec<u128>> {
        let mut graph = self.graph.lock();
        self.activate(&mut graph);
        graph.nodes.entry(key).or_default();
        graph.observe_ancestors(key);
        let nodes = &mut graph.nodes;
        let roots = reachable(nodes, key);
        let slot = &mut nodes.entry(key).or_default().listener;
        if let Some(sender) = slot {
            sender.send_replace(roots);
            sender.subscribe()
        } else {
            let (sender, receiver) = watch::channel(roots);
            *slot = Some(sender);
            graph.listeners += 1;
            receiver
        }
    }
}

impl Drop for Edge {
    fn drop(&mut self) {
        if !self.owner.observing.load(Ordering::Acquire) {
            let entry = self.owner.pending.entry((self.target, self.source));
            if !self.owner.observing.load(Ordering::Acquire) {
                let Entry::Occupied(mut live) = entry else {
                    unreachable!("live pending edge")
                };
                *live.get_mut() -= 1;
                if *live.get() == 0 {
                    live.remove();
                }
                return;
            }
        }
        let mut graph = self.owner.graph.lock();
        let before = graph.before_change(self.target, self.source, Change::Detach);
        let nodes = &mut graph.nodes;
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
                graph.remove(k);
            }
        }
        graph.refresh(self.target, before);
        if graph.nodes[&self.target].vacant() {
            graph.remove(self.target);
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
        assert!(graph.graph.lock().nodes.is_empty());
        assert_eq!(graph.graph.lock().listeners, 0);
    }

    #[test]
    fn inactive_analysis_and_a_shared_subgraph() {
        // Sized to the 58 requests in the publisher's replay.
        const REQUESTS: u32 = 58;
        let graph = Arc::new(Demand::default());
        let target = DiceKey { index: 0 };
        let root = graph.attach(target, ParentKey::None, 1);
        let leaves: Vec<_> = (1..=REQUESTS)
            .map(|index| graph.attach(DiceKey { index }, ParentKey::Some(target), 1))
            .collect();
        let join = || {
            for i in 2..=REQUESTS {
                let edge = graph.attach(target, ParentKey::None, i.into());
                std::hint::black_box(&edge);
            }
        };
        let start = std::time::Instant::now();
        join();
        let analysis = start.elapsed();
        let receivers: Vec<_> = leaves
            .iter()
            .map(|leaf| graph.subscribe(leaf.target))
            .collect();
        let start = std::time::Instant::now();
        join();
        let shared = start.elapsed();
        eprintln!(
            "58 children and 57 joins and departures, no listeners {analysis:?}, all listening {shared:?}"
        );
        assert!(receivers.iter().all(|rx| *rx.borrow() == [1]));
        drop(root);
        assert!(receivers.iter().all(|rx| rx.borrow().is_empty()));
        drop(leaves);
        assert!(graph.graph.lock().nodes.is_empty());
        assert_eq!(graph.graph.lock().listeners, 0);
    }

    #[test]
    fn another_route_to_the_same_root_keeps_the_demand_stable() {
        const WIDTH: u32 = 58;
        const DEPTH: u32 = 12;
        let graph = Arc::new(Demand::default());
        let key = |index| DiceKey { index };
        let first = graph.attach(key(0), ParentKey::None, 1);
        let primary = graph.attach(key(1), ParentKey::Some(key(0)), 1);
        let alternate = graph.attach(key(2), ParentKey::Some(key(0)), 1);
        let base = graph.attach(key(3), ParentKey::Some(key(1)), 1);
        let chain: Vec<_> = (4..=3 + DEPTH)
            .map(|i| graph.attach(key(i), ParentKey::Some(key(i - 1)), 1))
            .collect();
        let leaves: Vec<_> = (4 + DEPTH..4 + DEPTH + WIDTH)
            .map(|i| graph.attach(key(i), ParentKey::Some(key(3 + DEPTH)), 1))
            .collect();
        let receivers: Vec<_> = leaves
            .iter()
            .map(|leaf| graph.subscribe(leaf.target))
            .collect();
        let start = std::time::Instant::now();
        for _ in 1..WIDTH {
            let edge = graph.attach(key(3), ParentKey::Some(key(2)), 1);
            std::hint::black_box(&edge);
        }
        eprintln!(
            "{WIDTH} listeners, {DEPTH} ancestors, 57 redundant joins and departures {:?}",
            start.elapsed()
        );
        assert!(receivers.iter().all(|rx| !rx.has_changed().unwrap()));
        let held = graph.attach(key(3), ParentKey::Some(key(2)), 1);
        let later = graph.attach(key(2), ParentKey::None, 2);
        assert!(receivers.iter().all(|rx| *rx.borrow() == [1, 2]));
        drop(base);
        assert!(receivers.iter().all(|rx| *rx.borrow() == [1, 2]));
        drop(first);
        assert!(receivers.iter().all(|rx| *rx.borrow() == [2]));
        drop(later);
        assert!(receivers.iter().all(|rx| rx.borrow().is_empty()));
        drop((primary, alternate, held, chain, leaves));
        assert!(graph.graph.lock().nodes.is_empty());
    }

    #[test]
    fn a_late_path_propagates_the_last_departure_through_a_cycle() {
        let graph = Arc::new(Demand::default());
        let key = |index| DiceKey { index };
        let mut pending = graph.subscribe(key(3));
        let child = graph.attach(key(3), ParentKey::Some(key(2)), 1);
        let parent = graph.attach(key(2), ParentKey::Some(key(1)), 1);
        let cycle = graph.attach(key(1), ParentKey::Some(key(2)), 1);
        let source = graph.attach(key(1), ParentKey::None, 1);
        let retry = graph.attach(key(2), ParentKey::None, 2);
        assert_eq!(pending.borrow_and_update().as_slice(), [1, 2]);
        drop(source);
        assert_eq!(pending.borrow_and_update().as_slice(), [2]);
        drop(retry);
        assert!(pending.borrow_and_update().is_empty());
        drop((cycle, parent, child));
        assert!(graph.graph.lock().nodes.is_empty());
    }

    #[test]
    fn a_listener_beyond_an_independent_join_keeps_its_other_command() {
        let graph = Arc::new(Demand::default());
        let key = |index| DiceKey { index };
        let left = graph.attach(key(1), ParentKey::None, 1);
        let right = graph.attach(key(2), ParentKey::None, 2);
        let mut joined = graph.subscribe(key(4));
        let join = graph.attach(key(4), ParentKey::Some(key(3)), 2);
        let via_right = graph.attach(key(3), ParentKey::Some(key(2)), 2);
        let via_left = graph.attach(key(3), ParentKey::Some(key(1)), 1);
        let single = graph.attach(key(5), ParentKey::Some(key(1)), 1);
        let mut single_rx = graph.subscribe(key(5));
        let retry = graph.attach(key(1), ParentKey::None, 3);
        assert_eq!(joined.borrow_and_update().as_slice(), [1, 2, 3]);
        assert_eq!(single_rx.borrow_and_update().as_slice(), [1, 3]);
        drop(left);
        assert_eq!(joined.borrow_and_update().as_slice(), [2, 3]);
        assert_eq!(single_rx.borrow_and_update().as_slice(), [3]);
        drop(retry);
        assert_eq!(joined.borrow_and_update().as_slice(), [2]);
        assert!(single_rx.borrow_and_update().is_empty());
        drop(right);
        assert!(joined.borrow_and_update().is_empty());
        drop((join, via_left, via_right, single));
        assert!(graph.graph.lock().nodes.is_empty());
    }

    #[test]
    fn activation_observes_only_live_edges_and_their_counts() {
        let graph = Arc::new(Demand::default());
        let key = DiceKey { index: 1 };
        let gone = graph.attach(key, ParentKey::None, 77);
        let first = graph.attach(key, ParentKey::None, 1);
        let second = graph.attach(key, ParentKey::None, 1);
        drop(gone);
        assert_eq!(graph.pending.len(), 1);
        assert!(graph.graph.lock().nodes.is_empty());
        let demand = graph.subscribe(key);
        assert!(graph.pending.is_empty());
        assert_eq!(demand.borrow().as_slice(), [1]);
        drop(first);
        assert_eq!(demand.borrow().as_slice(), [1]);
        drop(second);
        assert!(demand.borrow().is_empty());
    }

    #[test]
    fn first_listener_races_a_join_and_a_departure() {
        let graph = Arc::new(Demand::default());
        let key = DiceKey { index: 2 };
        let first = graph.attach(key, ParentKey::None, 1);
        std::thread::scope(|scope| {
            let sub = scope.spawn(|| graph.subscribe(key));
            let second = graph.attach(key, ParentKey::None, 2);
            drop(first);
            let demand = sub.join().unwrap();
            assert_eq!(demand.borrow().as_slice(), [2]);
            assert!(graph.pending.is_empty());
            drop(second);
            assert!(demand.borrow().is_empty());
        });
    }
}
