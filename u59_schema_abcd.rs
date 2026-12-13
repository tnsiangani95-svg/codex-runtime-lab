//! U59 extension: synthetic schema discrimination. Stock upstream CLI, local provider.
//! The D variant uses a representative dual-field input schema; no private definition.
//! Exposure results are observations, not a cognitive qualification.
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

// All values and schema fields below are synthetic. No private server or source is copied.
#[derive(Clone, Copy, Debug)]
enum Variant { Witness, A, B, C, D }
impl Variant {
    fn input(self) -> Value {
        match self {
            Self::Witness | Self::B => json!({"type":"object","properties":{"methode":{"type":"string"}},"required":["methode"],"additionalProperties":false}),
            Self::A => json!({"type":"object","properties":{"methode":{"type":"string","enum":["sample-method","sample-other"]}},"required":["methode"],"additionalProperties":false}),
            Self::C | Self::D => json!({"type":"object","properties":{"methode":{"type":"string","enum":["sample-method","sample-other"]},"ressource":{"type":"string","enum":["sample-resource","sample-decoy"]}},"additionalProperties":false,"description":"Exactly one field."}),
        }
    }
    fn output(self) -> Option<Value> {
        let single = json!({"type":"object","properties":{"id":{"type":"string"},"name":{"type":"string"},"sha256":{"type":"string"},"bytes":{"type":"integer"},"status":{"type":"string"},"text":{"type":"string"}},"required":["id","name","sha256","bytes","status","text"]});
        match self {
            Self::B => Some(single),
            Self::C => Some(json!({"type":"object","$defs":{"First":single.clone(),"Second":single},"anyOf":[{"$ref":"#/$defs/First"},{"$ref":"#/$defs/Second"}]})),
            _ => None,
        }
    }
}
struct Witness { calls: Arc<Mutex<Vec<String>>>, variant: Variant }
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
                let schema = if *name == "lire_methode" { self.variant.input() } else { json!({"type":"object","properties":{},"additionalProperties":false}) };
                let mut tool = json!({"name": name, "description":"Synthetic bounded witness", "inputSchema": schema});
                if *name == "lire_methode" {
                    if let Some(output) = self.variant.output() { tool["outputSchema"] = output; }
                }
                tool
            }).collect::<Vec<_>>()}),
            Some("tools/call") => {
                let name = body["params"]["name"].as_str().expect("name");
                self.calls.lock().unwrap().push(name.to_string());
                json!({"content":[{"type":"text","text":json!({"id":"SYNTHETIC","name":name,"status":"PASS","text":"public fixture"}).to_string()}],"isError":false})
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

async fn replay(label: &str, pinned_model: Option<&str>, lite: bool, variant: Variant, call: bool) -> Result<bool> {
    let test = test_codex_exec();
    let provider = responses::start_mock_server().await;
    let mcp = responses::start_mock_server().await;
    let calls = Arc::new(Mutex::new(Vec::new()));
    Mock::given(method("POST")).and(path("/mcp"))
        .respond_with(Witness { calls: Arc::clone(&calls), variant }).mount(&mcp).await;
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
    let mut replies = Vec::new();
    if call {
        let args = if matches!(variant, Variant::D) { r#"{"ressource":"sample-resource"}"# } else { r#"{"methode":"sample-method"}"# };
        replies.push(responses::sse(vec![
            responses::ev_response_created("schema-read"),
            responses::ev_function_call_with_namespace("read-1", NAMESPACE, "lire_methode", args),
            responses::ev_completed("schema-read"),
        ]));
    }
    replies.push(responses::sse(vec![responses::ev_response_created("schema-end"), responses::ev_assistant_message("schema-end", &answer), responses::ev_completed("schema-end")]));
    let scripted = responses::mount_sse_sequence(&provider, replies).await;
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
    assert_eq!(requests.len(), if call { 2 } else { 1 }, "unexpected number of provider requests");
    let mut present = true;
    for (index, request) in requests.iter().enumerate() {
        let wire = request.body_json();
        let body = if lite {
            assert!(wire.get("tools").is_none(), "unexpected standard tool list");
            assert_eq!(wire["input"][0]["type"], "additional_tools");
            &wire["input"][0]
        } else { &wire };
        let observed: Vec<_> = TOOLS.iter().copied().filter(|name| responses::namespace_child_tool(body, NAMESPACE, name).is_some()).collect();
        let reader = observed.contains(&"lire_methode");
        present &= reader;
        println!("SCHEMA_ABCD label={label} variant={variant:?} lite={lite} call={call} request={index} reader={reader} tools={observed:?}");
        assert!(TOOLS.iter().filter(|&&name| name != "lire_methode").all(|name| observed.contains(name)), "other tools changed");
        let tools = body["tools"].as_array().expect("tools array");
        for tool in tools {
            let name = tool["name"].as_str().unwrap_or("");
            assert_ne!(name, "collaboration");
            assert_ne!(name, "spawn_agent");
            assert!(!name.starts_with("collaboration."));
            assert!(responses::namespace_child_tool(body, name, "spawn_agent").is_none());
        }
    }
    if call {
        assert!(present, "reader must be exposed for scripted call");
        assert_eq!(*calls.lock().unwrap(), vec!["lire_methode".to_string()]);
        let events: Vec<Value> = std::str::from_utf8(&output.stdout)?.lines().map(serde_json::from_str).collect::<std::result::Result<_, _>>()?;
        assert!(!events.iter().any(|v| v["type"] == "turn.failed"));
        let done: Vec<_> = events.iter().filter(|v| v["type"] == "item.completed" && v["item"]["type"] == "mcp_tool_call"
            && v["item"]["tool"] == "lire_methode").collect();
        assert_eq!(done.len(), 1);
        assert_eq!(done[0]["item"]["server"], SERVER);
        assert_eq!(done[0]["item"]["status"], "completed");
        // Verify the text receipt has reached the second provider request, not just the host.
        assert!(requests[1].body_json().to_string().contains("public fixture"), "text receipt absent from provider request");
        println!("SCHEMA_ABCD_TEXT_RECEIPT_PASS {label} {variant:?}");
    } else {
        assert!(calls.lock().unwrap().is_empty());
    }
    Ok(present)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn schema_abcd() -> Result<()> {
    for (label, model, lite) in [("STANDARD", Some("gpt-5.5"), false), ("LITE", None, true)] {
        let mut observations = Vec::new();
        for variant in [Variant::Witness, Variant::A, Variant::B, Variant::C, Variant::D] {
            observations.push(replay(label, model, lite, variant, false).await?);
        }
        let verdict = if observations[0] && observations[1] && !observations[2] && !observations[3] && observations[4] {
            "SYNTHETIC_OUTPUT_SCHEMA_DISCRIMINATED"
        } else if observations[3] != observations[4] {
            "SYNTHETIC_C_D_DIFFERENCE"
        } else { "NOT_DISCRIMINATED" };
        println!("SCHEMA_ABCD_VERDICT {label} {observations:?} {verdict}");
        assert!(observations[0], "baseline not exposed");
        if observations[4] { replay(label, model, lite, Variant::D, true).await?; }
        else { println!("SCHEMA_ABCD_D_NOT_EXPOSED {label}"); }
    }
    println!("SCHEMA_ABCD_COMPLETE_NO_PROMOTION");
    Ok(())
}
