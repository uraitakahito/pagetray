//! 書く引数の、定義の形では言えない決まりの検査と、送り手を castlist に聞く所（PutMessage が使う。2.x では、ページと file を
//! 置く操作と分け合っていた）。
use crate::castlist::Castlist;
use crate::db::NewSender;
use crate::errors::PutFailure;
use crate::i18n::{text, text_with};
use crate::legacy::{self, Legacy, SenderQuery};

/// URL の 1 段になる字（project・key・メッセージの id）。形（英数字と `.` `_` `-`）は定義が見るので、ここでは `.` と `..` だけを
/// 断る。
pub(crate) fn is_dot(s: &str) -> bool {
    s == "." || s == ".."
}

/// project・key と付随する id の組の、定義の形では言えない決まりを見る。合えば送り手の付随する id（出した物・参照）、
/// 合わなければ、その誤り。付随する id の形（`Issuer`・`SessionRef`）は、定義が見てある。古い名は [`legacy::pair`] が断る。
pub(crate) fn check(
    operation: &str,
    legacy: &Legacy,
    project: &str,
    key: Option<&str>,
    session: (Option<&String>, Option<&String>),
    actor: (Option<&String>, Option<&String>),
) -> Result<Option<SenderQuery>, PutFailure> {
    if is_dot(project) || project == "api" {
        return Err(PutFailure::Invalid(text("project-reserved")));
    }
    if key.is_some_and(is_dot) {
        return Err(PutFailure::Invalid(text("key-dots")));
    }
    legacy::pair(operation, legacy, session, actor)
}

/// 付随する id があれば、足す送り手の行を作る。castlist があれば聞いて答えを入れ（無ければ付随する id だけ）、
/// castlist に登録の無い送り手は 400、聞けなければ 503。書く取引を始める前に呼ぶ（待つ間、書く接続を握らない）。
pub(crate) async fn ask(
    castlist: Option<&Castlist>,
    query: Option<SenderQuery>,
) -> Result<Option<NewSender>, PutFailure> {
    let Some(SenderQuery {
        issuer,
        r#ref: session_ref,
    }) = query
    else {
        return Ok(None);
    };
    let answer = match castlist {
        None => None,
        Some(castlist) => match castlist.resolve(&issuer, &session_ref).await {
            Ok(Some(answer)) => Some(answer),
            Ok(None) => {
                // roster が、この文の日本語の字の頭で見分けている（locales/ja/main.ftl の注）。
                return Err(PutFailure::Field(
                    text_with("sender-unregistered", &[("ref", &session_ref)]),
                    "/sessionRef",
                ));
            }
            Err(why) => {
                // 記録には決まった字（頼みの言語で揺れない）、答えには頼みの言語の文。
                tracing::warn!("castlist: {} ref={session_ref}", why.log());
                return Err(PutFailure::Unreachable(why.message()));
            }
        },
    };
    Ok(Some(NewSender {
        issuer,
        session_ref,
        answer,
    }))
}

/// 呼ぶ側が書いた時刻（欄の名は `name`）を、残す字（UTC・ミリ秒まで・24 字）にする。ミリ秒より細かい時刻と、
/// 0001〜9999 年の外は断る（切って残すと、書いた時刻が替わる）。
pub(crate) fn stamp_of(name: &str, t: &aws_smithy_types::DateTime) -> Result<String, String> {
    if !t.subsec_nanos().is_multiple_of(1_000_000) {
        return Err(text_with("time-milliseconds", &[("name", &name)]));
    }
    time::OffsetDateTime::from_unix_timestamp_nanos(t.as_nanos())
        .ok()
        .filter(|t| (1..=9999).contains(&t.year()))
        .map(crate::db::stamp)
        .ok_or_else(|| text_with("time-range", &[("name", &name)]))
}
