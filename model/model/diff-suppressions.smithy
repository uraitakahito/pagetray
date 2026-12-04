$version: "2"

// ci/gen.sh --diff（smithy diff）が、新しい定義の suppressions で外す事。build と生成した crate には効かない。
// ai.castlist#ActorRow など castlist から取った定義（model/castlist/。ai.castlist）の項目の並べ替え（ChangedMemberOrder。DANGER）は、
// restJson1 の JSON（項目を名で読む）には効かず、ai.castlist は pagetray の API でもないので、CASTLIST_TAG を上げても止めない
// （castlist の v1.0.0 から v2.3.1 に 1 つある。t-9j3q）。ai.castlist のほかの壊す変わりと、ほかの namespace（ai.common など）の並べ替えは止める
// （ci/test-gen-diff.sh が見る）。castlist から取った定義は digest で固めて替えないので、ここに書く。
metadata suppressions = [
    {
        id: "ChangedMemberOrder"
        namespace: "ai.castlist"
        reason: "castlist から取った定義の項目の並べ替えは、restJson1 の JSON に効かず、pagetray の API でもない（t-9j3q）"
    }
]
