/*
 * Copyright (c) Meta Platforms, Inc. and affiliates.
 *
 * This source code is dual-licensed under either the MIT license found in the
 * LICENSE-MIT file in the root directory of this source tree or the Apache
 * License, Version 2.0 found in the LICENSE-APACHE file in the root directory
 * of this source tree. You may select, at your option, one of the
 * above-listed licenses.
 */

//! The documented type of a provider field that is routinely `None` has to say so.

use buck2_build_api::interpreter::rule_defs::provider::builtin::external_runner_test_info::ExternalRunnerTestInfoCallable;
use buck2_build_api::interpreter::rule_defs::provider::builtin::internal_runner_test_info::InternalRunnerTestInfoCallable;
use buck2_build_api::interpreter::rule_defs::provider::builtin::worker_run_info::WorkerRunInfoCallable;
use starlark::docs::DocItem;
use starlark::docs::DocMember;

fn field_type(doc: DocItem, field: &str) -> String {
    let DocItem::Type(ty) = doc else {
        panic!("provider documentation should be a type");
    };
    let (_, member) = ty
        .members
        .iter()
        .find(|(name, _)| *name == field)
        .unwrap_or_else(|| panic!("no field `{field}`"));
    let DocMember::Property(property) = member else {
        panic!("field `{field}` should be a property");
    };
    property.typ.to_string()
}

#[test]
fn test_optional_fields_are_documented_as_optional() {
    let external = starlark::values::Heap::temp(|heap| {
        heap.alloc(ExternalRunnerTestInfoCallable::new())
            .to_value()
            .documentation()
    });
    assert_eq!(
        "CommandExecutorConfig | None",
        field_type(external.clone(), "default_executor")
    );
    assert_eq!("None | WorkerInfo", field_type(external, "worker"));

    let internal = starlark::values::Heap::temp(|heap| {
        heap.alloc(InternalRunnerTestInfoCallable::new())
            .to_value()
            .documentation()
    });
    assert_eq!(
        "CommandExecutorConfig | None",
        field_type(internal.clone(), "default_executor")
    );
    assert_eq!("None | WorkerInfo", field_type(internal, "worker"));

    let worker_run = starlark::values::Heap::temp(|heap| {
        heap.alloc(WorkerRunInfoCallable::new())
            .to_value()
            .documentation()
    });
    assert_eq!("None | WorkerInfo", field_type(worker_run, "worker"));
}

#[test]
fn pinned_jvm_prelude_may_pass_remote_worker_none() {
    use starlark::environment::Globals;
    use starlark::environment::Module;
    use starlark::eval::Evaluator;
    use starlark::syntax::AstModule;
    use starlark::syntax::Dialect;
    Module::with_temp_heap(|module| {
        module.set(
            "WorkerRunInfo",
            module.heap().alloc(WorkerRunInfoCallable::new()).to_value(),
        );
        let source = "WorkerRunInfo(worker = None, remote_worker = None, exe = [])\nWorkerRunInfo(worker = None, exe = [])";
        let program =
            AstModule::parse("pinned.bzl", source.to_owned(), &Dialect::Standard).unwrap();
        Evaluator::new(&module)
            .eval_module(program, &Globals::standard())
            .unwrap();
    });
}

#[test]
fn reject_a_real_remote_worker_instead_of_silently_using_the_fallback() {
    use buck2_build_api::interpreter::rule_defs::provider::builtin::worker_info::WorkerInfoCallable;
    use starlark::environment::Globals;
    use starlark::environment::Module;
    use starlark::eval::Evaluator;
    use starlark::syntax::AstModule;
    use starlark::syntax::Dialect;
    Module::with_temp_heap(|module| {
        module.set(
            "WorkerRunInfo",
            module.heap().alloc(WorkerRunInfoCallable::new()).to_value(),
        );
        module.set(
            "WorkerInfo",
            module.heap().alloc(WorkerInfoCallable::new()).to_value(),
        );
        let source =
            r#"WorkerRunInfo(remote_worker = WorkerInfo(exe = ["worker"]), exe = ["fallback"])"#;
        let program =
            AstModule::parse("pinned.bzl", source.to_owned(), &Dialect::Standard).unwrap();
        let error = Evaluator::new(&module)
            .eval_module(program, &Globals::standard())
            .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("Remote persistent workers are unsupported"),
            "{error}"
        );
    });
}
