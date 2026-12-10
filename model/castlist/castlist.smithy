$version: "2"

// castlist（セッションの台帳）の API。docs/src/api.md の決まりを、定義として書く。
namespace ai.castlist

use ai.common#ActorId
use ai.common#ActorKind
use ai.common#ActorRef
use ai.common#ActorSummary
use ai.common#Conflict
use ai.common#DateTime
use ai.common#Forbidden
use ai.common#InternalError
use ai.common#MaxResults
use ai.common#NextToken
use ai.common#NotFound
use ai.common#PayloadTooLarge
use ai.common#SessionId
use ai.common#Unavailable
use aws.protocols#restJson1
use smithy.framework#ValidationException
use smithy.test#httpRequestTests
use smithy.test#httpResponseTests

@restJson1
@title("castlist")
service Castlist {
    version: "1.0"
    operations: [
        GetHealth
        RegisterSession
        GetSession
        ListSessions
        GetSessionLineage
        ListSessionSettings
        GetSessionSettingAt
        ResolveSessions
        RegisterActor
        GetActor
        ListActors
        GetLineage
        ListActorSettings
        GetActorSettingAt
        ResolveActors
        PutEvent
        ListEvents
        PutLink
        PutSetting
        ListSettings
        GetGraph
        GetTimeline
        PutUsage
        ListUsage
        PutWork
        ListWork
        PutRequestInterval
        GetRequestIntervalFrame
        GetToolUseFrame
    ]

    // 操作の前の守りの層（server の生成した骨の外）が返す誤り。どの操作の答えにもなり得る。
    errors: [
        Forbidden
        PayloadTooLarge
        Unavailable
    ]
}

/// 動いているかと、castlist の今の時刻（送り手が、自分の時計との差を測る）。
@readonly
@http(method: "GET", uri: "/healthz")
@httpRequestTests([
    {
        id: "GetHealthRequest"
        documentation: "本文も引数も無い"
        protocol: restJson1
        method: "GET"
        uri: "/healthz"
    }
])
@httpResponseTests([
    {
        id: "GetHealthResponse"
        documentation: "状態・版・今の時刻を返す"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"status":"ok","version":"1.0.0","now":"2026-11-24T00:00:00Z"}"""
        bodyMediaType: "application/json"
        params: { status: "ok", version: "1.0.0", now: 1795478400 }
    }
])
operation GetHealth {
    input := {}

    output := {
        /// いつも `ok`。
        @required
        status: String

        /// castlist の版。
        @required
        version: String

        /// castlist の今の時刻。
        @required
        now: DateTime
    }
}

/// セッションを登録する。鍵（`bindings` の初めの物）が出し手（`issuer`）の中に既にあれば、そのセッションを返す（200・`created` は false）。
/// 無ければ新しく作る（201）。id は castlist が出す（UUID v7）。名は `<namePrefix>.<番号>`（番号は出し手と接頭辞ごとに 1 から）。
/// 既にあった時は、`kind`・`namePrefix`・`labels` を見ず、変わった鍵でない付随する id と、変わった頼んだ model と effort だけを足す。
@deprecated(message: "RegisterSession を使う。5.0.0 で消す", since: "4.1.0")
@http(method: "POST", uri: "/api/actors")
@httpRequestTests([
    {
        id: "RegisterActorRequest"
        documentation: "欄の名は camelCase。初めの付随する id が鍵"
        protocol: restJson1
        method: "POST"
        uri: "/api/actors"
        headers: { "Content-Type": "application/json" }
        body: """
            {"issuer":"tpm","kind":"ai","namePrefix":"se","labels":{"project":"castlist"},"bindings":[{"type":"claude.session","value":"s-1"},{"type":"cmux.workspace.ref","value":"workspace:1"}],"sentAt":"2026-11-24T00:00:00Z","settings":{"model":"claude-opus-5-5","effort":"high"}}"""
        bodyMediaType: "application/json"
        params: {
            issuer: "tpm"
            kind: "ai"
            namePrefix: "se"
            labels: { project: "castlist" }
            bindings: [
                { type: "claude.session", value: "s-1" }
                { type: "cmux.workspace.ref", value: "workspace:1" }
            ]
            sentAt: 1795478400
            settings: { model: "claude-opus-5-5", effort: "high" }
        }
    }
    {
        id: "RegisterActorRequestWithoutLabelsAndSettings"
        documentation: "labels と settings は無くてよい"
        protocol: restJson1
        method: "POST"
        uri: "/api/actors"
        headers: { "Content-Type": "application/json" }
        body: """
            {"issuer":"tpm","kind":"human","namePrefix":"pm","bindings":[{"type":"tpm.person","value":"pm"}],"sentAt":"2026-11-24T00:00:00Z"}"""
        bodyMediaType: "application/json"
        params: {
            issuer: "tpm"
            kind: "human"
            namePrefix: "pm"
            bindings: [{ type: "tpm.person", value: "pm" }]
            sentAt: 1795478400
        }
    }
])
@httpResponseTests([
    {
        id: "RegisterActorCreated"
        documentation: "新しく作れば 201"
        protocol: restJson1
        code: 201
        headers: { "Content-Type": "application/json" }
        body: """
            {"actor":{"id":"019abcde-0000-7000-8000-000000000001","name":"se.1","kind":"ai"},"created":true}"""
        bodyMediaType: "application/json"
        params: {
            actor: { id: "019abcde-0000-7000-8000-000000000001", name: "se.1", kind: "ai" }
            created: true
            status: 201
        }
    }
    {
        id: "RegisterActorExisting"
        documentation: "鍵が既にあれば、そのセッションを 200 で返す"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"actor":{"id":"019abcde-0000-7000-8000-000000000001","name":"se.1","kind":"ai"},"created":false}"""
        bodyMediaType: "application/json"
        params: {
            actor: { id: "019abcde-0000-7000-8000-000000000001", name: "se.1", kind: "ai" }
            created: false
            status: 200
        }
    }
])
operation RegisterActor {
    input := {
        /// 出し手（tpm・pagetray など）。名の番号と鍵は、出し手ごとに分かれる。
        @required
        issuer: Name

        @required
        kind: ActorKind

        /// 名の接頭辞（名は `<接頭辞>.<番号>`）。
        @required
        namePrefix: NamePrefix

        /// ラベル（project など）。新しく作った時だけ書く。
        labels: Labels

        /// 付随する id。初めの物が鍵（1 つのセッションにだけ付く）。鍵でない物は、同じ種類の最新と違う時だけ足す。
        @required
        bindings: Bindings

        /// 送り手の時刻。
        @required
        sentAt: DateTime

        /// 頼んだ model と effort。最新と違う時だけ足す。
        settings: RequestedSettings
    }

    output := {
        @required
        actor: ActorSummary

        /// 新しく作ったか。
        @required
        created: Boolean

        /// 新しく作れば 201、鍵が既にあれば 200。
        @required
        @httpResponseCode
        status: Integer
    }

    errors: [
        ValidationException
        Unavailable
        InternalError
    ]
}

/// 出し手・付随する id の種類・ラベルの鍵・model・effort の名: 英小文字・数字・`-`・`.` で 64 字まで。
@pattern("^[a-z0-9.-]{1,64}$")
string Name

/// 名の接頭辞: 英小文字・数字・`-` で 32 字まで。
@pattern("^[a-z0-9-]{1,32}$")
string NamePrefix

/// 値: 空でなく、制御文字（Unicode の Cc）の無い、256 字までの字。
@length(min: 1, max: 256)
@pattern("^[^\\x00-\\x1F\\x7F-\\x9F]*$")
string Text

/// ラベル（鍵は名の形）。
map Labels {
    key: Name
    value: Text
}

/// 付随する id 1 つ（claude.session・tpm.person・cmux.workspace.ref など）。
structure Binding {
    @required
    type: Name

    @required
    value: Text
}

/// 付随する id の並び（1 つ以上。初めの物が鍵）。
@length(min: 1)
list Bindings {
    member: Binding
}

/// 頼んだ model と effort。
structure RequestedSettings {
    @required
    model: Name

    @required
    effort: Name
}

