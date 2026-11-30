# Permitted Python

Eric, 2026-11-29: "Please stop making Python. Please add a rule to your agents.md that you're not permitted to create any new Python programs without my explicit consent. And we probably need like a permitted python.md tracker, just like for gates." (recorded in Blackboard's `docs/decisions.toml`)

**The rule** (AGENTS.md): no new Python program may be created without Eric's explicit consent, recorded here with his words and date. That covers any new `.py` file, and Python embedded in another file, such as a heredoc in a script or a string in a Nix or Starlark file. Existing Python is not extended: when it is touched, it is ported to Rust or Nushell.

**This file** was filled on 2026-11-29 from `git ls-tree -r --name-only origin/main | grep '\.py$'` at main 9096fe2e; no tree walks. One row per directory, two levels deep, for now: each area's owner splits its row into one row per program and names the owner, by pull request. All but 3 of the 362 files come unchanged from upstream `meta/buck2`; the fork changes `prelude/git/tools/git_fetch.py`, `prelude/rust/tools/rustc_action.py` and `prelude/rust/tools/rustc_action_test.py`. The Python prelude-policy cases that Muninn's tracker places in this fork are not on main at 9096fe2e: they sit on unmerged branches (for example `t2df-c9-age-policy-r20617`, under `shim/nix/`), and get rows when they land. Nothing is "Approved by Eric" unless the record holds his words for it; none is today.

Status words: **Approved by Eric** (his words and date) · **Existing, not approved, to be ported** (with the port's pull request, if one exists) · **Removed**.

## Python files, by directory (`git ls-tree -r --name-only origin/main | grep '\.py$'` at 9096fe2e: 362 files in 38 directories)

Each Names cell opens with a one-line description of the Python in that directory.

| Directory | Files | Names | Status |
|---|---|---|---|
| `./` | 3 | Top-level upstream helper scripts (repository launcher, formatter, test runner): buck2.py, fmt.py, test.py | **Existing, not approved, to be ported** |
| `app/buck2_explain/` | 1 | Build step that bundles the `buck2 explain` HTML viewer: build_html.py | **Existing, not approved, to be ported** |
| `app/buck2_trailcam/` | 1 | Build step that bundles the Trailcam viewer into buck2: build_bundle.py | **Existing, not approved, to be ported** |
| `docs/developers/` | 5 | Performance-analysis scripts (heap and binary-size profiling) for buck2 developers: bin_waste.py, frag_symbolize.py, heap_aggregate.py, heap_diff.py, heap_stacks.py | **Existing, not approved, to be ported** |
| `examples/persistent_worker/` | 2 | Example persistent-worker implementation: one_shot.py, persistent_worker.py | **Existing, not approved, to be ported** |
| `examples/toolchains/` | 1 | Hello-world for the example Python toolchain: hello.py | **Existing, not approved, to be ported** |
| `examples/with_prelude/` | 4 | Examples of the Python rules (binary, library, C extension, wheel): main.py, print.py, cext.py, wheel_checker.py | **Existing, not approved, to be ported** |
| `games/bin/` | 1 | Sokoban level-generation pipeline for the games example: sokoban_pipeline.py | **Existing, not approved, to be ported** |
| `integrations/rust-project/` | 1 | Tests for the rust-project integration: test_rust_project.py | **Existing, not approved, to be ported** |
| `prelude/android/` | 18 | Android build tools (APK, dex, native-library and class handling) and their tests: combine_apk_with_relinked_libs.py, combine_native_library_dirs.py, consolidate_class_names.py, create_jdk_system_image.py, duplicate_class_checker.py, filter_dex.py, filter_extra_resources.py, filter_prebuilt_native_library_dir.py, and 10 more | **Existing, not approved, to be ported** |
| `prelude/apple/` | 97 | Apple build tools (bundling, code signing, selective debugging, Info.plist, resources) and their tests: action_metadata.py, action_metadata_test.py, assemble_bundle.py, assemble_bundle_types.py, bundle_spec_item_order_test.py, incremental_state.py, incremental_state_test.py, incremental_symlinks_test.py, and 89 more | **Existing, not approved, to be ported** |
| `prelude/cxx/` | 30 | C++ build tools (distributed ThinLTO, clang-tidy wrapper, dep files, diagnostics) and their tests: __init__.py, dist_lto_archive_mapper.py, dist_lto_compiler_stats_merger.py, dist_lto_copy.py, dist_lto_opt_darwin.py, dist_lto_opt_gnu.py, dist_lto_planner_darwin.py, dist_lto_planner_gnu.py, and 22 more | **Existing, not approved, to be ported** |
| `prelude/git/` | 1 | The `git_fetch` action; changed by the fork: git_fetch.py | **Existing, not approved, to be ported** |
| `prelude/go_bootstrap/` | 1 | Go bootstrap toolchain wrapper: go_wrapper.py | **Existing, not approved, to be ported** |
| `prelude/haskell/` | 2 | Haskell script-template processor and its test: script_template_processor.py, test_script_template_processor.py | **Existing, not approved, to be ported** |
| `prelude/ide_integrations/` | 2 | IDE helpers (Xcode build index, Visual Studio): main.py, vsgo.py | **Existing, not approved, to be ported** |
| `prelude/java/` | 14 | Java build tools (jar packaging, class-to-source maps) and their tests: class_to_source_map.py, compile_and_package.py, compiler_class_to_source_map.py, fat_jar.py, gen_class_to_source_map.py, list_class_names.py, merge_class_to_source_maps.py, run_postprocessor.py, and 6 more | **Existing, not approved, to be ported** |
| `prelude/js/` | 2 | JavaScript worker tool runner and its test: test_worker_tool_runner.py, worker_tool_runner.py | **Existing, not approved, to be ported** |
| `prelude/julia/` | 2 | Julia command parser and its test: parse_julia_cmd.py, test_parse_julia_cmd.py | **Existing, not approved, to be ported** |
| `prelude/kotlin/` | 3 | Kotlin compile and typecheck wrappers and their test: compile_kotlin.py, test_compile_kotlin.py, typechecker.py | **Existing, not approved, to be ported** |
| `prelude/lean/` | 1 | Lean dependency scanner: lean_deps.py | **Existing, not approved, to be ported** |
| `prelude/nodejs/` | 4 | Node.js package-tree tool and its tests: package_tree.py, test_archive.py, test_launchers.py, test_package_tree.py | **Existing, not approved, to be ported** |
| `prelude/python/` | 53 | Python rule runtime and tools (PAR bootstrap, link trees, manifests, sourcedb) and their tests: bootstrap.py, pyrefly_test.py, alias.py, lib.py, main.py, my_extension.py, __init__.py, util.py, and 45 more | **Existing, not approved, to be ported** |
| `prelude/rust/` | 18 | Rust build actions (`rustc_action`, build scripts, rustdoc, symlink trees) and their tests; `rustc_action.py` and its test are changed by the fork: buildscript_run.py, cd_run.py, extract_link_action.py, failure_filter_action.py, from_any_dir.py, redirect_stdout.py, rustc_action.py, rustc_action_test.py, and 10 more | **Existing, not approved, to be ported** |
| `prelude/test/` | 1 | Test-environment injector: inject_test_env.py | **Existing, not approved, to be ported** |
| `prelude/third-party/` | 1 | Third-party BUCK file generator: create_build.py | **Existing, not approved, to be ported** |
| `prelude/toolchains/` | 12 | Toolchain helpers (Conan, MSVC) and one Android test fixture: unzip.py, conanfile.py, conan_common.py, conan_generate.py, conan_init.py, conan_lock.py, conan_package.py, conan_package_extract.py, and 4 more | **Existing, not approved, to be ported** |
| `prelude/zip_file/` | 2 | Unzip tool and its test: test_unzip.py, unzip.py | **Existing, not approved, to be ported** |
| `shim/third-party/` | 1 | Protobuf release updater, not run in the build: update.py | **Existing, not approved, to be ported** |
| `shim/tools/` | 1 | clang-tidy wrapper for the open-source shim: clang_tidy_wrapper.py | **Existing, not approved, to be ported** |
| `starlark-rust/benchmark/` | 2 | Starlark benchmark runners: benchmark.py, run_benchmark.py | **Existing, not approved, to be ported** |
| `tests/core/` | 46 | Scripts run by the core integration tests, and one harness test: fail_compile.py, fail_indent.py, fail_large_error.py, fail_with_output.py, slow.py, slow.py, test.py, local_only.py, and 38 more | **Existing, not approved, to be ported** |
| `tests/e2e/` | 2 | End-to-end tests (daemon restart, Python launcher fixture): test_restart.py, app.py | **Existing, not approved, to be ported** |
| `tests/e2e_util/` | 21 | End-to-end test harness (buck API wrapper, golden files, helpers) and its tests: buck.py, buck_result.py, executable.py, fixtures.py, lsp.py, process.py, result.py, subscribe.py, and 13 more | **Existing, not approved, to be ported** |
| `tests/js_lockfiles/` | 1 | Yarn lockfile test: test_yarn_lockfiles.py | **Existing, not approved, to be ported** |
| `tests/lint_rules/` | 3 | Lint rules for the Python tests: no_inplace_true_in_build_isolated.py, no_redundant_inplace_false.py, no_unittest_skip.py | **Existing, not approved, to be ported** |
| `tests/tools/` | 1 | pytest-to-unittest converter: pytest_to_unittest.py | **Existing, not approved, to be ported** |
| `website/` | 1 | Documentation generator for the website: gen_docs.py | **Existing, not approved, to be ported** |
