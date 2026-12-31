/*
 * Copyright (c) Meta Platforms, Inc. and affiliates.
 *
 * This source code is dual-licensed under either the MIT license found in the
 * LICENSE-MIT file in the root directory of this source tree or the Apache
 * License, Version 2.0 found in the LICENSE-APACHE file in the root directory
 * of this source tree. You may select, at your option, one of the
 * above-listed licenses.
 */

//! Exercise the real gRPC channels across a simulated restart.

use std::time::Duration;

use buck2_re_configuration::Buck2OssReConfiguration;
use futures::TryStreamExt;
use re_grpc_proto::build::bazel::remote::execution::v2::Digest;

use crate::client::REClient;
use crate::client::REClientBuilder;
use crate::client::testing::FakeServer;
use crate::digest::TDigest;
use crate::metadata::RemoteExecutionMetadata;
use crate::request::DownloadRequest;
use crate::request::ExecuteRequest;

async fn download(client: &REClient, digests: &[&TDigest]) -> anyhow::Result<Vec<Vec<u8>>> {
    let request = DownloadRequest {
        inlined_digests: Some(digests.iter().map(|digest| (*digest).clone()).collect()),
        ..Default::default()
    };
    let response = client
        .download(&RemoteExecutionMetadata::default(), request)
        .await?;
    let blobs = response.inlined_blobs.unwrap_or_default();
    Ok(blobs.into_iter().map(|blob| blob.blob).collect())
}

async fn execute(client: &REClient, action: &TDigest) -> anyhow::Result<()> {
    let request = ExecuteRequest {
        action_digest: action.clone(),
        ..Default::default()
    };
    let metadata = RemoteExecutionMetadata::default();
    let progress = client.execute_with_progress(&metadata, request).await?;
    progress.try_collect::<Vec<_>>().await?;
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn execution_and_cas_survive_connection_refusal() -> anyhow::Result<()> {
    // SHA-256 of the six bytes served by the fixture.
    let action: TDigest =
        "bd938c688f49b77c7fc537c6b9222e2c97ebddd63076b87f2feaec66fb9c05d0:6".parse()?;
    let server = FakeServer(Digest {
        hash: action.hash.clone(),
        size_bytes: action.size_in_bytes,
    });
    // Binding without listening keeps the address reserved while connections are refused.
    let socket = tokio::net::TcpSocket::new_v4()?;
    socket.bind("127.0.0.1:0".parse()?)?;
    let address = format!("grpc://{}", socket.local_addr()?);
    let mut opts = Buck2OssReConfiguration {
        cas_address: Some(address.clone()),
        engine_address: Some(address.clone()),
        action_cache_address: Some(address),
        instance_name: Some("main".to_owned()),
        capabilities: Some(false),
        ..Default::default()
    };
    let client = REClientBuilder::build_and_connect(&opts).await?;
    opts.capabilities = Some(true);
    let restart = async {
        tokio::time::sleep(Duration::from_secs(120)).await;
        server.serve_on(socket.listen(128)?);
        anyhow::Ok(())
    };
    let digests = [&action];
    let (_, (), blobs, _) = tokio::try_join!(
        restart,
        execute(&client, &action),
        download(&client, &digests),
        REClientBuilder::build_and_connect(&opts),
    )?;
    assert_eq!(blobs, [b"action".to_vec()]);
    Ok(())
}