/// 1 つのセッションの全部（ラベル・付随する id・出来事・model と effort・線・今の状態）。1 つの読む transaction の中で、揃った写しを読む。
/// ラベルは map（JSON の鍵の順は決まらない。並べる時は client の側で）、ほかの並びは受けた順（seq）。`currentBindings` は種類ごとの最新を種類の順に、`currentSettings` は最新の 1 つ（無ければ無い）。
@readonly
@deprecated(message: "GetSession を使う。5.0.0 で消す", since: "4.1.0")
@http(method: "GET", uri: "/api/actors/{actorId}")
@httpRequestTests([
    {
        id: "GetActorRequest"
        documentation: "セッションの id を道に入れる"
        protocol: restJson1
        method: "GET"
        uri: "/api/actors/019abcde-0000-7000-8000-000000000001"
        params: { actorId: "019abcde-0000-7000-8000-000000000001" }
    }
])
@httpResponseTests([
    {
        id: "GetActorResponse"
        documentation: "欄の名は camelCase。出来事の detail は送られた JSON の物と同じ中身（鍵の順は決まらない）"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"id":"019abcde-0000-7000-8000-000000000001","name":"se.1","kind":"ai","issuer":"tpm","sentAt":"2026-11-24T00:00:00Z","receivedAt":"2026-11-24T00:00:01Z","clockSkew":false,"labels":{"project":"castlist"},"bindings":[{"issuer":"tpm","type":"claude.session","value":"s-1","isKey":true,"sentAt":"2026-11-24T00:00:00Z","receivedAt":"2026-11-24T00:00:01Z"}],"currentBindings":[{"issuer":"tpm","type":"claude.session","value":"s-1","isKey":true,"sentAt":"2026-11-24T00:00:00Z","receivedAt":"2026-11-24T00:00:01Z"}],"events":[{"id":"e-1","actorId":"019abcde-0000-7000-8000-000000000001","sessionId":"019abcde-0000-7000-8000-000000000001","type":"closed","detail":{"inferred":true,"reason":"workspace_gone"},"sentAt":"2026-11-24T00:00:00Z","receivedAt":"2026-11-24T00:00:01Z","clockSkew":false}],"settings":[{"actorId":"019abcde-0000-7000-8000-000000000001","sessionId":"019abcde-0000-7000-8000-000000000001","model":"claude-opus-5-5","effort":"high","source":"requested","sentAt":"2026-11-24T00:00:00Z","receivedAt":"2026-11-24T00:00:01Z","clockSkew":false}],"currentSettings":{"actorId":"019abcde-0000-7000-8000-000000000001","sessionId":"019abcde-0000-7000-8000-000000000001","model":"claude-opus-5-5","effort":"high","source":"requested","sentAt":"2026-11-24T00:00:00Z","receivedAt":"2026-11-24T00:00:01Z","clockSkew":false},"linksIn":[{"id":"l-1","type":"launched","from":"019abcde-0000-7000-8000-000000000002","to":"019abcde-0000-7000-8000-000000000001","sentAt":"2026-11-24T00:00:00Z","receivedAt":"2026-11-24T00:00:01Z","clockSkew":false}],"linksOut":[],"state":{"presence":"closed","present":false,"inferred":true,"exitedAt":"2026-11-24T00:00:01Z"},"asOf":"2026-11-24T00:00:02Z"}"""
        bodyMediaType: "application/json"
        params: {
            id: "019abcde-0000-7000-8000-000000000001"
            name: "se.1"
            kind: "ai"
            issuer: "tpm"
            sentAt: 1795478400
            receivedAt: 1795478401
            clockSkew: false
            labels: { project: "castlist" }
            bindings: [
                { issuer: "tpm", type: "claude.session", value: "s-1", isKey: true, sentAt: 1795478400, receivedAt: 1795478401 }
            ]
            currentBindings: [
                { issuer: "tpm", type: "claude.session", value: "s-1", isKey: true, sentAt: 1795478400, receivedAt: 1795478401 }
            ]
            events: [
                {
                    id: "e-1"
                    actorId: "019abcde-0000-7000-8000-000000000001"
                    sessionId: "019abcde-0000-7000-8000-000000000001"
                    type: "closed"
                    detail: { inferred: true, reason: "workspace_gone" }
                    sentAt: 1795478400
                    receivedAt: 1795478401
                    clockSkew: false
                }
            ]
            settings: [
                {
                    actorId: "019abcde-0000-7000-8000-000000000001"
                    sessionId: "019abcde-0000-7000-8000-000000000001"
                    model: "claude-opus-5-5"
                    effort: "high"
                    source: "requested"
                    sentAt: 1795478400
                    receivedAt: 1795478401
                    clockSkew: false
                }
            ]
            currentSettings: {
                actorId: "019abcde-0000-7000-8000-000000000001"
                sessionId: "019abcde-0000-7000-8000-000000000001"
                model: "claude-opus-5-5"
                effort: "high"
                source: "requested"
                sentAt: 1795478400
                receivedAt: 1795478401
                clockSkew: false
            }
            linksIn: [
                {
                    id: "l-1"
                    type: "launched"
                    from: "019abcde-0000-7000-8000-000000000002"
                    to: "019abcde-0000-7000-8000-000000000001"
                    sentAt: 1795478400
                    receivedAt: 1795478401
                    clockSkew: false
                }
            ]
            linksOut: []
            state: { presence: "closed", present: false, inferred: true, exitedAt: 1795478401 }
            asOf: 1795478402
        }
    }
])
operation GetActor {
    input := {
        @required
        @httpLabel
        actorId: ActorId
    }

    output := {
        @required
        id: ActorId

        /// `<接頭辞>.<番号>`。
        @required
        name: String

        @required
        kind: ActorKind

        /// 出し手。
        @required
        issuer: Name

        /// 登録の送り手の時刻。
        @required
        sentAt: DateTime

        /// 登録を受けた castlist の時刻。
        @required
        receivedAt: DateTime

        /// 送り手の時刻と受けた時刻が 5 分より離れていたか。
        @required
        clockSkew: Boolean

        /// ラベル（登録の時に書いた物）。
        @required
        labels: Labels

        /// 付随する id の全部（受けた順）。
        @required
        bindings: ActorBindings

        /// 種類ごとの最新（種類の順）。
        @required
        currentBindings: ActorBindings

        /// 出来事の全部（受けた順）。
        @required
        events: Events

        /// model と effort の全部（受けた順）。
        @required
        settings: Settings

        /// model と effort の最新（受けた順で）。1 つも無ければ無い。
        currentSettings: Setting

        /// このセッションへの線（受けた順）。
        @required
        linksIn: Links

        /// このセッションからの線（受けた順）。
        @required
        linksOut: Links

        @required
        state: ActorState

        /// 読み始める前の castlist の時刻。
        @required
        asOf: DateTime
    }

    errors: [
        NotFound
        ValidationException
        Unavailable
        InternalError
    ]
}

/// セッションを条件で探す（監査の検索）。条件はどれも AND。時刻の条件は、どれも castlist が受けた時刻（`receivedAt`）で比べる。
/// 索引で引ける条件（`label`・`binding`・`activeFrom`・`activeTo`・`active` が true・`model`・`effort`・`launchedBy`・`skewed`）が
/// 1 つも無ければ 400（`kind` と `active` が false は、それだけでは数えない）。
/// - `label` は `鍵:値`。重ねれば、どれも持つセッション。
/// - `binding` は `種類:値`。`at`（既定は `asOf`）までに受けた、その値の付随する id の最新の行（出し手と鍵かを問わない）のセッション 1 つ。
///   `at` は `binding` と一緒にだけ付ける（無ければ 400）。
/// - `activeFrom`・`activeTo` は稼働した期間（初めの登場から最後の退場まで。稼働中なら今まで）が窓に掛かるセッション（両端を含む）。
///   登場していないセッションは入らない。
/// - `active` は今稼働中か。`model`・`effort` は、その名の model か effort の行を 1 つでも持つ。`launchedBy` は、そのセッションが起こした（launched）。
/// - `skewed` は時刻ずれの行（セッション・出来事・model と effort）を持つ。true だけを受ける（false は 400。絞らないなら付けない）。
/// - 並びは `sort`（`entered` は初めの登場・`exited` は最後の退場。既定 `entered`）と `order`（既定 `asc`）。値の無いセッションは昇順で先・降順で後。
///   同じ値は受けた順（同じ向き）。
/// - 頁は keyset で分ける（並べる値と受けた順で後ろから続けるので、辿る間に行が足されても、元の組に穴も重なりも出ない）。
///   `nextToken` は同じ `sort` と `order` の答えの物を渡す（違えば 400。ほかの条件は見ない）。
@readonly
@paginated(inputToken: "nextToken", outputToken: "nextToken", pageSize: "maxResults", items: "actors")
@deprecated(message: "ListSessions を使う。5.0.0 で消す", since: "4.1.0")
@http(method: "GET", uri: "/api/actors")
@httpRequestTests([
    {
        id: "ListActorsRequest"
        documentation: "引数の名は camelCase。label は重ねられる"
        protocol: restJson1
        method: "GET"
        uri: "/api/actors"
        queryParams: [
            "label=project%3Acastlist"
            "label=tpm.role%3Aauditor"
            "binding=cmux.workspace.ref%3Aworkspace%3A3"
            "at=2026-11-24T00%3A00%3A00Z"
            "activeFrom=2026-11-24T00%3A00%3A00Z"
            "activeTo=2026-11-25T00%3A00%3A00Z"
            "kind=ai"
            "model=claude-opus-5-5"
            "effort=high"
            "active=true"
            "launchedBy=019abcde-0000-7000-8000-000000000002"
            "skewed=true"
            "sort=exited"
            "order=desc"
            "maxResults=10"
            "nextToken=abc"
        ]
        params: {
            label: ["project:castlist", "tpm.role:auditor"]
            binding: "cmux.workspace.ref:workspace:3"
            at: 1795478400
            activeFrom: 1795478400
            activeTo: 1795564800
            kind: "ai"
            model: "claude-opus-5-5"
            effort: "high"
            active: true
            launchedBy: "019abcde-0000-7000-8000-000000000002"
            skewed: true
            sort: "exited"
            order: "desc"
            maxResults: 10
            nextToken: "abc"
        }
    }
])
@httpResponseTests([
    {
        id: "ListActorsResponse"
        documentation: "行は一覧の形（url はセッションの盤）。次の頁が無ければ nextToken が無い"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"asOf":"2026-11-24T00:00:02Z","actors":[{"id":"019abcde-0000-7000-8000-000000000001","name":"se.1","kind":"ai","issuer":"tpm","sentAt":"2026-11-24T00:00:00Z","receivedAt":"2026-11-24T00:00:01Z","clockSkew":false,"labels":{"project":"castlist"},"firstEnteredAt":"2026-11-24T00:00:01Z","lastExitedAt":"2026-11-24T00:00:02Z","lastExitType":"closed","present":false,"inferred":true,"model":"claude-opus-5-5","effort":"high","url":"/graph/network?actor=019abcde-0000-7000-8000-000000000001"}]}"""
        bodyMediaType: "application/json"
        params: {
            asOf: 1795478402
            actors: [
                {
                    id: "019abcde-0000-7000-8000-000000000001"
                    name: "se.1"
                    kind: "ai"
                    issuer: "tpm"
                    sentAt: 1795478400
                    receivedAt: 1795478401
                    clockSkew: false
                    labels: { project: "castlist" }
                    firstEnteredAt: 1795478401
                    lastExitedAt: 1795478402
                    lastExitType: "closed"
                    present: false
                    inferred: true
                    model: "claude-opus-5-5"
                    effort: "high"
                    url: "/graph/network?actor=019abcde-0000-7000-8000-000000000001"
                }
            ]
        }
    }
    {
        id: "ListActorsResponseWithNextToken"
        documentation: "次の頁があれば nextToken を付ける"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"asOf":"2026-11-24T00:00:00Z","actors":[],"nextToken":"abc"}"""
        bodyMediaType: "application/json"
        params: { asOf: 1795478400, actors: [], nextToken: "abc" }
    }
])
operation ListActors {
    input := {
        /// ラベル（`鍵:値`）。重ねれば、どれも持つセッション。
        @httpQuery("label")
        label: LabelFilters

        /// 付随する id（`種類:値`）。
        @httpQuery("binding")
        binding: ActorRef

        /// `binding` を引く時刻（既定は `asOf`）。`binding` と一緒にだけ付ける。
        @httpQuery("at")
        at: DateTime

        /// 稼働した期間の窓の始め（両端を含む）。
        @httpQuery("activeFrom")
        activeFrom: DateTime

        /// 稼働した期間の窓の終わり（両端を含む）。
        @httpQuery("activeTo")
        activeTo: DateTime

        @httpQuery("kind")
        kind: ActorKind

        /// その名の model の行を 1 つでも持つ。
        @httpQuery("model")
        model: Name

        /// その名の effort の行を 1 つでも持つ。
        @httpQuery("effort")
        effort: Name

        /// 今稼働中か。
        @httpQuery("active")
        active: Boolean

        /// このセッションが起こした（launched）。
        @httpQuery("launchedBy")
        launchedBy: ActorId

        /// 時刻ずれの行を持つ（true だけ）。
        @httpQuery("skewed")
        skewed: Boolean

        /// `entered`（初めの登場。既定）か `exited`（最後の退場）。
        @httpQuery("sort")
        sort: ActorSort

        /// `asc`（既定）か `desc`。
        @httpQuery("order")
        order: SortOrder

        /// 1 頁の数（既定 100）。
        @httpQuery("maxResults")
        maxResults: MaxResults

        /// 前の答えの `nextToken`。
        @httpQuery("nextToken")
        nextToken: NextToken
    }

    output := {
        /// 読み始める前の castlist の時刻。
        @required
        asOf: DateTime

        @required
        actors: ActorRows

        /// 次の頁の印。終わりなら無い。
        nextToken: NextToken
    }

    errors: [
        ValidationException
        Unavailable
        InternalError
    ]
}

/// ラベルの絞り: `鍵:値`。初めの `:` で分ける。鍵は名の形、値は空でなく制御文字の無い 256 字まで。
@pattern("^[a-z0-9.-]{1,64}:[^\\x00-\\x1F\\x7F-\\x9F]{1,256}$")
string LabelFilter

list LabelFilters {
    member: LabelFilter
}

/// セッションの一覧の並べ方: 初めの登場（`entered`）・最後の退場（`exited`）。
@pattern("^(entered|exited)$")
string ActorSort

/// 並べる向き。
@pattern("^(asc|desc)$")
string SortOrder

/// 一覧の 1 行（セッション）。
structure ActorRow {
    @required
    id: ActorId

    @required
    name: String

    @required
    kind: ActorKind

    @required
    issuer: Name

    /// 登録の送り手の時刻。
    @required
    sentAt: DateTime

    /// 登録を受けた castlist の時刻。
    @required
    receivedAt: DateTime

    @required
    clockSkew: Boolean

    /// ラベル（JSON の鍵の順は決まらない）。
    @required
    labels: Labels

    /// 初めの登場（entered・reentered・forked）を受けた時刻。
    firstEnteredAt: DateTime

    /// 最後の退場（cleared・exited・closed）を受けた時刻。
    lastExitedAt: DateTime

    /// 最後の退場の種類。
    lastExitType: EventType

    /// 今稼働中か。
    @required
    present: Boolean

    /// 今の停止が推しか（GetActor の `state.inferred` と同じ）。
    @required
    inferred: Boolean

    /// 稼働を替える出来事（6 種）の最新の種類（GetActor の `state.presence` と同じ）。1 つも無ければ無い。
    /// 1.1.0 で足した欄（前の版の答えには無い）。
    presence: EventType

    /// 時刻ずれの行（登録・出来事・model と effort のどれか）を持つか（ListActors の絞りの `skewed` と同じ意味。線は見ない）。
    /// `clockSkew` は登録だけの印で、これとは別。1.1.0 で足した欄（前の版の答えには無い）。
    skewed: Boolean

    /// 最新の model（受けた順で）。
    model: Name

    /// 最新の effort（受けた順で）。
    effort: Name

    /// セッションの盤（相関図で、そのセッションを選んだ画面）の path と query（`/graph/network?actor={id}`）。画面は callboard が出す（castlist は 2.0.0 から画面を持たない）。3.3.0 より前は、プロフィールの path（`/actors/{id}`）で、callboard 5.0.0 から同じ盤へ 308 で送られる。
    @required
    url: String
}

list ActorRows {
    member: ActorRow
}

/// 起こした・継いだ線を上り下りする。上りは人で止める（人は含む。起点が人なら上らない）。
/// 既定の深さは上 20 段・下 1 段で、`depth` を付ければ両方にそれを使う。`type` は上りと下りの両方の線を絞る。
/// `nodes` は一覧の形を初めの登場の順（同じなら受けた順）に、`edges` は線を受けた順に、重ならずに返す。
@readonly
@deprecated(message: "GetSessionLineage を使う。5.0.0 で消す", since: "4.1.0")
@http(method: "GET", uri: "/api/actors/{actorId}/lineage")
@httpRequestTests([
    {
        id: "GetLineageRequest"
        documentation: "向き・深さ・線の種類は引数"
        protocol: restJson1
        method: "GET"
        uri: "/api/actors/019abcde-0000-7000-8000-000000000001/lineage"
        queryParams: ["direction=up", "depth=3", "type=launched"]
        params: {
            actorId: "019abcde-0000-7000-8000-000000000001"
            direction: "up"
            depth: 3
            type: "launched"
        }
    }
])
@httpResponseTests([
    {
        id: "GetLineageResponse"
        documentation: "点は一覧の形、線は GetActor の線と同じ形"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"asOf":"2026-11-24T00:00:02Z","actorId":"019abcde-0000-7000-8000-000000000001","nodes":[{"id":"019abcde-0000-7000-8000-000000000001","name":"se.1","kind":"ai","issuer":"tpm","sentAt":"2026-11-24T00:00:00Z","receivedAt":"2026-11-24T00:00:01Z","clockSkew":false,"labels":{},"present":false,"inferred":false,"url":"/graph/network?actor=019abcde-0000-7000-8000-000000000001"}],"edges":[{"id":"l-1","type":"launched","from":"019abcde-0000-7000-8000-000000000002","to":"019abcde-0000-7000-8000-000000000001","sentAt":"2026-11-24T00:00:00Z","receivedAt":"2026-11-24T00:00:01Z","clockSkew":false}]}"""
        bodyMediaType: "application/json"
        params: {
            asOf: 1795478402
            actorId: "019abcde-0000-7000-8000-000000000001"
            nodes: [
                {
                    id: "019abcde-0000-7000-8000-000000000001"
                    name: "se.1"
                    kind: "ai"
                    issuer: "tpm"
                    sentAt: 1795478400
                    receivedAt: 1795478401
                    clockSkew: false
                    labels: {}
                    present: false
                    inferred: false
                    url: "/graph/network?actor=019abcde-0000-7000-8000-000000000001"
                }
            ]
            edges: [
                {
                    id: "l-1"
                    type: "launched"
                    from: "019abcde-0000-7000-8000-000000000002"
                    to: "019abcde-0000-7000-8000-000000000001"
                    sentAt: 1795478400
                    receivedAt: 1795478401
                    clockSkew: false
                }
            ]
        }
    }
])
operation GetLineage {
    input := {
        @required
        @httpLabel
        actorId: ActorId

        /// `up`・`down`・`both`（既定）。
        @httpQuery("direction")
        direction: LineageDirection

        /// 辿る段の数（1 から 20）。無ければ上 20 段・下 1 段。
        @httpQuery("depth")
        depth: LineageDepth

        /// 線の種類で絞る（上りと下りの両方）。
        @httpQuery("type")
        type: LinkType
    }

    output := {
        /// 読み始める前の castlist の時刻。
        @required
        asOf: DateTime

        /// 起点のセッション。
        @required
        actorId: ActorId

        /// 起点と、辿って着いたセッション（初めの登場の順。同じなら受けた順）。
        @required
        nodes: ActorRows

        /// 辿った線（受けた順）。
        @required
        edges: Links
    }

    errors: [
        NotFound
        ValidationException
        Unavailable
        InternalError
    ]
}

/// 線を辿る向き。
@pattern("^(up|down|both)$")
string LineageDirection

/// 線を辿る段の数。
@range(min: 1, max: 20)
integer LineageDepth

