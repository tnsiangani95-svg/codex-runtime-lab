//! Public synthetic U59: replay U58 with agents.enabled=false on the stock,
//! unpatched codex-exec 0.172.0, with a scripted provider and a synthetic MCP server.
//! Question answered: with this exact override set and a code-mode-only model, are the seven
//! MCP tools declared directly to the model and is a native call executed? No real model.
use std::sync::{Arc, Mutex};
use anyhow::Result;
use core_test_support::responses;
use core_test_support::test_codex_exec::test_codex_exec;
use serde_json::{Value, json};
use wiremock::{Mock, Request, Respond, ResponseTemplate};
use wiremock::matchers::{method, path};

const SERVER: &str = "autoarchi_lot1";
const NAMESPACE: &str = "mcp__autoarchi_lot1";
const TOKEN: &str = "u58-synthetic-token";
const TOOLS: [&str; 7] = ["lire_methode", "lire_rendu_produit", "precalcul_structure", "rendre_parvis",
    "verifier_cache", "verifier_ifc", "verifier_programme"];
const URL_PLACEHOLDER: &str = "http://127.0.0.1:1/mcp";
// U58 worker overrides plus the agents switch (u58_contract.mission_config over frozen LIVE_CONFIG), generated, not retyped.
// Only two lines are substituted below, because the run has no ChatGPT login and no real provider:
// forced_login_method is dropped and model_provider points to the scripted local provider.
const C31_OVERRIDES: [&str; 40] = [
    r#"approval_policy="never""#,
    r#"forced_login_method="chatgpt""#,
    r#"model_provider="openai""#,
    r#"web_search="disabled""#,
    r#"hide_agent_reasoning=true"#,
    r#"features.shell_tool=false"#,
    r#"features.shell_snapshot=false"#,
    r#"features.apps=false"#,
    r#"features.multi_agent=false"#,
    r#"features.multi_agent_v2=false"#,
    r#"features.hooks=false"#,
    r#"features.goals=false"#,
    r#"features.memories=false"#,
    r#"features.view_image=false"#,
    r#"features.skill_mcp_dependency_install=false"#,
    r#"features.fast_mode=false"#,
    r#"features.ultrafast_mode=false"#,
    r#"features.browser_use=false"#,
    r#"features.browser_use_external=false"#,
    r#"features.computer_use=false"#,
    r#"features.plugins=false"#,
    r#"features.remote_plugin=false"#,
    r#"features.code_mode_host=false"#,
    r#"features.skill_search=false"#,
    r#"features.unified_exec=false"#,
    r#"features.browser_use_full_cdp_access=false"#,
    r#"features.image_generation=false"#,
    r#"features.code_mode=false"#,
    r#"features.in_app_browser=false"#,
    r#"features.daemon_auto_start=false"#,
    r#"features.unbounded_connection_retries=false"#,
    r#"features.auth_elicitation=false"#,
    r#"cli_auth_credentials_store="file""#,
    r#"check_for_update_on_startup=false"#,
    r#"history.persistence="none""#,
    r#"model_reasoning_summary="none""#,
    r#"sandbox_mode="read-only""#,
    r#"skills.bundled.enabled=false"#,
    r#"agents.enabled=false"#,
    r#"mcp_servers.autoarchi_lot1={url="http://127.0.0.1:1/mcp",bearer_token_env_var="AUTOARCHI_MCP_LAB_TOKEN",required=true,enabled_tools=["lire_methode", "lire_rendu_produit", "precalcul_structure", "rendre_parvis", "verifier_cache", "verifier_ifc", "verifier_programme"],omit_tools_from=["deferred","code_mode"],supports_parallel_tool_calls=true,default_tools_approval_mode="auto",tools={lire_methode={approval_mode="approve"},lire_rendu_produit={approval_mode="approve"},precalcul_structure={approval_mode="approve"},rendre_parvis={approval_mode="approve"},verifier_cache={approval_mode="approve"},verifier_ifc={approval_mode="approve"},verifier_programme={approval_mode="approve"}},startup_timeout_sec=60,tool_timeout_sec=660}"#,
];

