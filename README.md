# Native runtime laboratory — public synthetic test candidate

This standalone laboratory contains a newly authored, **uncompiled** Rust test and one GitHub Actions workflow. It uses only public upstream Codex source and synthetic witnesses. It does not contain project archives, model files, private paths, credentials, or operator receipts.

## Run
Create a separate **public** GitHub repository, initialized with a README. Add `u50_fixture.rs` and `.github/workflows/native-lab.yml` at the repository root and workflow path. The first push of the workflow to main triggers the laboratory; it can also be run manually from Actions. Subsequent changes to the workflow on main also trigger a run. Do not configure any API secrets or select paid runners. The workflow refuses private repositories. Standard public Ubuntu runner only. See https://docs.github.com/en/actions/concepts/billing-and-usage . Logs are public; use only the supplied synthetic test.

## Scope
Pinned upstream `rust-v0.172.0`, commit `3d86e43b075adeba2193ec5c22ac92f55afd82e6`; guard checks commit and relevant Git blobs. Reuses upstream `test_codex`, local SSE mock and Wiremock HTTP MCP responder, and the original startup ToolPolicy contract. Tests synthetic unannotated tools under Never + Auto, then explicit approval of one synthetic tool only. Verifies direct declarations, blocked unapproved tool, blocked internal/shell calls, immutable startup ceiling, and matching witness receipt. It is not a new router. No production authorization is granted. The two test sentinels must both appear alongside successful cargo exit. Compilation, runner resources, exact namespace representation and expected denial behavior have not been verified yet. Failures are diagnostic evidence, not reasons to relax restrictions.

## Limits
No proof of resume, Mac CLI integration, actual skills, native MCP event correlation, or production approvals. Wiremock is not the actual Python MCP SDK or U47 server. No independent proof of fully closed network in the runner; build downloads public dependencies, local test provider is supplied by upstream fixture. No claims of passing Rust tests before execution. If test or compilation fails, preserve logs. This is a first combined native test candidate, not promotion.

Upstream references:
- https://github.com/openai/codex/blob/rust-v0.172.0/codex-rs/core/tests/suite/managed_threads_tests.rs
- https://github.com/openai/codex/blob/rust-v0.172.0/codex-rs/core/tests/suite/mcp_sandbox_tests.rs
- https://github.com/openai/codex/blob/rust-v0.172.0/codex-rs/core/tests/suite/mcp_tool_exposure.rs
- https://github.com/openai/codex/blob/rust-v0.172.0/codex-rs/core/tests/suite/model_runtime_selectors.rs

## U58 — replay of the C-31 worker configuration (stock binary)
`u58_cli.rs` and `.github/workflows/u58-c31-config.yml` replay, on the **unpatched** `codex-exec` of `rust-v0.172.0`, the exact override list that the private worker passed to Codex in the C-31 session (generated from its contract, not retyped). Only two lines differ, because there is no ChatGPT login and no real provider: `forced_login_method` is dropped and `model_provider` points to a scripted local provider. Every catalog model is set to `code_mode_only`, as the fail-closed warning seen in U61 and C-31 implies. Two cases: model unset (as in C-31) and model pinned (`gpt-5.5`, as in U57). Each asserts that the seven MCP tools are declared directly to the model and that one native `lire_methode` call is executed and completed. Warnings and declared tools are printed before any assertion. Synthetic MCP server, no real model, no project data; a pass is not a promotion and does not prove behaviour of the real provider or account.