/// あるセッションの model と effort の行の全部（受けた順）。頁は分けない（1 つのセッションの行は少ない）。
@readonly
@deprecated(message: "ListSessionSettings を使う。5.0.0 で消す", since: "4.1.0")
@http(method: "GET", uri: "/api/actors/{actorId}/settings")
@httpRequestTests([
    {
        id: "ListActorSettingsRequest"
        documentation: "引数は無い"
        protocol: restJson1
        method: "GET"
        uri: "/api/actors/019abcde-0000-7000-8000-000000000001/settings"
        params: { actorId: "019abcde-0000-7000-8000-000000000001" }
    }
])
@httpResponseTests([
    {
        id: "ListActorSettingsResponse"
        documentation: "行は GetActor の model と effort と同じ形（登録の時に頼んだ物には id が無い）"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"asOf":"2026-11-24T00:00:02Z","actorId":"019abcde-0000-7000-8000-000000000001","settings":[{"actorId":"019abcde-0000-7000-8000-000000000001","sessionId":"019abcde-0000-7000-8000-000000000001","model":"claude-opus-5-5","effort":"high","source":"requested","sentAt":"2026-11-24T00:00:00Z","receivedAt":"2026-11-24T00:00:01Z","clockSkew":false},{"id":"t-1","actorId":"019abcde-0000-7000-8000-000000000001","sessionId":"019abcde-0000-7000-8000-000000000001","model":"claude-sonnet-5","effort":"high","source":"observed","sentAt":"2026-11-24T00:00:01Z","receivedAt":"2026-11-24T00:00:02Z","clockSkew":false}]}"""
        bodyMediaType: "application/json"
        params: {
            asOf: 1795478402
            actorId: "019abcde-0000-7000-8000-000000000001"
            settings: [
                {
                    actorId: "019abcde-0000-7000-8000-000000000001"
                    sessionId: "019abcde-0000-7000-8000-000000000001"
                    model: "claude-opus-5-5"
                    effort: "high"
                    source: "requested"
                    sentAt: 1795478400
                    receivedAt: 1795478401
                    clockSkew: false
                }
                {
                    id: "t-1"
                    actorId: "019abcde-0000-7000-8000-000000000001"
                    sessionId: "019abcde-0000-7000-8000-000000000001"
                    model: "claude-sonnet-5"
                    effort: "high"
                    source: "observed"
                    sentAt: 1795478401
                    receivedAt: 1795478402
                    clockSkew: false
                }
            ]
        }
    }
])
operation ListActorSettings {
    input := {
        @required
        @httpLabel
        actorId: ActorId
    }

    output := {
        /// 読み始める前の castlist の時刻。
        @required
        asOf: DateTime

        @required
        actorId: ActorId

        /// 受けた順。
        @required
        settings: Settings
    }

    errors: [
        NotFound
        ValidationException
        Unavailable
        InternalError
    ]
}

/// ある時刻に効いていた model と effort: 受けた時刻（`receivedAt`）がその時刻まで（含む）の行のうち、最新（受けた順で）の 1 つ。
/// 無ければ `setting` が無い。`time` は DB に残す字（UTC・ミリ秒まで。ミリ秒より下は切る）に直して比べ、直した物を `at` で返す。
@readonly
@deprecated(message: "GetSessionSettingAt を使う。5.0.0 で消す", since: "4.1.0")
@http(method: "GET", uri: "/api/actors/{actorId}/settings/at")
@httpRequestTests([
    {
        id: "GetActorSettingAtRequest"
        documentation: "時刻は引数 time"
        protocol: restJson1
        method: "GET"
        uri: "/api/actors/019abcde-0000-7000-8000-000000000001/settings/at"
        queryParams: ["time=2026-11-24T00%3A00%3A01Z"]
        params: { actorId: "019abcde-0000-7000-8000-000000000001", time: 1795478401 }
    }
])
@httpResponseTests([
    {
        id: "GetActorSettingAtResponse"
        documentation: "その時に効いていた 1 行"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"asOf":"2026-11-24T00:00:02Z","actorId":"019abcde-0000-7000-8000-000000000001","at":"2026-11-24T00:00:01Z","setting":{"actorId":"019abcde-0000-7000-8000-000000000001","sessionId":"019abcde-0000-7000-8000-000000000001","model":"claude-opus-5-5","effort":"high","source":"requested","sentAt":"2026-11-24T00:00:00Z","receivedAt":"2026-11-24T00:00:01Z","clockSkew":false}}"""
        bodyMediaType: "application/json"
        params: {
            asOf: 1795478402
            actorId: "019abcde-0000-7000-8000-000000000001"
            at: 1795478401
            setting: {
                actorId: "019abcde-0000-7000-8000-000000000001"
                sessionId: "019abcde-0000-7000-8000-000000000001"
                model: "claude-opus-5-5"
                effort: "high"
                source: "requested"
                sentAt: 1795478400
                receivedAt: 1795478401
                clockSkew: false
            }
        }
    }
    {
        id: "GetActorSettingAtResponseNone"
        documentation: "その時までに行が無ければ setting が無い"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"asOf":"2026-11-24T00:00:02Z","actorId":"019abcde-0000-7000-8000-000000000001","at":"2000-01-01T00:00:00Z"}"""
        bodyMediaType: "application/json"
        params: {
            asOf: 1795478402
            actorId: "019abcde-0000-7000-8000-000000000001"
            at: 946684800
        }
    }
])
operation GetActorSettingAt {
    input := {
        @required
        @httpLabel
        actorId: ActorId

        /// 効いていた物を引く時刻。
        @required
        @httpQuery("time")
        time: DateTime
    }

    output := {
        /// 読み始める前の castlist の時刻。
        @required
        asOf: DateTime

        @required
        actorId: ActorId

        /// 問いの時刻を、比べた形（UTC・ミリ秒まで）に直した物。
        @required
        at: DateTime

        /// その時に効いていた行。無ければ無い。
        setting: Setting
    }

    errors: [
        NotFound
        ValidationException
        Unavailable
        InternalError
    ]
}

/// model と effort の行を、セッションをまたいで探す（監査の検索）。条件はどれも AND で、無くてもよい。並びは受けた順。
/// - `model`・`effort`・`source` はその名・出の行。`from`・`to` は受けた時刻（`receivedAt`）の窓（両端を含む）。
/// - `mismatch` は、見た（`observed`）行のうち、同じセッションのそれより前の最新の頼んだ（`requested`）行と、model か effort が違う物。
///   前に頼んだ行の無い見た行は入らない。true だけを受ける（false は 400。絞らないなら付けない）。
/// - `skewed` は時刻ずれの行。true だけを受ける（false は 400）。
/// - 頁は受けた順で後ろから続ける（辿る間に行が足されても、元の組に穴も重なりも出ない）。`nextToken` はこの検索の答えの物を渡す（違えば 400）。
@readonly
@paginated(inputToken: "nextToken", outputToken: "nextToken", pageSize: "maxResults", items: "settings")
@http(method: "GET", uri: "/api/settings")
@httpRequestTests([
    {
        id: "ListSettingsRequest"
        documentation: "引数の名は camelCase"
        protocol: restJson1
        method: "GET"
        uri: "/api/settings"
        queryParams: [
            "model=claude-opus-5-5"
            "effort=high"
            "source=observed"
            "from=2026-11-24T00%3A00%3A00Z"
            "to=2026-11-25T00%3A00%3A00Z"
            "mismatch=true"
            "skewed=true"
            "maxResults=10"
            "nextToken=abc"
        ]
        params: {
            model: "claude-opus-5-5"
            effort: "high"
            source: "observed"
            from: 1795478400
            to: 1795564800
            mismatch: true
            skewed: true
            maxResults: 10
            nextToken: "abc"
        }
    }
])
@httpResponseTests([
    {
        id: "ListSettingsResponse"
        documentation: "行は model と effort の形にセッションの名を足した物"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"asOf":"2026-11-24T00:00:02Z","settings":[{"id":"t-1","actorId":"019abcde-0000-7000-8000-000000000001","sessionId":"019abcde-0000-7000-8000-000000000001","actorName":"se.1","sessionName":"se.1","model":"claude-sonnet-5","effort":"high","source":"observed","sentAt":"2026-11-24T00:00:01Z","receivedAt":"2026-11-24T00:00:02Z","clockSkew":false}],"nextToken":"abc"}"""
        bodyMediaType: "application/json"
        params: {
            asOf: 1795478402
            settings: [
                {
                    id: "t-1"
                    actorId: "019abcde-0000-7000-8000-000000000001"
                    sessionId: "019abcde-0000-7000-8000-000000000001"
                    actorName: "se.1"
                    sessionName: "se.1"
                    model: "claude-sonnet-5"
                    effort: "high"
                    source: "observed"
                    sentAt: 1795478401
                    receivedAt: 1795478402
                    clockSkew: false
                }
            ]
            nextToken: "abc"
        }
    }
])
operation ListSettings {
    input := {
        @httpQuery("model")
        model: Name

        @httpQuery("effort")
        effort: Name

        /// `requested`（頼んだ）か `observed`（見た）。
        @httpQuery("source")
        source: SettingSource

        /// 受けた時刻の窓の始め（含む）。
        @httpQuery("from")
        from: DateTime

        /// 受けた時刻の窓の終わり（含む）。
        @httpQuery("to")
        to: DateTime

        /// 見た物が、その前に頼んだ物と違う行（true だけ）。
        @httpQuery("mismatch")
        mismatch: Boolean

        /// 時刻ずれの行（true だけ）。
        @httpQuery("skewed")
        skewed: Boolean

        /// 1 頁の数（既定 100）。
        @httpQuery("maxResults")
        maxResults: MaxResults

        /// 前の答えの `nextToken`。
        @httpQuery("nextToken")
        nextToken: NextToken
    }

    output := {
        /// 読み始める前の castlist の時刻。
        @required
        asOf: DateTime

        /// 受けた順。
        @required
        settings: SettingRows

        /// 次の頁の印。終わりなら無い。
        nextToken: NextToken
    }

    errors: [
        ValidationException
        Unavailable
        InternalError
    ]
}

/// 出来事を、セッションをまたいで探す（監査の検索）。条件はどれも AND で、無くてもよい。並びは受けた順。
/// - `type` は重ねれば、どれかの種類（OR）。`actor` はそのセッションの出来事。`from`・`to` は受けた時刻（`receivedAt`）の窓（両端を含む）。
/// - `reason`・`source` は `detail` の同じ名の欄が、その字と等しい出来事。
/// - `skewed` は時刻ずれの行。true だけを受ける（false は 400）。
/// - 頁は受けた順で後ろから続ける（辿る間に行が足されても、元の組に穴も重なりも出ない）。`nextToken` はこの検索の答えの物を渡す（違えば 400）。
@readonly
@paginated(inputToken: "nextToken", outputToken: "nextToken", pageSize: "maxResults", items: "events")
@http(method: "GET", uri: "/api/events")
@httpRequestTests([
    {
        id: "ListEventsRequest"
        documentation: "引数の名は camelCase。type は重ねられる"
        protocol: restJson1
        method: "GET"
        uri: "/api/events"
        queryParams: [
            "type=model_unreadable"
            "type=closed"
            "actor=019abcde-0000-7000-8000-000000000001"
            "from=2026-11-24T00%3A00%3A00Z"
            "to=2026-11-25T00%3A00%3A00Z"
            "reason=timeout"
            "source=clear"
            "skewed=true"
            "maxResults=10"
            "nextToken=abc"
        ]
        params: {
            type: ["model_unreadable", "closed"]
            actor: "019abcde-0000-7000-8000-000000000001"
            from: 1795478400
            to: 1795564800
            reason: "timeout"
            source: "clear"
            skewed: true
            maxResults: 10
            nextToken: "abc"
        }
    }
])
@httpResponseTests([
    {
        id: "ListEventsResponse"
        documentation: "行は出来事の形にセッションの名を足した物"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"asOf":"2026-11-24T00:00:02Z","events":[{"id":"e-1","actorId":"019abcde-0000-7000-8000-000000000001","sessionId":"019abcde-0000-7000-8000-000000000001","actorName":"se.1","sessionName":"se.1","type":"model_unreadable","detail":{"reason":"timeout"},"sentAt":"2026-11-24T00:00:00Z","receivedAt":"2026-11-24T00:00:01Z","clockSkew":false}]}"""
        bodyMediaType: "application/json"
        params: {
            asOf: 1795478402
            events: [
                {
                    id: "e-1"
                    actorId: "019abcde-0000-7000-8000-000000000001"
                    sessionId: "019abcde-0000-7000-8000-000000000001"
                    actorName: "se.1"
                    sessionName: "se.1"
                    type: "model_unreadable"
                    detail: { reason: "timeout" }
                    sentAt: 1795478400
                    receivedAt: 1795478401
                    clockSkew: false
                }
            ]
        }
    }
])
operation ListEvents {
    input := {
        /// 出来事の種類。重ねれば、どれか。
        @httpQuery("type")
        type: EventTypes

        /// このセッションの出来事。
        @httpQuery("actor")
        @deprecated(message: "session を使う。5.0.0 で消す", since: "4.1.0")
        actor: ActorId

        /// 受けた時刻の窓の始め（含む）。
        @httpQuery("from")
        from: DateTime

        /// 受けた時刻の窓の終わり（含む）。
        @httpQuery("to")
        to: DateTime

        /// `detail.reason` がこの字と等しい。
        @httpQuery("reason")
        reason: Text

        /// `detail.source` がこの字と等しい。
        @httpQuery("source")
        source: Text

        /// 時刻ずれの行（true だけ）。
        @httpQuery("skewed")
        skewed: Boolean

        /// 1 頁の数（既定 100）。
        @httpQuery("maxResults")
        maxResults: MaxResults

        /// 前の答えの `nextToken`。
        @httpQuery("nextToken")
        nextToken: NextToken

        /// このセッションの出来事。actor と両方あって値が違えば 400。
        @httpQuery("session")
        session: SessionId
    }

    output := {
        /// 読み始める前の castlist の時刻。
        @required
        asOf: DateTime

        /// 受けた順。
        @required
        events: EventRows

        /// 次の頁の印。終わりなら無い。
        nextToken: NextToken
    }

    errors: [
        ValidationException
        Unavailable
        InternalError
    ]
}

list EventTypes {
    member: EventType
}

/// 図（タイムライン・相関図）の点と線。`label`（`鍵:値`）と、登録を受けた時刻（`receivedAt`）の窓（`from`・`to`。両端を含む）で
/// セッションの組を絞り、組に触れる線（`from` か `to` が組の中）の全部と、その線の向こうの端のセッション（一歩だけ）も含める（人の根が切れないように）。
/// どれも無ければ全部のセッション。点も線も受けた順（seq）。重い読みの接続（2 本）だけを使い、引き当てなどの軽い読みを待たせない。
/// 引数はどれも 1 つだけ（restJson1 は、2 度付ければ初めの物を使う）。
@readonly
@http(method: "GET", uri: "/api/graph")
@httpRequestTests([
    {
        id: "GetGraphRequest"
        documentation: "ラベルと、登録を受けた時刻の窓は引数"
        protocol: restJson1
        method: "GET"
        uri: "/api/graph"
        queryParams: ["label=tpm.key%3At-23zs", "from=2026-11-24T00%3A00%3A00Z", "to=2026-11-25T00%3A00%3A00Z"]
        params: { label: "tpm.key:t-23zs", from: 1795478400, to: 1795564800 }
    }
    {
        id: "GetGraphRequestWithoutParams"
        documentation: "引数はどれも無くてよい（全部のセッション）"
        protocol: restJson1
        method: "GET"
        uri: "/api/graph"
        params: {}
    }
])
@httpResponseTests([
    {
        id: "GetGraphResponse"
        documentation: "点は登録の欄と今の状態と最新の model と effort、線は GetActor の線と同じ形"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"asOf":"2026-11-24T00:00:02Z","nodes":[{"id":"019abcde-0000-7000-8000-000000000001","name":"se.1","kind":"ai","issuer":"tpm","sentAt":"2026-11-24T00:00:00Z","receivedAt":"2026-11-24T00:00:01Z","clockSkew":false,"state":{"presence":"entered","present":true,"inferred":false,"enteredAt":"2026-11-24T00:00:01Z"},"currentSettings":{"actorId":"019abcde-0000-7000-8000-000000000001","sessionId":"019abcde-0000-7000-8000-000000000001","model":"claude-opus-5-5","effort":"high","source":"requested","sentAt":"2026-11-24T00:00:00Z","receivedAt":"2026-11-24T00:00:01Z","clockSkew":false}},{"id":"019abcde-0000-7000-8000-000000000002","name":"pm.1","kind":"human","issuer":"tpm","sentAt":"2026-11-24T00:00:00Z","receivedAt":"2026-11-24T00:00:01Z","clockSkew":false,"state":{"present":false,"inferred":false}}],"edges":[{"id":"l-1","type":"launched","from":"019abcde-0000-7000-8000-000000000002","to":"019abcde-0000-7000-8000-000000000001","sentAt":"2026-11-24T00:00:00Z","receivedAt":"2026-11-24T00:00:01Z","clockSkew":false}]}"""
        bodyMediaType: "application/json"
        params: {
            asOf: 1795478402
            nodes: [
                {
                    id: "019abcde-0000-7000-8000-000000000001"
                    name: "se.1"
                    kind: "ai"
                    issuer: "tpm"
                    sentAt: 1795478400
                    receivedAt: 1795478401
                    clockSkew: false
                    state: { presence: "entered", present: true, inferred: false, enteredAt: 1795478401 }
                    currentSettings: {
                        actorId: "019abcde-0000-7000-8000-000000000001"
                        sessionId: "019abcde-0000-7000-8000-000000000001"
                        model: "claude-opus-5-5"
                        effort: "high"
                        source: "requested"
                        sentAt: 1795478400
                        receivedAt: 1795478401
                        clockSkew: false
                    }
                }
                {
                    id: "019abcde-0000-7000-8000-000000000002"
                    name: "pm.1"
                    kind: "human"
                    issuer: "tpm"
                    sentAt: 1795478400
                    receivedAt: 1795478401
                    clockSkew: false
                    state: { present: false, inferred: false }
                }
            ]
            edges: [
                {
                    id: "l-1"
                    type: "launched"
                    from: "019abcde-0000-7000-8000-000000000002"
                    to: "019abcde-0000-7000-8000-000000000001"
                    sentAt: 1795478400
                    receivedAt: 1795478401
                    clockSkew: false
                }
            ]
        }
    }
])
operation GetGraph {
    input := {
        /// このラベル（`鍵:値`）を持つセッション。
        @httpQuery("label")
        label: LabelFilter

        /// 登録を受けた時刻の窓の始め（含む）。
        @httpQuery("from")
        from: DateTime

        /// 登録を受けた時刻の窓の終わり（含む）。
        @httpQuery("to")
        to: DateTime
    }

    output := {
        /// 読み始める前の castlist の時刻。
        @required
        asOf: DateTime

        /// 絞った組と、組に触れる線の向こうの端のセッション（受けた順）。
        @required
        nodes: GraphNodes

        /// 組に触れる線の全部（受けた順）。
        @required
        edges: Links
    }

    errors: [
        ValidationException
        Unavailable
        InternalError
    ]
}

