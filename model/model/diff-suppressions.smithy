$version: "2"

// ci/gen.sh --diff（smithy diff）が、新しい定義の suppressions で外す事。build と生成した crate には効かない。
// ai.castlist#ActorRow など castlist から取った定義（model/castlist/。ai.castlist）の項目の並べ替え（ChangedMemberOrder。DANGER）は、
// restJson1 の JSON（項目を名で読む）には効かず、ai.castlist は pagetray の API でもないので、CASTLIST_TAG を上げても止めない
// （castlist の v1.0.0 から v2.3.1 に 1 つある。t-9j3q）。ai.castlist のほかの壊す変わりと、ほかの namespace（ai.common など）の並べ替えは止める
// （ci/test-gen-diff.sh が見る）。castlist から取った定義は digest で固めて替えないので、ここに書く。
// この file は消さない（release の tag に入った後に消すと、smithy diff が RemovedMetadata の DANGER で落ちる）。
// 外すのをやめる時は metadata suppressions = [] にする（空の配列は通る）。事や namespace を足す・広げる変わりは --diff では止まらないので、
// 足す時は TPM 担当に聞く。
metadata suppressions = [
    {
        id: "ChangedMemberOrder"
        namespace: "ai.castlist"
        reason: "castlist から取った定義の項目の並べ替えは、restJson1 の JSON に効かず、pagetray の API でもない（t-9j3q）"
    }
]