struct Witness { calls: Arc<Mutex<Vec<String>>> }
impl Respond for Witness {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let auth = request.headers.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or("");
        assert_eq!(auth, format!("Bearer {TOKEN}"), "bearer token not forwarded");
        let body: Value = request.body_json().expect("MCP request");
        let result = match body["method"].as_str() {
            Some("initialize") => json!({
                "protocolVersion":"2025-11-25", "capabilities":{"tools":{}},
                "serverInfo":{"name":"synthetic-u58","version":"1"}
            }),
            Some("notifications/initialized") => return ResponseTemplate::new(202),
            Some("tools/list") => json!({"tools": TOOLS.iter().map(|name| {
                let schema = if *name == "lire_methode" {
                    json!({"type":"object","properties":{"methode":{"type":"string"}},"required":["methode"],"additionalProperties":false})
                } else {
                    json!({"type":"object","properties":{},"additionalProperties":false})
                };
                json!({"name": name, "description":"Synthetic bounded witness", "inputSchema": schema})
            }).collect::<Vec<_>>()}),
            Some("tools/call") => {
                let name = body["params"]["name"].as_str().expect("name");
                self.calls.lock().unwrap().push(name.to_string());
                json!({"content":[{"type":"text","text":format!("U58_RECEIPT_{name}")}],"isError":false})
            }
            other => panic!("unexpected MCP method: {other:?}"),
        };
        ResponseTemplate::new(200).set_body_json(json!({"jsonrpc":"2.0","id":body["id"],"result":result}))
    }
}

// Evidence first: every event, and the full text of any non-fatal error item (warnings).
fn report_run(label: &str, output: &std::process::Output, calls: &Arc<Mutex<Vec<String>>>) {
    eprintln!("U59 {label}: exit={:?} stdout_bytes={} stderr_bytes={} witness_calls={:?}",
        output.status.code(), output.stdout.len(), output.stderr.len(), calls.lock().unwrap());
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        match serde_json::from_str::<Value>(line) {
            Ok(v) => {
                let kind = v["type"].as_str().unwrap_or("unknown");
                if matches!(kind, "error" | "turn.failed") || v["item"]["type"] == "error" {
                    let diagnostic: String = v.to_string().chars().take(8192).collect();
                    eprintln!("U59 {label} diagnostic={diagnostic}");
                } else {
                    eprintln!("U59 {label} event={kind} item_type={} tool={} status={}",
                        v["item"]["type"], v["item"]["tool"], v["item"]["status"]);
                }
            }
            Err(err) => eprintln!("U59 {label} invalid JSONL: {err}"),
        }
    }
    let stderr: String = String::from_utf8_lossy(&output.stderr).chars().take(8192).collect();
    eprintln!("U59 {label} stderr={stderr}");
}