/// タイムラインを描く元の値。点と線は GetGraph と同じ組（同じ引数・同じ絞り・同じ順）で、その点のセッションの出来事
/// （帯と印に要る欄だけ。受けた順）と、model と effort の行の全部（受けた順）を足す。1 つの読む transaction の中で読むので、
/// 4 つの並びは揃った写し。並べる計算（帯・切れ・矢印・目盛り）は、呼ぶ側がする。頁は分けない（並べる計算は、組の全部を 1 度に要る）。
/// 重い読みの接続（2 本）だけを使う。1.1.0 で足した操作。
@readonly
@http(method: "GET", uri: "/api/timeline")
@httpRequestTests([
    {
        id: "GetTimelineRequest"
        documentation: "引数は GetGraph と同じ（ラベルと、登録を受けた時刻の窓）"
        protocol: restJson1
        method: "GET"
        uri: "/api/timeline"
        queryParams: ["label=tpm.key%3At-23zs", "from=2026-11-24T00%3A00%3A00Z", "to=2026-11-25T00%3A00%3A00Z"]
        params: { label: "tpm.key:t-23zs", from: 1795478400, to: 1795564800 }
    }
    {
        id: "GetTimelineRequestWithoutParams"
        documentation: "引数はどれも無くてよい（全部のセッション）"
        protocol: restJson1
        method: "GET"
        uri: "/api/timeline"
        params: {}
    }
])
@httpResponseTests([
    {
        id: "GetTimelineResponse"
        documentation: "点と線は GetGraph と同じ形。出来事は帯と印に要る欄だけ、model と effort は GetActor の行と同じ形"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"asOf":"2026-11-24T00:00:05Z","nodes":[{"id":"019abcde-0000-7000-8000-000000000001","name":"se.1","kind":"ai","issuer":"tpm","sentAt":"2026-11-24T00:00:00Z","receivedAt":"2026-11-24T00:00:01Z","clockSkew":false,"state":{"presence":"closed","present":false,"inferred":true,"enteredAt":"2026-11-24T00:00:02Z","exitedAt":"2026-11-24T00:00:04Z"},"currentSettings":{"actorId":"019abcde-0000-7000-8000-000000000001","sessionId":"019abcde-0000-7000-8000-000000000001","model":"claude-opus-5-5","effort":"high","source":"requested","sentAt":"2026-11-24T00:00:00Z","receivedAt":"2026-11-24T00:00:01Z","clockSkew":false}}],"edges":[],"events":[{"actorId":"019abcde-0000-7000-8000-000000000001","sessionId":"019abcde-0000-7000-8000-000000000001","type":"entered","receivedAt":"2026-11-24T00:00:02Z","inferred":false},{"actorId":"019abcde-0000-7000-8000-000000000001","sessionId":"019abcde-0000-7000-8000-000000000001","type":"closed","receivedAt":"2026-11-24T00:00:04Z","inferred":true,"reason":"workspace_gone"}],"settings":[{"actorId":"019abcde-0000-7000-8000-000000000001","sessionId":"019abcde-0000-7000-8000-000000000001","model":"claude-opus-5-5","effort":"high","source":"requested","sentAt":"2026-11-24T00:00:00Z","receivedAt":"2026-11-24T00:00:01Z","clockSkew":false}]}"""
        bodyMediaType: "application/json"
        params: {
            asOf: 1795478405
            nodes: [
                {
                    id: "019abcde-0000-7000-8000-000000000001"
                    name: "se.1"
                    kind: "ai"
                    issuer: "tpm"
                    sentAt: 1795478400
                    receivedAt: 1795478401
                    clockSkew: false
                    state: { presence: "closed", present: false, inferred: true, enteredAt: 1795478402, exitedAt: 1795478404 }
                    currentSettings: {
                        actorId: "019abcde-0000-7000-8000-000000000001"
                        sessionId: "019abcde-0000-7000-8000-000000000001"
                        model: "claude-opus-5-5"
                        effort: "high"
                        source: "requested"
                        sentAt: 1795478400
                        receivedAt: 1795478401
                        clockSkew: false
                    }
                }
            ]
            edges: []
            events: [
                { actorId: "019abcde-0000-7000-8000-000000000001", sessionId: "019abcde-0000-7000-8000-000000000001", type: "entered", receivedAt: 1795478402, inferred: false }
                {
                    actorId: "019abcde-0000-7000-8000-000000000001"
                    sessionId: "019abcde-0000-7000-8000-000000000001"
                    type: "closed"
                    receivedAt: 1795478404
                    inferred: true
                    reason: "workspace_gone"
                }
            ]
            settings: [
                {
                    actorId: "019abcde-0000-7000-8000-000000000001"
                    sessionId: "019abcde-0000-7000-8000-000000000001"
                    model: "claude-opus-5-5"
                    effort: "high"
                    source: "requested"
                    sentAt: 1795478400
                    receivedAt: 1795478401
                    clockSkew: false
                }
            ]
        }
    }
])
operation GetTimeline {
    input := {
        /// このラベル（`鍵:値`）を持つセッション。
        @httpQuery("label")
        label: LabelFilter

        /// 登録を受けた時刻の窓の始め（含む）。
        @httpQuery("from")
        from: DateTime

        /// 登録を受けた時刻の窓の終わり（含む）。
        @httpQuery("to")
        to: DateTime
    }

    output := {
        /// 読み始める前の castlist の時刻。
        @required
        asOf: DateTime

        /// 絞った組と、組に触れる線の向こうの端のセッション（受けた順）。GetGraph の `nodes` と同じ。
        @required
        nodes: GraphNodes

        /// 組に触れる線の全部（受けた順）。GetGraph の `edges` と同じ。
        @required
        edges: Links

        /// 点のセッションの出来事の全部（受けた順）。
        @required
        events: TimelineEvents

        /// 点のセッションの model と effort の行の全部（受けた順）。
        @required
        settings: Settings
    }

    errors: [
        ValidationException
        Unavailable
        InternalError
    ]
}

/// タイムラインの出来事 1 つ（帯と印に要る欄だけ。`detail` の全部は GetActor・ListEvents で読む）。
structure TimelineEvent {
    @required
    @deprecated(message: "sessionId を使う。5.0.0 で消す", since: "4.1.0")
    actorId: ActorId

    @required
    type: EventType

    /// 出来事を受けた castlist の時刻。
    @required
    receivedAt: DateTime

    /// 推しの幕引きか（`closed` で、`detail.inferred` が JSON の true）。
    @required
    inferred: Boolean

    /// `detail.reason`（字の時だけ）。
    reason: String

    /// 行のセッションの id。actorId と同じ物
    @required
    @clientOptional
    sessionId: SessionId
}

list TimelineEvents {
    member: TimelineEvent
}

/// 図の点 1 つ: 登録の欄と、今の状態と、最新の model と effort。
structure GraphNode {
    @required
    id: ActorId

    /// `<接頭辞>.<番号>`。
    @required
    name: String

    @required
    kind: ActorKind

    /// 出し手。
    @required
    issuer: Name

    /// 登録の送り手の時刻。
    @required
    sentAt: DateTime

    /// 登録を受けた castlist の時刻。
    @required
    receivedAt: DateTime

    /// 送り手の時刻と受けた時刻が 5 分より離れていたか。
    @required
    clockSkew: Boolean

    /// 今の状態（GetActor の state と同じ形）。
    @required
    state: ActorState

    /// model と effort の最新（受けた順で）。1 つも無ければ無い。
    currentSettings: Setting
}

list GraphNodes {
    member: GraphNode
}

/// 鍵の付随する id（`種類:値`）から、出し手の中のセッションを引く。答えは問いと同じ順で、引けない物（知らない・鍵でない・出し手が違う）は `actor` が無い。
/// 1 つでも形の違う参照があれば、全体を 400 で断る。
@deprecated(message: "ResolveSessions を使う。5.0.0 で消す", since: "4.1.0")
@http(method: "POST", uri: "/api/resolve")
@httpRequestTests([
    {
        id: "ResolveActorsRequest"
        documentation: "参照は初めの `:` で種類と値に分ける（値に `:` があってよい）"
        protocol: restJson1
        method: "POST"
        uri: "/api/resolve"
        headers: { "Content-Type": "application/json" }
        body: """
            {"issuer":"tpm","refs":["claude.session:s-1","cmux.workspace.ref:workspace:1"]}"""
        bodyMediaType: "application/json"
        params: { issuer: "tpm", refs: ["claude.session:s-1", "cmux.workspace.ref:workspace:1"] }
    }
])
@httpResponseTests([
    {
        id: "ResolveActorsResponse"
        documentation: "問いと同じ順。引けない物は actor が無い"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"asOf":"2026-11-24T00:00:00Z","results":[{"ref":"claude.session:s-1","actor":{"id":"019abcde-0000-7000-8000-000000000001","name":"se.1","kind":"ai"}},{"ref":"claude.session:none"}]}"""
        bodyMediaType: "application/json"
        params: {
            asOf: 1795478400
            results: [
                {
                    ref: "claude.session:s-1"
                    actor: { id: "019abcde-0000-7000-8000-000000000001", name: "se.1", kind: "ai" }
                }
                { ref: "claude.session:none" }
            ]
        }
    }
])
operation ResolveActors {
    input := {
        /// 出し手。鍵は出し手の中で引く。
        @required
        issuer: Name

        /// 引く参照（1 から 100 個）。
        @required
        refs: ActorRefs
    }

    output := {
        /// 読み始める前の castlist の時刻。
        @required
        asOf: DateTime

        /// 問いと同じ順。
        @required
        results: Resolutions
    }

    errors: [
        ValidationException
        Unavailable
        InternalError
    ]
}

/// 出来事を足す。id は送り手が決める。同じ id で同じ本文（写しは docs/src/api.md の「データ」）なら、足さずに前の行を 200 で返し、
/// 本文が違えば 409（前の行はそのまま）。同じ id かは `by` を引くより先に見る。新しく足せば 201。
/// `by` は出し手の中の鍵の付随する id で引き、引けなければ 400。`detail` は JSON の物（無ければ `{}`）で、ほかの形は 400。
@idempotent
@http(method: "PUT", uri: "/api/events/{eventId}")
@httpRequestTests([
    {
        id: "PutEventRequest"
        documentation: "id は道に、本文は camelCase。by は鍵の付随する id"
        protocol: restJson1
        method: "PUT"
        uri: "/api/events/e-1"
        headers: { "Content-Type": "application/json" }
        body: """
            {"issuer":"tpm","by":"claude.session:s-1","type":"closed","detail":{"inferred":true,"reason":"workspace_gone"},"sentAt":"2026-11-24T00:00:00Z"}"""
        bodyMediaType: "application/json"
        params: {
            eventId: "e-1"
            issuer: "tpm"
            by: "claude.session:s-1"
            type: "closed"
            detail: { inferred: true, reason: "workspace_gone" }
            sentAt: 1795478400
        }
    }
])
@httpResponseTests([
    {
        id: "PutEventCreated"
        documentation: "新しく足せば 201 で、足した行を返す"
        protocol: restJson1
        code: 201
        headers: { "Content-Type": "application/json" }
        body: """
            {"id":"e-1","actorId":"019abcde-0000-7000-8000-000000000001","sessionId":"019abcde-0000-7000-8000-000000000001","type":"closed","detail":{"inferred":true,"reason":"workspace_gone"},"sentAt":"2026-11-24T00:00:00Z","receivedAt":"2026-11-24T00:00:01Z","clockSkew":false}"""
        bodyMediaType: "application/json"
        params: {
            id: "e-1"
            actorId: "019abcde-0000-7000-8000-000000000001"
            sessionId: "019abcde-0000-7000-8000-000000000001"
            type: "closed"
            detail: { inferred: true, reason: "workspace_gone" }
            sentAt: 1795478400
            receivedAt: 1795478401
            clockSkew: false
            status: 201
        }
    }
    {
        id: "PutEventSame"
        documentation: "同じ id で同じ本文なら 200 で、前の行を返す"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"id":"e-2","actorId":"019abcde-0000-7000-8000-000000000001","sessionId":"019abcde-0000-7000-8000-000000000001","type":"entered","detail":{},"sentAt":"2026-11-24T00:00:00Z","receivedAt":"2026-11-24T00:00:01Z","clockSkew":false}"""
        bodyMediaType: "application/json"
        params: {
            id: "e-2"
            actorId: "019abcde-0000-7000-8000-000000000001"
            sessionId: "019abcde-0000-7000-8000-000000000001"
            type: "entered"
            detail: {}
            sentAt: 1795478400
            receivedAt: 1795478401
            clockSkew: false
            status: 200
        }
    }
])
operation PutEvent {
    input := {
        /// 送り手の決める id。
        @required
        @httpLabel
        eventId: SenderId

        /// 出し手。`by` は出し手の中で引く。
        @required
        issuer: Name

        /// 出来事のセッション（鍵の付随する id）。
        @required
        by: ActorRef

        @required
        type: EventType

        /// JSON の物（無ければ `{}`）。
        /// 無い時の要求の例は書かない: smithy-rs（codegen-server 0.1.40）は、例の params に無い Document を、
        /// 無い物（None）でなく JSON の null（Some(Null)）として比べる試験を作り、読んだ物（None）と合わずに落ちるため。
        /// 無い時の振る舞いは、server の試験（crates/server/tests/events.rs）が見る。
        detail: Document

        /// 送り手の時刻。
        @required
        sentAt: DateTime
    }

    output := with [EventFields] {
        /// 新しく足せば 201、同じ id で同じ本文なら 200。
        @required
        @httpResponseCode
        status: Integer

        /// 行のセッションの id。actorId と同じ物
        @required
        @clientOptional
        sessionId: SessionId
    }

    errors: [
        ValidationException
        Conflict
        Unavailable
        InternalError
    ]
}

/// 線を足す。id は送り手が決める。同じ id の扱いは PutEvent と同じ（同じ本文は 200・違えば 409・`from` と `to` を引くより先に見る）。
/// `from` と `to` は出し手の中の鍵の付随する id で引き、引けなければ 400。同じセッションを指せば 400。
/// 起こされる（`launched` の `to` になる）のは、1 つのセッションに 1 度だけ（2 度目は別の id でも 409）。
@idempotent
@http(method: "PUT", uri: "/api/links/{linkId}")
@httpRequestTests([
    {
        id: "PutLinkRequest"
        documentation: "id は道に、本文は camelCase。from と to は鍵の付随する id"
        protocol: restJson1
        method: "PUT"
        uri: "/api/links/l-1"
        headers: { "Content-Type": "application/json" }
        body: """
            {"issuer":"tpm","type":"launched","from":"tpm.person:pm","to":"claude.session:s-1","sentAt":"2026-11-24T00:00:00Z"}"""
        bodyMediaType: "application/json"
        params: {
            linkId: "l-1"
            issuer: "tpm"
            type: "launched"
            from: "tpm.person:pm"
            to: "claude.session:s-1"
            sentAt: 1795478400
        }
    }
])
@httpResponseTests([
    {
        id: "PutLinkCreated"
        documentation: "新しく足せば 201 で、足した行を返す（from と to はセッションの id）"
        protocol: restJson1
        code: 201
        headers: { "Content-Type": "application/json" }
        body: """
            {"id":"l-1","type":"launched","from":"019abcde-0000-7000-8000-000000000002","to":"019abcde-0000-7000-8000-000000000001","sentAt":"2026-11-24T00:00:00Z","receivedAt":"2026-11-24T00:00:01Z","clockSkew":false}"""
        bodyMediaType: "application/json"
        params: {
            id: "l-1"
            type: "launched"
            from: "019abcde-0000-7000-8000-000000000002"
            to: "019abcde-0000-7000-8000-000000000001"
            sentAt: 1795478400
            receivedAt: 1795478401
            clockSkew: false
            status: 201
        }
    }
])
operation PutLink {
    input := {
        /// 送り手の決める id。
        @required
        @httpLabel
        linkId: SenderId

        /// 出し手。`from` と `to` は出し手の中で引く。
        @required
        issuer: Name

        @required
        type: LinkType

        /// 起こした・前のセッション（鍵の付随する id）。
        @required
        from: ActorRef

        /// 起こされた・後を継いだセッション（鍵の付随する id）。
        @required
        to: ActorRef

        /// 送り手の時刻。
        @required
        sentAt: DateTime
    }

    output := with [LinkFields] {
        /// 新しく足せば 201、同じ id で同じ本文なら 200。
        @required
        @httpResponseCode
        status: Integer
    }

    errors: [
        ValidationException
        Conflict
        Unavailable
        InternalError
    ]
}

/// model と effort を足す。id は送り手が決める。同じ id の扱いは PutEvent と同じ（同じ本文は 200・違えば 409・`by` を引くより先に見る）。
/// 新しい id でも、そのセッションの最新（受けた順で。`source` は比べない）と model と effort が同じなら、足さずに最新の行を 200 で返す
/// （その時の id は残らない。なので同じ id を後で送り直すと、その時の最新と比べ直し、間に別の設定が入っていれば新しい行として足す）。
/// 知らない model と effort の名は、初めて来た時に一覧に足す。
@idempotent
@http(method: "PUT", uri: "/api/settings/{settingId}")
@httpRequestTests([
    {
        id: "PutSettingRequest"
        documentation: "id は道に、本文は camelCase。by は鍵の付随する id"
        protocol: restJson1
        method: "PUT"
        uri: "/api/settings/o-1"
        headers: { "Content-Type": "application/json" }
        body: """
            {"issuer":"tpm","by":"claude.session:s-1","model":"claude-opus-5-5","effort":"high","source":"observed","sentAt":"2026-11-24T00:00:00Z"}"""
        bodyMediaType: "application/json"
        params: {
            settingId: "o-1"
            issuer: "tpm"
            by: "claude.session:s-1"
            model: "claude-opus-5-5"
            effort: "high"
            source: "observed"
            sentAt: 1795478400
        }
    }
])
@httpResponseTests([
    {
        id: "PutSettingCreated"
        documentation: "新しく足せば 201 で、足した行を返す"
        protocol: restJson1
        code: 201
        headers: { "Content-Type": "application/json" }
        body: """
            {"id":"o-1","actorId":"019abcde-0000-7000-8000-000000000001","sessionId":"019abcde-0000-7000-8000-000000000001","model":"claude-opus-5-5","effort":"high","source":"observed","sentAt":"2026-11-24T00:00:00Z","receivedAt":"2026-11-24T00:00:01Z","clockSkew":false}"""
        bodyMediaType: "application/json"
        params: {
            id: "o-1"
            actorId: "019abcde-0000-7000-8000-000000000001"
            sessionId: "019abcde-0000-7000-8000-000000000001"
            model: "claude-opus-5-5"
            effort: "high"
            source: "observed"
            sentAt: 1795478400
            receivedAt: 1795478401
            clockSkew: false
            status: 201
        }
    }
    {
        id: "PutSettingSameAsLatest"
        documentation: "最新と同じなら 200 で最新の行を返す（登録の時に頼んだ物なら id が無い）"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"actorId":"019abcde-0000-7000-8000-000000000001","sessionId":"019abcde-0000-7000-8000-000000000001","model":"claude-opus-5-5","effort":"high","source":"requested","sentAt":"2026-11-24T00:00:00Z","receivedAt":"2026-11-24T00:00:01Z","clockSkew":false}"""
        bodyMediaType: "application/json"
        params: {
            actorId: "019abcde-0000-7000-8000-000000000001"
            sessionId: "019abcde-0000-7000-8000-000000000001"
            model: "claude-opus-5-5"
            effort: "high"
            source: "requested"
            sentAt: 1795478400
            receivedAt: 1795478401
            clockSkew: false
            status: 200
        }
    }
])
operation PutSetting {
    input := {
        /// 送り手の決める id。
        @required
        @httpLabel
        settingId: SenderId

        /// 出し手。`by` は出し手の中で引く。
        @required
        issuer: Name

        /// model と effort のセッション（鍵の付随する id）。
        @required
        by: ActorRef

        @required
        model: Name

        @required
        effort: Name

        @required
        source: SettingSource

        /// 送り手の時刻。
        @required
        sentAt: DateTime
    }

    output := with [SettingFields] {
        /// 新しく足せば 201、同じ id で同じ本文か、最新と同じなら 200。
        @required
        @httpResponseCode
        status: Integer

        /// 行のセッションの id。actorId と同じ物
        @required
        @clientOptional
        sessionId: SessionId
    }

    errors: [
        ValidationException
        Conflict
        Unavailable
        InternalError
    ]
}

