/*
 * Copyright (c) Meta Platforms, Inc. and affiliates.
 *
 * This source code is dual-licensed under either the MIT license found in the
 * LICENSE-MIT file in the root directory of this source tree or the Apache
 * License, Version 2.0 found in the LICENSE-APACHE file in the root directory
 * of this source tree. You may select, at your option, one of the
 * above-listed licenses.
 */

//! Per-execution demand from the current DICE key, separate from the action digest.

use std::future::Future;
use std::path::PathBuf;

use buck2_wrapper_common::invocation_id::TraceId;
use tokio::sync::oneshot;
#[cfg(test)]
use tokio::sync::watch;

tokio::task_local! {
    static REQUESTS: Option<dice::JobDemand>;
}

pub async fn scope<T>(requests: Option<dice::JobDemand>, action: impl Future<Output = T>) -> T {
    REQUESTS.scope(requests, action).await
}

/// Dropping this handle retires the record after any publication already in progress.
pub(crate) struct Attempt {
    pub id: String,
    _until: oneshot::Sender<()>,
}

impl Attempt {
    pub fn start(origin: &TraceId) -> Option<Self> {
        let subscribe = REQUESTS.try_with(Clone::clone).ok()??;
        let marker = std::env::var_os("MUNINN_BUCK2_WHOLE_BUILD")?;
        let id = TraceId::new().to_string();
        let root = std::path::Path::new(&marker).parent()?;
        let path = root.join(format!("demand-v2.{id}.demand"));
        let first = u128::from_be_bytes(*origin.as_bytes());
        let mut requests = subscribe();
        let (until, mut end) = oneshot::channel();
        tokio::spawn(async move {
            let mut lease = None;
            loop {
                let ids = requests.borrow_and_update().clone();
                if lease.is_some() || ids.as_slice() != [first] {
                    match publish(&path, ids).await {
                        Ok(file) => lease = Some(file),
                        Err(e) => tracing::warn!(%e,"Cannot publish remote action subscribers"),
                    }
                }
                tokio::select! {
                    _=&mut end=>break,
                    changed=requests.changed()=>if changed.is_err(){
                        // The last pending edge left while the RPC may still be visible.
                        // Hold its empty override until the attempt retires.
                        let _ = end.await;
                        break;
                    },
                }
            }
            if lease.is_some()
                && let Err(e) = tokio::fs::remove_file(path).await
                && e.kind() != std::io::ErrorKind::NotFound
            {
                tracing::warn!(%e,"Cannot retire remote action subscribers");
            }
        });
        Some(Self { id, _until: until })
    }
}

async fn publish(path: &std::path::Path, ids: Vec<u128>) -> std::io::Result<std::fs::File> {
    let path: PathBuf = path.to_owned();
    let mut text = String::new();
    for id in ids {
        use std::fmt::Write;
        let hex = format!("{id:032x}");
        writeln!(
            text,
            "{}-{}-{}-{}-{}",
            &hex[..8],
            &hex[8..12],
            &hex[12..16],
            &hex[16..20],
            &hex[20..]
        )
        .expect("format in memory");
    }
    tokio::task::spawn_blocking(move || {
        use std::io::Write;
        let mut pending = tempfile::NamedTempFile::new_in(
            path.parent().ok_or(std::io::ErrorKind::InvalidInput)?,
        )?;
        pending.write_all(text.as_bytes())?;
        pending.as_file().try_lock()?;
        Ok(pending.persist(path)?)
    })
    .await?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn last_departure_arrives_before_graph_closure() {
        let (sender, mut requests) = watch::channel(vec![1_u128]);
        assert_eq!(requests.borrow_and_update().as_slice(), [1]);
        sender.send_replace(Vec::new());
        drop(sender);
        requests.changed().await.expect("last membership update");
        assert!(requests.borrow_and_update().is_empty());
        assert!(requests.changed().await.is_err());
    }

    #[tokio::test]
    async fn execution_demand_carries_the_same_ids_as_buck_and_clears_on_departure() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("demand-v2.test.demand");
        let first = TraceId::new();
        let second = TraceId::new();
        let ids = vec![
            u128::from_be_bytes(*first.as_bytes()),
            u128::from_be_bytes(*second.as_bytes()),
        ];
        let (_sender, rx) = watch::channel(ids.clone());
        scope(Some(std::sync::Arc::new(move || rx.clone())), async {
            let seen = REQUESTS.with(|r| r.as_ref().unwrap()().borrow().clone());
            assert_eq!(seen, ids);
            let lease = publish(&path, seen).await.unwrap();
            assert!(matches!(
                std::fs::File::open(&path).unwrap().try_lock_shared(),
                Err(std::fs::TryLockError::WouldBlock)
            ));
            assert_eq!(
                std::fs::read_to_string(&path).unwrap(),
                format!("{first}\n{second}\n")
            );
            let replacement = publish(&path, vec![ids[1]]).await.unwrap();
            drop(lease);
            assert_eq!(
                std::fs::read_to_string(&path).unwrap(),
                format!("{second}\n")
            );
            let empty = publish(&path, vec![]).await.unwrap();
            drop(replacement);
            assert_eq!(std::fs::read(&path).unwrap(), Vec::<u8>::new());
            drop(empty);
            std::fs::File::open(&path)
                .unwrap()
                .try_lock_shared()
                .unwrap();
        })
        .await;
        assert!(REQUESTS.try_with(|_| ()).is_err());
    }
    #[tokio::test]
    async fn a_cache_hit_does_not_subscribe() {
        let subscribe: dice::JobDemand =
            std::sync::Arc::new(|| panic!("a cached action never opens a remote attempt"));
        let value = scope(Some(subscribe), async { 42 }).await;
        assert_eq!(value, 42);
    }
}
