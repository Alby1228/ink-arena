use crate::{AppState, authenticate, call_game_tool, no_cache, toolset};
use axum::Json;
use axum::extract::{State, rejection::JsonRejection};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};

const VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26"];

pub async fn handle(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Result<Json<Value>, JsonRejection>,
) -> Response {
    let faction = match authenticate(&state, &headers) {
        Ok(faction) => faction,
        Err(error) => return error,
    };
    if headers.get("MCP-Protocol-Version").is_some_and(|value| {
        value
            .to_str()
            .map_or(true, |version| !VERSIONS.contains(&version))
    }) {
        return rpc_error(
            Value::Null,
            -32600,
            "Unsupported MCP protocol version",
            StatusCode::BAD_REQUEST,
        );
    }
    let Json(message) = match body {
        Ok(message) => message,
        Err(error) => {
            let code = if matches!(error, JsonRejection::JsonSyntaxError(_)) {
                -32700
            } else {
                -32600
            };
            return rpc_error(Value::Null, code, &error.body_text(), error.status());
        }
    };

    let id = message.get("id").cloned();
    let method = message.get("method").and_then(Value::as_str);
    let valid_id = id
        .as_ref()
        .is_none_or(|id| id.is_string() || id.is_number());
    if message["jsonrpc"] != "2.0" || !valid_id || method.is_none() {
        return rpc_error(
            Value::Null,
            -32600,
            "Invalid JSON-RPC request",
            StatusCode::BAD_REQUEST,
        );
    }
    let Some(id) = id else {
        return StatusCode::ACCEPTED.into_response();
    };
    let params = &message["params"];
    let result = match method.expect("validated method") {
        "initialize" => {
            let Some(requested) = params["protocolVersion"].as_str() else {
                return rpc_error(id, -32602, "protocolVersion is required", StatusCode::OK);
            };
            let version = if VERSIONS.contains(&requested) {
                requested
            } else {
                VERSIONS[0]
            };
            json!({
                "protocolVersion": version,
                "capabilities": {"tools": {"listChanged": false}},
                "serverInfo": {"name": "ink-arena", "version": env!("CARGO_PKG_VERSION")},
                "instructions": "You command one faction in a fictional strategy game. Read battlefield.rules for fog, units, bridges and capital supply. Use plan_route to estimate travel. Write your strategy, dry-run opening orders locally and start your action loop before calling ready. The last ready starts combat immediately. During the live match, read battlefield and use submit_orders, choose_card or play_card with your next shared sequence whenever you want to act. Check tactics.hands and tactics.catalog before choosing and playing cards. Commands are executed on arrival."
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools": toolset::definitions()}),
        "tools/call" => {
            let Some(name) = params["name"].as_str() else {
                return rpc_error(id, -32602, "Tool name is required", StatusCode::OK);
            };
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let (value, is_error) = match call_game_tool(&state, faction, name, args) {
                Ok(value) => (value, false),
                Err(error) if error.code == "unknown_tool" => {
                    return rpc_error(id, -32602, &error.message, StatusCode::OK);
                }
                Err(error) => (error.body(), true),
            };
            json!({
                "content": [{"type": "text", "text": value.to_string()}],
                "structuredContent": value,
                "isError": is_error
            })
        }
        _ => return rpc_error(id, -32601, "Method not found", StatusCode::OK),
    };
    no_cache(Json(json!({"jsonrpc": "2.0", "id": id, "result": result})))
}

pub async fn no_event_stream(State(state): State<AppState>, headers: HeaderMap) -> Response {
    match authenticate(&state, &headers) {
        Ok(_) => (StatusCode::METHOD_NOT_ALLOWED, [(header::ALLOW, "POST")]).into_response(),
        Err(error) => error,
    }
}

fn rpc_error(id: Value, code: i32, message: &str, status: StatusCode) -> Response {
    no_cache((
        status,
        Json(json!({
            "jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}
        })),
    ))
}