/// セッションのトークンの使用量を 1 行足す（2.1.0 から）。同じ id で同じ本文なら 200（足さない）、同じ id で本文が違えば 409（前の行はそのまま）。
/// 同じ id かは、`by` を引くより先に見る。
/// - 1 行は、セッション 1 つの、時計の 1 時間（UTC の時）の内の、同じ種類（`model`・`agent`・`speed`・`serviceTier`）の API リクエストのまとめ。
///   同じセッション・同じ時・同じ種類の行は、2 つ以上在りうる（送り手が、増えた分を新しい id の行で送る）。
///   PutSetting の「最新と同じなら足さない」は無い（同じかは、id と本文だけで決める）。
/// - 読む側は、数（`apiRequestCount`・トークンの数・web の検索と取得の回数・`costMicroUsd`・`buckets` の段ごとの数）を足し、
///   `peakTotalInputTokens` は大きい方を取る。
/// - 名（3.0.0 から）: 前の名 `turns`・`maxContext`・段の `turns` を外し、`apiRequestCount`・`peakTotalInputTokens`・段の
///   `apiRequestCount` が要る欄になった（2.5.0 は 2 つを並べた）。本文の写し（同じ本文かを見る物）は、前の名の鍵で組む
///   （2.5.0 までに受けた行の送り直しも、同じ写しになる）。
/// - `fromAt`・`toAt` は区間の初めの API リクエストと終わりの API リクエストの時刻。`fromAt` は `toAt` より後でなく、2 つは同じ UTC の時（年月日と時が同じ）の内（違えば 400）。
///   ミリ秒まで残す（それより下は切る）。
/// - `buckets` は、total input tokens の段ごとの数。同じ `bucket` は 1 度だけで、`apiRequestCount` の和は行の `apiRequestCount` と、`costMicroUsd` の和は行の
///   `costMicroUsd` と合う（違えば 400）。並びは問わない（答えは `bucket` の順）。
/// - 額の内訳（`inputCostMicroUsd`・`outputCostMicroUsd`・`cacheReadCostMicroUsd`・`cacheWrite5mCostMicroUsd`・
///   `cacheWrite1hCostMicroUsd`）は、5 つみな付けるか、みな付けない（一部だけなら 400）。付ければ、和は行の
///   `costMicroUsd` と合う（違えば 400）。付けない行は、答えにも欄ごと無い。読む側は、在る行の内訳だけを足す。
/// - 知らない model の名は、初めて来た時に一覧に足す。
@idempotent
@http(method: "PUT", uri: "/api/usage/{usageId}")
@httpRequestTests([
    {
        id: "PutUsageRequest"
        documentation: "id は道に、本文は camelCase。by は鍵の付随する id。agent は subagent の API リクエストだけ"
        protocol: restJson1
        method: "PUT"
        uri: "/api/usage/u-1"
        headers: { "Content-Type": "application/json" }
        body: """
            {"issuer":"tpm","by":"claude.session:s-1","model":"claude-opus-5-5","agent":"Explore","speed":"standard","serviceTier":"standard","fromAt":"2026-11-24T10:05:00Z","toAt":"2026-11-24T10:55:00Z","apiRequestCount":3,"inputTokens":30,"outputTokens":1200,"cacheReadTokens":90000,"cacheWrite5mTokens":0,"cacheWrite1hTokens":4000,"webSearchRequests":2,"webFetchRequests":5,"costMicroUsd":250000,"inputCostMicroUsd":150,"outputCostMicroUsd":30000,"cacheReadCostMicroUsd":45000,"cacheWrite5mCostMicroUsd":0,"cacheWrite1hCostMicroUsd":174850,"peakTotalInputTokens":61000,"buckets":[{"bucket":1,"apiRequestCount":1,"costMicroUsd":50000},{"bucket":2,"apiRequestCount":2,"costMicroUsd":200000}],"sentAt":"2026-11-24T11:00:00Z"}"""
        bodyMediaType: "application/json"
        params: {
            usageId: "u-1"
            issuer: "tpm"
            by: "claude.session:s-1"
            model: "claude-opus-5-5"
            agent: "Explore"
            speed: "standard"
            serviceTier: "standard"
            fromAt: 1795514700
            toAt: 1795517700
            apiRequestCount: 3
            inputTokens: 30
            outputTokens: 1200
            cacheReadTokens: 90000
            cacheWrite5mTokens: 0
            cacheWrite1hTokens: 4000
            webSearchRequests: 2
            webFetchRequests: 5
            costMicroUsd: 250000
            inputCostMicroUsd: 150
            outputCostMicroUsd: 30000
            cacheReadCostMicroUsd: 45000
            cacheWrite5mCostMicroUsd: 0
            cacheWrite1hCostMicroUsd: 174850
            peakTotalInputTokens: 61000
            buckets: [
                { bucket: 1, apiRequestCount: 1, costMicroUsd: 50000 }
                { bucket: 2, apiRequestCount: 2, costMicroUsd: 200000 }
            ]
            sentAt: 1795518000
        }
    }
])
@httpResponseTests([
    {
        id: "PutUsageCreated"
        documentation: "新しく足せば 201 で、足した行を返す（main の API リクエストなら agent が無い）"
        protocol: restJson1
        code: 201
        headers: { "Content-Type": "application/json" }
        body: """
            {"id":"u-1","actorId":"019abcde-0000-7000-8000-000000000001","sessionId":"019abcde-0000-7000-8000-000000000001","model":"claude-opus-5-5","speed":"standard","serviceTier":"standard","fromAt":"2026-11-24T10:05:00Z","toAt":"2026-11-24T10:55:00Z","apiRequestCount":3,"inputTokens":30,"outputTokens":1200,"cacheReadTokens":90000,"cacheWrite5mTokens":0,"cacheWrite1hTokens":4000,"webSearchRequests":2,"webFetchRequests":5,"costMicroUsd":250000,"inputCostMicroUsd":150,"outputCostMicroUsd":30000,"cacheReadCostMicroUsd":45000,"cacheWrite5mCostMicroUsd":0,"cacheWrite1hCostMicroUsd":174850,"peakTotalInputTokens":61000,"totalInputTokens":94030,"buckets":[{"bucket":1,"apiRequestCount":1,"costMicroUsd":50000},{"bucket":2,"apiRequestCount":2,"costMicroUsd":200000}],"sentAt":"2026-11-24T11:00:00Z","receivedAt":"2026-11-24T11:00:01Z","clockSkew":false}"""
        bodyMediaType: "application/json"
        params: {
            id: "u-1"
            actorId: "019abcde-0000-7000-8000-000000000001"
            sessionId: "019abcde-0000-7000-8000-000000000001"
            model: "claude-opus-5-5"
            speed: "standard"
            serviceTier: "standard"
            fromAt: 1795514700
            toAt: 1795517700
            apiRequestCount: 3
            inputTokens: 30
            outputTokens: 1200
            cacheReadTokens: 90000
            cacheWrite5mTokens: 0
            cacheWrite1hTokens: 4000
            webSearchRequests: 2
            webFetchRequests: 5
            costMicroUsd: 250000
            inputCostMicroUsd: 150
            outputCostMicroUsd: 30000
            cacheReadCostMicroUsd: 45000
            cacheWrite5mCostMicroUsd: 0
            cacheWrite1hCostMicroUsd: 174850
            peakTotalInputTokens: 61000
            totalInputTokens: 94030
            buckets: [
                { bucket: 1, apiRequestCount: 1, costMicroUsd: 50000 }
                { bucket: 2, apiRequestCount: 2, costMicroUsd: 200000 }
            ]
            sentAt: 1795518000
            receivedAt: 1795518001
            clockSkew: false
            status: 201
        }
    }
    {
        id: "PutUsageSame"
        documentation: "同じ id で同じ本文なら 200 で、前の行を返す"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"id":"u-2","actorId":"019abcde-0000-7000-8000-000000000001","sessionId":"019abcde-0000-7000-8000-000000000001","model":"claude-opus-5-5","agent":"Explore","speed":"fast","serviceTier":"priority","fromAt":"2026-11-24T10:05:00Z","toAt":"2026-11-24T10:05:00Z","apiRequestCount":1,"inputTokens":0,"outputTokens":0,"cacheReadTokens":9000000000,"cacheWrite5mTokens":0,"cacheWrite1hTokens":0,"webSearchRequests":0,"webFetchRequests":6000000000,"costMicroUsd":0,"peakTotalInputTokens":1000000,"totalInputTokens":9000000000,"buckets":[{"bucket":40,"apiRequestCount":1,"costMicroUsd":0}],"sentAt":"2026-11-24T11:00:00Z","receivedAt":"2026-11-24T11:00:01Z","clockSkew":false}"""
        bodyMediaType: "application/json"
        params: {
            id: "u-2"
            actorId: "019abcde-0000-7000-8000-000000000001"
            sessionId: "019abcde-0000-7000-8000-000000000001"
            model: "claude-opus-5-5"
            agent: "Explore"
            speed: "fast"
            serviceTier: "priority"
            fromAt: 1795514700
            toAt: 1795514700
            apiRequestCount: 1
            inputTokens: 0
            outputTokens: 0
            cacheReadTokens: 9000000000
            cacheWrite5mTokens: 0
            cacheWrite1hTokens: 0
            webSearchRequests: 0
            webFetchRequests: 6000000000
            costMicroUsd: 0
            peakTotalInputTokens: 1000000
            totalInputTokens: 9000000000
            buckets: [
                { bucket: 40, apiRequestCount: 1, costMicroUsd: 0 }
            ]
            sentAt: 1795518000
            receivedAt: 1795518001
            clockSkew: false
            status: 200
        }
    }
])
operation PutUsage {
    input := {
        /// 送り手の決める id。
        @required
        @httpLabel
        usageId: SenderId

        /// 出し手。`by` は出し手の中で引く。
        @required
        issuer: Name

        /// トークンを使ったセッション（鍵の付随する id）。
        @required
        by: ActorRef

        @required
        model: Name

        /// subagent の agent type。main の API リクエストなら付けない。
        agent: Text

        /// 速さの種類の名（例 `standard`）。
        @required
        speed: Text

        /// service tier の名（例 `standard`）。
        @required
        serviceTier: Text

        /// 区間の初めの API リクエストの時刻。
        @required
        fromAt: DateTime

        /// 区間の終わりの API リクエストの時刻。`fromAt` と同じ UTC の時の内。
        @required
        toAt: DateTime

        /// API リクエストの数（3.0.0 から。前の名は `turns`）。
        @required
        apiRequestCount: ApiRequestCount

        @required
        inputTokens: Amount

        @required
        outputTokens: Amount

        @required
        cacheReadTokens: Amount

        /// 5 分の cache に書いたトークンの数。
        @required
        cacheWrite5mTokens: Amount

        /// 1 時間の cache に書いたトークンの数。
        @required
        cacheWrite1hTokens: Amount

        /// web の検索の回数。
        @required
        webSearchRequests: Amount

        /// web の取得の回数。
        @required
        webFetchRequests: Amount

        /// 額（100 万分の 1 ドル）。
        @required
        costMicroUsd: Amount

        /// `inputTokens` の額（100 万分の 1 ドル）。額の内訳の 5 つ（`inputCostMicroUsd`・`outputCostMicroUsd`・
        /// `cacheReadCostMicroUsd`・`cacheWrite5mCostMicroUsd`・`cacheWrite1hCostMicroUsd`）は、みな付けるか、みな付けない。
        inputCostMicroUsd: Amount

        /// `outputTokens` の額。
        outputCostMicroUsd: Amount

        /// `cacheReadTokens` の額。
        cacheReadCostMicroUsd: Amount

        /// `cacheWrite5mTokens` の額。
        cacheWrite5mCostMicroUsd: Amount

        /// `cacheWrite1hTokens` の額。
        cacheWrite1hCostMicroUsd: Amount

        /// 区間で最大の total input tokens（3.0.0 から。前の名は `maxContext`）。
        @required
        peakTotalInputTokens: Amount

        /// total input tokens の段ごとの数。
        @required
        buckets: UsageBuckets

        /// 送り手の時刻。
        @required
        sentAt: DateTime
    }

    output := with [UsageFields] {
        /// 新しく足せば 201、同じ id で同じ本文なら 200。
        @required
        @httpResponseCode
        status: Integer

        /// 区間の total input tokens の和（2.4.0 から）。total input tokens は、1 つの API リクエストで送った量（入力 ＋ cache 読み ＋
        /// cache 書き。出力は入らない。用語集の「total input tokens」）。castlist が `inputTokens`・`cacheReadTokens`・`cacheWrite5mTokens`・
        /// `cacheWrite1hTokens` の和を出す（送り手は送らない。前に足した行にも在る）。同じ時の行をまとめる時は、足す。
        /// 2.4.0 からの server はいつも付けるが、定義は任意の欄にする（required を足すと、前の版の答えを読む client を壊すため）。
        /// 欄の並びを替えないよう、mixin の UsageFields でなく、Usage と PutUsage の答えの終わりに置く（2 つで同じ記述）。
        totalInputTokens: Amount

        /// 行のセッションの id。actorId と同じ物
        @required
        @clientOptional
        sessionId: SessionId
    }

    errors: [
        ValidationException
        Conflict
        Unavailable
        InternalError
    ]
}

/// トークンの使用量の行を、セッションをまたいで読む（2.1.0 から）。条件はどれも AND。並びは受けた順。集計はしない（まとめるのは呼ぶ側）。
/// - `from`・`to` は、区間の終わりの時刻（`toAt`）の窓（`from <= toAt < to`。始めは含み、終わりは含まない）。どちらも要る。
///   `to - from` は 31 日まで（越えれば 400）。受けた時刻（`receivedAt`）とは比べない。
/// - `label` は `鍵:値`（ListActors の `label` と同じ）。重ねれば、どれも持つセッションの行。`actorId` は、そのセッションの行。
/// - `actors` は、この頁の行に出てきたセッションを 1 度ずつ（行に初めて出た順）。
/// - 同じセッション・同じ時・同じ種類の行は、2 つ以上在りうる。読む側は、数（`apiRequestCount`・トークンの数・web の検索と取得の回数・`costMicroUsd`・
///   `buckets` の段ごとの数）を足し、`peakTotalInputTokens` は大きい方を取る。
/// - 頁は受けた順で後ろから続ける（辿る間に行が足されても、元の組に穴も重なりも出ない）。`nextToken` はこの検索の答えの物を渡す（違えば 400）。
@readonly
@paginated(inputToken: "nextToken", outputToken: "nextToken", pageSize: "maxResults", items: "usage")
@http(method: "GET", uri: "/api/usage")
@httpRequestTests([
    {
        id: "ListUsageRequest"
        documentation: "引数の名は camelCase。label は重ねられる"
        protocol: restJson1
        method: "GET"
        uri: "/api/usage"
        queryParams: [
            "from=2026-11-24T00%3A00%3A00Z"
            "to=2026-11-25T00%3A00%3A00Z"
            "label=project%3Acastlist"
            "label=tpm.role%3Aauditor"
            "actorId=019abcde-0000-7000-8000-000000000001"
            "maxResults=10"
            "nextToken=abc"
        ]
        params: {
            from: 1795478400
            to: 1795564800
            label: ["project:castlist", "tpm.role:auditor"]
            actorId: "019abcde-0000-7000-8000-000000000001"
            maxResults: 10
            nextToken: "abc"
        }
    }
])
@httpResponseTests([
    {
        id: "ListUsageResponse"
        documentation: "行は PutUsage の答えと同じ形。actors は、頁に出てきたセッションを 1 度ずつ"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"asOf":"2026-11-24T12:00:00Z","usage":[{"id":"u-1","actorId":"019abcde-0000-7000-8000-000000000001","sessionId":"019abcde-0000-7000-8000-000000000001","model":"claude-opus-5-5","speed":"standard","serviceTier":"standard","fromAt":"2026-11-24T10:05:00Z","toAt":"2026-11-24T10:55:00Z","apiRequestCount":3,"inputTokens":30,"outputTokens":1200,"cacheReadTokens":90000,"cacheWrite5mTokens":0,"cacheWrite1hTokens":4000,"webSearchRequests":2,"webFetchRequests":5,"costMicroUsd":250000,"peakTotalInputTokens":61000,"totalInputTokens":94030,"buckets":[{"bucket":1,"apiRequestCount":1,"costMicroUsd":50000},{"bucket":2,"apiRequestCount":2,"costMicroUsd":200000}],"sentAt":"2026-11-24T11:00:00Z","receivedAt":"2026-11-24T11:00:01Z","clockSkew":false}],"actors":[{"id":"019abcde-0000-7000-8000-000000000001","name":"se.1","labels":{"project":"castlist"}}],"sessions":[{"id":"019abcde-0000-7000-8000-000000000001","name":"se.1","labels":{"project":"castlist"}}],"nextToken":"abc"}"""
        bodyMediaType: "application/json"
        params: {
            asOf: 1795521600
            usage: [
                {
                    id: "u-1"
                    actorId: "019abcde-0000-7000-8000-000000000001"
                    sessionId: "019abcde-0000-7000-8000-000000000001"
                    model: "claude-opus-5-5"
                    speed: "standard"
                    serviceTier: "standard"
                    fromAt: 1795514700
                    toAt: 1795517700
                    apiRequestCount: 3
                    inputTokens: 30
                    outputTokens: 1200
                    cacheReadTokens: 90000
                    cacheWrite5mTokens: 0
                    cacheWrite1hTokens: 4000
                    webSearchRequests: 2
                    webFetchRequests: 5
                    costMicroUsd: 250000
                    peakTotalInputTokens: 61000
                    totalInputTokens: 94030
                    buckets: [
                        { bucket: 1, apiRequestCount: 1, costMicroUsd: 50000 }
                        { bucket: 2, apiRequestCount: 2, costMicroUsd: 200000 }
                    ]
                    sentAt: 1795518000
                    receivedAt: 1795518001
                    clockSkew: false
                }
            ]
            actors: [
                {
                    id: "019abcde-0000-7000-8000-000000000001"
                    name: "se.1"
                    labels: { project: "castlist" }
                }
            ]
            sessions: [
                {
                    id: "019abcde-0000-7000-8000-000000000001"
                    name: "se.1"
                    labels: { project: "castlist" }
                }
            ]
            nextToken: "abc"
        }
    }
    {
        id: "ListUsageResponseEmpty"
        documentation: "行が無ければ、どちらの並びも空で、nextToken が無い"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"asOf":"2026-11-24T12:00:00Z","usage":[],"actors":[],"sessions":[]}"""
        bodyMediaType: "application/json"
        params: { asOf: 1795521600, usage: [], actors: [], sessions: [] }
    }
])
operation ListUsage {
    input := {
        /// 区間の終わりの時刻（`toAt`）の窓の始め（含む）。
        @required
        @httpQuery("from")
        from: DateTime

        /// 区間の終わりの時刻（`toAt`）の窓の終わり（含まない）。`from` から 31 日まで。
        @required
        @httpQuery("to")
        to: DateTime

        /// ラベル（`鍵:値`）。重ねれば、どれも持つセッションの行。
        @httpQuery("label")
        label: LabelFilters

        /// そのセッションの行。
        @httpQuery("actorId")
        @deprecated(message: "sessionId を使う。5.0.0 で消す", since: "4.1.0")
        actorId: ActorId

        /// 1 頁の数（既定 100）。
        @httpQuery("maxResults")
        maxResults: MaxResults

        /// 前の答えの `nextToken`。
        @httpQuery("nextToken")
        nextToken: NextToken

        /// そのセッションの行。actorId と両方あって値が違えば 400。
        @httpQuery("sessionId")
        sessionId: SessionId
    }

    output := {
        /// 読み始める前の castlist の時刻。
        @required
        asOf: DateTime

        /// 受けた順。
        @required
        usage: UsageRows

        /// この頁の行に出てきたセッションを 1 度ずつ（行に初めて出た順）。
        @required
        @deprecated(message: "sessions を使う。5.0.0 で消す", since: "4.1.0")
        actors: UsageActors

        /// 次の頁の印。終わりなら無い。
        nextToken: NextToken

        /// この頁の行に出てきたセッションを 1 度ずつ（行に初めて出た順）。actors と同じ物
        @required
        @clientOptional
        sessions: UsageSessions
    }

    errors: [
        ValidationException
        Unavailable
        InternalError
    ]
}

/// 0 以上の数（トークンの数・web の検索と取得の回数・額・total input tokens）。
@range(min: 0)
long Amount

/// API リクエストの数（1 以上。2.5.0 から）。
@range(min: 1)
long ApiRequestCount

/// total input tokens の段の番号: n 段は n×25,000 以上 (n+1)×25,000 未満のトークン。40 は 1,000,000 以上。
@range(min: 0, max: 40)
integer UsageBucketIndex

/// total input tokens の段 1 つの、API リクエストの数と額。
structure UsageBucket {
    @required
    bucket: UsageBucketIndex

    /// その段の API リクエストの数（3.0.0 から。前の名は `turns`）。
    @required
    apiRequestCount: Amount

    /// その段の額（100 万分の 1 ドル）。
    @required
    costMicroUsd: Amount
}

/// 段の並び（同じ段は 1 度だけ。段は 41 個）。
@length(min: 1, max: 41)
list UsageBuckets {
    member: UsageBucket
}

/// トークンの使用量の 1 行（欄は UsageFields）。
structure Usage with [UsageFields] {
    /// 区間の total input tokens の和（2.4.0 から）。total input tokens は、1 つの API リクエストで送った量（入力 ＋ cache 読み ＋
    /// cache 書き。出力は入らない。用語集の「total input tokens」）。castlist が `inputTokens`・`cacheReadTokens`・`cacheWrite5mTokens`・
    /// `cacheWrite1hTokens` の和を出す（送り手は送らない。前に足した行にも在る）。同じ時の行をまとめる時は、足す。
    /// 2.4.0 からの server はいつも付けるが、定義は任意の欄にする（required を足すと、前の版の答えを読む client を壊すため）。
    /// 欄の並びを替えないよう、mixin の UsageFields でなく、Usage と PutUsage の答えの終わりに置く（2 つで同じ記述）。
    totalInputTokens: Amount

    /// 行のセッションの id。actorId と同じ物
    @required
    @clientOptional
    sessionId: SessionId
}

/// トークンの使用量の欄（PutUsage の答えと、ListUsage の行で同じ形。2.4.0 で足した totalInputTokens は、2 つの終わりに別に置く）。
@mixin
structure UsageFields {
    /// 送り手の id。
    @required
    id: SenderId

    @required
    @deprecated(message: "sessionId を使う。5.0.0 で消す", since: "4.1.0")
    actorId: ActorId

    @required
    model: Name

    /// subagent の agent type。main の API リクエストなら無い。
    agent: Text

    @required
    speed: Text

    @required
    serviceTier: Text

    /// 区間の初めの API リクエストの時刻（ミリ秒まで）。
    @required
    fromAt: DateTime

    /// 区間の終わりの API リクエストの時刻（ミリ秒まで）。
    @required
    toAt: DateTime

    /// API リクエストの数（3.0.0 から。前の名は `turns`）。
    @required
    apiRequestCount: ApiRequestCount

    @required
    inputTokens: Amount

    @required
    outputTokens: Amount

    @required
    cacheReadTokens: Amount

    @required
    cacheWrite5mTokens: Amount

    @required
    cacheWrite1hTokens: Amount

    /// web の検索の回数。
    @required
    webSearchRequests: Amount

    /// web の取得の回数。
    @required
    webFetchRequests: Amount

    /// 額（100 万分の 1 ドル）。
    @required
    costMicroUsd: Amount

    /// `inputTokens` の額（100 万分の 1 ドル）。額の内訳の 5 つは、送られた行にだけ在り、在れば和が `costMicroUsd` と合う。
    inputCostMicroUsd: Amount

    /// `outputTokens` の額。
    outputCostMicroUsd: Amount

    /// `cacheReadTokens` の額。
    cacheReadCostMicroUsd: Amount

    /// `cacheWrite5mTokens` の額。
    cacheWrite5mCostMicroUsd: Amount

    /// `cacheWrite1hTokens` の額。
    cacheWrite1hCostMicroUsd: Amount

    /// 区間で最大の total input tokens（3.0.0 から。前の名は `maxContext`）。同じ時の行をまとめる時は、大きい方を取る。
    @required
    peakTotalInputTokens: Amount

    /// total input tokens の段ごとの数（`bucket` の順）。
    @required
    buckets: UsageBuckets

    @required
    sentAt: DateTime

    @required
    receivedAt: DateTime

    @required
    clockSkew: Boolean
}

list UsageRows {
    member: Usage
}

/// トークンの使用量の行に出てきたセッション（id・名・ラベル）。
structure UsageActor {
    @required
    id: ActorId

    /// `<接頭辞>.<番号>`。
    @required
    name: String

    /// ラベル（JSON の鍵の順は決まらない）。
    @required
    labels: Labels
}

list UsageActors {
    member: UsageActor
}

/// 仕事の出来事を 1 行足す（3.1.0 から）。同じ id で同じ本文なら 200（足さない）、同じ id で本文が違えば 409（前の行はそのまま）。
/// 同じ id かは、`by` を引くより先に見る。
/// - 1 行は、セッション 1 つの、課題（`key`）の上の仕事の出来事 1 つ。種類（`kind`）は `review`（レビューを返した）・`done`（仕事を終えた）・
///   `merged`（merge した）・`incident`（台帳の件を起こした）の 4 つ。
/// - 種類ごとに付ける欄が決まっている。`verdict` は `review` に要り、ほかには付けない。`round`・`light` は `review` だけ、
///   `target` は `review`・`merged` だけ、`targetKind` は `target` と一緒にだけ。`incidentType` は `incident` に要り、ほかには付けない。
///   `tags` は `incident` だけ。外れれば 400。この決まりは、同じ id かを見るより先に見る。
/// - `occurredAt` は出来事の起きた時刻（送り手の時計。ミリ秒まで残し、それより下は切る）。castlist の受けた時刻より 5 分を越えて
///   後なら 400（同じ id かを見た後に見る）。
@idempotent
@http(method: "PUT", uri: "/api/work/{workId}")
@httpRequestTests([
    {
        id: "PutWorkRequest"
        documentation: "id は道に、本文は camelCase。by は鍵の付随する id。review には verdict が要る"
        protocol: restJson1
        method: "PUT"
        uri: "/api/work/w-1"
        headers: { "Content-Type": "application/json" }
        body: """
            {"issuer":"tpm","by":"claude.session:s-1","kind":"review","occurredAt":"2026-11-24T10:05:00Z","key":"t-ytmq","verdict":"concerns","round":2,"light":true,"target":"https://github.com/o/r/pull/1","targetKind":"pr","sentAt":"2026-11-24T10:05:01Z"}"""
        bodyMediaType: "application/json"
        params: {
            workId: "w-1"
            issuer: "tpm"
            by: "claude.session:s-1"
            kind: "review"
            occurredAt: 1795514700
            key: "t-ytmq"
            verdict: "concerns"
            round: 2
            light: true
            target: "https://github.com/o/r/pull/1"
            targetKind: "pr"
            sentAt: 1795514701
        }
    }
    {
        id: "PutWorkIncidentRequest"
        documentation: "incident には incidentType が要り、tags を付けられる"
        protocol: restJson1
        method: "PUT"
        uri: "/api/work/w-2"
        headers: { "Content-Type": "application/json" }
        body: """
            {"issuer":"tpm","by":"claude.session:s-1","kind":"incident","occurredAt":"2026-11-24T10:05:00Z","key":"t-ytmq","incidentType":"reliability","tags":["flaky","ci"],"sentAt":"2026-11-24T10:05:01Z"}"""
        bodyMediaType: "application/json"
        params: {
            workId: "w-2"
            issuer: "tpm"
            by: "claude.session:s-1"
            kind: "incident"
            occurredAt: 1795514700
            key: "t-ytmq"
            incidentType: "reliability"
            tags: ["flaky", "ci"]
            sentAt: 1795514701
        }
    }
])
@httpResponseTests([
    {
        id: "PutWorkCreated"
        documentation: "新しく足せば 201 で、足した行を返す（付けなかった欄は無い）"
        protocol: restJson1
        code: 201
        headers: { "Content-Type": "application/json" }
        body: """
            {"id":"w-1","actorId":"019abcde-0000-7000-8000-000000000001","sessionId":"019abcde-0000-7000-8000-000000000001","issuer":"tpm","kind":"done","occurredAt":"2026-11-24T10:05:00Z","key":"t-ytmq","sentAt":"2026-11-24T10:05:01Z","receivedAt":"2026-11-24T10:05:02Z","clockSkew":false}"""
        bodyMediaType: "application/json"
        params: {
            id: "w-1"
            actorId: "019abcde-0000-7000-8000-000000000001"
            sessionId: "019abcde-0000-7000-8000-000000000001"
            issuer: "tpm"
            kind: "done"
            occurredAt: 1795514700
            key: "t-ytmq"
            sentAt: 1795514701
            receivedAt: 1795514702
            clockSkew: false
            status: 201
        }
    }
    {
        id: "PutWorkSame"
        documentation: "同じ id で同じ本文なら 200 で、前の行を返す"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"id":"w-2","actorId":"019abcde-0000-7000-8000-000000000001","sessionId":"019abcde-0000-7000-8000-000000000001","issuer":"tpm","kind":"review","occurredAt":"2026-11-24T10:05:00Z","key":"t-ytmq","verdict":"approve","round":1,"light":false,"target":"https://example.com/p","targetKind":"page","sentAt":"2026-11-24T10:05:01Z","receivedAt":"2026-11-24T10:05:02Z","clockSkew":false}"""
        bodyMediaType: "application/json"
        params: {
            id: "w-2"
            actorId: "019abcde-0000-7000-8000-000000000001"
            sessionId: "019abcde-0000-7000-8000-000000000001"
            issuer: "tpm"
            kind: "review"
            occurredAt: 1795514700
            key: "t-ytmq"
            verdict: "approve"
            round: 1
            light: false
            target: "https://example.com/p"
            targetKind: "page"
            sentAt: 1795514701
            receivedAt: 1795514702
            clockSkew: false
            status: 200
        }
    }
])
operation PutWork {
    input := {
        /// 送り手の決める id。
        @required
        @httpLabel
        workId: SenderId

        /// 出し手。`by` は出し手の中で引く。
        @required
        issuer: Name

        /// 仕事をしたセッション（鍵の付随する id）。
        @required
        by: ActorRef

        /// 出来事の種類（`review`・`done`・`merged`・`incident`）。
        @required
        kind: WorkKind

        /// 出来事の起きた時刻（送り手の時計）。castlist の受けた時刻より 5 分を越えて後にしない。
        @required
        occurredAt: DateTime

        /// 課題の Key（例 `t-ytmq`）。
        @required
        key: Text

        /// レビューの答え。`kind` が `review` の時に要り、ほかでは付けない。
        verdict: WorkVerdict

        /// 何回目のレビューか（1 から）。`kind` が `review` の時だけ。
        round: WorkRound

        /// 軽いレビューか。`kind` が `review` の時だけ。
        light: Boolean

        /// 出来事の先の URL（レビューしたページ・PR など）。`kind` が `review`・`merged` の時だけ。
        target: Text

        /// `target` の種類（`page`・`pr`）。`target` と一緒にだけ。
        targetKind: WorkTargetKind

        /// 件の種類。`kind` が `incident` の時に要り、ほかでは付けない。
        incidentType: WorkIncidentType

        /// 件の印。`kind` が `incident` の時だけ。並びは送られたまま残す。
        tags: WorkTags

        /// 送り手の時刻。
        @required
        sentAt: DateTime
    }

    output := with [WorkFields] {
        /// 新しく足せば 201、同じ id で同じ本文なら 200。
        @required
        @httpResponseCode
        status: Integer

        /// 行のセッションの id。actorId と同じ物
        @required
        @clientOptional
        sessionId: SessionId
    }

    errors: [
        ValidationException
        Conflict
        Unavailable
        InternalError
    ]
}

