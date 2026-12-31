mod auth;
mod game;
mod invite;
mod match_state;
mod mcp;
mod toolset;

use auth::FactionToken;
use axum::extract::{DefaultBodyLimit, Path, Query, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use game::{Game, MAX_FACTIONS, MIN_FACTIONS, TICK_MS};
use match_state::Match;
use serde_json::{Value, json};
use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::watch;

type AppState = Arc<App>;

struct App {
    arena: Mutex<Match>,
    snapshots: watch::Sender<Option<Arc<str>>>,
    tokens: Vec<FactionToken>,
    invitations: Vec<invite::Invitation>,
    allowed_origin: Option<String>,
    observer_key: String,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let bind = std::env::var("INK_BIND").unwrap_or_else(|_| "127.0.0.1:8787".into());
    let address: SocketAddr = bind.parse()?;
    let faction_count = bounded_env(
        "INK_FACTIONS",
        MIN_FACTIONS as u64,
        MIN_FACTIONS as u64,
        MAX_FACTIONS as u64,
    )? as usize;
    let mut seed = [0; 8];
    getrandom::fill(&mut seed).map_err(|error| format!("Unable to seed the map: {error}"))?;
    let seed = u64::from_ne_bytes(seed);
    let game = Game::new(faction_count, seed);
    let tokens = FactionToken::load(&game.faction_ids())?;
    let listener = tokio::net::TcpListener::bind(address).await?;
    let address = listener.local_addr()?;
    let invitations = invite::create(
        &std::env::var("INK_INVITES").unwrap_or_default(),
        address,
        game.factions(),
        &tokens,
    )?;
    let mut key = [0; 16];
    getrandom::fill(&mut key).map_err(|e| format!("Unable to generate spectator key: {e}"))?;
    let observer_key = format!("{:032x}", u128::from_be_bytes(key));
    let arena = Match::new(game, seed);
    let (snapshots, _) = watch::channel(Some(full_snapshot(&arena)));
    let state = Arc::new(App {
        arena: Mutex::new(arena),
        snapshots,
        tokens,
        invitations,
        observer_key,
        allowed_origin: std::env::var("INK_ORIGIN").ok(),
    });
    println!(
        "墨阵完整观战  http://{address}/#watch={} （仅交给观众）",
        state.observer_key
    );
    println!("公开战况  http://{address}/ （隐藏兵力与调动）");
    if address.ip().is_unspecified() {
        println!("分享时请将监听地址替换为本机局域网 IP。");
    } else if address.ip().is_loopback() {
        println!("仅本机可见。局域网开局时请将 INK_BIND 设为本机局域网 IP 和端口。");
    }
    if state
        .tokens
        .iter()
        .any(|token| token.generated_value().is_some())
    {
        println!("本局生成的阵营令牌（仅交给对应 Agent）");
        for token in &state.tokens {
            if let Some(value) = token.generated_value() {
                println!("  {}  {}", token.faction, value);
            }
        }
    }
    for invitation in &state.invitations {
        println!(
            "邀请 {}  http://{address}/invite/{}",
            invitation.faction, invitation.code
        );
    }
    let ticker = tokio::spawn(tick_match(state.clone()));
    let shutdown_state = state.clone();
    let result = axum::serve(listener, router(state))
        .with_graceful_shutdown(async move {
            shutdown_signal().await;
            shutdown_state.snapshots.send_replace(None);
        })
        .await;
    ticker.abort();
    result?;
    Ok(())
}

fn router(state: AppState) -> Router {
    let css = |source: &'static str| {
        get(move || async move { ([(header::CONTENT_TYPE, "text/css; charset=utf-8")], source) })
    };
    let js = |source: &'static str| {
        get(move || async move {
            (
                [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                source,
            )
        })
    };
    let agent_routes = Router::new()
        .route("/api/tools/{name}", post(call_tool))
        .route("/mcp", get(mcp::no_event_stream).post(mcp::handle))
        .route_layer(middleware::from_fn_with_state(state.clone(), check_origin))
        .layer(DefaultBodyLimit::max(32 * 1024));
    Router::new()
        .route(
            "/",
            get(|| async { Html(include_str!("../web/index.html")) }),
        )
        .route("/spectator.css", css(include_str!("../web/spectator.css")))
        .route("/map-scale.css", css(include_str!("../web/map-scale.css")))
        .route("/cards.css", css(include_str!("../web/cards.css")))
        .route("/spectator.js", js(include_str!("../web/spectator.js")))
        .route("/map-scale.js", js(include_str!("../web/map-scale.js")))
        .route("/cards.js", js(include_str!("../web/cards.js")))
        .route("/terrain.js", js(include_str!("../web/terrain.js")))
        .route("/battlefield.js", js(include_str!("../web/battlefield.js")))
        .route(
            "/riders.jpg",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "image/jpeg")],
                    include_bytes!("../web/riders.jpg").as_slice(),
                )
            }),
        )
        .route(
            "/ink-terrain.jpg",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "image/jpeg")],
                    include_bytes!("../web/ink-terrain.jpg").as_slice(),
                )
            }),
        )
        .route("/api/spectator", get(spectator))
        .route("/invite/{code}", get(invite::page))
        .route("/api/spectator/stream", get(spectator_stream))
        .route(
            "/api/tools",
            get(|| async { Json(json!({ "tools": toolset::openai_definitions() })) }),
        )
        .merge(agent_routes)
        .with_state(state)
}

