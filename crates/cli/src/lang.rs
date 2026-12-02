//! CLI の言語（AI-48）。
//!
//! CLI は、起こす時に自分の言語を 1 つ決める（[`decide`]）。help と（これから）出力の字をその言語で出し、置き場のサーバーへの
//! どの頼みにも `Accept-Language` で付ける（サーバーは、言語を付けない頼みに英語の誤りの文を返す。CLI に出るサーバーの誤りの文が、
//! CLI の言語と揃う）。
//!
//! 決め方: 引数の `--lang <ja|en>` → 環境変数 `PAGETRAY_LANG` → `LC_ALL` → `LC_MESSAGES` → `LANG` の順に見て、初めの空でない値で決める
//! （POSIX の決まり: 空でない `LC_ALL` は、後ろをみな上書きする）。`ja_JP.UTF-8`・`ja-JP` は `ja`。`C`・`POSIX`（`C.UTF-8` も）は
//! 「訳さない」の意味なので英語。どれも無い・`ja`・`en` のどちらでもなければ、既定の英語。GNU の `LANGUAGE` は見ない。
//! roster は、担当の席に `PAGETRAY_LANG=ja` を渡す（担当は日本語で読む）。
//!
//! `--lang` は、clap で読む前に手で見る（[`from_args`]）。help を作る前に言語が要り、`--help` が付くと clap は読んだ物を返さずに
//! help を出して終わるため。`--lang` の値の誤り（`ja`・`en` のほか）は、後から clap が断る。

use clap::{Arg, Command};
use std::ffi::OsString;

/// CLI の言語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    Ja,
}

/// 言語の環境が無い時の言語。
pub const DEFAULT: Lang = Lang::En;

impl Lang {
    /// サーバーへの頼みに付ける字（`Accept-Language` の値）。
    pub const fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Ja => "ja",
        }
    }

    /// `--lang` に書ける名（`ja`・`en`）。
    pub const NAMES: [&'static str; 2] = ["ja", "en"];

    /// `--lang` の値（`ja`・`en` の字そのもの）。ほかは None。
    fn named(value: &str) -> Option<Self> {
        match value {
            "ja" => Some(Lang::Ja),
            "en" => Some(Lang::En),
            _ => None,
        }
    }

    /// 言語の名（`ja`・`ja_JP.UTF-8`・`en-US` など）を、ja か en に寄せる。どちらでもなければ None。
    fn parse(value: &str) -> Option<Self> {
        let locale = value.split(['.', '@']).next().unwrap_or_default();
        let base = locale.split(['_', '-']).next().unwrap_or_default();
        if base.eq_ignore_ascii_case("ja") {
            Some(Lang::Ja)
        } else if base.eq_ignore_ascii_case("en") {
            Some(Lang::En)
        } else {
            None
        }
    }
}

/// 起こす時の言語。`args` は命令の名を除いた引数、`root` は命令の木、`var` は環境変数を読む関数。
pub fn decide(args: &[OsString], root: &Command, var: impl Fn(&str) -> Option<String>) -> Lang {
    from_args(args, root).unwrap_or_else(|| from_env(var))
}

/// 引数の `--lang ja`・`--lang=ja` の言語（`ja`・`en` だけ。ほかの値と、値が無い時は None。clap が後から断る）。
/// 2 つ書いてあれば、後ろの物（これも clap が断る）。
///
/// clap と同じ読み方で、`--lang` でない `--lang` を飛ばす:
/// - `--` から後ろは読まない（みな、位置の引数の値）。
/// - 値を取る引数（`-p`・`--field` など）のすぐ後ろの語は、その引数の値（`-p --lang` の `--lang` は project の名）。
///   どの引数が値を取るかは、命令の木（`root`）に聞く。命令の名に当たる語で、下の命令へ降りる。
pub fn from_args(args: &[OsString], root: &Command) -> Option<Lang> {
    let mut command = root;
    let mut found = None;
    let mut args = args.iter().map(|arg| arg.to_string_lossy());
    while let Some(arg) = args.next() {
        if arg == "--" {
            break;
        }
        if let Some(long) = arg.strip_prefix("--") {
            let (name, value) = match long.split_once('=') {
                Some((name, value)) => (name, Some(value.to_owned())),
                None => (long, None),
            };
            if name == "lang" {
                found = value
                    .or_else(|| args.next().map(|value| value.into_owned()))
                    .and_then(|value| Lang::named(&value));
            } else if value.is_none()
                && takes_next_word(command, root, |arg| arg.get_long() == Some(name))
            {
                args.next();
            }
        } else if let Some(shorts) = arg.strip_prefix('-').filter(|rest| !rest.is_empty()) {
            // `-wo FILE`・`-L5` の形: 値を取る引数に当たれば、残りの字（無ければ次の語）がその値。
            for (at, short) in shorts.char_indices() {
                if takes_next_word(command, root, |arg| arg.get_short() == Some(short)) {
                    if shorts[at + short.len_utf8()..].is_empty() {
                        args.next();
                    }
                    break;
                }
            }
        } else if let Some(sub) = command.find_subcommand(arg.as_ref()) {
            command = sub;
        }
    }
    found
}

