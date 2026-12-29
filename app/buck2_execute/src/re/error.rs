/*
 * Copyright (c) Meta Platforms, Inc. and affiliates.
 *
 * This source code is dual-licensed under either the MIT license found in the
 * LICENSE-MIT file in the root directory of this source tree or the Apache
 * License, Version 2.0 found in the LICENSE-APACHE file in the root directory
 * of this source tree. You may select, at your option, one of the
 * above-listed licenses.
 */

use allocative::Allocative;
use buck2_error::ErrorTag;
use buck2_error::TypedContext;
#[cfg(not(fbcode_build))]
use buck2_error::buck2_error;
use remote_execution::REClientError;
use remote_execution::TCode;
use remote_execution::TCodeReasonGroup;
#[cfg(not(fbcode_build))]
use remote_execution::UnsupportedDigestFunction;

pub fn get_re_error_tag(tcode: &TCode) -> ErrorTag {
    match *tcode {
        TCode::CANCELLED => ErrorTag::ReCancelled,
        TCode::UNKNOWN => ErrorTag::ReUnknown,
        TCode::INVALID_ARGUMENT => ErrorTag::ReInvalidArgument,
        TCode::DEADLINE_EXCEEDED => ErrorTag::ReDeadlineExceeded,
        TCode::NOT_FOUND => ErrorTag::ReNotFound,
        TCode::ALREADY_EXISTS => ErrorTag::ReAlreadyExists,
        TCode::PERMISSION_DENIED => ErrorTag::RePermissionDenied,
        TCode::RESOURCE_EXHAUSTED => ErrorTag::ReResourceExhausted,
        TCode::FAILED_PRECONDITION => ErrorTag::ReFailedPrecondition,
        TCode::ABORTED => ErrorTag::ReAborted,
        TCode::OUT_OF_RANGE => ErrorTag::ReOutOfRange,
        TCode::UNIMPLEMENTED => ErrorTag::ReUnimplemented,
        TCode::INTERNAL => ErrorTag::ReInternal,
        TCode::UNAVAILABLE => ErrorTag::ReUnavailable,
        TCode::DATA_LOSS => ErrorTag::ReDataLoss,
        TCode::UNAUTHENTICATED => ErrorTag::ReUnauthenticated,
        _ => ErrorTag::ReUnknownTcode,
    }
}

pub fn get_re_group_tag(group: &TCodeReasonGroup) -> Option<ErrorTag> {
    match *group {
        TCodeReasonGroup::RE_CONNECTION => Some(ErrorTag::ReConnection),
        TCodeReasonGroup::USER_QUOTA => Some(ErrorTag::ReUserQuota),
        TCodeReasonGroup::USER_BAD_CERTS => Some(ErrorTag::ReUserBadCerts),
        TCodeReasonGroup::USER_ACTION_LOST_WORKERS => Some(ErrorTag::ReActionLostWorkers),
        _ => None,
    }
}

#[derive(Allocative, Debug, Clone, buck2_error::Error)]
#[error("Remote Execution Error on {} for ReSession {}\nError: ({})", .re_action, .re_session_id, .message)]
#[buck2(tag = get_re_error_tag(code))]
pub struct RemoteExecutionError {
    re_action: String,
    re_session_id: String,
    pub message: String,
    #[allocative(skip)]
    pub code: TCode,
    #[allocative(skip)]
    pub group: TCodeReasonGroup,
    pub re_error_info: Option<buck2_data::ReErrorInfo>,
}

impl TypedContext for RemoteExecutionError {
    fn eq(&self, other: &dyn TypedContext) -> bool {
        match (other as &dyn std::any::Any).downcast_ref::<Self>() {
            Some(right) => self.eq(right),
            None => false,
        }
    }

    fn display(&self) -> Option<String> {
        None
    }
}

fn re_error(
    re_action: &str,
    re_session_id: &str,
    message: String,
    code: TCode,
    group: TCodeReasonGroup,
    re_error_info: Option<buck2_data::ReErrorInfo>,
) -> buck2_error::Error {
    let re_error = RemoteExecutionError {
        re_error_info,
        re_action: re_action.to_owned(),
        re_session_id: re_session_id.to_owned(),
        message,
        code,
        group,
    };
    let error = buck2_error::Error::from(re_error.clone()).context(re_error);
    if let Some(tag) = get_re_group_tag(&group) {
        error.tag([tag])
    } else {
        error.string_tag(&group.to_string())
    }
}

pub(crate) fn with_error_handler<T>(
    re_action: &str,
    re_session_id: &str,
    result: anyhow::Result<T>,
) -> buck2_error::Result<T> {
    match result {
        Ok(val) => Ok(val),
        Err(e) => {
            // The client did not ask the server: it is the configuration of the build that has
            // to change.
            #[cfg(not(fbcode_build))]
            if let Some(unsupported) = e.downcast_ref::<UnsupportedDigestFunction>() {
                return Err(buck2_error!(
                    ErrorTag::ReUnsupportedDigestFunction,
                    "{unsupported}"
                ));
            }

            let client_error = e.downcast_ref::<REClientError>();
            let code = client_error.map_or(TCode::UNKNOWN, |e| e.code);
            let group = client_error.map_or(TCodeReasonGroup::UNKNOWN, |e| e.group);
            let re_error_info = client_error
                .and_then(|e| e.re_error_info.as_ref())
                .map(|info| buck2_data::ReErrorInfo {
                    domain: info.domain.clone(),
                    reason: info.reason.clone(),
                });

            Err(re_error(
                re_action,
                re_session_id,
                format!("{e:#}"),
                code,
                group,
                re_error_info,
            ))
        }
    }
}

pub fn test_re_error(message: &str, code: TCode) -> buck2_error::Error {
    test_re_error_with_group(message, code, TCodeReasonGroup::UNKNOWN)
}

pub(crate) fn test_re_error_with_group(
    message: &str,
    code: TCode,
    group: TCodeReasonGroup,
) -> buck2_error::Error {
    re_error("test", "test", message.to_owned(), code, group, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn re_error_info_in_command_status() {
        let mut diagnostic = None;
        for re_error_info in [
            None,
            Some(remote_execution::ReErrorInfo {
                domain: "nativelink.com".to_owned(),
                reason: "ACTION_OOM_KILLED".to_owned(),
            }),
        ] {
            let client = REClientError {
                message: "ACTION_OOM_KILLED".to_owned(),
                code: TCode::RESOURCE_EXHAUSTED,
                re_error_info: re_error_info.clone(),
                ..Default::default()
            };
            let error = with_error_handler::<()>(
                "Execute",
                "session",
                Err(anyhow::Error::new(client).context("stream")),
            )
            .unwrap_err();
            let status =
                crate::execute::result::command_execution_error_proto("remote_call_error", &error);
            assert!(status.tags.contains(&1308));
            assert_eq!(
                &status.error,
                diagnostic.get_or_insert_with(|| status.error.clone())
            );
            assert_eq!(
                status.re_error_info,
                re_error_info.map(|info| buck2_data::ReErrorInfo {
                    domain: info.domain,
                    reason: info.reason,
                })
            );
        }
    }

    #[test]
    fn test_extract_re_error() {
        let error: buck2_error::Error = re_error(
            "test",
            "test",
            "test".to_owned(),
            TCode::UNKNOWN,
            TCodeReasonGroup::UNKNOWN,
            None,
        );

        let err = error.find_typed_context::<RemoteExecutionError>().unwrap();
        assert_eq!(err.code, TCode::UNKNOWN);
    }
}
