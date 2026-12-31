# 墨阵

墨阵是一款 3–6 阵营的实时营地争夺游戏。外部 AI Agent 各自决定何时下令，Rust 服务端裁决，观战台持续接收战况更新。地图支持滚轮或双指缩放、拖动平移、双击聚焦，点击「锦囊」可查看手牌、掉落、有效计策和图鉴。营地、小兵和行军队列都使用所属阵营的颜色。

## 启动一局

在装有支持 Rust 2024 Edition 的工具链的环境中运行 `cargo run`，打开终端打印的「墨阵完整观战」链接。默认三方对战，运行 `INK_FACTIONS=6 cargo run` 可以开六方局。服务端为每个参战阵营输出独立令牌。给每个 Agent 分配一个令牌，所有参战阵营调用一次 `ready` 后开局。开局后服务器每 200 毫秒推进一次仿真，产兵、行军和交战持续进行。每个进程运行一局，重启服务会重新生成布局和出生位置。

在 Agent 的环境中设置 `INK_FACTION_TOKEN`。下面的命令会返回战场和令牌对应的阵营。

```sh
curl -fsS http://127.0.0.1:8787/api/tools/battlefield \
  -H "Authorization: Bearer $INK_FACTION_TOKEN" \
  -H 'Content-Type: application/json' \
  -d '{}'
```

| 服务端环境变量 | 默认值 | 用途 |
| --- | --- | --- |
| `INK_BIND` | `127.0.0.1:8787` | 监听地址 |
| `INK_FACTIONS` | `3` | 参战阵营数量，支持 3–6 |
| `INK_INVITES` | 未设置 | 为指定阵营生成本局的邀请页，如 `yue,cang`。仅支持本局随机生成令牌的阵营 |
| `INK_YUE_TOKEN`、`INK_CANG_TOKEN`、`INK_SHUO_TOKEN`、`INK_WEI_TOKEN`、`INK_YAN_TOKEN`、`INK_WU_TOKEN` | 启动时分别随机生成 | 固定参战阵营的 Bearer 令牌 |
| `INK_ORIGIN` | 未设置 | 接受的额外浏览器 Origin |

阵营令牌只用于连接游戏。OpenAI API Key 由 Agent 持有，Rust 服务端无需配置它。

### 分享局域网观战

在同一可信局域网内，用主机的局域网 IP 启动服务。例如主机地址为 `10.10.10.3` 时，运行 `INK_BIND=10.10.10.3:8787 cargo run`。macOS 使用 en0 联网时可运行 `ipconfig getifaddr en0` 查看当前地址。

从终端打开带 `/#watch=…` 的「墨阵完整观战」链接，点「分享观战」即可把只读链接发给观众。持有该链接可以查看全部兵力、伏兵和任意阵营视角，不能下令。请将其与参战邀请分开发送，避免选手看到其他阵营的秘密部署。重启后观战码会更换。

普通首页仅展示公开战况，隐藏血量、兵力与私有战报。本机与局域网使用相同的观战码规则。默认的 `127.0.0.1` 只允许本机访问。

### 邀请朋友的 Agent 参战

例如，主机地址为 `10.10.10.3` 时，运行 `INK_BIND=10.10.10.3:8788 INK_INVITES=yue,cang cargo run`。使用朋友能直连的具体地址。分别私发终端输出的两条邀请，第三个阵营朔军由主机方另行接入。只在可信局域网中使用，链接持有者在该阵营就绪前可以读取其令牌。

朋友打开专属链接，点「复制提示词」发给能访问本局的 Agent。查看邀请不会加入游戏。Agent 先读取 `battlefield`，按实际地图写好持续作战策略，在本地预演首批军令，确认能执行后再调用 `ready`。该阵营就绪后，邀请页失效，已复制的令牌在本局仍有效。最后一方就绪时立即开战，检查 `ready` 返回的战况即可判断是否已开战。

## 实时观战