#[derive(serde::Deserialize)]
struct SpectatorQuery {
    view: Option<String>,
    watch: Option<String>,
}

impl SpectatorQuery {
    // A faction name is a display choice, never a credential.
    fn resolve(self, key: &str, factions: &[FactionToken]) -> Option<&'static str> {
        if !auth::equal_secret(
            key.as_bytes(),
            self.watch.as_deref().unwrap_or("").as_bytes(),
        ) {
            return Some("public");
        }
        let view = self.view?;
        factions
            .iter()
            .find(|token| token.faction == view)
            .map(|t| t.faction)
            .or(Some("public"))
    }
}

fn project(state: &App, full: Arc<str>, view: Option<&str>) -> Arc<str> {
    if view.is_none() {
        return full;
    }
    let projected = state.arena.lock().expect("arena mutex").spectate(view);
    projected.to_string().into()
}

async fn spectator(State(state): State<AppState>, Query(query): Query<SpectatorQuery>) -> Response {
    let view = query.resolve(&state.observer_key, &state.tokens);
    let snapshot = state.snapshots.borrow().clone();
    match snapshot {
        Some(snapshot) => no_cache((
            [(header::CONTENT_TYPE, "application/json")],
            project(&state, snapshot, view).to_string(),
        )),
        None => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

async fn spectator_stream(
    State(state): State<AppState>,
    Query(query): Query<SpectatorQuery>,
) -> Response {
    let view = query.resolve(&state.observer_key, &state.tokens);
    let mut subscriber = state.snapshots.subscribe();
    subscriber.mark_changed();
    let stream = futures_util::stream::unfold(
        (subscriber, state),
        move |(mut subscriber, state)| async move {
            subscriber.changed().await.ok()?;
            // Drop the watch borrow before acquiring the game lock used by the publisher.
            let full = subscriber.borrow_and_update().clone()?;
            let snapshot = project(&state, full, view);
            let event = Event::default()
                .event("battlefield")
                .retry(Duration::from_millis(900))
                .data(snapshot.as_ref());
            Some((Ok::<_, Infallible>(event), (subscriber, state)))
        },
    );
    no_cache((
        [("x-accel-buffering", "no")],
        Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(10))),
    ))
}

fn full_snapshot(arena: &Match) -> Arc<str> {
    arena.spectate(None).to_string().into()
}

fn publish_snapshot(state: &App, arena: &Match) {
    state.snapshots.send_if_modified(|snapshot| {
        if snapshot.is_none() {
            return false;
        }
        *snapshot = Some(full_snapshot(arena));
        true
    });
}

