load("@prelude//rust:cargo_test_runtime.bzl", "cargo_test_runtime")

def _impl(ctx):
    cargo_test_runtime(ctx, runner_applies = False, remote = False)
    return [DefaultInfo()]

# Exercise rust_test runtime analysis without compiling a Rust binary.
cargo_test_env = rule(
    impl = _impl,
    attrs = {
        "args": attrs.list(attrs.string(), default = []),
        "cargo_bin_exes": attrs.dict(attrs.string(), attrs.dep(), default = {}),
        "compile_env": attrs.dict(attrs.string(), attrs.string(), default = {}),
        "env": attrs.dict(attrs.string(), attrs.string(), default = {}),
        "extra_resources": attrs.list(attrs.source(), default = []),
        "run_env": attrs.dict(attrs.string(), attrs.string(), default = {}),
        "runtime_tools": attrs.option(attrs.dep(), default = None),
        "source_resource_sets": attrs.list(attrs.dep(), default = []),
        "srcs": attrs.list(attrs.source(), default = []),
    },
)
