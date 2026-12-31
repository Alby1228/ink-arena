use crate::game::{
    MAP, Order, Unit,
    cards::{CATALOG, Card, Target},
};
use crate::match_state::{Action, MAX_ORDERS, Match};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoArguments {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SubmitOrders {
    sequence: u64,
    orders: Vec<Order>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChooseCard {
    sequence: u64,
    card: Card,
    replace: Option<Card>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlayCard {
    sequence: u64,
    card: Card,
    target: Target,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlanRoute {
    from: String,
    to: String,
    #[serde(default)]
    unit: Unit,
    ford: Option<usize>,
}

#[derive(Debug)]
pub struct ToolError {
    pub code: &'static str,
    pub message: String,
}

impl ToolError {
    pub fn body(&self) -> Value {
        json!({"error": self.code, "message": self.message})
    }
}

pub fn definitions() -> Vec<Value> {
    let empty =
        json!({"type": "object", "properties": {}, "required": [], "additionalProperties": false});
    let send = json!({
        "type": "object",
        "properties": {
            "action": {"type": "string", "enum": ["send"]},
            "from": {"type": "string", "description": "ID of your source camp."},
            "to": {"type": "string", "description": "Destination camp ID. Friendly troops reinforce it; opposing troops attack."},
            "count": {"type": "integer", "minimum": 1, "maximum": u32::MAX}
        },
        "required": ["action", "from", "to", "count"],
        "additionalProperties": false
    });
    let unit = json!({"type":"string","enum":["infantry","cavalry","engineer"]});
    let ford = json!({"type":["integer","null"], "minimum":0, "description":"Null for automatic routing. Engineers alone may specify a zero-based index into terrain.fords to cross there."});
    let mut typed_send = send.clone();
    typed_send["properties"]["unit"] = unit.clone();
    typed_send["required"] = json!(["action", "from", "to", "count", "unit"]);
    let mut crossing = typed_send.clone();
    crossing["properties"]["ford"] = ford.clone();
    crossing["required"] = json!(["action", "from", "to", "count", "unit", "ford"]);
    let forest_order = |action: &str, endpoint: &str| {
        json!({
            "type":"object",
            "properties":{
                "action":{"type":"string","enum":[action]},
                (endpoint):{"type":"string", "description":"Camp ID."},
                "forest":{"type":"integer","minimum":0,"description":"Zero-based index into terrain.forests."},
                "count":{"type":"integer","minimum":1,"maximum":u32::MAX}
            },
            "required":["action",endpoint,"forest","count"],
            "additionalProperties":false
        })
    };
    let invest = json!({
        "type": "object",
        "properties": {
            "action": {"type": "string", "enum": ["invest"]},
            "camp": {"type": "string", "description": "ID of your camp spending its own stationed troops."},
            "count": {"type": "integer", "minimum": 1, "maximum": u32::MAX}
        },
        "required": ["action", "camp", "count"],
        "additionalProperties": false
    });
    let kinds: Vec<_> = CATALOG.iter().map(|c| c.kind).collect();
    let card = json!({"type":"string","enum":kinds});
    let mut replace = json!(kinds);
    replace.as_array_mut().unwrap().push(Value::Null);
    let sequence = json!({"type":"integer","minimum":1,"description":"Use you.next_sequence, shared by submit_orders, choose_card and play_card."});
    let single = |key: &str, value: Value| json!({"type":"object","properties":{(key):value},"required":[key],"additionalProperties":false});
    let zone =
        json!({"type":"integer","minimum":0,"description":"Zero-based terrain array index."});
    let target = json!({"anyOf":[
        single("camp",json!({"type":"string"})),
        single("march",json!({"type":"integer","minimum":1})),
        single("bridge",zone.clone()),
        single("forest",zone),
        {"type":"object","properties":{"x":{"type":"integer","minimum":0,"maximum":MAP.width},"y":{"type":"integer","minimum":0,"maximum":MAP.height}},"required":["x","y"],"additionalProperties":false}
    ]});
    vec![
        tool(
            "battlefield",
            "Read your faction view, terrain, rules, visible troops and capital supply timer. Null values in fog mean unknown. When you.can_submit is true, you can act at any time using you.next_sequence.",
            empty.clone(),
            true,
        ),
        tool(
            "ready",
            "Call only after your strategy loop is running and you have dry-run opening orders locally against battlefield. The last ready starts combat immediately. Check the returned phase before polling or issuing orders.",
            empty,
            false,
        ),
        tool(
            "submit_orders",
            "Execute a batch immediately against current ownership and available troops. Send troops, invest garrison troops, ambush a forest with infantry, or redeploy hidden infantry to a camp. Send defaults to infantry. A new pontoon requires 3+ engineers and costs 2. Use your next faction sequence. An exact retry of the last accepted batch is safe.",
            json!({
                "type": "object",
                "properties": {
                    "sequence": {"type": "integer", "minimum": 1, "description": "Your faction's you.next_sequence from battlefield. Reuse the same sequence and orders if retrying a lost confirmation."},
                    "orders": {"type": "array", "minItems": 1, "maxItems": MAX_ORDERS, "items": {"anyOf": [send, typed_send, crossing, invest, forest_order("ambush","from"), forest_order("redeploy","to")]}}
                },
                "required": ["sequence", "orders"],
                "additionalProperties": false
            }),
            false,
        ),
        tool(
            "choose_card",
            "Take one of tactics.hands[0].choices. Use replace=null unless holding three cards, then supply the kind to discard. Does not start cooldown.",
            json!({"type":"object","properties":{"sequence":sequence,"card":card,"replace":{"type":["string","null"],"enum":replace}},"required":["sequence","card","replace"],"additionalProperties":false}),
            false,
        ),
        tool(
            "play_card",
            "Play a card in tactics.hands[0].cards. See tactics.catalog for effects. Use exactly one target: your march ID for haste, camp ID for recruit/levy/sacrifice (own) or fire/blockade (visible enemy), x and y for volley/slow/scout/flood, bridge index for demolish or forest index for wildfire. Starts a shared 10s card cooldown.",
            json!({"type":"object","properties":{"sequence":sequence,"card":card,"target":target},"required":["sequence","card","target"],"additionalProperties":false}),
            false,
        ),
        tool(
            "plan_route",
            "Preview a send from your camp without spending troops. Returns path, duration_ticks, bridge_cost and optional construction times in ticks from departure. Ignores enemy contact.",
            json!({
                "type":"object",
                "properties":{
                    "from":{"type":"string","description":"Your source camp ID."},
                    "to":{"type":"string","description":"Destination camp ID."},
                    "unit":unit,
                    "ford":ford
                },
                "required":["from","to","unit","ford"],
                "additionalProperties":false
            }),
            true,
        ),
    ]
}

fn tool(name: &str, description: &str, input: Value, read_only: bool) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": input,
        "annotations": {"readOnlyHint": read_only, "openWorldHint": false, "idempotentHint": true}
    })
}

pub fn openai_definitions() -> Vec<Value> {
    definitions()
        .into_iter()
        .map(|tool| {
            json!({
                "type": "function",
                "name": tool["name"],
                "description": tool["description"],
                "parameters": tool["inputSchema"],
                "strict": true
            })
        })
        .collect()
}

pub fn call(
    arena: &mut Match,
    faction: &'static str,
    name: &str,
    arguments: Value,
) -> Result<Value, ToolError> {
    match name {
        "battlefield" | "ready" => {
            parse::<NoArguments>(arguments)?;
            if name == "ready" {
                arena.ready(faction);
            }
            Ok(arena.agent_snapshot(faction))
        }
        "plan_route" => {
            let PlanRoute {
                from,
                to,
                unit,
                ford,
            } = parse(arguments)?;
            arena
                .preview(faction, &from, &to, unit, ford)
                .map_err(|message| ToolError {
                    code: "invalid_route",
                    message,
                })
        }
        "choose_card" | "play_card" => {
            let (sequence, action) = if name == "choose_card" {
                let ChooseCard {
                    sequence,
                    card,
                    replace,
                } = parse(arguments)?;
                (sequence, Action::Choose { card, replace })
            } else {
                let PlayCard {
                    sequence,
                    card,
                    target,
                } = parse(arguments)?;
                (sequence, Action::Play { card, target })
            };
            arena
                .act(faction, sequence, action)
                .map_err(|error| ToolError {
                    code: error.code,
                    message: error.message,
                })
        }
        "submit_orders" => {
            let SubmitOrders { sequence, orders } = parse(arguments)?;
            arena
                .submit(faction, sequence, orders)
                .map_err(|error| ToolError {
                    code: error.code,
                    message: error.message,
                })
        }
        _ => Err(ToolError {
            code: "unknown_tool",
            message: format!("Unknown tool: {name}"),
        }),
    }
}

fn parse<T: serde::de::DeserializeOwned>(arguments: Value) -> Result<T, ToolError> {
    serde_json::from_value(arguments).map_err(|error| ToolError {
        code: "invalid_arguments",
        message: error.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Game;

    #[test]
    fn tools_project_only_own_view_and_preview_without_committing() {
        let mut arena = Match::new(Game::new(3, 42), 42);
        for id in ["yue", "shuo", "cang"] {
            arena.ready(id);
        }
        let state = call(&mut arena, "yue", "battlefield", json!({})).unwrap();
        assert_eq!(state["view"], "yue");
        let revision = arena.revision();
        let camps = state["camps"].as_array().unwrap();
        let a = &camps.iter().find(|c| c["faction"] == "yue").unwrap()["id"];
        let b = &camps.iter().find(|c| c["faction"] == "shuo").unwrap()["id"];
        assert!(call(&mut arena, "yue", "battlefield", json!({"view":"shuo"})).is_err());
        assert!(call(&mut arena, "yue", "plan_route", json!({"from":b,"to":a})).is_err());
        let route = call(
            &mut arena,
            "yue",
            "plan_route",
            json!({"from":a,"to":b,"unit":"cavalry","ford":null}),
        )
        .unwrap();
        assert_eq!(arena.revision(), revision);
        assert!(route["duration_ticks"].as_u64().unwrap() > 0);
        let orders = json!({"sequence":1,"orders":[
            {"action":"send","from":a,"to":b,"count":1},
            {"action":"send","from":a,"to":b,"count":2,"unit":"cavalry"},
            {"action":"ambush","from":a,"forest":1,"count":3}
        ]});
        call(&mut arena, "yue", "submit_orders", orders.clone()).unwrap();
        let retry = call(&mut arena, "yue", "submit_orders", orders).unwrap();
        assert_eq!(retry["duplicate"], true);
        let board = arena.spectate(Some("yue"));
        assert!(board.get("you").is_none());
        assert_eq!(board["marches"][0]["unit"], "infantry");
        assert_eq!(board["marches"][1]["eta_ticks"], route["duration_ticks"]);
        assert_eq!(board["marches"][2]["forest"], 1);
        assert_eq!(board["marches"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn openai_and_mcp_expose_the_same_strict_object_schemas() {
        fn validate(schema: &Value) {
            if schema["type"] == "object" {
                assert_eq!(schema["additionalProperties"], false);
                let properties = schema["properties"].as_object().unwrap();
                let required = schema["required"].as_array().unwrap();
                assert_eq!(properties.len(), required.len());
                for (name, child) in properties {
                    assert!(required.contains(&json!(name)));
                    validate(child);
                }
            }
            if let Some(items) = schema.get("items") {
                validate(items)
            }
            if let Some(choices) = schema["anyOf"].as_array() {
                for choice in choices {
                    validate(choice);
                }
            }
        }
        let openai = openai_definitions();
        assert_eq!(openai.len(), 6);
        for (mcp, api) in definitions().iter().zip(openai) {
            assert_eq!(api["strict"], true);
            assert_eq!(mcp["name"], api["name"]);
            assert_eq!(mcp["inputSchema"], api["parameters"]);
            validate(&api["parameters"]);
        }
    }
}
