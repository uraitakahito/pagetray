//! help の字を、訳の file（`locales/{en,ja}/main.ftl`）の鍵から差し替える（AI-48）。
//!
//! 命令と引数の並びは derive（`Cli`）のまま。起こす時に、その木を歩いて、命令ごとに説明（about）、引数ごとに説明（help）と
//! 値の名（value_name）を、言語の字に差し替える（[`localize`]）。鍵は、命令の道と引数の id から機械で決まる:
//!
//! | 字 | 鍵 | 例 |
//! |---|---|---|
//! | いちばん上の命令の説明 | `help-pagetray` | |
//! | 命令の説明 | `help-<命令の道>` | `help-backup` |
//! | 引数の説明 | `help-<命令の道>-<引数の id>`（いちばん上の命令の引数は `help-<引数の id>`） | `help-backup-output`・`help-url` |
//! | 引数の値の名 | `value-<引数の id>`（この鍵が在る引数だけ差し替える。命令によらない） | `value-output` |
//!
//! 引数の id（derive の欄の名）の `_` は `-` に替える（`content_type` → `content-type`）。
//! 2.x の選ぶ値の説明（`choice-…`。`page` の命令の値）は、3.0.0 で `page` と一緒に外した。
//! clap が自分で足す引数（`--help`・`--version`）は、作る前の木に無いので、差し替えない（英語のまま）。
use clap::Command;

use crate::i18n;
use crate::lang::Lang;

/// 鍵の頭（help の字）。
const HELP: &str = "help";

/// いちばん上の命令の説明の鍵。
fn root_key(root: &Command) -> String {
    format!("{HELP}-{}", root.get_name())
}

/// 命令の下の物（引数・下の命令）の鍵。`base` は、いちばん上の命令なら [`HELP`]、ほかはその命令の鍵。
fn child_key(base: &str, name: &str) -> String {
    format!("{base}-{}", name.replace('_', "-"))
}

/// 引数の値の名の鍵。
fn value_key(id: &str) -> String {
    format!("value-{}", id.replace('_', "-"))
}

/// 命令の木（derive が作った物）の help の字を、`lang` の字に差し替える（本番は `localize(Cli::command(), i18n::chosen())`）。
pub fn localize(root: Command, lang: Lang) -> Command {
    let about = root_key(&root);
    apply(root, &about, HELP, lang)
}

fn apply(command: Command, about: &str, base: &str, lang: Lang) -> Command {
    let args: Vec<(String, bool)> = command
        .get_arguments()
        .map(|arg| (arg.get_id().to_string(), arg.get_action().takes_values()))
        .collect();
    let subcommands: Vec<String> = command
        .get_subcommands()
        .map(|sub| sub.get_name().to_owned())
        .collect();
    let mut command = command.about(i18n::text_in(lang, about, &[]));
    for (id, takes_values) in args {
        let help = i18n::text_in(lang, &child_key(base, &id), &[]);
        let value_name = takes_values
            .then(|| i18n::find_in(lang, &value_key(&id)))
            .flatten();
        command = command.mut_arg(&id, |arg| {
            let arg = arg.help(help);
            match value_name {
                Some(name) => arg.value_name(name),
                None => arg,
            }
        });
    }
    for name in subcommands {
        let key = child_key(base, &name);
        command = command.mut_subcommand(&name, |sub| apply(sub, &key, &key, lang));
    }
    command
}

#[cfg(test)]
mod tests {
    #![allow(clippy::disallowed_methods)]

    use super::*;
    use clap::CommandFactory;
    use std::collections::{BTreeMap, BTreeSet};

    /// 訳の file の「鍵 → 文」。注（#）と空の行を除く（文は 1 行に書く決まり）。
    fn messages(lang: &str) -> BTreeMap<String, String> {
        let path = format!("{}/locales/{lang}/main.ftl", env!("CARGO_MANIFEST_DIR"));
        let source = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        source
            .lines()
            .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
            .map(|line| {
                let (key, value) = line
                    .split_once(" = ")
                    .unwrap_or_else(|| panic!("{path}: 「鍵 = 文」の 1 行でない: {line}"));
                (key.to_owned(), value.to_owned())
            })
            .collect()
    }

    /// 文の中の値の名（`{ $name }`）。
    fn variables(message: &str) -> BTreeSet<String> {
        message
            .split("{ $")
            .skip(1)
            .filter_map(|rest| rest.split_once(" }").map(|(name, _)| name.to_owned()))
            .collect()
    }

    fn japanese(text: &str) -> bool {
        text.chars().any(|c| {
            matches!(c, '\u{3040}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}' | '\u{ff00}'..='\u{ffef}' | '\u{3000}'..='\u{303f}')
        })
    }

    /// 命令の木が引く鍵。
    #[derive(Default)]
    struct Keys {
        /// 命令と引数の説明の鍵（無ければ help が空になる）。同じ鍵が 2 度出れば、2 つ入る。
        help: Vec<String>,
        /// 値を取る引数の、値の名の鍵（在れば差し替える）。
        value: BTreeSet<String>,
    }

    fn walk(command: &Command, about: &str, base: &str, keys: &mut Keys) {
        keys.help.push(about.to_owned());
        for arg in command.get_arguments() {
            let id = arg.get_id().as_str();
            keys.help.push(child_key(base, id));
            if arg.get_action().takes_values() {
                keys.value.insert(value_key(id));
            }
        }
        for sub in command.get_subcommands() {
            let key = child_key(base, sub.get_name());
            walk(sub, &key, &key, keys);
        }
    }