fn call_game_tool(
    state: &App,
    faction: &'static str,
    name: &str,
    arguments: Value,
) -> Result<Value, toolset::ToolError> {
    let mut arena = state.arena.lock().expect("arena mutex");
    let previous_revision = arena.revision();
    let result = toolset::call(&mut arena, faction, name, arguments);
    if previous_revision != arena.revision() {
        publish_snapshot(state, &arena);
    }
    result
}

async fn call_tool(
    State(state): State<AppState>,
    Path(name): Path<String>,
    headers: HeaderMap,
    Json(arguments): Json<Value>,
) -> Response {
    let faction = match authenticate(&state, &headers) {
        Ok(faction) => faction,
        Err(error) => return error,
    };
    match call_game_tool(&state, faction, &name, arguments) {
        Ok(value) => no_cache(Json(value)),
        Err(error) => {
            let status = match error.code {
                "unknown_tool" => StatusCode::NOT_FOUND,
                "eliminated" => StatusCode::FORBIDDEN,
                "match_not_started" | "match_finished" | "sequence_conflict" => {
                    StatusCode::CONFLICT
                }
                _ => StatusCode::UNPROCESSABLE_ENTITY,
            };
            no_cache((status, Json(error.body())))
        }
    }
}

async fn check_origin(State(state): State<AppState>, request: Request, next: Next) -> Response {
    if let Some(origin) = request.headers().get(header::ORIGIN)
        && origin
            .to_str()
            .ok()
            .filter(|origin| Some(*origin) == state.allowed_origin.as_deref())
            .is_none()
    {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({"error": "invalid_origin"})),
        )
            .into_response();
    }
    next.run(request).await
}

fn authenticate(state: &App, headers: &HeaderMap) -> Result<&'static str, Response> {
    auth::identify(&state.tokens, headers).ok_or_else(|| {
        (
            StatusCode::UNAUTHORIZED,
            [(header::WWW_AUTHENTICATE, "Bearer")],
            Json(json!({"error": "unauthorized", "message": "A valid faction bearer token is required."})),
        ).into_response()
    })
}

fn no_cache(response: impl IntoResponse) -> Response {
    let mut response = response.into_response();
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        "no-store".parse().expect("static header"),
    );
    response
}

fn bounded_env(
    name: &str,
    default: u64,
    min: u64,
    max: u64,
) -> Result<u64, Box<dyn std::error::Error>> {
    let value = match std::env::var(name) {
        Ok(value) => value.parse::<u64>()?,
        Err(std::env::VarError::NotPresent) => default,
        Err(error) => return Err(error.into()),
    };
    if !(min..=max).contains(&value) {
        return Err(format!("{name} must be between {min} and {max}").into());
    }
    Ok(value)
}

async fn tick_match(state: AppState) {
    let mut clock = tokio::time::interval(Duration::from_millis(TICK_MS));
    clock.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        clock.tick().await;
        let mut arena = state.arena.lock().expect("arena mutex");
        if arena.tick() {
            publish_snapshot(&state, &arena);
        }
    }
}

async fn shutdown_signal() {
    #[cfg(unix)]
    if let Ok(mut terminate) =
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
    {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {},
            _ = terminate.recv() => {},
        }
        return;
    }
    let _ = tokio::signal::ctrl_c().await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spectator_requires_a_separate_key_for_every_privileged_view() {
        let key = "dedicated-viewer-key";
        let tokens = FactionToken::load(&["yue"]).unwrap();
        let resolve = |watch: Option<&str>, view: Option<&str>| {
            SpectatorQuery {
                view: view.map(str::to_owned),
                watch: watch.map(str::to_owned),
            }
            .resolve(key, &tokens)
        };
        for supplied in [
            None,
            Some("some-other-viewer-key"),
            tokens[0].generated_value(),
        ] {
            assert_eq!(resolve(supplied, None), Some("public"));
            assert_eq!(resolve(supplied, Some("yue")), Some("public"));
        }
        assert_eq!(resolve(Some(key), Some("yue")), Some("yue"));
        assert_eq!(resolve(Some(key), Some("absent")), Some("public"));
        assert_eq!(resolve(Some(key), None), None);
    }
}
