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
use tokio::sync::watch;

tokio::task_local! {
    static REQUESTS: Option<watch::Receiver<Vec<u128>>>;
}

pub async fn scope<T>(
    requests: Option<watch::Receiver<Vec<u128>>>,
    action: impl Future<Output = T>,
) -> T {
    REQUESTS.scope(requests, action).await
}

/// Dropping this handle retires the record after any publication already in progress.
pub(crate) struct Attempt {
    pub id: String,
    _until: oneshot::Sender<()>,
}

impl Attempt {
    pub fn start(origin: &TraceId) -> Option<Self> {
        let mut requests = REQUESTS.try_with(Clone::clone).ok()??;
        let marker = std::env::var_os("MUNINN_BUCK2_WHOLE_BUILD")?;
        let id = TraceId::new().to_string();
        let root = std::path::Path::new(&marker).parent()?;
        let path = root.join(format!("demand-v1.{id}.demand"));
        let first = u128::from_be_bytes(*origin.as_bytes());
        let (until, mut end) = oneshot::channel();
        tokio::spawn(async move {
            let mut published = false;
            loop {
                let ids = requests.borrow_and_update().clone();
                if published || ids.iter().any(|id| *id != first) {
                    if let Err(e) = publish(&path, ids).await {
                        tracing::warn!(%e,"Cannot publish remote action subscribers");
                    } else {
                        published = true;
                    }
                }
                tokio::select! {
                    _=&mut end=>break,
                    changed=requests.changed()=>if changed.is_err(){break;},
                }
            }
            if published && let Err(e) = tokio::fs::remove_file(path).await {
                tracing::warn!(%e,"Cannot retire remote action subscribers");
            }
        });
        Some(Self { id, _until: until })
    }
}

async fn publish(path: &std::path::Path, ids: Vec<u128>) -> std::io::Result<()> {
    let pending: PathBuf = path.with_extension("pending");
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
    tokio::fs::write(&pending, text).await?;
    tokio::fs::rename(pending, path).await
}
