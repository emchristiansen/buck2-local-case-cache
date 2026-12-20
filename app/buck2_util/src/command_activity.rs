/*
 * Copyright (c) Meta Platforms, Inc. and affiliates.
 *
 * This source code is dual-licensed under either the MIT license found in the
 * LICENSE-MIT file in the root directory of this source tree or the Apache
 * License, Version 2.0 found in the LICENSE-APACHE file in the root directory
 * of this source tree. You may select, at your option, one of the
 * above-listed licenses.
 */

//! Keep a daemon command active until its last task finishes, even after a disconnect.
//! Capture before spawning, since Tokio does not inherit task locals.
//! Daemon-wide services must use the runtime directly to avoid pinning their first command.

use std::sync::Arc;

use tokio::task::JoinHandle;

tokio::task_local! {
    static CURRENT: CommandActivity;
}

/// Clones share one admission until the last one drops.
/// Shared helpers can also run outside a daemon command.
#[derive(Clone, Default)]
pub struct CommandActivity {
    _guard: Option<Arc<dyn Send + Sync>>,
}

impl CommandActivity {
    pub fn new(guard: impl Send + Sync + 'static) -> Self {
        Self {
            _guard: Some(Arc::new(guard)),
        }
    }

    pub fn capture() -> Self {
        CURRENT.try_with(Clone::clone).unwrap_or_default()
    }

    pub fn scope<F: Future>(self, future: F) -> impl Future<Output = F::Output> {
        CURRENT.scope(self, future)
    }

    pub fn wrap<T>(self, work: impl FnOnce() -> T) -> impl FnOnce() -> T {
        move || CURRENT.sync_scope(self, work)
    }
}

pub fn spawn<F>(future: F) -> JoinHandle<F::Output>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    tokio::spawn(CommandActivity::capture().scope(future))
}

pub fn spawn_blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> JoinHandle<T> {
    tokio::task::spawn_blocking(CommandActivity::capture().wrap(work))
}