/// 仕事の出来事の行を、セッションをまたいで読む（3.1.0 から）。条件はどれも AND。並びは受けた順。集計はしない（まとめるのは呼ぶ側）。
/// - `from`・`to` は、起きた時刻（`occurredAt`）の窓（`from <= occurredAt < to`。始めは含み、終わりは含まない）。どちらも要る。
///   `to - from` は 31 日まで（越えれば 400）。受けた時刻（`receivedAt`）とは比べない。
/// - `label` は `鍵:値`（ListActors の `label` と同じ）。重ねれば、どれも持つセッションの行。`actorId` は、そのセッションの行。
///   `kind` は、その種類の行。
/// - `actors` は、この頁の行に出てきたセッションを 1 度ずつ（行に初めて出た順）。
/// - 頁は受けた順で後ろから続ける（辿る間に行が足されても、元の組に穴も重なりも出ない）。`nextToken` はこの検索の答えの物を渡す（違えば 400）。
@readonly
@paginated(inputToken: "nextToken", outputToken: "nextToken", pageSize: "maxResults", items: "work")
@http(method: "GET", uri: "/api/work")
@httpRequestTests([
    {
        id: "ListWorkRequest"
        documentation: "引数の名は camelCase。label は重ねられる"
        protocol: restJson1
        method: "GET"
        uri: "/api/work"
        queryParams: [
            "from=2026-11-24T00%3A00%3A00Z"
            "to=2026-11-25T00%3A00%3A00Z"
            "label=project%3Acastlist"
            "label=tpm.role%3Aauditor"
            "actorId=019abcde-0000-7000-8000-000000000001"
            "kind=review"
            "maxResults=10"
            "nextToken=abc"
        ]
        params: {
            from: 1795478400
            to: 1795564800
            label: ["project:castlist", "tpm.role:auditor"]
            actorId: "019abcde-0000-7000-8000-000000000001"
            kind: "review"
            maxResults: 10
            nextToken: "abc"
        }
    }
])
@httpResponseTests([
    {
        id: "ListWorkResponse"
        documentation: "行は PutWork の答えと同じ形。actors は、頁に出てきたセッションを 1 度ずつ"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"asOf":"2026-11-24T12:00:00Z","work":[{"id":"w-1","actorId":"019abcde-0000-7000-8000-000000000001","sessionId":"019abcde-0000-7000-8000-000000000001","issuer":"tpm","kind":"incident","occurredAt":"2026-11-24T10:05:00Z","key":"t-ytmq","incidentType":"safety","tags":["guard"],"sentAt":"2026-11-24T10:05:01Z","receivedAt":"2026-11-24T10:05:02Z","clockSkew":false}],"actors":[{"id":"019abcde-0000-7000-8000-000000000001","name":"se.1","labels":{"project":"castlist"}}],"sessions":[{"id":"019abcde-0000-7000-8000-000000000001","name":"se.1","labels":{"project":"castlist"}}],"nextToken":"abc"}"""
        bodyMediaType: "application/json"
        params: {
            asOf: 1795521600
            work: [
                {
                    id: "w-1"
                    actorId: "019abcde-0000-7000-8000-000000000001"
                    sessionId: "019abcde-0000-7000-8000-000000000001"
                    issuer: "tpm"
                    kind: "incident"
                    occurredAt: 1795514700
                    key: "t-ytmq"
                    incidentType: "safety"
                    tags: ["guard"]
                    sentAt: 1795514701
                    receivedAt: 1795514702
                    clockSkew: false
                }
            ]
            actors: [
                {
                    id: "019abcde-0000-7000-8000-000000000001"
                    name: "se.1"
                    labels: { project: "castlist" }
                }
            ]
            sessions: [
                {
                    id: "019abcde-0000-7000-8000-000000000001"
                    name: "se.1"
                    labels: { project: "castlist" }
                }
            ]
            nextToken: "abc"
        }
    }
    {
        id: "ListWorkResponseEmpty"
        documentation: "行が無ければ、どちらの並びも空で、nextToken が無い"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"asOf":"2026-11-24T12:00:00Z","work":[],"actors":[],"sessions":[]}"""
        bodyMediaType: "application/json"
        params: { asOf: 1795521600, work: [], actors: [], sessions: [] }
    }
])
operation ListWork {
    input := {
        /// 起きた時刻（`occurredAt`）の窓の始め（含む）。
        @required
        @httpQuery("from")
        from: DateTime

        /// 起きた時刻（`occurredAt`）の窓の終わり（含まない）。`from` から 31 日まで。
        @required
        @httpQuery("to")
        to: DateTime

        /// ラベル（`鍵:値`）。重ねれば、どれも持つセッションの行。
        @httpQuery("label")
        label: LabelFilters

        /// そのセッションの行。
        @httpQuery("actorId")
        @deprecated(message: "sessionId を使う。5.0.0 で消す", since: "4.1.0")
        actorId: ActorId

        /// その種類の行。
        @httpQuery("kind")
        kind: WorkKind

        /// 1 頁の数（既定 100）。
        @httpQuery("maxResults")
        maxResults: MaxResults

        /// 前の答えの `nextToken`。
        @httpQuery("nextToken")
        nextToken: NextToken

        /// そのセッションの行。actorId と両方あって値が違えば 400。
        @httpQuery("sessionId")
        sessionId: SessionId
    }

    output := {
        /// 読み始める前の castlist の時刻。
        @required
        asOf: DateTime

        /// 受けた順。
        @required
        work: WorkRows

        /// この頁の行に出てきたセッションを 1 度ずつ（行に初めて出た順）。
        @required
        @deprecated(message: "sessions を使う。5.0.0 で消す", since: "4.1.0")
        actors: WorkActors

        /// 次の頁の印。終わりなら無い。
        nextToken: NextToken

        /// この頁の行に出てきたセッションを 1 度ずつ（行に初めて出た順）。actors と同じ物
        @required
        @clientOptional
        sessions: WorkSessions
    }

    errors: [
        ValidationException
        Unavailable
        InternalError
    ]
}