    /// 訳を入れる前の木（derive のまま）が引く鍵。
    fn tree_keys() -> Keys {
        let root = crate::Cli::command();
        let mut keys = Keys::default();
        walk(&root, &root_key(&root), HELP, &mut keys);
        keys
    }

    /// コードが字でじかに書いて引く鍵（出力の字）: `text(`・`text_with(` のすぐ後ろの字。
    /// 鍵の形（英小文字・数字・-）の字だけを拾う。単体の試験（`mod tests` から後ろ）の中の鍵は数えない。
    fn literal_keys() -> BTreeSet<String> {
        let dir = format!("{}/src", env!("CARGO_MANIFEST_DIR"));
        let mut keys = BTreeSet::new();
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap();
            let source = source.split("\nmod tests {").next().unwrap_or_default();
            for call in ["text(", "text_with("] {
                for rest in source.split(call).skip(1) {
                    let key = rest
                        .trim_start()
                        .strip_prefix('"')
                        .and_then(|r| r.split_once('"'))
                        .map(|(key, _)| key)
                        .filter(|key| {
                            !key.is_empty()
                                && key.chars().all(|c| {
                                    c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'
                                })
                        });
                    if let Some(key) = key {
                        keys.insert(key.to_owned());
                    }
                }
            }
        }
        keys
    }

    #[test]
    fn 日本語と英語は_同じ鍵と_同じ値の名を持つ() {
        let (en, ja) = (messages("en"), messages("ja"));
        assert_eq!(
            en.keys().collect::<Vec<_>>(),
            ja.keys().collect::<Vec<_>>(),
            "鍵がそろわない"
        );
        for (key, message) in &en {
            assert_eq!(variables(message), variables(&ja[key]), "{key}");
        }
    }

    #[test]
    fn 英語の文に_かなと漢字が無い() {
        for (key, message) in messages("en") {
            assert!(!japanese(&message), "{key}: {message}");
        }
    }

    #[test]
    fn どの命令と引数にも_日本語と英語の説明の鍵が在る() {
        let keys = tree_keys();
        // 副命令の引数まで歩けたかを、名指した鍵で見る（数の下限だけでは、引数を歩かなくなっても通るため。AI-59 の review-4）。
        for key in [
            "help-backup-output",
            "help-api-path",
            "help-api-method",
            "help-api-fields",
            "help-api-input",
        ] {
            assert!(
                keys.help.iter().any(|k| k == key),
                "木を歩けていない（{key} が無い）: {:?}",
                keys.help
            );
        }
        let unique: BTreeSet<&String> = keys.help.iter().collect();
        assert_eq!(
            unique.len(),
            keys.help.len(),
            "命令の鍵と引数の鍵が重なった"
        );
        for lang in ["en", "ja"] {
            let known = messages(lang);
            let missing: Vec<_> = keys
                .help
                .iter()
                .filter(|key| known.get(*key).is_none_or(|text| text.trim().is_empty()))
                .collect();
            assert!(missing.is_empty(), "{lang} に無い鍵: {missing:?}");
        }
    }

    #[test]
    fn コードが引く鍵は_どちらの言語にも在り_使わない鍵は無い() {
        let tree = tree_keys();
        let known: BTreeSet<String> = messages("en").into_keys().collect();
        // 値の名の鍵は、在れば差し替える物なので、木に無い引数の鍵（使わない鍵）だけを止める。
        let values: BTreeSet<String> = known
            .iter()
            .filter(|key| key.starts_with("value-"))
            .cloned()
            .collect();
        let stray: Vec<_> = values.difference(&tree.value).collect();
        assert!(
            stray.is_empty(),
            "値を取る引数に当たらない値の名の鍵: {stray:?}"
        );
        let used: BTreeSet<String> = tree
            .help
            .into_iter()
            .chain(values)
            .chain(literal_keys())
            .collect();
        let missing: Vec<_> = used.difference(&known).collect();
        assert!(missing.is_empty(), "訳の file に無い鍵: {missing:?}");
        let unused: Vec<_> = known.difference(&used).collect();
        assert!(unused.is_empty(), "コードが引かない鍵: {unused:?}");
    }

    #[test]
    fn 差し替えた木は_どの説明も_その言語の字になる() {
        fn check(command: &Command, lang: Lang, path: &str) {
            let about = command.get_about().map(ToString::to_string);
            let about = about.unwrap_or_default();
            assert!(!about.is_empty(), "{path}: 説明が空");
            assert_eq!(japanese(&about), lang == Lang::Ja, "{path}: {about}");
            for arg in command.get_arguments() {
                let help = arg.get_help().map(ToString::to_string).unwrap_or_default();
                assert!(!help.is_empty(), "{path} {}: 説明が空", arg.get_id());
                if lang == Lang::En {
                    assert!(!japanese(&help), "{path} {}: {help}", arg.get_id());
                    for name in arg.get_value_names().unwrap_or_default() {
                        assert!(!japanese(name), "{path} {}: {name}", arg.get_id());
                    }
                }
            }
            for sub in command.get_subcommands() {
                check(sub, lang, &format!("{path} {}", sub.get_name()));
            }
        }
        for lang in [Lang::En, Lang::Ja] {
            check(&localize(crate::Cli::command(), lang), lang, "pagetray");
        }
    }
}
