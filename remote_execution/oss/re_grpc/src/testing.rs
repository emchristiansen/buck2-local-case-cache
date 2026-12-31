/*
 * Copyright (c) Meta Platforms, Inc. and affiliates.
 *
 * This source code is dual-licensed under either the MIT license found in the
 * LICENSE-MIT file in the root directory of this source tree or the Apache
 * License, Version 2.0 found in the LICENSE-APACHE file in the root directory
 * of this source tree. You may select, at your option, one of the
 * above-listed licenses.
 */

//! A loopback RE server with one action already in the CAS.

use futures::StreamExt;
use futures::stream::BoxStream;
use prost::Message;
use re_grpc_proto::build::bazel::remote::execution::v2::capabilities_server::Capabilities;
use re_grpc_proto::build::bazel::remote::execution::v2::capabilities_server::CapabilitiesServer;
use re_grpc_proto::build::bazel::remote::execution::v2::content_addressable_storage_server::ContentAddressableStorage;
use re_grpc_proto::build::bazel::remote::execution::v2::content_addressable_storage_server::ContentAddressableStorageServer;
use re_grpc_proto::build::bazel::remote::execution::v2::execution_server::Execution;
use re_grpc_proto::build::bazel::remote::execution::v2::execution_server::ExecutionServer;
use re_grpc_proto::build::bazel::remote::execution::v2::*;
use re_grpc_proto::google::longrunning::Operation;
use re_grpc_proto::google::longrunning::operation;
use tokio_stream::wrappers::TcpListenerStream;
use tonic::Request;
use tonic::Response;
use tonic::Streaming;
use tonic::transport::Server;

#[derive(Clone)]
pub(super) struct FakeServer(pub Digest);

impl FakeServer {
    pub(super) fn serve_on(self, listener: tokio::net::TcpListener) {
        tokio::spawn(
            Server::builder()
                .add_service(CapabilitiesServer::new(self.clone()))
                .add_service(ContentAddressableStorageServer::new(self.clone()))
                .add_service(ExecutionServer::new(self))
                .serve_with_incoming(TcpListenerStream::new(listener)),
        );
    }
}

#[tonic::async_trait]
impl Capabilities for FakeServer {
    async fn get_capabilities(
        &self,
        _: Request<GetCapabilitiesRequest>,
    ) -> Result<Response<ServerCapabilities>, tonic::Status> {
        Ok(Response::new(ServerCapabilities::default()))
    }
}

#[tonic::async_trait]
impl ContentAddressableStorage for FakeServer {
    type GetTreeStream = BoxStream<'static, Result<GetTreeResponse, tonic::Status>>;
    type GetChunkMappingStream = BoxStream<'static, Result<GetChunkMappingResponse, tonic::Status>>;

    async fn find_missing_blobs(
        &self,
        _: Request<FindMissingBlobsRequest>,
    ) -> Result<Response<FindMissingBlobsResponse>, tonic::Status> {
        Err(tonic::Status::unimplemented("FindMissingBlobs"))
    }

    async fn batch_update_blobs(
        &self,
        _: Request<BatchUpdateBlobsRequest>,
    ) -> Result<Response<BatchUpdateBlobsResponse>, tonic::Status> {
        Err(tonic::Status::unimplemented("BatchUpdateBlobs"))
    }

    async fn batch_read_blobs(
        &self,
        request: Request<BatchReadBlobsRequest>,
    ) -> Result<Response<BatchReadBlobsResponse>, tonic::Status> {
        if request.into_inner().digests != [self.0.clone()] {
            return Err(tonic::Status::not_found("No such blob"));
        }
        let responses = vec![batch_read_blobs_response::Response {
            digest: Some(self.0.clone()),
            status: Some(Default::default()),
            data: b"action".to_vec(),
            ..Default::default()
        }];
        Ok(Response::new(BatchReadBlobsResponse { responses }))
    }

    async fn get_tree(
        &self,
        _request: Request<GetTreeRequest>,
    ) -> Result<Response<Self::GetTreeStream>, tonic::Status> {
        Err(tonic::Status::unimplemented("GetTree"))
    }

    async fn split_blob(
        &self,
        _request: Request<SplitBlobRequest>,
    ) -> Result<Response<SplitBlobResponse>, tonic::Status> {
        Err(tonic::Status::unimplemented("SplitBlob"))
    }

    async fn get_chunk_mapping(
        &self,
        _request: Request<GetChunkMappingRequest>,
    ) -> Result<Response<Self::GetChunkMappingStream>, tonic::Status> {
        Err(tonic::Status::unimplemented("GetChunkMapping"))
    }

    async fn splice_blob(
        &self,
        _request: Request<SpliceBlobRequest>,
    ) -> Result<Response<SpliceBlobResponse>, tonic::Status> {
        Err(tonic::Status::unimplemented("SpliceBlob"))
    }

    async fn register_chunk_mapping(
        &self,
        _request: Request<Streaming<RegisterChunkMappingRequest>>,
    ) -> Result<Response<RegisterChunkMappingResponse>, tonic::Status> {
        Err(tonic::Status::unimplemented("RegisterChunkMapping"))
    }
}

fn empty_action_result() -> ActionResult {
    ActionResult {
        execution_metadata: Some(ExecutedActionMetadata::default()),
        ..Default::default()
    }
}

#[tonic::async_trait]
impl Execution for FakeServer {
    type ExecuteStream = BoxStream<'static, Result<Operation, tonic::Status>>;
    type WaitExecutionStream = BoxStream<'static, Result<Operation, tonic::Status>>;

    async fn execute(
        &self,
        request: Request<ExecuteRequest>,
    ) -> Result<Response<Self::ExecuteStream>, tonic::Status> {
        if request.into_inner().action_digest.as_ref() != Some(&self.0) {
            return Err(tonic::Status::failed_precondition(
                "The action is not in the CAS",
            ));
        }
        let response = ExecuteResponse {
            result: Some(empty_action_result()),
            ..Default::default()
        };
        let done = Operation {
            name: "operations/1".to_owned(),
            done: true,
            result: Some(operation::Result::Response(prost_types::Any {
                type_url: String::new(),
                value: response.encode_to_vec(),
            })),
            ..Default::default()
        };
        Ok(Response::new(futures::stream::iter([Ok(done)]).boxed()))
    }

    async fn wait_execution(
        &self,
        _request: Request<WaitExecutionRequest>,
    ) -> Result<Response<Self::WaitExecutionStream>, tonic::Status> {
        Err(tonic::Status::unimplemented("WaitExecution"))
    }
}
