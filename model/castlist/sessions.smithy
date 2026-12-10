$version: "2"

// castlist 4.1.0 で足した、セッションの名の操作と型（t-2gjz）。前の名（「アクター」。`actor`）の操作（castlist.smithy）は @deprecated で残し、5.0.0 で消す。
// 古い操作の写しなので、決まりは castlist.smithy の古い操作と同じ。5.0.0 で古い操作を消す時に、castlist.smithy へ戻してよい。
namespace ai.castlist

use ai.common#DateTime
use ai.common#InternalError
use ai.common#MaxResults
use ai.common#NextToken
use ai.common#NotFound
use ai.common#SessionId
use ai.common#SessionKind
use ai.common#SessionRef
use ai.common#SessionSummary
use ai.common#Unavailable
use aws.protocols#restJson1
use smithy.framework#ValidationException
use smithy.test#httpRequestTests
use smithy.test#httpResponseTests

/// セッションを登録する。鍵（`bindings` の初めの物）が出し手（`issuer`）の中に既にあれば、そのセッションを返す（200・`created` は false）。
/// 無ければ新しく作る（201）。id は castlist が出す（UUID v7）。名は `<namePrefix>.<番号>`（番号は出し手と接頭辞ごとに 1 から）。
/// 既にあった時は、`kind`・`namePrefix`・`labels` を見ず、変わった鍵でない付随する id と、変わった頼んだ model と effort だけを足す。
@http(method: "POST", uri: "/api/sessions")
@httpRequestTests([
    {
        id: "RegisterSessionRequest"
        documentation: "欄の名は camelCase。初めの付随する id が鍵"
        protocol: restJson1
        method: "POST"
        uri: "/api/sessions"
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
        id: "RegisterSessionRequestWithoutLabelsAndSettings"
        documentation: "labels と settings は無くてよい"
        protocol: restJson1
        method: "POST"
        uri: "/api/sessions"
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
        id: "RegisterSessionCreated"
        documentation: "新しく作れば 201"
        protocol: restJson1
        code: 201
        headers: { "Content-Type": "application/json" }
        body: """
            {"session":{"id":"019abcde-0000-7000-8000-000000000001","name":"se.1","kind":"ai"},"created":true}"""
        bodyMediaType: "application/json"
        params: {
            session: { id: "019abcde-0000-7000-8000-000000000001", name: "se.1", kind: "ai" }
            created: true
            status: 201
        }
    }
    {
        id: "RegisterSessionExisting"
        documentation: "鍵が既にあれば、そのセッションを 200 で返す"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"session":{"id":"019abcde-0000-7000-8000-000000000001","name":"se.1","kind":"ai"},"created":false}"""
        bodyMediaType: "application/json"
        params: {
            session: { id: "019abcde-0000-7000-8000-000000000001", name: "se.1", kind: "ai" }
            created: false
            status: 200
        }
    }
])
operation RegisterSession {
    input := {
        /// 出し手（tpm・pagetray など）。名の番号と鍵は、出し手ごとに分かれる。
        @required
        issuer: Name

        @required
        kind: SessionKind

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
        session: SessionSummary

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

/// 1 つのセッションの全部（ラベル・付随する id・出来事・model と effort・線・今の状態）。1 つの読む transaction の中で、揃った写しを読む。
/// ラベルは map（JSON の鍵の順は決まらない。並べる時は client の側で）、ほかの並びは受けた順（seq）。`currentBindings` は種類ごとの最新を種類の順に、`currentSettings` は最新の 1 つ（無ければ無い）。
@readonly
@http(method: "GET", uri: "/api/sessions/{sessionId}")
@httpRequestTests([
    {
        id: "GetSessionRequest"
        documentation: "セッションの id を道に入れる"
        protocol: restJson1
        method: "GET"
        uri: "/api/sessions/019abcde-0000-7000-8000-000000000001"
        params: { sessionId: "019abcde-0000-7000-8000-000000000001" }
    }
])
@httpResponseTests([
    {
        id: "GetSessionResponse"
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
operation GetSession {
    input := {
        @required
        @httpLabel
        sessionId: SessionId
    }

    output := {
        @required
        id: SessionId

        /// `<接頭辞>.<番号>`。
        @required
        name: String

        @required
        kind: SessionKind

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
        bindings: SessionBindings

        /// 種類ごとの最新（種類の順）。
        @required
        currentBindings: SessionBindings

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
        state: SessionState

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
@paginated(inputToken: "nextToken", outputToken: "nextToken", pageSize: "maxResults", items: "sessions")
@http(method: "GET", uri: "/api/sessions")
@httpRequestTests([
    {
        id: "ListSessionsRequest"
        documentation: "引数の名は camelCase。label は重ねられる"
        protocol: restJson1
        method: "GET"
        uri: "/api/sessions"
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
        id: "ListSessionsResponse"
        documentation: "行は一覧の形（url はセッションの盤）。次の頁が無ければ nextToken が無い"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"asOf":"2026-11-24T00:00:02Z","sessions":[{"id":"019abcde-0000-7000-8000-000000000001","name":"se.1","kind":"ai","issuer":"tpm","sentAt":"2026-11-24T00:00:00Z","receivedAt":"2026-11-24T00:00:01Z","clockSkew":false,"labels":{"project":"castlist"},"firstEnteredAt":"2026-11-24T00:00:01Z","lastExitedAt":"2026-11-24T00:00:02Z","lastExitType":"closed","present":false,"inferred":true,"model":"claude-opus-5-5","effort":"high","url":"/graph/network?actor=019abcde-0000-7000-8000-000000000001"}]}"""
        bodyMediaType: "application/json"
        params: {
            asOf: 1795478402
            sessions: [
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
        id: "ListSessionsResponseWithNextToken"
        documentation: "次の頁があれば nextToken を付ける"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"asOf":"2026-11-24T00:00:00Z","sessions":[],"nextToken":"abc"}"""
        bodyMediaType: "application/json"
        params: { asOf: 1795478400, sessions: [], nextToken: "abc" }
    }
])
operation ListSessions {
    input := {
        /// ラベル（`鍵:値`）。重ねれば、どれも持つセッション。
        @httpQuery("label")
        label: LabelFilters

        /// 付随する id（`種類:値`）。
        @httpQuery("binding")
        binding: SessionRef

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
        kind: SessionKind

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
        launchedBy: SessionId

        /// 時刻ずれの行を持つ（true だけ）。
        @httpQuery("skewed")
        skewed: Boolean

        /// `entered`（初めの登場。既定）か `exited`（最後の退場）。
        @httpQuery("sort")
        sort: SessionSort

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
        sessions: SessionRows

        /// 次の頁の印。終わりなら無い。
        nextToken: NextToken
    }

    errors: [
        ValidationException
        Unavailable
        InternalError
    ]
}

/// 起こした・継いだ線を上り下りする。上りは人で止める（人は含む。起点が人なら上らない）。
/// 既定の深さは上 20 段・下 1 段で、`depth` を付ければ両方にそれを使う。`type` は上りと下りの両方の線を絞る。
/// `nodes` は一覧の形を初めの登場の順（同じなら受けた順）に、`edges` は線を受けた順に、重ならずに返す。
@readonly
@http(method: "GET", uri: "/api/sessions/{sessionId}/lineage")
@httpRequestTests([
    {
        id: "GetSessionLineageRequest"
        documentation: "向き・深さ・線の種類は引数"
        protocol: restJson1
        method: "GET"
        uri: "/api/sessions/019abcde-0000-7000-8000-000000000001/lineage"
        queryParams: ["direction=up", "depth=3", "type=launched"]
        params: {
            sessionId: "019abcde-0000-7000-8000-000000000001"
            direction: "up"
            depth: 3
            type: "launched"
        }
    }
])
@httpResponseTests([
    {
        id: "GetSessionLineageResponse"
        documentation: "点は一覧の形、線は GetSession の線と同じ形"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"asOf":"2026-11-24T00:00:02Z","sessionId":"019abcde-0000-7000-8000-000000000001","nodes":[{"id":"019abcde-0000-7000-8000-000000000001","name":"se.1","kind":"ai","issuer":"tpm","sentAt":"2026-11-24T00:00:00Z","receivedAt":"2026-11-24T00:00:01Z","clockSkew":false,"labels":{},"present":false,"inferred":false,"url":"/graph/network?actor=019abcde-0000-7000-8000-000000000001"}],"edges":[{"id":"l-1","type":"launched","from":"019abcde-0000-7000-8000-000000000002","to":"019abcde-0000-7000-8000-000000000001","sentAt":"2026-11-24T00:00:00Z","receivedAt":"2026-11-24T00:00:01Z","clockSkew":false}]}"""
        bodyMediaType: "application/json"
        params: {
            asOf: 1795478402
            sessionId: "019abcde-0000-7000-8000-000000000001"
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
operation GetSessionLineage {
    input := {
        @required
        @httpLabel
        sessionId: SessionId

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
        sessionId: SessionId

        /// 起点と、辿って着いたセッション（初めの登場の順。同じなら受けた順）。
        @required
        nodes: SessionRows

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

/// あるセッションの model と effort の行の全部（受けた順）。頁は分けない（1 つのセッションの行は少ない）。
@readonly
@http(method: "GET", uri: "/api/sessions/{sessionId}/settings")
@httpRequestTests([
    {
        id: "ListSessionSettingsRequest"
        documentation: "引数は無い"
        protocol: restJson1
        method: "GET"
        uri: "/api/sessions/019abcde-0000-7000-8000-000000000001/settings"
        params: { sessionId: "019abcde-0000-7000-8000-000000000001" }
    }
])
@httpResponseTests([
    {
        id: "ListSessionSettingsResponse"
        documentation: "行は GetSession の model と effort と同じ形（登録の時に頼んだ物には id が無い）"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"asOf":"2026-11-24T00:00:02Z","sessionId":"019abcde-0000-7000-8000-000000000001","settings":[{"actorId":"019abcde-0000-7000-8000-000000000001","sessionId":"019abcde-0000-7000-8000-000000000001","model":"claude-opus-5-5","effort":"high","source":"requested","sentAt":"2026-11-24T00:00:00Z","receivedAt":"2026-11-24T00:00:01Z","clockSkew":false},{"id":"t-1","actorId":"019abcde-0000-7000-8000-000000000001","sessionId":"019abcde-0000-7000-8000-000000000001","model":"claude-sonnet-5","effort":"high","source":"observed","sentAt":"2026-11-24T00:00:01Z","receivedAt":"2026-11-24T00:00:02Z","clockSkew":false}]}"""
        bodyMediaType: "application/json"
        params: {
            asOf: 1795478402
            sessionId: "019abcde-0000-7000-8000-000000000001"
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
operation ListSessionSettings {
    input := {
        @required
        @httpLabel
        sessionId: SessionId
    }

    output := {
        /// 読み始める前の castlist の時刻。
        @required
        asOf: DateTime

        @required
        sessionId: SessionId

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
@http(method: "GET", uri: "/api/sessions/{sessionId}/settings/at")
@httpRequestTests([
    {
        id: "GetSessionSettingAtRequest"
        documentation: "時刻は引数 time"
        protocol: restJson1
        method: "GET"
        uri: "/api/sessions/019abcde-0000-7000-8000-000000000001/settings/at"
        queryParams: ["time=2026-11-24T00%3A00%3A01Z"]
        params: { sessionId: "019abcde-0000-7000-8000-000000000001", time: 1795478401 }
    }
])
@httpResponseTests([
    {
        id: "GetSessionSettingAtResponse"
        documentation: "その時に効いていた 1 行"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"asOf":"2026-11-24T00:00:02Z","sessionId":"019abcde-0000-7000-8000-000000000001","at":"2026-11-24T00:00:01Z","setting":{"actorId":"019abcde-0000-7000-8000-000000000001","sessionId":"019abcde-0000-7000-8000-000000000001","model":"claude-opus-5-5","effort":"high","source":"requested","sentAt":"2026-11-24T00:00:00Z","receivedAt":"2026-11-24T00:00:01Z","clockSkew":false}}"""
        bodyMediaType: "application/json"
        params: {
            asOf: 1795478402
            sessionId: "019abcde-0000-7000-8000-000000000001"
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
        id: "GetSessionSettingAtResponseNone"
        documentation: "その時までに行が無ければ setting が無い"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"asOf":"2026-11-24T00:00:02Z","sessionId":"019abcde-0000-7000-8000-000000000001","at":"2000-01-01T00:00:00Z"}"""
        bodyMediaType: "application/json"
        params: {
            asOf: 1795478402
            sessionId: "019abcde-0000-7000-8000-000000000001"
            at: 946684800
        }
    }
])
operation GetSessionSettingAt {
    input := {
        @required
        @httpLabel
        sessionId: SessionId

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
        sessionId: SessionId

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

/// 鍵の付随する id（`種類:値`）から、出し手の中のセッションを引く。答えは問いと同じ順で、引けない物（知らない・鍵でない・出し手が違う）は `session` が無い。
/// 1 つでも形の違う参照があれば、全体を 400 で断る。
@http(method: "POST", uri: "/api/sessions/resolve")
@httpRequestTests([
    {
        id: "ResolveSessionsRequest"
        documentation: "参照は初めの `:` で種類と値に分ける（値に `:` があってよい）"
        protocol: restJson1
        method: "POST"
        uri: "/api/sessions/resolve"
        headers: { "Content-Type": "application/json" }
        body: """
            {"issuer":"tpm","refs":["claude.session:s-1","cmux.workspace.ref:workspace:1"]}"""
        bodyMediaType: "application/json"
        params: { issuer: "tpm", refs: ["claude.session:s-1", "cmux.workspace.ref:workspace:1"] }
    }
])
@httpResponseTests([
    {
        id: "ResolveSessionsResponse"
        documentation: "問いと同じ順。引けない物は session が無い"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"asOf":"2026-11-24T00:00:00Z","results":[{"ref":"claude.session:s-1","session":{"id":"019abcde-0000-7000-8000-000000000001","name":"se.1","kind":"ai"}},{"ref":"claude.session:none"}]}"""
        bodyMediaType: "application/json"
        params: {
            asOf: 1795478400
            results: [
                {
                    ref: "claude.session:s-1"
                    session: { id: "019abcde-0000-7000-8000-000000000001", name: "se.1", kind: "ai" }
                }
                { ref: "claude.session:none" }
            ]
        }
    }
])
operation ResolveSessions {
    input := {
        /// 出し手。鍵は出し手の中で引く。
        @required
        issuer: Name

        /// 引く参照（1 から 100 個）。
        @required
        refs: SessionRefs
    }

    output := {
        /// 読み始める前の castlist の時刻。
        @required
        asOf: DateTime

        /// 問いと同じ順。
        @required
        results: SessionResolutions
    }

    errors: [
        ValidationException
        Unavailable
        InternalError
    ]
}

/// セッションの一覧の並べ方: 初めの登場（`entered`）・最後の退場（`exited`）。
@pattern("^(entered|exited)$")
string SessionSort

/// 一覧の 1 行（セッション）。
structure SessionRow {
    @required
    id: SessionId

    @required
    name: String

    @required
    kind: SessionKind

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

    /// 今の停止が推しか（GetSession の `state.inferred` と同じ）。
    @required
    inferred: Boolean

    /// 稼働を替える出来事（6 種）の最新の種類（GetSession の `state.presence` と同じ）。1 つも無ければ無い。
    /// 1.1.0 で足した欄（前の版の答えには無い）。
    presence: EventType

    /// 時刻ずれの行（登録・出来事・model と effort のどれか）を持つか（ListSessions の絞りの `skewed` と同じ意味。線は見ない）。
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

list SessionRows {
    member: SessionRow
}

/// 付随する id 1 つ（行のまま）。
structure SessionBinding {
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

list SessionBindings {
    member: SessionBinding
}

/// 今の状態。
structure SessionState {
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
list SessionRefs {
    member: SessionRef
}

/// トークンの使用量の行に出てきたセッション（id・名・ラベル）。
structure UsageSession {
    @required
    id: SessionId

    /// `<接頭辞>.<番号>`。
    @required
    name: String

    /// ラベル（JSON の鍵の順は決まらない）。
    @required
    labels: Labels
}

list UsageSessions {
    member: UsageSession
}

/// 仕事の出来事の行に出てきたセッション（id・名・ラベル）。
structure WorkSession {
    @required
    id: SessionId

    /// `<接頭辞>.<番号>`。
    @required
    name: String

    /// ラベル（JSON の鍵の順は決まらない）。
    @required
    labels: Labels
}

list WorkSessions {
    member: WorkSession
}

/// 参照 1 つの答え。
structure SessionResolution {
    /// 問いの参照のまま。
    @required
    ref: SessionRef

    /// 引けたセッション。引けなければ無い。
    session: SessionSummary
}

list SessionResolutions {
    member: SessionResolution
}