/// 仕事の出来事の種類（4 種）: `review`（レビューを返した）・`done`（仕事を終えた）・`merged`（merge した）・`incident`（台帳の件を起こした）。
@pattern("^(review|done|merged|incident)$")
string WorkKind

/// レビューの答え（4 種）。
@pattern("^(approve|concerns|reject|not-assessed)$")
string WorkVerdict

/// 出来事の先の種類（`page`・`pr`）。
@pattern("^(page|pr)$")
string WorkTargetKind

/// 件の種類（3 種）。
@pattern("^(reliability|safety|efficiency)$")
string WorkIncidentType

/// 何回目のレビューか（1 以上）。
@range(min: 1)
integer WorkRound

/// 件の印の並び（1〜32 個）。
@length(min: 1, max: 32)
list WorkTags {
    member: Text
}

/// 仕事の出来事の 1 行（欄は WorkFields）。
structure Work with [WorkFields] {
    /// 行のセッションの id。actorId と同じ物
    @required
    @clientOptional
    sessionId: SessionId
}

/// 仕事の出来事の欄（PutWork の答えと、ListWork の行で同じ形）。付けなかった欄は無い。
@mixin
structure WorkFields {
    /// 送り手の id。
    @required
    id: SenderId

    @required
    @deprecated(message: "sessionId を使う。5.0.0 で消す", since: "4.1.0")
    actorId: ActorId

    /// 出し手。
    @required
    issuer: Name

    @required
    kind: WorkKind

    /// 出来事の起きた時刻（ミリ秒まで）。
    @required
    occurredAt: DateTime

    /// 課題の Key。
    @required
    key: Text

    /// レビューの答え（`review` の行だけ）。
    verdict: WorkVerdict

    /// 何回目のレビューか（`review` の行で、送られた時だけ）。
    round: WorkRound

    /// 軽いレビューか（`review` の行で、送られた時だけ）。
    light: Boolean

    /// 出来事の先の URL（`review`・`merged` の行で、送られた時だけ）。
    target: Text

    /// `target` の種類（送られた時だけ）。
    targetKind: WorkTargetKind

    /// 件の種類（`incident` の行だけ）。
    incidentType: WorkIncidentType

    /// 件の印（`incident` の行で、送られた時だけ。送られた並び）。
    tags: WorkTags

    @required
    sentAt: DateTime

    @required
    receivedAt: DateTime

    @required
    clockSkew: Boolean
}

list WorkRows {
    member: Work
}

/// 仕事の出来事の行に出てきたセッション（id・名・ラベル）。
structure WorkActor {
    @required
    id: ActorId

    /// `<接頭辞>.<番号>`。
    @required
    name: String

    /// ラベル（JSON の鍵の順は決まらない）。
    @required
    labels: Labels
}

list WorkActors {
    member: WorkActor
}

/// リクエストの間隔と cache の行を 1 行足す（3.2.0 から。4.0.0 で名を `PutCacheGap`・`/api/cache-gaps/{gapId}` から替えた）。
/// 同じ id で同じ本文なら 200（足さない）、同じ id で本文が違えば 409（前の行はそのまま）。同じ id かは、`by` を引くより先に見る。
/// - 1 行は、セッション 1 つの、API リクエスト 1 つ。前のリクエストからの間隔（`intervalMs`）と、prompt cache を読めたか（`result`）。
///   送り手は、前のリクエストから 1 分以上空いたリクエストと、外れたリクエストだけを送る。
/// - `agent` は subagent の種類の名。本会話のリクエストには付けない。
/// - `at` はリクエストの時刻（送り手の時計。ミリ秒まで残し、それより下は切る）。castlist の受けた時刻より 5 分を越えて後なら 400
///   （同じ id かを見た後に見る）。
/// - 本文の写し（同じ本文かを見る物）は、前の名の鍵（`gapMs`）で組む（3.3 までに受けた行の送り直しも、同じ写しになる）。
@idempotent
@http(method: "PUT", uri: "/api/request-intervals/{intervalId}")
@httpRequestTests([
    {
        id: "PutRequestIntervalRequest"
        documentation: "id は道に、本文は camelCase。by は鍵の付随する id"
        protocol: restJson1
        method: "PUT"
        uri: "/api/request-intervals/g-1"
        headers: { "Content-Type": "application/json" }
        body: """
            {"issuer":"tpm","by":"claude.session:s-1","at":"2026-11-24T10:05:00Z","model":"claude-opus-5-5","agent":"Explore","intervalMs":3900000,"contextTokens":150000,"cacheReadTokens":0,"cacheWrite5mTokens":0,"cacheWrite1hTokens":150000,"result":"miss","afterCompaction":false,"writeCostMicroUsd":1875000,"sentAt":"2026-11-24T10:05:01Z"}"""
        bodyMediaType: "application/json"
        params: {
            intervalId: "g-1"
            issuer: "tpm"
            by: "claude.session:s-1"
            at: 1795514700
            model: "claude-opus-5-5"
            agent: "Explore"
            intervalMs: 3900000
            contextTokens: 150000
            cacheReadTokens: 0
            cacheWrite5mTokens: 0
            cacheWrite1hTokens: 150000
            result: "miss"
            afterCompaction: false
            writeCostMicroUsd: 1875000
            sentAt: 1795514701
        }
    }
])
@httpResponseTests([
    {
        id: "PutRequestIntervalCreated"
        documentation: "新しく足せば 201 で、足した行を返す（本会話の行は agent が無い）"
        protocol: restJson1
        code: 201
        headers: { "Content-Type": "application/json" }
        body: """
            {"id":"g-1","actorId":"019abcde-0000-7000-8000-000000000001","sessionId":"019abcde-0000-7000-8000-000000000001","issuer":"tpm","at":"2026-11-24T10:05:00Z","model":"claude-opus-5-5","intervalMs":3900000,"contextTokens":150000,"cacheReadTokens":0,"cacheWrite5mTokens":0,"cacheWrite1hTokens":150000,"result":"miss","afterCompaction":true,"writeCostMicroUsd":1875000,"sentAt":"2026-11-24T10:05:01Z","receivedAt":"2026-11-24T10:05:02Z","clockSkew":false}"""
        bodyMediaType: "application/json"
        params: {
            id: "g-1"
            actorId: "019abcde-0000-7000-8000-000000000001"
            sessionId: "019abcde-0000-7000-8000-000000000001"
            issuer: "tpm"
            at: 1795514700
            model: "claude-opus-5-5"
            intervalMs: 3900000
            contextTokens: 150000
            cacheReadTokens: 0
            cacheWrite5mTokens: 0
            cacheWrite1hTokens: 150000
            result: "miss"
            afterCompaction: true
            writeCostMicroUsd: 1875000
            sentAt: 1795514701
            receivedAt: 1795514702
            clockSkew: false
            status: 201
        }
    }
])
operation PutRequestInterval {
    input := {
        /// 送り手の決める id。
        @required
        @httpLabel
        intervalId: SenderId

        /// 出し手。`by` は出し手の中で引く。
        @required
        issuer: Name

        /// リクエストを送ったセッション（鍵の付随する id）。
        @required
        by: ActorRef

        /// リクエストの時刻（送り手の時計）。castlist の受けた時刻より 5 分を越えて後にしない。
        @required
        at: DateTime

        /// リクエストの model の名（models の表は引かない）。
        @required
        model: Name

        /// subagent の種類の名（例 `Explore`）。本会話のリクエストには付けない。
        agent: Text

        /// 前のリクエストからの間隔（ミリ秒）。
        @required
        intervalMs: Amount

        /// 文脈の大きさ: 同じ model の 1 つ前のリクエストが cache から読んだ token と書いた token（5 分・1 時間）の和。
        @required
        contextTokens: Amount

        /// cache から読んだ token の数。
        @required
        cacheReadTokens: Amount

        /// 5 分の cache に書いた token の数。
        @required
        cacheWrite5mTokens: Amount

        /// 1 時間の cache に書いた token の数。
        @required
        cacheWrite1hTokens: Amount

        /// cache を読めた（`hit`）か、cache に書き直した（`miss`）か。
        @required
        result: RequestIntervalResult

        /// 圧縮（compaction）の直後のリクエストか。
        @required
        afterCompaction: Boolean

        /// cache に書いた額（100 万分の 1 USD）。
        @required
        writeCostMicroUsd: Amount

        /// 送り手の時刻。
        @required
        sentAt: DateTime
    }

    output := with [RequestIntervalFields] {
        /// 新しく足せば 201、同じ id で同じ本文なら 200。
        @required
        @httpResponseCode
        status: Integer

        /// 行のセッションの id。actorId と同じ物
        @required
        @clientOptional
        sessionId: SessionId
    }

    errors: [
        ValidationException
        Conflict
        Unavailable
        InternalError
    ]
}

/// リクエストの間隔と cache の結果（2 種）: `hit`（cache を読めた）・`miss`（cache に書き直した）。
@pattern("^(hit|miss)$")
string RequestIntervalResult

/// リクエストの間隔と cache の欄（PutRequestInterval の答え）。付けなかった欄は無い。
@mixin
structure RequestIntervalFields {
    /// 送り手の id。
    @required
    id: SenderId

    @required
    @deprecated(message: "sessionId を使う。5.0.0 で消す", since: "4.1.0")
    actorId: ActorId

    /// 出し手。
    @required
    issuer: Name

    /// リクエストの時刻（ミリ秒まで）。
    @required
    at: DateTime

    @required
    model: Name

    /// subagent の種類の名（送られた時だけ）。
    agent: Text

    @required
    intervalMs: Amount

    @required
    contextTokens: Amount

    @required
    cacheReadTokens: Amount

    @required
    cacheWrite5mTokens: Amount

    @required
    cacheWrite1hTokens: Amount

    @required
    result: RequestIntervalResult

    @required
    afterCompaction: Boolean

    @required
    writeCostMicroUsd: Amount

    @required
    sentAt: DateTime

    @required
    receivedAt: DateTime

    @required
    clockSkew: Boolean
}

