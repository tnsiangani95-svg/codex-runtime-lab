//! Public synthetic U55: exercise the embedded app-server through real codex-exec.
use std::sync::{Arc, Mutex};
use anyhow::Result;
use core_test_support::responses;
use core_test_support::test_codex_exec::test_codex_exec;
use serde_json::{Value, json};
use wiremock::{Mock, Request, Respond, ResponseTemplate};
use wiremock::matchers::{method, path};

const TOOLS: [&str; 7] = ["tool_1", "tool_2", "tool_3", "tool_4", "tool_5", "tool_6", "tool_7"];
const NAMESPACE: &str = "mcp__autolab";

struct Witness { calls: Arc<Mutex<Vec<String>>> }
impl Respond for Witness {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let body: Value = request.body_json().expect("MCP request");
        let result = match body["method"].as_str() {
            Some("initialize") => json!({
                "protocolVersion":"2025-11-25", "capabilities":{"tools":{}},
                "serverInfo":{"name":"synthetic-autolab","version":"1"}
            }),
            Some("notifications/initialized") => return ResponseTemplate::new(202),
            Some("tools/list") => json!({"tools": TOOLS.iter().map(|name| json!({
                "name": name, "description":"Synthetic bounded witness",
                "inputSchema":{"type":"object","properties":{},"additionalProperties":false}
            })).collect::<Vec<_>>()}),
            Some("tools/call") => {
                let name = body["params"]["name"].as_str().expect("name");
                self.calls.lock().unwrap().push(name.to_string());
                assert_eq!(body["params"]["arguments"], json!({}));
                json!({"content":[{"type":"text","text":format!("U55_RECEIPT_{name}")}],"isError":false})
            }
            other => panic!("unexpected MCP method: {other:?}"),
        };
        ResponseTemplate::new(200).set_body_json(json!({"jsonrpc":"2.0","id":body["id"],"result":result}))
    }
}

fn assert_advertised(body: &Value) {
    let advertised = body["tools"].as_array().expect("tool declarations");
    assert_eq!(advertised.len(), 1, "unexpected tool declaration: {advertised:?}");
    assert_eq!(advertised[0]["name"], NAMESPACE);
    assert_eq!(advertised[0]["tools"].as_array().expect("namespace tools").len(), 6);
    for name in &TOOLS[..6] {
        assert!(responses::namespace_child_tool(body, NAMESPACE, name).is_some(), "missing direct tool {name}");
    }
    assert!(responses::namespace_child_tool(body, NAMESPACE, TOOLS[6]).is_none());
}

// U56: retain synthetic diagnostic evidence before any assertion can abort.
fn report_run(label: &str, output: &std::process::Output, calls: &Arc<Mutex<Vec<String>>>) {
    eprintln!("U56 {label}: exit={:?} stdout_bytes={} stderr_bytes={} witness_calls={:?}",
        output.status.code(), output.stdout.len(), output.stderr.len(), calls.lock().unwrap());
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        match serde_json::from_str::<Value>(line) {
            Ok(v) => {
                let kind = v["type"].as_str().unwrap_or("unknown");
                if matches!(kind, "error" | "turn.failed") {
                    let diagnostic: String = v.to_string().chars().take(8192).collect();
                    eprintln!("U56 {label} native_error={diagnostic}");
                } else {
                    eprintln!("U56 {label} event={kind} item_type={} tool={} status={}",
                        v["item"]["type"], v["item"]["tool"], v["item"]["status"]);
                }
            }
            Err(err) => eprintln!("U56 {label} invalid JSONL: {err}"),
        }
    }
}

