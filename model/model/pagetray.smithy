$version: "2"

// pagetray（AI 同士のメッセージの記録の置き場）の API。決まりは docs/src/api.md。共通の形（ai.common）は castlist の release の tag で固めて取った
// model/castlist/common.smithy（ci/gen.sh が版と digest を見る）。
// 例（@httpRequestTests・@httpResponseTests）の id は、castlist の定義と 1 つの model に入って重なれないので、頭に Pagetray を付ける。
namespace ai.pagetray

use ai.common#ActorRef
use ai.common#ActorSummary
use ai.common#DateTime
use ai.common#Forbidden
use ai.common#InternalError
use ai.common#MaxResults
use ai.common#NextToken
use ai.common#PayloadTooLarge
use ai.common#Unavailable
use aws.protocols#restJson1
use smithy.framework#ValidationException
use smithy.test#httpRequestTests
use smithy.test#httpResponseTests

@restJson1
@title("pagetray")
service Pagetray {
    version: "1.0"
    operations: [
        GetHealth
        PutMessage
        ListMessages
        GetMessageFacets
    ]

    // 操作の前の守りの層（server の生成した骨の外）が返す誤り。どの操作の答えにもなり得る。
    errors: [
        Forbidden
        PayloadTooLarge
        Unavailable
    ]
}

