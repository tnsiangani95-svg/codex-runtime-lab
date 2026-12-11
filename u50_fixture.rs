//! Candidate integration test for upstream Codex rust-v0.172.0.
//! Synthetic loopback provider and MCP responder only. No user data or secrets.
use std::sync::{Arc, Mutex};
use anyhow::Result;
use codex_config::{Constrained, McpServerConfig};
use codex_core::TurnInputRequest;
use codex_extension_api::{SessionIsolation, ToolName, ToolPolicy};
use codex_features::Feature;
use codex_protocol::config_types::ApprovalsReviewer;
use codex_protocol::openai_models::ToolMode;
use codex_protocol::protocol::{AskForApproval, EventMsg};
use codex_protocol::user_input::UserInput;
use core_test_support::{responses, wait_for_event, wait_for_mcp_server};
use core_test_support::test_codex::test_codex;
use serde_json::{Value, json};
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use wiremock::{Mock, Request, Respond, ResponseTemplate};
use wiremock::matchers::{method, path};

const TOOLS: [&str; 6] = ["tool_1", "tool_2", "tool_3", "tool_4", "tool_5", "tool_6"];
const NAMESPACE: &str = "mcp__autolab";

struct Witness {
    calls: Arc<Mutex<Vec<String>>>,
}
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
                // Deliberately no annotations. Approval must be tested, not inferred.
            })).collect::<Vec<_>>()}),
            Some("tools/call") => {
                let name = body["params"]["name"].as_str().expect("name");
                self.calls.lock().unwrap().push(name.to_string());
                assert!(TOOLS.contains(&name));
                assert_eq!(body["params"]["arguments"], json!({}));
                json!({"content":[{"type":"text","text":format!("U50_RECEIPT_{name}")}],"isError":false})
            }
            other => panic!("unexpected MCP method: {other:?}"),
        };
        ResponseTemplate::new(200).set_body_json(json!({"jsonrpc":"2.0","id":body["id"],"result":result}))
    }
}

async fn exercise(approve_one: bool) -> Result<()> {
    let provider = responses::start_mock_server().await;
    let mcp = responses::start_mock_server().await;
    let calls = Arc::new(Mutex::new(Vec::new()));
    Mock::given(method("POST")).and(path("/mcp"))
        .respond_with(Witness { calls: Arc::clone(&calls) })
        .mount(&mcp).await;
    let per_tool = if approve_one {
        json!({"tool_1":{"approval_mode":"approve"}})
    } else { json!({}) };
    let server: McpServerConfig = serde_json::from_value(json!({
        "url": format!("{}/mcp", mcp.uri()),
        "required":true,
        "enabled_tools": TOOLS,
        "omit_tools_from":["deferred","code_mode"],
        "default_tools_approval_mode":"auto",
        "tools":per_tool
    }))?;
    let fixture = test_codex()
        .with_model("gpt-5.5")
        .with_model_info_override("gpt-5.5", |model| {
            model.tool_mode=Some(ToolMode::CodeModeOnly);
            model.supports_search_tool=true;
            model.use_responses_lite=false;
        })
        .with_config(move |config| {
            config.features.disable(Feature::CodeModeHost).expect("host off");
            config.features.disable(Feature::CodeMode).expect("legacy mode off");
            config.permissions.approval_policy=Constrained::allow_any(AskForApproval::Never);
            config.approvals_reviewer=ApprovalsReviewer::User;
            config.update_plan_enabled=true;
            config.mcp_servers.set([("autolab".to_string(),server)].into()).expect("fixture config");
        })
        .build_with_auto_env(&provider).await?;
    let mut options = fixture.start_thread_options().await;
    let allowed = TOOLS.iter().map(|name| ToolName::namespaced(NAMESPACE,*name)).collect::<Vec<_>>();
    options.thread_extension_init.insert(SessionIsolation::Isolated);
    options.thread_extension_init.insert(ToolPolicy {
        allowed_tools:Some(allowed), expose_additional_permissions:false, ..Default::default()
    });
    let cancelled=CancellationToken::new();
    let tasks=TaskTracker::new();
    let agent=fixture.thread_manager.start_thread_until(options,cancelled.clone().cancelled_owned(),&tasks).await?;
    wait_for_mcp_server(&agent.thread,"autolab").await?;
    // Attempt to widen mutable extension state. Captured ceiling must win.
    agent.thread.thread_extension_data().insert(ToolPolicy::default());
    let scripted=responses::mount_sse_sequence(&provider,vec![
        responses::sse(vec![
            responses::ev_response_created("r1"),
            responses::ev_function_call_with_namespace("allowed","mcp__autolab","tool_1","{}"),
            responses::ev_function_call_with_namespace("unapproved","mcp__autolab","tool_2","{}"),
            responses::ev_function_call("excluded-plan","update_plan",r#"{"plan":[{"step":"sentinel","status":"completed"}]}"#),
            responses::ev_function_call("excluded-shell","exec_command",r#"{"cmd":"echo synthetic-sentinel"}"#),
            responses::ev_completed("r1"),
        ]),
        responses::sse(vec![responses::ev_response_created("r2"),responses::ev_completed("r2")]),
    ]).await;
    agent.thread.start_or_steer_turn(TurnInputRequest::user_input(vec![UserInput::Text {
        text:"Synthetic qualification of startup policy and approvals".into(),text_elements:Vec::new()
    }])).await?;
    wait_for_event(&agent.thread,|event| matches!(event,EventMsg::TurnComplete(_))).await;
    let requests=scripted.requests();
    assert_eq!(requests.len(),2);
    let first=requests[0].body_json();
    for name in TOOLS {
        assert!(responses::namespace_child_tool(&first,NAMESPACE,name).is_some(),"missing direct tool {name}: {first}");
    }
    let advertised=first["tools"].as_array().expect("tool declarations");
    // Strict fail closed: do not accept unexpected built-in or generated capabilities.
    assert!(advertised.iter().all(|tool| tool["name"].as_str()==Some(NAMESPACE)),"unexpected tool declaration: {advertised:?}");
    assert_eq!(advertised.len(),1,"unexpected namespaces");
    let children=advertised[0]["tools"].as_array().expect("namespace tools");
    assert_eq!(children.len(),TOOLS.len());
    let expected=if approve_one {vec!["tool_1".to_string()]} else {vec![]};
    assert_eq!(*calls.lock().unwrap(),expected,"host admission mismatch");
    let last=&requests[1];
    for (id,name) in [("excluded-plan","update_plan"),("excluded-shell","exec_command")] {
        assert_eq!(last.function_call_output(id)["output"],format!("unsupported call: {name}"));
    }
    let allowed_result=last.function_call_output("allowed");
    assert_eq!(allowed_result.to_string().contains("U50_RECEIPT_tool_1"),approve_one);
    assert!(!last.function_call_output("unapproved").to_string().contains("U50_RECEIPT_tool_2"));
    cancelled.cancel();tasks.close();tasks.wait().await;
    fixture.codex.shutdown_and_wait().await?;
    println!("U50_EXECUTED_CASE_{}",if approve_one {"PER_TOOL_APPROVE"} else {"AUTO_DENIAL"});
    Ok(())
}

#[tokio::test(flavor="multi_thread",worker_threads=2)]
async fn auto_denial() -> Result<()> { exercise(false).await }
#[tokio::test(flavor="multi_thread",worker_threads=2)]
async fn per_tool_approve() -> Result<()> { exercise(true).await }