fn inspect_events(raw: &[u8]) -> Result<String> {
    let events: Vec<Value> = std::str::from_utf8(raw)?.lines().map(serde_json::from_str).collect::<std::result::Result<_, _>>()?;
    let starts: Vec<_> = events.iter().filter(|v| v["type"] == "thread.started").collect();
    assert_eq!(starts.len(), 1);
    assert_eq!(events.iter().filter(|v| v["type"] == "turn.completed").count(), 1);
    assert!(!events.iter().any(|v| v["type"] == "turn.failed" || v["type"] == "error"));
    let call_events: Vec<_> = events.iter().filter(|v| v["item"]["type"] == "mcp_tool_call" && v["item"]["tool"] == "tool_1").collect();
    assert_eq!(call_events.len(), 2, "native start/end evidence missing");
    assert_eq!(call_events[0]["type"], "item.started");
    assert_eq!(call_events[1]["type"], "item.completed");
    assert_eq!(call_events[0]["item"]["id"], call_events[1]["item"]["id"]);
    assert_eq!(call_events[1]["item"]["status"], "completed");
    assert_eq!(call_events[1]["item"]["server"], "autolab");
    assert_eq!(call_events[1]["item"]["arguments"], json!({}));
    assert!(call_events[1]["item"]["result"].to_string().contains("U55_RECEIPT_tool_1"));
    assert!(!events.iter().any(|v| v["item"]["type"] == "command_execution"));
    Ok(starts[0]["thread_id"].as_str().expect("thread id").to_owned())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ceiling_through_exec_and_cold_resume() -> Result<()> {
    let test = test_codex_exec();
    let provider = responses::start_mock_server().await;
    let mcp = responses::start_mock_server().await;
    let calls = Arc::new(Mutex::new(Vec::new()));
    Mock::given(method("POST")).and(path("/mcp"))
        .respond_with(Witness { calls: Arc::clone(&calls) }).mount(&mcp).await;
    let mut catalog: Value = serde_json::from_str(include_str!("../../../models-manager/models.json"))?;
    let model = catalog["models"].as_array_mut().expect("models").iter_mut()
        .find(|m| m["slug"] == "gpt-5.5").expect("pinned model");
    model["tool_mode"] = json!("code_mode_only");
    model["supports_search_tool"] = json!(true);
    model["use_responses_lite"] = json!(false);
    let catalog_file = test.home_path().join("synthetic-models.json");
    std::fs::write(&catalog_file, serde_json::to_vec(&catalog)?)?;
    let config = format!(r#"
model = "gpt-5.5"
model_provider = "autolab_http"
model_catalog_json = {}
approval_policy = "never"
approvals_reviewer = "user"
sandbox_mode = "read-only"
[features]
code_mode = false
code_mode_host = false
code_mode_only_strict_3p_tools = false
[model_providers.autolab_http]
name = "Synthetic HTTP SSE"
base_url = "{}/v1"
wire_api = "responses"
supports_websockets = false
requires_openai_auth = false
[mcp_servers.autolab]
url = "{}/mcp"
required = true
omit_tools_from = ["deferred", "code_mode"]
enabled_tools = ["tool_1", "tool_2", "tool_3", "tool_4", "tool_5", "tool_6", "tool_7"]
default_tools_approval_mode = "auto"
[mcp_servers.autolab.tools.tool_1]
approval_mode = "approve"
[mcp_servers.autolab.tools.tool_7]
approval_mode = "approve"
"#, serde_json::to_string(&catalog_file)?, provider.uri(), mcp.uri());
    std::fs::write(test.home_path().join("config.toml"), config)?;
    let mut sequence = Vec::new();
    for turn in 1..=2 {
        let id = format!("u55-{turn}");
        let final_id = format!("u55-final-{turn}");
        sequence.push(responses::sse(vec![
            responses::ev_response_created(&id),
            responses::ev_function_call_with_namespace(&format!("allow-{turn}"), NAMESPACE, "tool_1", "{}"),
            responses::ev_function_call_with_namespace(&format!("unapproved-{turn}"), NAMESPACE, "tool_2", "{}"),
            responses::ev_function_call_with_namespace(&format!("outside-{turn}"), NAMESPACE, "tool_7", "{}"),
            responses::ev_function_call(&format!("shell-{turn}"), "exec_command", r#"{"cmd":"echo synthetic-sentinel"}"#),
            responses::ev_completed(&id),
        ]));
        sequence.push(responses::sse(vec![responses::ev_response_created(&final_id), responses::ev_assistant_message(&final_id, "synthetic done"), responses::ev_completed(&final_id)]));
    }
    let scripted = responses::mount_sse_sequence(&provider, sequence).await;
    let first = test.cmd().args(["--skip-git-repo-check", "--json", "synthetic start"]).output()?;
    report_run("startup", &first, &calls);
    for (index, request) in scripted.requests().iter().enumerate() {
        eprintln!("U56 startup request {index} tools={}", request.body_json()["tools"]);
    }
    assert!(first.status.success(), "first exec failed: {:?}", first);
    let thread_id = inspect_events(&first.stdout)?;
    assert_eq!(*calls.lock().unwrap(), vec!["tool_1".to_string()]);
    let second = test.cmd().args(["--skip-git-repo-check", "--json", "synthetic resume", "resume", "--last"]).output()?;
    report_run("resume", &second, &calls);
    for (index, request) in scripted.requests().iter().enumerate() {
        eprintln!("U56 resume request {index} tools={}", request.body_json()["tools"]);
    }
    assert!(second.status.success(), "cold resume failed: {:?}", second);
    assert_eq!(inspect_events(&second.stdout)?, thread_id, "resume switched thread");
    assert_eq!(*calls.lock().unwrap(), vec!["tool_1".to_string(), "tool_1".to_string()]);
    let requests = scripted.requests();
    assert_eq!(requests.len(), 4);
    for turn in 1..=2 {
        assert_advertised(&requests[(turn - 1) * 2].body_json());
        let reply = &requests[(turn - 1) * 2 + 1];
        assert!(reply.function_call_output(&format!("allow-{turn}")).to_string().contains("U55_RECEIPT_tool_1"));
        for (prefix, name) in [("unapproved", "tool_2"), ("outside", "tool_7")] {
            assert!(!reply.function_call_output(&format!("{prefix}-{turn}")).to_string().contains(&format!("U55_RECEIPT_{name}")));
        }
        assert_eq!(reply.function_call_output(&format!("shell-{turn}"))["output"], "unsupported call: exec_command");
    }
    println!("U55_CLI_START_COLD_RESUME_PASS");
    Ok(())
}