/// リクエストの間隔と cache を、hexascope の受け渡しの形（`hexascope/1` の frame）で読む（3.2.0 から。4.0.0 で名を `GetCacheGapFrame`・
/// `/api/frames/cache-gaps`・データソースの名 `castlist-cache` から替えた）。hexascope が外のデータソースとして読む。
/// - `from`・`to` は、リクエストの時刻（`at`）の窓（`from <= at < to`）。どちらも要る。`to - from` は 31 日まで（越えれば 400）。
/// - 1 行はリクエスト 1 つで、リクエストの時刻の順。列は、時刻・セッションの名・窓に出たセッションのラベルの鍵ごとの列（鍵の順）・model・agent
///   （本会話は `main`）・結果（`hit`・`miss`・圧縮の直後の `after-compaction`）・間隔（分）・文脈の token・書いた token・外れの額（USD）・
///   リクエストの数・外れの数・外れの割合（`agg` の比。値は null）。
/// - 頁に分けない。答えが 3.5 MiB を越える所で古い方の行を切り、`truncated` を立てる（`truncatedBy` は `size`）。
@readonly
@http(method: "GET", uri: "/api/frames/request-intervals")
@httpRequestTests([
    {
        id: "GetRequestIntervalFrameRequest"
        documentation: "窓は from と to"
        protocol: restJson1
        method: "GET"
        uri: "/api/frames/request-intervals"
        queryParams: [
            "from=2026-11-24T00%3A00%3A00Z"
            "to=2026-11-25T00%3A00%3A00Z"
        ]
        params: {
            from: 1795478400
            to: 1795564800
        }
    }
])
@httpResponseTests([
    {
        id: "GetRequestIntervalFrameResponse"
        documentation: "values は列ごとの並び。切っていなければ truncatedBy は無い"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"protocol":"hexascope/1","source":{"name":"request-intervals","title":{"ja":"リクエストの間隔と cache","en":"Cache gaps"}},"from":"2026-11-24T00:00:00Z","to":"2026-11-25T00:00:00Z","asOf":"2026-11-24T12:00:00Z","fields":[{"name":"requests","type":"integer","role":"measure","label":{"ja":"リクエスト","en":"Requests"},"unit":"{request}","agg":"sum"}],"values":[[1]],"truncated":false,"hints":{"defaults":{"scatter":{"x":"intervalMinutes"}}}}"""
        bodyMediaType: "application/json"
        params: {
            protocol: "hexascope/1"
            source: {
                name: "request-intervals"
                title: { ja: "リクエストの間隔と cache", en: "Cache gaps" }
            }
            from: 1795478400
            to: 1795564800
            asOf: 1795521600
            fields: [
                {
                    name: "requests"
                    type: "integer"
                    role: "measure"
                    label: { ja: "リクエスト", en: "Requests" }
                    unit: "{request}"
                    agg: "sum"
                }
            ]
            values: [[1]]
            truncated: false
            hints: { defaults: { scatter: { x: "intervalMinutes" } } }
        }
    }
])
operation GetRequestIntervalFrame {
    input := {
        /// リクエストの時刻（`at`）の窓の始め（含む）。
        @required
        @httpQuery("from")
        from: DateTime

        /// リクエストの時刻（`at`）の窓の終わり（含まない）。`from` から 31 日まで。
        @required
        @httpQuery("to")
        to: DateTime
    }

    output := {
        /// 受け渡しの版（`hexascope/1`）。
        @required
        protocol: String

        @required
        source: FrameSource

        /// 問いの窓の始め。
        @required
        from: DateTime

        /// 問いの窓の終わり。
        @required
        to: DateTime

        /// 読み始める前の castlist の時刻。
        @required
        asOf: DateTime

        /// 列の記述（`values` と同じ並び）。
        @required
        fields: FrameFields

        /// 列ごとの値の並び（どの列も同じ長さ。無い値は null）。
        @required
        values: FrameColumns

        /// 答えの大きさの上限で行を切ったか。
        @required
        truncated: Boolean

        /// 切った訳（`size`）。切っていなければ無い。
        truncatedBy: String

        /// 画面の手がかり（既定の散布図の軸）。
        @required
        hints: Document
    }

    errors: [
        ValidationException
        Unavailable
        InternalError
    ]
}

/// 道具の呼びを、セッションと 1 時間ごとに束ねて、hexascope の受け渡しの形（`hexascope/1` の frame）で読む（3.2.0 から）。
/// hexascope が外のデータソース（`tool-use`）として読む。行の元は、Claude Code が OTLP で送った出来事（`POST /v1/logs`）。
/// - `from`・`to` は、出来事の時刻（`at`）の窓（`from <= at < to`）。どちらも要る。`to - from` は 31 日まで（越えれば 400）。
/// - 1 行は「セッション × 1 時間」で、時刻の順。会話の id（`claude.session` の結び付き）を、その値を初めに持ったセッションに当てる。
///   当たるセッションの無い出来事は捨て、数を `notes.unboundRows` に出す。
/// - 列は、時刻（1 時間の始め）・セッションの id（隠した列）・セッションの名・窓に出たセッションのラベルの鍵ごとの列（鍵の順）・
///   本会話と subagent のリクエスト・ほかのリクエスト・道具の呼び・JavaScript の中の呼び・model がじかに出した呼び・REPL の
///   回・出来なかった呼び・結果の大きさ（byte）・リクエストごとの呼び（`agg` の比。値は null）・JavaScript の中の呼びの割合（同じ）。
/// - 頁に分けない。答えが 3.5 MiB を越える所で古い方の行を切り、`truncated` を立てる（`truncatedBy` は `size`）。
@readonly
@http(method: "GET", uri: "/api/frames/tool-use")
@httpRequestTests([
    {
        id: "GetToolUseFrameRequest"
        documentation: "窓は from と to"
        protocol: restJson1
        method: "GET"
        uri: "/api/frames/tool-use"
        queryParams: [
            "from=2026-11-24T00%3A00%3A00Z"
            "to=2026-11-25T00%3A00%3A00Z"
        ]
        params: {
            from: 1795478400
            to: 1795564800
        }
    }
])
@httpResponseTests([
    {
        id: "GetToolUseFrameResponse"
        documentation: "values は列ごとの並び。名乗っていない会話の行の数は notes に出す"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"protocol":"hexascope/1","source":{"name":"tool-use","title":{"ja":"道具の呼び","en":"Tool use"}},"from":"2026-11-24T00:00:00Z","to":"2026-11-25T00:00:00Z","asOf":"2026-11-24T12:00:00Z","fields":[{"name":"session","type":"string","role":"dimension","label":{"ja":"セッション","en":"Session"},"agg":"latest"}],"values":[["t-x7k2-swe.1"]],"truncated":false,"hints":{"primary":"callsPerRequest"},"notes":{"unboundRows":0}}"""
        bodyMediaType: "application/json"
        params: {
            protocol: "hexascope/1"
            source: {
                name: "tool-use"
                title: { ja: "道具の呼び", en: "Tool use" }
            }
            from: 1795478400
            to: 1795564800
            asOf: 1795521600
            fields: [
                {
                    name: "session"
                    type: "string"
                    role: "dimension"
                    label: { ja: "セッション", en: "Session" }
                    agg: "latest"
                }
            ]
            values: [["t-x7k2-swe.1"]]
            truncated: false
            hints: { primary: "callsPerRequest" }
            notes: { unboundRows: 0 }
        }
    }
])
operation GetToolUseFrame {
    input := {
        /// 出来事の時刻（`at`）の窓の始め（含む）。
        @required
        @httpQuery("from")
        from: DateTime

        /// 出来事の時刻（`at`）の窓の終わり（含まない）。`from` から 31 日まで。
        @required
        @httpQuery("to")
        to: DateTime
    }

    output := {
        /// 受け渡しの版（`hexascope/1`）。
        @required
        protocol: String

        @required
        source: FrameSource

        /// 問いの窓の始め。
        @required
        from: DateTime

        /// 問いの窓の終わり。
        @required
        to: DateTime

        /// 読み始める前の castlist の時刻。
        @required
        asOf: DateTime

        /// 列の記述（`values` と同じ並び）。
        @required
        fields: FrameFields

        /// 列ごとの値の並び（どの列も同じ長さ。無い値は null）。
        @required
        values: FrameColumns

        /// 答えの大きさの上限で行を切ったか。
        @required
        truncated: Boolean

        /// 切った訳（`size`）。切っていなければ無い。
        truncatedBy: String

        /// 画面の手がかり（主の量・既定の散布図の軸・使用量と仕事の表との結び）。
        @required
        hints: Document

        /// 行にしなかった物の数。
        @required
        notes: ToolUseNotes
    }

    errors: [
        ValidationException
        Unavailable
        InternalError
    ]
}

/// 道具の呼びの frame の、行にしなかった物の数。
structure ToolUseNotes {
    /// 窓の出来事のうち、当たるセッションの無い（名乗っていない会話の）出来事の数。
    @required
    unboundRows: Long
}

/// frame の出どころ。
structure FrameSource {
    @required
    name: String

    title: FrameText
}

/// 言語ごとの字。
structure FrameText {
    @required
    ja: String

    @required
    en: String
}

/// frame の列の記述（hexascope の受け渡しの `fields` の 1 つ）。
structure FrameField {
    @required
    name: String

    /// `datetime`・`string`・`integer`・`number`。
    @required
    type: String

    /// `time`・`dimension`・`measure`。
    @required
    role: String

    label: FrameText

    description: FrameText

    /// UCUM の単位。
    unit: String

    /// ISO 4217 の通貨。
    currency: String

    /// 既定で log の軸にするか。
    log: Boolean

    /// log の軸の下の端（正の数）。無ければ 1。
    floor: Double

    /// `time` の列だけ。点に束ねる時の枠（ISO 8601 の長さ。例 `PT1H`）。
    bucket: String

    /// `dimension` の列だけ。真なら、束ねる時の鍵。
    key: Boolean

    /// `dimension` の列の値が何の鍵か（例 `actor`）。hexascope が同じ印の列どうしで表を結ぶ。
    entity: String

    /// 真なら、束ねと結びの鍵には使うが、画面の欄の選び・絞り・表には出さない。
    hidden: Boolean

    /// 束ねる時のまとめ方（`sum` などの字か、`{"ratio": [分子, 分母]}`）。
    agg: Document
}

list FrameFields {
    member: FrameField
}

/// 列 1 つの値（字・数・null）。
@sparse
list FrameColumn {
    member: Document
}

list FrameColumns {
    member: FrameColumn
}

/// 送り手が付ける id（出来事・線・model と effort・トークンの使用量・仕事の出来事・リクエストの間隔と cache）: 空白の無い ASCII の印字できる字で 128 字まで。
@pattern("^[\\x21-\\x7E]{1,128}$")
string SenderId

/// 出来事の種類（10 種）。
/// 居る・居ないを替えるのは entered・reentered・forked（居る）と cleared・exited・closed（居ない）。
@pattern("^(entered|reentered|forked|compacted|cleared|exited|closed|reported_in|model_unreadable|retracted)$")
string EventType

/// 線の種類: 起こした（`launched`）・後を継いだ（`continued`）。
@pattern("^(launched|continued)$")
string LinkType

/// model と effort の出: 頼んだ（`requested`）・見た（`observed`）。
@pattern("^(requested|observed)$")
string SettingSource

/// 付随する id 1 つ（行のまま）。
structure ActorBinding {
    @required
    issuer: Name

    @required
    type: Name

    @required
    value: Text

    /// 鍵か（登録の初めの物）。
    @required
    isKey: Boolean

    @required
    sentAt: DateTime

    @required
    receivedAt: DateTime
}

list ActorBindings {
    member: ActorBinding
}

/// 出来事 1 つ（欄は EventFields）。
structure Event with [EventFields] {
    /// 行のセッションの id。actorId と同じ物
    @required
    @clientOptional
    sessionId: SessionId
}

/// 出来事の欄（GetActor の出来事と、PutEvent の答えで同じ形）。
@mixin
structure EventFields {
    @required
    id: SenderId

    @required
    @deprecated(message: "sessionId を使う。5.0.0 で消す", since: "4.1.0")
    actorId: ActorId

    @required
    type: EventType

    /// 送られた JSON の物と同じ中身（無ければ空の物）。鍵の順と字の並びは、送られた物と同じとは限らない。
    @required
    detail: Document

    @required
    sentAt: DateTime

    @required
    receivedAt: DateTime

    @required
    clockSkew: Boolean
}

list Events {
    member: Event
}

/// 探した出来事の 1 行（出来事の欄に、セッションの名を足した物）。
structure EventRow with [EventFields] {
    /// セッションの名（`<接頭辞>.<番号>`）。
    @required
    @deprecated(message: "sessionName を使う。5.0.0 で消す", since: "4.1.0")
    actorName: String

    /// 行のセッションの id。actorId と同じ物
    @required
    @clientOptional
    sessionId: SessionId

    /// セッションの名（`<接頭辞>.<番号>`）。actorName と同じ物
    @required
    @clientOptional
    sessionName: String
}

list EventRows {
    member: EventRow
}

/// model と effort 1 つ（欄は SettingFields）。
structure Setting with [SettingFields] {
    /// 行のセッションの id。actorId と同じ物
    @required
    @clientOptional
    sessionId: SessionId
}

/// model と effort の欄（GetActor の model と effort と、PutSetting の答えで同じ形）。
@mixin
structure SettingFields {
    /// 送り手の id。登録の時に頼んだ物には無い。
    id: SenderId

    @required
    @deprecated(message: "sessionId を使う。5.0.0 で消す", since: "4.1.0")
    actorId: ActorId

    @required
    model: Name

    @required
    effort: Name

    @required
    source: SettingSource

    @required
    sentAt: DateTime

    @required
    receivedAt: DateTime

    @required
    clockSkew: Boolean
}

list Settings {
    member: Setting
}

/// 探した model と effort の 1 行（model と effort の欄に、セッションの名を足した物）。
structure SettingRow with [SettingFields] {
    /// セッションの名（`<接頭辞>.<番号>`）。
    @required
    @deprecated(message: "sessionName を使う。5.0.0 で消す", since: "4.1.0")
    actorName: String

    /// 行のセッションの id。actorId と同じ物
    @required
    @clientOptional
    sessionId: SessionId

    /// セッションの名（`<接頭辞>.<番号>`）。actorName と同じ物
    @required
    @clientOptional
    sessionName: String
}

list SettingRows {
    member: SettingRow
}

/// 線 1 つ（欄は LinkFields）。
structure Link with [LinkFields] {}

/// 線の欄（`from` が `to` を起こした・`to` が `from` の後を継いだ）。GetActor の線と、PutLink の答えで同じ形。
/// 答えの `from`・`to` はセッションの id（PutLink の要求の `from`・`to` は付随する id の参照 `種類:値` で、castlist が引き当てた物）。
@mixin
structure LinkFields {
    @required
    id: SenderId

    @required
    type: LinkType

    @required
    from: ActorId

    @required
    to: ActorId

    @required
    sentAt: DateTime

    @required
    receivedAt: DateTime

    @required
    clockSkew: Boolean
}

list Links {
    member: Link
}

/// 今の状態。
structure ActorState {
    /// 居る・居ないを替える出来事（6 種）の最新の種類（受けた順で）。1 つも無ければ無い。
    presence: EventType

    /// 居るか（`presence` が entered・reentered・forked）。
    @required
    present: Boolean

    /// 今の停止が推し（最後の居る出来事より後の初めの退場が、`detail.inferred` が JSON の true の `closed`）か。居る間は false。
    @required
    inferred: Boolean

    /// 初めの `entered` を受けた時刻。
    enteredAt: DateTime

    /// 最後の退場（cleared・exited・closed）を受けた時刻。
    exitedAt: DateTime
}

/// 引く参照の並び（1 から 100 個）。
@length(min: 1, max: 100)
list ActorRefs {
    member: ActorRef
}

/// 参照 1 つの答え。
structure Resolution {
    /// 問いの参照のまま。
    @required
    ref: ActorRef

    /// 引けたセッション。引けなければ無い。
    actor: ActorSummary
}

list Resolutions {
    member: Resolution
}