async fn replay(label: &str, pinned_model: Option<&str>, lite: bool) -> Result<()> {
    let test = test_codex_exec();
    let provider = responses::start_mock_server().await;
    let mcp = responses::start_mock_server().await;
    let calls = Arc::new(Mutex::new(Vec::new()));
    Mock::given(method("POST")).and(path("/mcp"))
        .respond_with(Witness { calls: Arc::clone(&calls) }).mount(&mcp).await;
    // Synthetic catalog only. Keep tool mode fixed across the two wire formats.
    let mut catalog: Value = serde_json::from_str(include_str!("../../../models-manager/models.json"))?;
    for model in catalog["models"].as_array_mut().expect("models") {
        model["tool_mode"] = json!("code_mode_only");
        model["supports_search_tool"] = json!(true);
        model["use_responses_lite"] = json!(lite);
    }
    let catalog_file = test.home_path().join("synthetic-models.json");
    std::fs::write(&catalog_file, serde_json::to_vec(&catalog)?)?;
    let mut overrides: Vec<String> = Vec::new();
    for item in C31_OVERRIDES {
        if item.starts_with("forced_login_method=") { continue; }
        let item = if item.starts_with("model_provider=") { r#"model_provider="u58_http""#.to_owned() }
            else { item.replace(URL_PLACEHOLDER, &format!("{}/mcp", mcp.uri())) };
        overrides.push(item);
    }
    overrides.push(format!("model_catalog_json={}", serde_json::to_string(&catalog_file)?));
    overrides.push(format!(r#"model_providers.u58_http={{name="Synthetic HTTP SSE",base_url={},wire_api="responses",supports_websockets=false,requires_openai_auth=false}}"#,
        serde_json::to_string(&format!("{}/v1", provider.uri()))?));
    if let Some(model) = pinned_model { overrides.push(format!("model={}", serde_json::to_string(model)?)); }
    let answer = json!({"conclusion":"synthetic","analyse":"NON|INCONNU\nsynthetic","competences_utilisees":[],"limites":[],"lecon":null}).to_string();
    let scripted = responses::mount_sse_sequence(&provider, vec![
        responses::sse(vec![
            responses::ev_response_created("u58-1"),
            responses::ev_function_call_with_namespace("read-1", NAMESPACE, "lire_methode", r#"{"methode":"systematic-debugging"}"#),
            responses::ev_completed("u58-1"),
        ]),
        responses::sse(vec![responses::ev_response_created("u58-2"), responses::ev_assistant_message("u58-2", &answer), responses::ev_completed("u58-2")]),
    ]).await;
    let schema = test.home_path().join("schema.json");
    std::fs::write(&schema, r#"{"type":"object","additionalProperties":false,"required":["conclusion","analyse","competences_utilisees","limites","lecon"],"properties":{"conclusion":{"type":"string"},"analyse":{"type":"string"},"competences_utilisees":{"type":"array","items":{"type":"string"}},"limites":{"type":"array","items":{"type":"string"}},"lecon":{"type":["string","null"],"maxLength":1500}}}"#)?;
    let last = test.home_path().join("answer.json");
    let mut cmd = test.cmd();
    cmd.env("AUTOARCHI_MCP_LAB_TOKEN", TOKEN)
        .args(["--sandbox", "read-only", "--ignore-user-config", "--strict-config"]);
    for item in &overrides { cmd.arg("-c").arg(item); }
    let cwd = test.cwd_path().to_path_buf();
    cmd.arg("-C").arg(&cwd).args(["--skip-git-repo-check", "--output-schema"]).arg(&schema)
        .arg("--output-last-message").arg(&last).args(["--json", "--color", "never", "-"])
        .write_stdin("Synthetic U58 mission. Choose and read one method if useful.");
    let output = cmd.output()?;
    report_run(label, &output, &calls);
    let requests = scripted.requests();
    assert!(output.status.success(), "exec failed: {:?}", output);
    assert_eq!(requests.len(), 2, "expected one read followed by a final answer");
    for (index, request) in requests.iter().enumerate() {
        let wire = request.body_json();
        // core/tests/suite/responses_lite.rs uses input[0] for the tool list.
        let body = if lite {
            assert!(wire.get("tools").is_none(), "unexpected standard tool list");
            assert_eq!(wire["input"][0]["type"], "additional_tools");
            &wire["input"][0]
        } else {
            assert_ne!(wire["input"][0]["type"], "additional_tools");
            &wire
        };
        for name in TOOLS {
            assert!(responses::namespace_child_tool(body, NAMESPACE, name).is_some(),
                "{label} request {index}: missing {name}");
        }
        eprintln!("U59 {label} request {index} lite={lite} direct_mcp={}", TOOLS.len());
        let tools = body["tools"].as_array().expect("tools array");
        for tool in tools {
            let name = tool["name"].as_str().unwrap_or("");
            assert_ne!(name, "collaboration");
            assert_ne!(name, "spawn_agent");
            assert!(!name.starts_with("collaboration."));
            assert!(responses::namespace_child_tool(body, name, "spawn_agent").is_none());
        }
    }
    assert_eq!(*calls.lock().unwrap(), vec!["lire_methode".to_string()], "native MCP call not executed");
    let events: Vec<Value> = std::str::from_utf8(&output.stdout)?.lines().map(serde_json::from_str).collect::<std::result::Result<_, _>>()?;
    assert!(!events.iter().any(|v| v["type"] == "turn.failed"));
    let done: Vec<_> = events.iter().filter(|v| v["type"] == "item.completed" && v["item"]["type"] == "mcp_tool_call"
        && v["item"]["tool"] == "lire_methode").collect();
    assert_eq!(done.len(), 1, "native completion event missing");
    assert_eq!(done[0]["item"]["server"], SERVER);
    assert_eq!(done[0]["item"]["status"], "completed");
    println!("U59_C31_CONFIG_{label}_PASS");
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn c31_config_model_unset() -> Result<()> { replay("MODEL_UNSET", None, false).await }

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn c31_config_model_unset_lite() -> Result<()> { replay("MODEL_UNSET_LITE", None, true).await }

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn c31_config_model_pinned() -> Result<()> { replay("MODEL_PINNED", Some("gpt-5.5"), false).await }