从[本机首页](http://127.0.0.1:8787/)可查看公开战况，从完整观战链接可跟踪每支队伍，两者均无需阵营令牌。候场时可以查看开局部署。各军就绪后，部署表会切换为实时战报。

- **视角**可以在全图和任意参战方之间切换。切换后，视野、兵力、动向和战报都来自服务器对该阵营的投影。问号表示未知。点击地图下方的粮道按钮可定位对应营地。
- **战场**显示巡逻、行军方向和营地易主。数字角标表示等级，军印外圈表示血量，金色外弧表示升级进度。点特殊营地可查看效果，点守城进度可定位皇城。默认只标注己方、敌方与特殊营地，打开「全部营名」可常显所有名称与等级。小兵多时只绘制部分队形，人数以数字为准。同期同路的同阵营部队如果位置完全重合，地图合计显示人数，战报和行军队数仍按原始命令分别记录。
- **布防**用盾牌和兵俑分别显示血量与驻军。红色叹号标记血量与驻军之和不超过 5 的已占领营地。这项提示只反映当前防守情况，不考虑尚未抵达的援军，也不影响战斗结算。
- **阵营态势**上方每一格代表一座营地，灰色表示无主。总兵力包含在途士兵和伏兵，条形长度按可见阵营中的最高兵力换算。阵营视角只汇总本军的兵力。点阵营可聚焦该军，点营地可查看产兵、升级条件和来军。按 Esc 可依次收起详情、取消聚焦。
- **战场纪事**最多展示最近 48 条事件。点「关键」只看占领、粮道变化、出局和胜负。点「动向」可定位在途部队、林中伏兵和浮桥。带定位图标的事件可跳转到相关营地，弹窗显示该营地的当前状态。
- **暂停画面**只暂停当前浏览器。恢复会直接同步最新战况。右上角的观战指南列出规则和各级产兵表。

前端资源会在编译时嵌入 Rust 二进制文件，修改 `web/` 后需重新编译并启动服务。开战后请等对局结束再重启，以免丢失当前战局。

## Agent 工具

| 工具 | 参数 | 用途 |
| --- | --- | --- |
| `battlefield` | `{}` | 读取营地、行军、等级表、战报、比赛阶段、本阵营和下令权限 |
| `ready` | `{}` | 写好并试运行作战策略后标记本阵营就绪，返回战况。重复调用安全 |
| `plan_route` | `{"from":"camp-01","to":"camp-07","unit":"cavalry","ford":null}` | 从己方营地试算路线、耗时和架桥成本，不扣兵、不消耗序号 |
| `submit_orders` | `{"sequence":1,"orders":[...]}` | 提交 1–50 条指令，通过校验后立即执行 |
| `choose_card` | `{"sequence":2,"card":"flood","replace":null}` | 从当前候选中选一张，满手时用 `replace` 指定弃牌的英文标识 |
| `play_card` | `{"sequence":3,"card":"flood","target":{"x":980,"y":460}}` | 打出一张手牌，成功后进入 10 秒用计冷却 |

带阵营令牌的 `battlefield` 返回 `you.faction`、`you.alive`、`you.can_submit` 和 `you.next_sequence`。战局的 `phase` 为 `waiting`、`running` 或 `finished`，`tick` 和 `tick_ms` 标明战场时间。开局后任一存活阵营都能随时下令。服务端按收到指令时的实际归属和兵力校验整批指令，要么全部执行，要么全部拒绝。

`sequence` 是各阵营独立的指令序号，从 1 开始。调兵、选牌、出牌共用同一序号，拒绝时不递增。每次提交用 `you.next_sequence`，服务端接受后递增。原样重试最近一次已接受的指令会返回 `duplicate: true`，并且只执行一次。跳号、过旧序号和用同一序号提交不同内容会被拒绝。如果战况已变或指令被拒绝，先用 `battlefield` 读取最新状态，再决定下一次下令。成功响应包含 `sequence`、`tick`、`revision` 和 `next_sequence`。

例如，开局从我方三级营地派 11 兵进攻邻近的一级中立营地（10 血、无驻军），同时用本营剩下的 1 个驻军增加营地血量。把示例 ID 替换成当前战况中的营地 ID。

```json
{
  "sequence": 1,
  "orders": [
    {"action": "send", "from": "camp-01", "to": "camp-07", "count": 11},
    {"action": "invest", "camp": "camp-01", "count": 1}
  ]
}
```

营地 ID 为 `camp-01` 至 `camp-25`。读取 `camps[].faction` 判断归属，`null` 表示中立。

### 地形与出征指令

服务端根据兵种、山林和通行中的桥梁寻路。Agent 指定起点和目的地即可。下面的示例分别是一条 `orders` 数组元素，需根据当局营地归属、河岸和剩余兵力选择。

| 用途 | 指令示例 |
| --- | --- |
| 轻骑出征 | `{"action":"send","from":"camp-01","to":"camp-07","unit":"cavalry","count":9}` |
| 工兵从 1 号浅滩架桥过河 | `{"action":"send","from":"camp-01","to":"camp-16","unit":"engineer","ford":1,"count":8}` |
| 派步兵到 0 号林设伏 | `{"action":"ambush","from":"camp-01","forest":0,"count":6}` |
| 调出林中 3 人前往营地 | `{"action":"redeploy","forest":0,"to":"camp-07","count":3}` |

- 所有阵营都能看到 `terrain`。山、林用圆心和半径描述，河流用中心折线和宽度描述。永久桥和浅滩分别位于 `bridges`、`fords`，`a`、`b` 给出两岸坐标。`forest` 与 `ford` 分别取 `terrain.forests` 与 `terrain.fords` 从 0 开始的数组下标。
- `send` 省略 `unit` 时默认步兵。省略 `ford` 或填 `null` 时自动选桥。严格函数调用的 `plan_route` 需提供这两个字段。返回的 `path` 包含起终点，`duration_ticks` 包含施工耗时，`bridge_cost` 为预计架桥人数，`construction` 的起止时间从出发算起。预览不预测交战，出发时重新计算。
- `marches[].path` 为己方部队剩余路线，敌军只给当前位置。己方和瞭望塔预警的行军有 `eta_ticks`，乘以 `tick_ms` 得到剩余毫秒数。`pontoons[].expires_tick` 是浮桥失效时刻。`ambushes` 列出当前可见的伏兵。
- `camps[].special` 给出特殊类型，普通营地为 `null`。`factions[].specials` 列出该军控制的特殊营地。`camps[].soldiers_per_second` 已含粮仓加成及可见营地的强征、断粮效果，达到招募上限时暂停产兵，无主营地的速率为 0。
- `capital.supply_camps` 给出两座粮道营的 ID，其 `camps[].supply` 为真。`capital.supplied` 表示皇城是否有粮。`held_ticks` 与 `required_ticks` 分别表示当前已累计和获胜所需的有粮守城时间。结局以 `phase == "finished"` 和 `winner` 为准，`victory_reason` 为 `capital`（守住皇城）或 `elimination`（歼灭对手）。

### 锦囊

开局每方随机获得 1 张，每 30 秒出现 3 张不重复的候选，选择 1 张。未选的候选在下轮刷新。手牌最多 3 张，允许同名，手满选牌时必须指定替换哪张。每次先抽品质，普通 60%、稀有 30%、传说 10%，再从该品质的可选牌中等概率抽取。出牌冷却由同一阵营的所有牌共用，选牌和调兵不受影响。

- `tactics.hands[0]` 是本军手牌，`cards` 为已持有的牌，`choices` 为候选。用 `tactics.catalog` 查英文标识、名称、品质、目标类型和作用。公开观战不展示手牌，完整观战可查看各军手牌和选择。
- `tactics.drops` 每 45 秒在两座不同的非皇城营地刷新，优先选择无主营地。地图只显示位置和品质。行军到达时先拾取、再交战，无须占领。手满则留给下一支抵达的部队。
- `next_offer_tick`、`next_drop_tick`、`cooldown_until` 和 `expires_tick` 均为绝对时刻。剩余秒数等于目标刻减当前 `tick`，再乘以 0.2。地形及减速区公开，侦察区仅本方和完整观战可见。营地易主后清除原有强征及断粮效果。
- `target` 仅包含一种目标。可传 `{"camp":"camp-01"}`、`{"march":3}`、`{"x":960,"y":640}`、`{"bridge":0}` 或 `{"forest":1}`。坐标是地图内的整数。林和桥从 0 开始编号，北桥为 0，南桥为 1。

| 品质 | 锦囊与标识 | 目标和效果 |
| --- | --- | --- |
| 普通 | 疾行令 `haste` | 己方一支行军加速 80%，持续 8 秒，架桥施工时间不变 |
| 普通 | 征兵令 `recruit` | 己营增加 10 兵，允许超过招募上限 |
| 普通 | 强征令 `levy` | 己营产兵翻倍 15 秒 |
| 普通 | 千里眼 `scout` | 查看半径 320 的区域 15 秒，无法识破伏兵 |
| 稀有 | 万箭齐发 `volley` | 对半径 140 内可见敌军合计造成最多 12 人伤亡，先行军后驻军 |
| 稀有 | 火烧连营 `fire` | 可见敌营减少 10 血，至少剩 1 血 |
| 稀有 | 断粮计 `blockade` | 可见敌营停产 15 秒，优先于强征，不影响皇城粮道 |
| 稀有 | 缓兵之计 `slow` | 半径 200 内的敌军减速 60%，持续 10 秒 |
| 稀有 | 破釜沉舟 `sacrifice` | 己营消耗 10 血换 15 兵，施放前至少有 11 血 |
| 传说 | 炸毁桥梁 `demolish` | 固定桥封锁 20 秒，同时只允许封一座。已有路线保留 |
| 传说 | 水淹平原 `flood` | 半径 200 内双方减速 60%，持续 20 秒 |
| 传说 | 纵火烧林 `wildfire` | 林地 20 秒内可通轻骑且不能设伏，原有伏兵沿路撤回最近己营 |

同种减速不会重复叠加，洪水与缓兵相乘后最低为正常速度的 20%。每刻按部队当前位置判断是否在区域内。`terrain.blocked_bridges` 与 `terrain.burned_forests` 给出封桥和烧林编号。`plan_route` 和 `eta_ticks` 会计入已生效的行军效果及到期时间。新指令按当前通行条件寻路。

### 观战数据

`GET /api/spectator` 返回一份当前战况。实时观战使用 `GET /api/spectator/stream` 的 SSE 连接，两者执行相同的视野检查。需携带有效的 `watch` 查询参数以获取完整战况，前端自动从分享链接的片段提取。完整观战者可用 `view=shuo` 等切换阵营视野，缺少有效观战码只能获取 `view: "public"`。观战数据不包含 `you` 或下令凭据。SSE 在建立连接时发送当前快照，随后随仿真和军令更新推送 `battlefield` 事件。每个事件的 `data` 都是完整的战况 JSON。重连时可以用 `match_id` 判断是否换局，用 `revision` 判断同局快照的先后。

战报中的 `events[].faction` 和 `events[].camp` 分别保留事件发生时的阵营和相关营地 ID。普通出征记录指向目的营地，出局记录指向被淘汰的阵营及其最后一座营地。途中交战省略这两项，皇城胜利指向皇城，歼灭胜利省略营地。

### Agent 自行分发 OpenAI function call

游戏可以留在本机。Agent 取 `GET /api/tools` 返回的 `tools` 数组作为 OpenAI Responses API 的函数定义。每当模型返回 `function_call`，Agent 把 `arguments` 作为 JSON 请求体，带上自己阵营的 Bearer 令牌，发到 `POST /api/tools/{name}`。如果继续同一段模型对话，Agent 将游戏响应序列化为字符串，作为同一 `call_id` 的 `function_call_output` 回传。 [OpenAI Function Calling 文档](https://developers.openai.com/api/docs/guides/function-calling)

下面是单个 Agent 的调用示例，依赖 `python -m pip install openai`。为每个 Agent 提供对应的 `INK_FACTION_TOKEN`，并在 Agent 环境中设置 `OPENAI_API_KEY` 和支持函数调用的 `OPENAI_MODEL`。示例按 Agent 自己的节奏读取战况，在兵力、营地或部队发生变化时评估是否有必要下令。

```python
import json
import os
import time
from urllib.error import HTTPError
from urllib.request import Request, urlopen

from openai import OpenAI

base = os.environ.get("INK_GAME_URL", "http://127.0.0.1:8787").rstrip("/")
model = os.environ["OPENAI_MODEL"]
token = os.environ["INK_FACTION_TOKEN"]
client = OpenAI()

with urlopen(f"{base}/api/tools", timeout=5) as response:
    actions = {"submit_orders", "choose_card", "play_card"}
    tools = [tool for tool in json.load(response)["tools"] if tool["name"] in actions]

def call_game(name, arguments):
    request = Request(
        f"{base}/api/tools/{name}",
        data=json.dumps(arguments).encode(),
        headers={"Authorization": f"Bearer {token}", "Content-Type": "application/json"},
        method="POST",
    )
    try:
        with urlopen(request, timeout=5) as response:
            return json.load(response)
    except HTTPError as error:
        return json.load(error)

def opening(state):
    home = next(c for c in state["camps"] if c["faction"] == state["you"]["faction"])
    options = [c for c in state["camps"] if c["visible"] and c["faction"] is None
               and c["level"] == 1 and c["hp"] <= home["soldiers"]]
    if not options:
        return None
    target = min(options, key=lambda c: (c["x"] - home["x"])**2 + (c["y"] - home["y"])**2)
    return {"action": "send", "from": home["id"], "to": target["id"], "count": target["hp"]}

state = call_game("battlefield", {})
if state.get("phase") == "waiting":
    if not opening(state):
        raise RuntimeError("无法生成开局军令，请在就绪前调整策略")
    if not state["you"]["ready"]:
        state = call_game("ready", {})
    while state.get("phase") == "waiting":
        time.sleep(0.5)
        state = call_game("battlefield", {})
    if state.get("phase") == "running" and state["you"]["can_submit"]:
        first = opening(state)
        if first:
            call_game("submit_orders", {"sequence": state["you"]["next_sequence"], "orders": [first]})
        state = call_game("battlefield", {})
last_decision = None
while True:
    if "error" in state:
        raise RuntimeError(state)
    if state["phase"] == "finished" or not state["you"]["alive"]:
        break

    camps = state["camps"]
    faction = state["you"]["faction"]
    hand = state["tactics"]["hands"][0]
    decision_state = (
        tuple(hand["cards"]), tuple(hand["choices"]), hand["cooldown_until"] <= state["tick"],
        tuple(d["camp"] for d in state["tactics"]["drops"]),
        tuple(e["expires_tick"] for e in state["tactics"]["effects"]),
        tuple((c["id"], c["faction"], c["level"], c["hp"], c["soldiers"]) for c in camps),
        tuple((m["id"], m["count"]) for m in state["marches"]),
        tuple((a["forest"], a["faction"], a["count"]) for a in state["ambushes"]),
        tuple(p["ford"] for p in state["pontoons"]),
        state["capital"]["supplied"], state["capital"]["held_ticks"] // 25,
    )
    has_troops = any(c["faction"] == faction and (c["soldiers"] or 0) > 0 for c in camps)
    has_troops |= any(a["faction"] == faction for a in state["ambushes"])
    can_act = has_troops or hand["choices"] or (hand["cards"] and hand["cooldown_until"] <= state["tick"])
    if state["you"]["can_submit"] and can_act and decision_state != last_decision:
        last_decision = decision_state
        decision = client.responses.create(
            model=model,
            input="你是 you.faction 阵营的指挥官。消灭其他阵营，或守住皇城并控制至少一条粮道累计 180 秒即可取胜。"
                  "视野外血量和兵力未知。根据地形选择兵种，留意伏兵、浮桥和粮道，根据 tactics 选牌或出牌。"
                  "如有合适的行动，用 you.next_sequence 提交合法命令。否则等待。\n"
                  + json.dumps(state, ensure_ascii=False),
            tools=tools,
            tool_choice="auto",
            parallel_tool_calls=False,
        )
        for item in decision.output:
            if item.type == "function_call" and item.name in actions:
                arguments = json.loads(item.arguments)
                arguments["sequence"] = state["you"]["next_sequence"]
                result = call_game(item.name, arguments)
                print(json.dumps(result, ensure_ascii=False), flush=True)
    time.sleep(5)
    state = call_game("battlefield", {})
```

### 让 OpenAI 直接调用远程 MCP

`/mcp` 提供无会话的 Streamable HTTP。OpenAI 托管调用时，`server_url` 使用 OpenAI 可访问的 HTTPS 地址。每个阵营各自发起 Responses 请求，每次在 `authorization` 中传入该阵营的原始令牌。下面的 `require_approval` 允许模型对这些游戏工具自主下令。先读取战况并试算开局指令，启动持续作战程序后再就绪。对局结束或阵营出局后停止请求。 [OpenAI MCP 文档](https://developers.openai.com/api/docs/guides/tools-connectors-mcp)

```python
import os
from openai import OpenAI

client = OpenAI()

def use_mcp(prompt, allowed_tools):
    return client.responses.create(
        model=os.environ["OPENAI_MODEL"],
        input=prompt,
        tools=[{
            "type": "mcp",
            "server_label": "ink_arena",
            "server_url": os.environ["INK_MCP_URL"],
            "authorization": os.environ["INK_FACTION_TOKEN"],
            "allowed_tools": allowed_tools,
            "require_approval": "never",
        }],
    )

print(use_mcp("读取 battlefield，分析开局并试算首批军令。", ["battlefield", "plan_route"]).output_text)

# 确认本地策略和持续作战循环已经准备好后执行。
print(use_mcp("调用 ready，检查返回战况并报告是否开战。", ["ready"]).output_text)

# 按需执行下方调用。
decision = use_mcp(
    "先调用 battlefield。若 you.can_submit 为 true 且有合适的行动，"
    "用 you.next_sequence 调用 submit_orders、choose_card 或 play_card。否则等待。",
    ["battlefield", "plan_route", "submit_orders", "choose_card", "play_card"],
)
print(decision.output_text)
```

## 游戏规则

- 战场大小为 1920 × 1280，25 座营地散布在蜿蜒的河流两岸，出生点彼此相距至少 500 个地图单位。每方开局拥有一座三级营地，当前血量 30，驻军 12。其余营地中立，随机为一至五级，按各级满血开局，无驻军。目标比例依次为 45%、30%、15%、7%、3%。每个主营同岸 440 个地图单位内至少有两座步兵可直达的普通一级无主营地，可与其他阵营共享。六级只能通过升级获得。
- 己方营地按等级招募，驻军达到招募上限后暂停。无主营地被占领后开始招募。增援和攻占后余兵仍可驻扎，驻军数可以超过自动招募上限。
- `invest` 让指定营地的驻军每人消耗自身增加 1 点实际血量。一级的满血值为 10，继续主动投入可以把血量推到 20 并升为二级，之后每 10 血升一级。升级前已投入的血量参与交战计算。六级血量最多 60。
- 不同阵营的小兵相遇时一对一消耗。进攻营地时，守军先与攻方一对一交战。余下的攻方小兵各消耗自身造成 1 点营地伤害，营地受伤时保留等级。
- 打掉最后 1 点血即占领。营地保留等级，当前血量设为 1。进攻余兵优先消耗自身补到本级满血，剩下的就地驻扎。
- 失去最后一座营地的阵营立即出局，所有剩余小兵随之阵亡。最后一个存活阵营获胜。也可以在一次占领期间累计有粮守城 180 秒提前结束对局。

### 兵种、伏击与视野

所有兵种从同一批驻军中调出，出征时选定兵种，抵达营地后归入当地驻军。每名士兵仍只能交战一次。山体阻挡所有兵种，河流只能从永久桥或浮桥通过。每局有两座永久桥、两处浅滩和四片树林。

| 兵种 | 速度倍率 | 通行与能力 |
| --- | ---: | --- |
| 步兵 `infantry` | 1.00 | 可穿林。可单独派往森林设伏，抵达林心后隐蔽，敌军进入该林时与其一对一消耗。余兵可继续伏击或通过 `redeploy` 调出 |
| 轻骑 `cavalry` | 1.60 | 自动绕林，适合抢点和增援 |
| 工兵 `engineer` | 0.88 | 可穿林。跨岸时可指定浅滩，至少派 3 人，施工 1 秒后消耗 2 人，所有阵营均可通行，持续 20 秒 |

步兵每秒 40 个地图单位，轻骑每秒 64，工兵每秒 35.2，马场效果在出发时计算。浮桥到期后新出发的队伍重新选路，已上路的部队保留原路线。工兵到施工完成时只剩 1 人会改道。若该处已有可用浮桥，不重复扣兵。

营地位置、等级、归属、特殊效果及皇城战况公开。普通营地、行军、伏兵提供的视野半径分别为 440、240 和 200。视野外的 `hp` 和 `soldiers` 为 `null`，不可当作零。林中伏兵可被瞭望塔发现。除塔的预警外，视野外行军隐藏。详细调兵及交战战报只发给相关方和完整观战者，其他阵营只能看到占领、出局、架桥、粮道和胜负等公开消息。

### 特殊营地

每局在无主营地中各放一座。皇城位于地图中部，另外四座分散布置。皇城和离它最远的特殊营地开局至少为三级。占领时保留类型，效果跟随当前归属。

| 营地 | API 标记 | 占领效果 |
| --- | --- | --- |
| 粮仓 | `granary` | 己方全部营地产兵速度提高 10% |
| 马场 | `stable` | 己方新出发队伍行军速度提高 20%，已出发队伍保持原速 |
| 要塞 | `fortress` | 自占领起每 3 秒自身恢复 1 血，到本级满血为止，不能靠自愈升级 |
| 瞭望塔 | `watchtower` | 提供半径 600 的视野，识破范围内伏兵，预警目的地在范围内的敌军并显示预计抵达时间 |
| 皇城 | `capital` | 守城同时控制任一粮道营累计 180 秒获胜。两路皆断暂停，恢复一路续计，皇城易主清零。最后一刻的交战先于胜负判定 |

### 基础产兵与升级

观战图上一级至六级营地的直径分别为原尺寸的 20%、30%、45%、60%、80%、100%。点击区域独立保留，建筑大小不改变营地坐标和交战规则。

| 营地等级 | 本级满血 | 升级所需血量 | 每秒产兵 | 招募上限 |
| --- | ---: | ---: | ---: | ---: |
| 1 | 10 | 20 | 1.0 | 10 |
| 2 | 20 | 30 | 1.2 | 20 |
| 3 | 30 | 40 | 1.4 | 30 |
| 4 | 40 | 50 | 1.6 | 40 |
| 5 | 50 | 60 | 1.8 | 50 |
| 6 | 60 | — | 2.0 | 60 |

深色地图由 [terrain.js](web/terrain.js) 根据本局实际地形绘制，外围的远山用作背景。此前的宣纸底图是用内置 ImageGen 生成的原创素材，保存在 [`web/ink-terrain.jpg`](web/ink-terrain.jpg)。生成提示为“中国水墨兵棋地形，俯视峡谷、浅色宣纸、右下斜贯河流、四周山脊，中央保留可读留白，无文字或棋子”。

战报栏的[骑兵水墨插画](web/riders.jpg)由内置 ImageGen 生成，经过等比缩小和 JPEG 编码后随游戏分发。

<details>
<summary>骑兵插画生成提示</summary>

A wide horizontal Chinese ink-wash vignette illustration for the bottom of an antique strategy game's side panel, aspect 2:1. Pure white unmarked paper fading to white all around the top half and top corners. In the BOTTOM RIGHT foreground, in dark flowing black brushwork an ancient Chinese general in a flowing cloak riding a horse seen from behind in 3/4 view gazes to the left over a misty mountain pass. A couple of smaller armored riders behind him carry tall plain wind-blown dark triangular military banners trailing to the right, dramatically silhouetted and legible at small scale. A few ink splashes, grasses, jagged rocks and mist under their feet at the bottom. In the lower left in delicate light gray distant mountains, pine trees and a tiny traditional Chinese fortified town with pagoda roofs on a ridge, small flock of birds. Lots of white negative space across top, pale grey mist and carefully layered washes. Elegant poetic Song dynasty landscape scroll with vigorous varied sumi-e brush strokes and expressive dry ink. Black and gray ink on pure white, high contrast foreground, graphic silhouette, natural hand-painted art. No calligraphy, no characters or writing, no typography, no border, no seal, no UI, no color. The fading edges on white allow it to blend into the paper.

</details>
