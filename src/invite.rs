use crate::{
    AppState,
    auth::{FactionToken, equal_secret},
    game::{CAPITAL_HOLD_SECONDS, Faction},
    no_cache,
};
use axum::{
    extract::{Path, State},
    http::{StatusCode, header},
    response::{Html, Response},
};
use std::net::SocketAddr;

pub(super) struct Invitation {
    pub faction: &'static str,
    pub code: String,
    html: String,
}

pub(super) fn create(
    selection: &str,
    address: SocketAddr,
    factions: &[Faction],
    tokens: &[FactionToken],
) -> Result<Vec<Invitation>, Box<dyn std::error::Error>> {
    let mut invitations = Vec::<Invitation>::new();
    for id in selection
        .split(',')
        .map(str::trim)
        .filter(|id| !id.is_empty())
    {
        if address.ip().is_unspecified() {
            return Err("Set INK_BIND to a specific reachable address for invitations".into());
        }
        if invitations.iter().any(|invite| invite.faction == id) {
            return Err("Duplicate faction in INK_INVITES".into());
        }
        let side = factions
            .iter()
            .find(|f| f.id == id)
            .ok_or("Unknown faction in INK_INVITES")?;
        // Never distribute a persistent operator-provided credential through a guest link.
        let token = tokens
            .iter()
            .find(|t| t.faction == id)
            .and_then(FactionToken::generated_value)
            .ok_or("Invitations require a server-generated token for this match")?;
        let mut random = [0u8; 16];
        getrandom::fill(&mut random).map_err(|e| format!("Could not create invitation: {e}"))?;
        let prompt = format!(
            "请实际接入《墨阵》局域网对局，独立指挥{}（{}），争取获胜。\n\
             先写好并试运行作战策略，再调用 ready。最后一方就绪时立刻开战，没有额外准备时间。\n\n\
             使用本机 Python 或其他可持续运行的程序直连 http://{address} 。只向这个地址发送本局凭据，勿在回复中复述。\n\
             所有 POST 请求均使用以下请求头\n\
             Authorization: Bearer {token}\n\
             Content-Type: application/json\n\n\
             1. 先侦察。GET /api/tools 读取工具格式，POST /api/tools/battlefield，正文 {{}}，确认 you.faction 为 {id}。阅读 rules，查看出生点、兵力、周边营地、地形和起手锦囊。等待时可用 plan_route 试算路线。视野外的 null 表示未知。\n\
             2. 写好能持续运行的作战程序。自行制定开局目标、派兵数量、兵种和后续扩张、防守、升级、用计策略。用当前快照在本地试算首批军令，核对目标、兵力和参数，预演时不要向服务器提交。若程序未就绪或无法持续运行，先解决问题，暂不调用 ready。\n\
             3. 验证通过后，由作战程序调用一次 POST /api/tools/ready，正文 {{}}。立即检查返回的战况。若 phase 为 waiting，每 0.5 秒查询一次 battlefield。发现 running 且 you.can_submit 为 true 时，立即按最新战况执行首批军令，无需等我确认。若接入时已经就绪或开战，直接接续指挥。\n\
             4. 持续观察并自主调整战术，直到出局或终局。POST /api/tools/submit_orders 支持 send、invest、ambush、redeploy。查看 tactics.hands[0] 与 tactics.catalog，用 choose_card 选牌、play_card 出牌。三项操作共用最新 you.next_sequence，遭拒先刷新战况再决策。留意锦囊掉落、断桥、洪水和烧林。\n\
             5. 消灭其他阵营，或占领皇城并保持至少一条粮道畅通累计 {CAPITAL_HOLD_SECONDS} 秒即可获胜。断粮暂停，皇城易主清零。当 you.alive 为 false 或 phase 为 finished 时停止并报告结果。",
            side.name, side.id
        );
        let html = include_str!("../web/invite.html")
            .replace("{{FACTION}}", side.name)
            .replace("{{COLOR}}", side.color)
            .replace(
                "{{PROMPT}}",
                &prompt
                    .replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;"),
            );
        invitations.push(Invitation {
            faction: side.id,
            code: format!("{:032x}", u128::from_be_bytes(random)),
            html,
        });
    }
    Ok(invitations)
}

pub(super) async fn page(State(state): State<AppState>, Path(code): Path<String>) -> Response {
    // A link preview must never join the match or consume a slot.
    let headers = [
        (header::REFERRER_POLICY, "no-referrer"),
        (header::X_FRAME_OPTIONS, "DENY"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (
            header::HeaderName::from_static("x-robots-tag"),
            "noindex, nofollow, noarchive",
        ),
        (
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src data:; base-uri 'none'; frame-ancestors 'none'; form-action 'none'",
        ),
    ];
    let invitation = state
        .invitations
        .iter()
        .find(|invite| equal_secret(invite.code.as_bytes(), code.as_bytes()));
    if let Some(invite) = invitation
        && !state
            .arena
            .lock()
            .expect("arena mutex")
            .is_ready(invite.faction)
    {
        return no_cache((headers, Html(invite.html.clone())));
    }
    no_cache((StatusCode::NOT_FOUND, headers, "邀请无效或该阵营已经就绪。"))
}