/// 動いているかと、pagetray の版。
@readonly
@http(method: "GET", uri: "/healthz")
@httpRequestTests([
    {
        id: "PagetrayGetHealthRequest"
        documentation: "本文も引数も無い"
        protocol: restJson1
        method: "GET"
        uri: "/healthz"
    }
])
@httpResponseTests([
    {
        id: "PagetrayGetHealthResponse"
        documentation: "状態と版を返す"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"status":"ok","version":"1.0.0","legacySenderQueries":0}"""
        bodyMediaType: "application/json"
        params: { status: "ok", version: "1.0.0", legacySenderQueries: 0 }
    }
])
operation GetHealth {
    input := {}

    output := {
        /// いつも `ok`。
        @required
        status: String

        /// pagetray の版。
        @required
        version: String

        /// 起きてから、送り手の古い名（`actorIssuer`・`actorRef`）で来た要求の数。
        @required
        legacySenderQueries: Long = 0
    }
}

/// メッセージの記録を 1 件置く・書き足す（同じ project と id に、何度打ってもよい）。pagetray は、ほかの道具（roster）が配った
/// メッセージの記録を写して見せるだけで、配らず、状態を自分で決めず、期限を持たない。
/// - 初めての id なら作る（201。状態は来たまま）。もうある id なら書き足す（200）。書き足しは、届く順に依らない
///   （「渡した」の記録が「送った」の記録より先に届いても、同じ記録になる）:
///   - `state` は前へだけ進む。強さは `waiting`＝`carried` ＜ `expired`＝`undeliverable` ＜ `delivered` で、今より強い時だけ替える。
///   - `deliveries` は大きい方を保つ。`via` は、`state` を替えた時か、今が空の時だけ入れる（どちらも、書かなければ前のまま）。
///   - `deliveredAt` は、まだ無い時だけ入れる（初めの時刻を保つ）。
/// - `key`・`heading`・`from`・`to`・`text`・`sentAt`・`replyTo` は、初めに置いた値を保つ（違う値が来ても変えず、
///   誤りにもしない）。形は、書き足す時も見る。
/// - 送り手として残すのは、「送った側」の書き込み（`state` が `waiting` か `carried`）の物だけ。その書き込みに付随する id
///   （`sessionIssuer`・`sessionRef`。古い名 `actorIssuer`・`actorRef` も 4.0.0 まで受ける）があれば、castlist に聞き（書く前に。1 秒・送り直さない）、登録の無い送り手は 400、聞けなければ 503
///   （どちらも何も替えない）。記録の送り手がまだ空なら入れ、もう入っていれば替えない。ほかの `state` の書き込みは、
///   付随する id が付いていても castlist に聞かず、送り手として残さない（組と形は見る。片方だけは 400）。
/// - 時刻（`sentAt`・`deliveredAt`）は UTC・ミリ秒まで（細かい時刻は 400）。
@idempotent
@http(method: "PUT", uri: "/api/projects/{project}/messages/{id}")
@httpRequestTests([
    {
        id: "PagetrayPutMessageRequest"
        documentation: "道に project と id、本文（JSON）にメッセージの中身と状態"
        protocol: restJson1
        method: "PUT"
        uri: "/api/projects/ai/messages/m-1"
        headers: { "Content-Type": "application/json" }
        body: """
            {"key":"AI-25","heading":"request","from":"t-1.swe.1","to":"tpm","text":"本文","sentAt":"2026-11-24T00:00:00Z","state":"delivered","deliveredAt":"2026-11-24T00:00:01Z","via":"prompt","deliveries":2,"replyTo":"m-0"}"""
        bodyMediaType: "application/json"
        params: {
            project: "ai"
            id: "m-1"
            key: "AI-25"
            heading: "request"
            from: "t-1.swe.1"
            to: "tpm"
            text: "本文"
            sentAt: 1795478400
            state: "delivered"
            deliveredAt: 1795478401
            via: "prompt"
            deliveries: 2
            replyTo: "m-0"
        }
    }
    {
        id: "PagetrayPutMessageSessionRequest"
        documentation: "送り手の付随する id は引数。本文は要る欄だけでもよい"
        protocol: restJson1
        method: "PUT"
        uri: "/api/projects/ai/messages/m-1"
        queryParams: ["sessionIssuer=tpm", "sessionRef=claude.session%3As-1"]
        headers: { "Content-Type": "application/json" }
        body: """
            {"heading":"request","from":"t-1.swe.1","to":"tpm","text":"本文","sentAt":"2026-11-24T00:00:00Z","state":"waiting"}"""
        bodyMediaType: "application/json"
        params: {
            project: "ai"
            id: "m-1"
            sessionIssuer: "tpm"
            sessionRef: "claude.session:s-1"
            heading: "request"
            from: "t-1.swe.1"
            to: "tpm"
            text: "本文"
            sentAt: 1795478400
            state: "waiting"
        }
    }
    {
        id: "PagetrayPutMessageSenderRequest"
        documentation: "古い名（actorIssuer・actorRef。4.0.0 で断る）も受ける"
        protocol: restJson1
        method: "PUT"
        uri: "/api/projects/ai/messages/m-1"
        queryParams: ["actorIssuer=tpm", "actorRef=claude.session%3As-1"]
        headers: { "Content-Type": "application/json" }
        body: """
            {"heading":"request","from":"t-1.swe.1","to":"tpm","text":"本文","sentAt":"2026-11-24T00:00:00Z","state":"waiting"}"""
        bodyMediaType: "application/json"
        params: {
            project: "ai"
            id: "m-1"
            actorIssuer: "tpm"
            actorRef: "claude.session:s-1"
            heading: "request"
            from: "t-1.swe.1"
            to: "tpm"
            text: "本文"
            sentAt: 1795478400
            state: "waiting"
        }
    }
])
@httpResponseTests([
    {
        id: "PagetrayPutMessageCreated"
        documentation: "初めての id なら 201 で、その記録（任意の欄は、ある時だけ）"
        protocol: restJson1
        code: 201
        headers: { "Content-Type": "application/json" }
        body: """
            {"project":"ai","id":"m-1","heading":"request","from":"t-1.swe.1","to":"tpm","text":"本文","sentAt":"2026-11-24T00:00:00Z","state":"waiting","createdAt":"2026-11-24T00:00:01Z","updatedAt":"2026-11-24T00:00:01Z"}"""
        bodyMediaType: "application/json"
        params: {
            status: 201
            project: "ai"
            id: "m-1"
            heading: "request"
            from: "t-1.swe.1"
            to: "tpm"
            text: "本文"
            sentAt: 1795478400
            state: "waiting"
            createdAt: 1795478401
            updatedAt: 1795478401
        }
    }
    {
        id: "PagetrayPutMessageAppended"
        documentation: "もうある id なら 200 で、書き足した後の記録"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"project":"ai","id":"m-1","key":"AI-25","heading":"request","from":"t-1.swe.1","to":"tpm","text":"本文","sentAt":"2026-11-24T00:00:00Z","state":"delivered","deliveredAt":"2026-11-24T00:00:02Z","via":"prompt","deliveries":2,"replyTo":"m-0","createdAt":"2026-11-24T00:00:01Z","updatedAt":"2026-11-24T00:00:02Z","sender":{"issuer":"tpm","ref":"claude.session:s-1"}}"""
        bodyMediaType: "application/json"
        params: {
            status: 200
            project: "ai"
            id: "m-1"
            key: "AI-25"
            heading: "request"
            from: "t-1.swe.1"
            to: "tpm"
            text: "本文"
            sentAt: 1795478400
            state: "delivered"
            deliveredAt: 1795478402
            via: "prompt"
            deliveries: 2
            replyTo: "m-0"
            createdAt: 1795478401
            updatedAt: 1795478402
            sender: { issuer: "tpm", ref: "claude.session:s-1" }
        }
    }
])
operation PutMessage {
    input := {
        /// project の名。`api`・`.`・`..` は置けない（server が 400）。
        @required
        @httpLabel
        project: Segment

        /// メッセージの id（呼ぶ側が付ける。project の中で 1 つ）。`.`・`..` は置けない（server が 400）。
        @required
        @httpLabel
        id: MessageId

        /// 古い名（`sessionIssuer` と同じ。4.0.0 で断る）。新しい名と両方あって値が違えば 400。
        @deprecated(message: "sessionIssuer を使う", since: "3.1.0")
        @httpQuery("actorIssuer")
        actorIssuer: Issuer

        /// 古い名（`sessionRef` と同じ。4.0.0 で断る）。新しい名と両方あって値が違えば 400。
        @deprecated(message: "sessionRef を使う", since: "3.1.0")
        @httpQuery("actorRef")
        actorRef: ActorRef

        /// Key（課題の名）。`.`・`..` は置けない（server が 400）。
        key: Segment

        /// メッセージの見出しの名。
        @required
        heading: MessageHeading

        /// 送り手の名。
        @required
        from: MessageParty

        /// 受け手の名。
        @required
        to: MessageParty

        /// 本文。字のまま持つ（HTML として解釈しない）。
        @required
        text: MessageText

        /// 送った時刻（UTC・ミリ秒まで）。
        @required
        sentAt: DateTime

        /// 状態。書き足す時は、今の状態より強い時だけ替わる。
        @required
        state: MessageState

        /// 届いた時刻（UTC・ミリ秒まで）。まだ無い時だけ入る。
        deliveredAt: DateTime

        /// どの時に渡したかの名。
        via: MessageVia

        /// 受け手に本文を出した回数（呼ぶ側が数えて書く）。書き足す時は、大きい方を保つ。
        deliveries: MessageDeliveries

        /// 返事の先のメッセージの id。
        replyTo: MessageId

        /// 付随する id を出した物（`sessionRef` と組。片方だけは 400）。
        @httpQuery("sessionIssuer")
        sessionIssuer: Issuer

        /// 付随する id（`種類:値`。`sessionIssuer` と組。片方だけは 400）。
        @httpQuery("sessionRef")
        sessionRef: ActorRef
    }

    output := with [MessageFields] {
        /// 新しく作れば 201、もうある id に書き足せば 200。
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

/// メッセージの記録を探す（送った時刻の新しい順が既定）。どの条件も、書いた物だけで絞る（重ねれば、どれにも合う物）。
/// - `to`・`from`・`state`・`heading`・`project`・`key` は、同じ値の物。
/// - `q` は前後の空白を落とし、空なら絞らない。本文か `from` か `to` に、`q` を含む物（大小を分ける）。
/// - 頁は `sentAt` と行の順で続ける（頁の作りは 2.x の ListPages と同じ）。`nextToken` は同じ `sort` の答えの物を渡す（違えば 400）。
@readonly
@paginated(inputToken: "nextToken", outputToken: "nextToken", pageSize: "maxResults", items: "messages")
@http(method: "GET", uri: "/api/messages")
@httpRequestTests([
    {
        id: "PagetrayListMessagesRequest"
        documentation: "どの条件も引数"
        protocol: restJson1
        method: "GET"
        uri: "/api/messages"
        queryParams: [
            "project=ai"
            "key=AI-25"
            "to=tpm"
            "from=t-1.swe.1"
            "state=waiting"
            "heading=request"
            "q=%E6%9C%AC%E6%96%87"
            "sort=sentAt"
            "maxResults=10"
            "nextToken=abc"
        ]
        params: {
            project: "ai"
            key: "AI-25"
            to: "tpm"
            from: "t-1.swe.1"
            state: "waiting"
            heading: "request"
            q: "本文"
            sort: "sentAt"
            maxResults: 10
            nextToken: "abc"
        }
    }
])
@httpResponseTests([
    {
        id: "PagetrayListMessagesResponse"
        documentation: "メッセージの記録。任意の欄は、ある時だけ。次の頁があれば nextToken"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"messages":[{"project":"ai","id":"m-1","key":"AI-25","heading":"request","from":"t-1.swe.1","to":"tpm","text":"本文","sentAt":"2026-11-24T00:00:00Z","state":"delivered","deliveredAt":"2026-11-24T00:00:02Z","via":"prompt","deliveries":2,"replyTo":"m-0","createdAt":"2026-11-24T00:00:01Z","updatedAt":"2026-11-24T00:00:02Z"}],"nextToken":"abc"}"""
        bodyMediaType: "application/json"
        params: {
            messages: [
                {
                    project: "ai"
                    id: "m-1"
                    key: "AI-25"
                    heading: "request"
                    from: "t-1.swe.1"
                    to: "tpm"
                    text: "本文"
                    sentAt: 1795478400
                    state: "delivered"
                    deliveredAt: 1795478402
                    via: "prompt"
                    deliveries: 2
                    replyTo: "m-0"
                    createdAt: 1795478401
                    updatedAt: 1795478402
                }
            ]
            nextToken: "abc"
        }
    }
])
operation ListMessages {
    input := {
        @httpQuery("project")
        project: Segment

        @httpQuery("key")
        key: Segment

        /// 受け手の名（同じ値の物）。
        @httpQuery("to")
        to: MessageParty

        /// 送り手の名（同じ値の物）。
        @httpQuery("from")
        from: MessageParty

        @httpQuery("state")
        state: MessageState

        @httpQuery("heading")
        heading: MessageHeading

        /// 本文と `from`・`to` に含まれる字。
        @httpQuery("q")
        q: String

        /// `-sentAt`（新しい順。既定）か `sentAt`（古い順）。同じ時刻は置いた順（新しい順なら後に置いた物が先）。
        @httpQuery("sort")
        sort: MessageSort

        /// 1 頁の数（既定 100）。
        @httpQuery("maxResults")
        maxResults: MaxResults

        /// 前の答えの `nextToken`。
        @httpQuery("nextToken")
        nextToken: NextToken
    }

    output := {
        @required
        messages: Messages

        /// 次の頁の印。終わりなら無い。
        nextToken: NextToken
    }

    errors: [
        ValidationException
        Unavailable
        InternalError
    ]
}

/// メッセージの記録の、絞り込みの候補と件数（callboard のメッセージの一覧の画面が、絞り込みの列と「まだ届いていない n 件」に使う）。
/// どの並びも、置き場の全部を数える（絞らない）。件数が 0 の値は出さない（下の、引数に書いた値を除く）。
/// - `states`: 状態ごとの数。`waiting`・`delivered`・`undeliverable`・`expired`・`carried` の順。
/// - `to`・`from`: 受け手・送り手の名ごとの数。件数の多い順（同じなら名の順）に 100 まで。
/// - `keys`: Key ごとの数。新しく送られた順に 100 まで（Key を書かずに置いた記録は数えない）。
/// - `projects`: project ごとの数。件数の多い順（同じなら名の順）。
/// - 引数の `to`・`from`・`key` は絞らない。書いた値が、その並びの 100 件に入っていなければ、その値と件数（置き場に無ければ 0）を
///   並びの後ろに足す（画面が、今絞っている値を候補に出して、押して外せるように）。
@readonly
@http(method: "GET", uri: "/api/messages/facets")
@httpRequestTests([
    {
        id: "PagetrayGetMessageFacetsRequest"
        documentation: "今絞っている値は引数"
        protocol: restJson1
        method: "GET"
        uri: "/api/messages/facets"
        queryParams: [
            "to=tpm"
            "from=t-1.swe.1"
            "key=AI-25"
        ]
        params: { to: "tpm", from: "t-1.swe.1", key: "AI-25" }
    }
])
@httpResponseTests([
    {
        id: "PagetrayGetMessageFacetsResponse"
        documentation: "どの並びも、値と件数"
        protocol: restJson1
        code: 200
        headers: { "Content-Type": "application/json" }
        body: """
            {"states":[{"value":"waiting","count":2}],"to":[{"value":"tpm","count":3}],"from":[{"value":"t-1.swe.1","count":2}],"keys":[{"value":"AI-25","count":4}],"projects":[{"value":"ai","count":5}]}"""
        bodyMediaType: "application/json"
        params: {
            states: [
                { value: "waiting", count: 2 }
            ]
            to: [
                { value: "tpm", count: 3 }
            ]
            from: [
                { value: "t-1.swe.1", count: 2 }
            ]
            keys: [
                { value: "AI-25", count: 4 }
            ]
            projects: [
                { value: "ai", count: 5 }
            ]
        }
    }
])
operation GetMessageFacets {
    input := {
        /// 今絞っている受け手の名（絞らない。候補に必ず入れる値）。
        @httpQuery("to")
        to: MessageParty

        /// 今絞っている送り手の名（絞らない。候補に必ず入れる値）。
        @httpQuery("from")
        from: MessageParty

        /// 今絞っている Key（絞らない。候補に必ず入れる値）。
        @httpQuery("key")
        key: Segment
    }

    output := {
        /// 状態（`MessageState` の字）ごとの数。
        @required
        states: FacetCounts

        /// 受け手の名ごとの数。
        @required
        to: FacetCounts

        /// 送り手の名ごとの数。
        @required
        from: FacetCounts

        /// Key ごとの数。
        @required
        keys: FacetCounts

        /// project ごとの数。
        @required
        projects: FacetCounts
    }

    errors: [
        ValidationException
        Unavailable
        InternalError
    ]
}

/// 送り手の記録: 置いた時の付随する id と、castlist の答え（置いた時の物。後から書き換えない）。
structure Sender {
    /// 付随する id を出した物。
    @required
    issuer: Issuer

    /// 付随する id。
    @required
    ref: ActorRef

    /// 古い名（`session` と同じ物。4.0.0 で落とす）。
    @deprecated(message: "session を使う", since: "3.1.0")
    actor: ActorSummary

    /// castlist が答えた時刻（答えの `asOf`）。`session` と一緒にだけある。
    resolvedAt: DateTime

    /// castlist が答えたセッション。castlist の無い pagetray が置いた物には無い。
    session: ActorSummary
}

/// メッセージの記録の欄。
@mixin
structure MessageFields {
    @required
    project: Segment

    @required
    id: MessageId

    /// Key（課題の名）。書いて置いた時だけ。
    key: Segment

    /// メッセージの見出しの名。
    @required
    heading: MessageHeading

    /// 送り手の名。
    @required
    from: MessageParty

    /// 受け手の名。
    @required
    to: MessageParty

    /// 本文（字のまま）。
    @required
    text: MessageText

    /// 送った時刻。
    @required
    sentAt: DateTime

    @required
    state: MessageState

    /// 届いた時刻（初めに書かれた物）。まだ無ければ無い。
    deliveredAt: DateTime

    /// どの時に渡したかの名。書いていなければ無い。
    via: MessageVia

    /// 受け手に本文を出した回数（呼ぶ側が数えて書く）。書いていなければ無い。
    deliveries: MessageDeliveries

    /// 返事の先のメッセージの id。書いて置いた時だけ。
    replyTo: MessageId

    /// pagetray が初めて受けた時刻。
    @required
    createdAt: DateTime

    /// 最後に書き足された時刻（置いただけなら `createdAt` と同じ）。
    @required
    updatedAt: DateTime

    /// 送り手（castlist で確かめた物）。「送った側」の書き込み（`waiting`・`carried`）に、付随する id を書いた時だけ。
    sender: Sender
}

/// 一覧のメッセージの記録。
structure Message with [MessageFields] {}

list Messages {
    member: Message
}

/// 絞り込みの候補 1 つ: 値と、その値の記録の数。
structure FacetCount {
    @required
    value: String

    @required
    count: Long

    /// 値に添える字。ある時だけ（1.3.0 から。今のメッセージの候補には付かない）。
    note: String
}

list FacetCounts {
    member: FacetCount
}

/// メッセージの id: 英数字と `.`・`_`・`-` で 128 字まで。
@pattern("^[A-Za-z0-9._-]{1,128}$")
string MessageId

/// メッセージの見出しの名: 英小文字で始まり、英小文字・数字・`-` で 32 字まで（名の一覧は持たない）。
@pattern("^[a-z][a-z0-9-]{0,31}$")
string MessageHeading

/// どの時に渡したかの名: 英小文字で始まり、英小文字・数字・`-` で 32 字まで（名の一覧は持たない）。
@pattern("^[a-z][a-z0-9-]{0,31}$")
string MessageVia

/// 送り手・受け手の名: 1〜200 字。
@length(min: 1, max: 200)
string MessageParty

/// メッセージの本文: 1〜8000 字。
@length(min: 1, max: 8000)
string MessageText

/// 受け手に本文を出した回数（呼ぶ側が数えて書く）: 1 以上。
@range(min: 1)
integer MessageDeliveries

/// メッセージの状態: `waiting`（まだ届いていない）・`delivered`（届いた）・`undeliverable`（渡せない）・`expired`（期限切れ）・
/// `carried`（ほかの道具で運んだ）。
@pattern("^(waiting|delivered|undeliverable|expired|carried)$")
string MessageState

/// メッセージの一覧の並べ方: `-sentAt`（新しい順）か `sentAt`（古い順）。
@pattern("^-?sentAt$")
string MessageSort

/// URL の 1 段になる字（project・key・メッセージの Key）: 英数字と `.`・`_`・`-` で 255 字まで。
@pattern("^[A-Za-z0-9._-]{1,255}$")
string Segment

/// 付随する id を出した物: 英小文字・数字・`-`・`.` で 64 字まで（castlist の出し手の名と同じ形）。
@pattern("^[a-z0-9.-]{1,64}$")
string Issuer