/// `command` の引数（と、どの命令にも付く `root` の引数）のうち `is` に当たる物が、次の語を値に取るか。
/// `--json[=<欄>]` のように `=` でしか値を書けない引数は、次の語を取らない。
fn takes_next_word(command: &Command, root: &Command, is: impl Fn(&Arg) -> bool) -> bool {
    command
        .get_arguments()
        .chain(root.get_arguments().filter(|arg| arg.is_global_set()))
        .find(|arg| is(arg))
        .is_some_and(|arg| arg.get_action().takes_values() && !arg.is_require_equals_set())
}

/// 環境の言語。`var` は環境変数を読む関数。
pub fn from_env(var: impl Fn(&str) -> Option<String>) -> Lang {
    ["PAGETRAY_LANG", "LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|name| var(name))
        .find(|value| !value.is_empty())
        .and_then(|value| Lang::parse(&value))
        .unwrap_or(DEFAULT)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |name| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| (*value).to_owned())
        }
    }

    #[test]
    fn 言語の環境が無ければ英語() {
        assert_eq!(from_env(env(&[])), Lang::En);
        assert_eq!(
            from_env(env(&[("PAGETRAY_LANG", ""), ("LANG", "")])),
            Lang::En
        );
    }

    #[test]
    fn 初めの空でない値で決める() {
        assert_eq!(from_env(env(&[("LANG", "ja_JP.UTF-8")])), Lang::Ja);
        assert_eq!(from_env(env(&[("LANG", "en_US.UTF-8")])), Lang::En);
        // PAGETRAY_LANG がいちばん先。
        assert_eq!(
            from_env(env(&[("PAGETRAY_LANG", "ja"), ("LC_ALL", "en_US.UTF-8")])),
            Lang::Ja
        );
        assert_eq!(
            from_env(env(&[("PAGETRAY_LANG", "en"), ("LANG", "ja_JP.UTF-8")])),
            Lang::En
        );
        // 空でない LC_ALL は、LC_MESSAGES と LANG を上書きする。
        assert_eq!(
            from_env(env(&[("LC_ALL", "ja_JP.UTF-8"), ("LANG", "en_US.UTF-8")])),
            Lang::Ja
        );
        assert_eq!(
            from_env(env(&[
                ("LC_MESSAGES", "en_US.UTF-8"),
                ("LANG", "ja_JP.UTF-8")
            ])),
            Lang::En
        );
        // 空の値は、無い物として次を見る。
        assert_eq!(
            from_env(env(&[
                ("PAGETRAY_LANG", ""),
                ("LC_ALL", ""),
                ("LANG", "ja-JP")
            ])),
            Lang::Ja
        );
    }

    #[test]
    fn c_と_posix_と_ほかの言語は英語() {
        assert_eq!(
            from_env(env(&[("LC_ALL", "C"), ("LANG", "ja_JP.UTF-8")])),
            Lang::En
        );
        assert_eq!(from_env(env(&[("LANG", "C.UTF-8")])), Lang::En);
        assert_eq!(from_env(env(&[("LANG", "POSIX")])), Lang::En);
        assert_eq!(from_env(env(&[("PAGETRAY_LANG", "fr")])), Lang::En);
    }

    fn words(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    fn scan(args: &[&str]) -> Option<Lang> {
        use clap::CommandFactory;
        from_args(&words(args), &crate::Cli::command())
    }

    #[test]
    fn 引数の_lang_を読む() {
        assert_eq!(scan(&["--lang", "ja", "status"]), Some(Lang::Ja));
        assert_eq!(scan(&["--lang=en", "status"]), Some(Lang::En));
        // 命令の後ろに書いてもよい（どの命令にも付く引数）。
        assert_eq!(scan(&["api", "--lang", "ja", "--help"]), Some(Lang::Ja));
        assert_eq!(scan(&["backup", "--lang=ja"]), Some(Lang::Ja));
        assert_eq!(scan(&["status"]), None);
        assert_eq!(scan(&[]), None);
        // ja・en のほかの値と、値が無い時は決めない（clap が断る）。
        assert_eq!(scan(&["--lang", "fr", "status"]), None);
        assert_eq!(scan(&["--lang=ja_JP", "status"]), None);
        assert_eq!(scan(&["status", "--lang"]), None);
    }

    #[test]
    fn lang_でない_lang_を読まない() {
        // `--` から後ろは、位置の引数の値。
        assert_eq!(scan(&["api", "--", "--lang", "ja"]), None);
        // 値を取る引数のすぐ後ろの語は、その引数の値。
        assert_eq!(scan(&["api", "/x", "-f", "--lang=ja"]), None);
        assert_eq!(scan(&["api", "/x", "--field", "--lang", "ja"]), None);
        assert_eq!(scan(&["api", "/x", "-X", "--lang", "ja"]), None);
        assert_eq!(scan(&["--url", "--lang", "status"]), None);
        // 値を書いた後ろの --lang は読む。
        assert_eq!(
            scan(&["api", "/x", "-f", "--lang", "--lang", "ja"]),
            Some(Lang::Ja)
        );
        assert_eq!(
            scan(&["api", "/x", "-f=a=b", "--lang", "ja"]),
            Some(Lang::Ja)
        );
        assert_eq!(
            scan(&["api", "/x", "-XPUT", "--lang", "ja"]),
            Some(Lang::Ja)
        );
        assert_eq!(
            scan(&["api", "/x", "--method=put", "--lang", "ja"]),
            Some(Lang::Ja)
        );
        // 値を取らない引数は、次の語を取らない。
        assert_eq!(scan(&["status", "--json", "--lang", "ja"]), Some(Lang::Ja));
        // 下の命令の引数は、その命令へ降りてから当たる（-o は backup の引数。いちばん上には無い）。
        assert_eq!(scan(&["backup", "-o", "--lang", "ja"]), None);
    }

    /// 手で見た `--lang` が、clap の読みと同じ（clap が通す並びで）。
    #[test]
    fn 手の読みは_clap_の読みと同じ() {
        use clap::CommandFactory;
        for args in [
            &["--lang", "ja", "status"][..],
            &["status", "--lang=en"],
            &["status"],
            &["status", "--json", "--lang", "ja"],
            &["api", "/x", "-f", "--lang", "--lang", "ja"],
            &["api", "/x", "-f", "--lang"],
            &["api", "/x", "-f", "--lang=ja"],
            &["api", "--lang", "ja", "/x"],
            &["api", "/x", "--lang", "ja"],
            &["api", "/x", "-XPUT", "--input", "-", "--lang", "en"],
            &["api", "--", "--lang"],
            &["api", "/x", "-f", "--lang=ja", "-f", "a=b"],
            &["api", "/x", "--lang", "en", "-X", "put"],
            &[
                "--url",
                "http://127.0.0.1:1",
                "backup",
                "-o",
                "x",
                "--lang=ja",
            ],
        ] {
            let matches = crate::Cli::command()
                .try_get_matches_from(std::iter::once("pagetray").chain(args.iter().copied()))
                .unwrap_or_else(|e| panic!("{args:?}: {e}"));
            // どの命令にも付く引数の値は、いちばん下の命令の所まで写される。
            let mut deepest = &matches;
            while let Some((_, sub)) = deepest.subcommand() {
                deepest = sub;
            }
            let clap = deepest
                .get_one::<String>("lang")
                .map(|value| Lang::named(value).unwrap());
            assert_eq!(scan(args), clap, "{args:?}");
        }
    }
}
