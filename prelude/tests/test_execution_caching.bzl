# Copyright (c) Meta Platforms, Inc. and affiliates.
#
# This source code is dual-licensed under either the MIT license found in the
# LICENSE-MIT file in the root directory of this source tree or the Apache
# License, Version 2.0 found in the LICENSE-APACHE file in the root directory
# of this source tree. You may select, at your option, one of the
# above-listed licenses.

# Muninn: a test's result is reused by default, and an opt-out carries its reason.
#
# Buck2 reuses a test result only when the test's provider says
# `supports_test_execution_caching = True`; with False it turns the remote cache off
# for that test, so the test runs again on every invocation even when none of its
# declared inputs changed. NativeLink stores successful results only, so a failure is
# never reused either way. Reuse is therefore the default. A target that opts out
# must say why in `test_execution_caching_opt_out_reason`, and analysis fails
# without one: no reason, no build. The owning repository also lists every opt-out
# in its central record (Blackboard: docs/nativelink-exceptions.md, section
# "In NativeLink, not cached"), which a cached check compares with the BUCK files.

# The rule the reason must meet, said wherever an opt-out is refused.
TEST_EXECUTION_CACHING_OPT_OUT_STANDARD = (
    "Opting out is almost certainly wrong: a test whose declared inputs did not change " +
    "gives the same result, and running it again is wasted work. The standard of " +
    "evidence is extremely high: the reason must name the machine state the test reads " +
    "or changes that is itself under test, can change between runs, and cannot be " +
    "declared as an input. The usual fix is to declare that input, not to opt out."
)

def test_execution_caching_attrs(prefix: str = "") -> dict[str, Attr]:
    """The caching flag, on by default, and the opt-out reason, under `prefix`."""
    return {
        prefix + "supports_test_execution_caching": attrs.bool(
            default = True,
            doc = """
                Whether Buck2 may reuse this test's result when none of its declared
                inputs changed. On by default; False needs
                `{}test_execution_caching_opt_out_reason`. {}
            """.format(prefix, TEST_EXECUTION_CACHING_OPT_OUT_STANDARD),
        ),
        prefix + "test_execution_caching_opt_out_reason": attrs.string(
            default = "",
            doc = """
                Why this test's result may never be reused; required when
                `{}supports_test_execution_caching = False` and refused otherwise.
            """.format(prefix),
        ),
    }

def checked_test_execution_caching(ctx: AnalysisContext, prefix: str = "") -> bool:
    """The target's caching flag, refused when an opt-out has no reason or a reason has no opt-out."""
    flag = prefix + "supports_test_execution_caching"
    reason_attr = prefix + "test_execution_caching_opt_out_reason"
    caching = getattr(ctx.attrs, flag)
    reason = getattr(ctx.attrs, reason_attr).strip()
    if not caching and not reason:
        fail("{}: `{} = False` needs `{}`, a reason saying why this test's result may never be reused. {} Then list the target in the repository's central record of cache opt-outs.".format(
            ctx.label,
            flag,
            reason_attr,
            TEST_EXECUTION_CACHING_OPT_OUT_STANDARD,
        ))
    if caching and reason:
        fail("{}: `{}` is set but `{}` is True: a reason without an opt-out is stale; remove it.".format(
            ctx.label,
            reason_attr,
            flag,
        ))
    return caching
