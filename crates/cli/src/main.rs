//! pagetray: AI 同士のメッセージの記録の置き場（pagetray の server）を、端末から操作する CLI。
//! 形の決まりは docs/src/cli.md。置き場に認証は無く、相手はこの Mac の中の置き場だけ。
//! 2.x の `page`・`file` の命令は、3.0.0 で外した（ページと file は artifact-shelf に移した）。
//!
//! 終わりの code: 0 できた・1 置き場が断った・2 使い方の誤り・3 置き場が応えない・
//! 4 置き場の API が、この CLI の話す形でない（定義より古い置き場）。

mod client;
mod help;
mod i18n;
mod lang;
mod output;

use clap::{Args, CommandFactory, FromArgMatches, Parser, Subcommand};
use client::{Failure, REFUSED, Route, Store, TIMEOUT};
use i18n::{text, text_with};
use serde_json::json;
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::process::ExitCode;

/// 置き場の URL の既定（README の「動かす」の port。3.0.0 から 8806）。
const DEFAULT_URL: &str = "http://127.0.0.1:8806";

// help の字（命令と引数の説明・値の名）は、ここに書かない。訳の file（locales/{en,ja}/main.ftl）に置き、起こす時に
// 鍵（help-<命令の道>・help-<命令の道>-<欄の名>・value-<欄の名>）から差し替える（help::localize）。
#[derive(Parser)]
#[command(name = "pagetray", version, disable_help_subcommand = true)]
struct Cli {
    #[arg(long, global = true, env = "PAGETRAY_URL", default_value = DEFAULT_URL, value_name = "URL")]
    url: String,
    // 読むのは lang::from_args（help を作る前に言語が要るので、clap より先に手で見る）。ここは、clap に形を教えるだけ
    // （help に出す・`ja`・`en` のほかの値を断る）。
    #[arg(long, global = true, value_name = "LANG", value_parser = lang::Lang::NAMES)]
    #[allow(dead_code)]
    lang: Option<String>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    Status(StatusArgs),
    Backup(BackupArgs),
    Api(ApiArgs),
    Completion { shell: clap_complete::Shell },
}

#[derive(Args)]
struct StatusArgs {
    #[arg(long)]
    json: bool,
}

#[derive(Args)]
struct BackupArgs {
    #[arg(short, long, value_name = "FILE")]
    output: PathBuf,
}

#[derive(Args)]
struct ApiArgs {
    path: String,
    #[arg(short = 'X', long, value_name = "METHOD")]
    method: Option<String>,
    #[arg(short, long = "field", allow_hyphen_values = true)]
    fields: Vec<String>,
    #[arg(long, value_name = "FILE")]
    input: Option<PathBuf>,
    #[arg(long, default_value = "application/json", value_name = "TYPE")]
    content_type: String,
}

fn main() -> ExitCode {
    // 言語を決めてから、その言語の help を付けた命令の木で引数を読む（`--help` と使い方の誤りは、ここで出て終わる）。
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let lang = lang::decide(&args, &Cli::command(), |name| std::env::var(name).ok());
    i18n::choose(lang);
    let mut command = command();
    let mut matches = command.get_matches_mut();
    let cli = match Cli::from_arg_matches_mut(&mut matches) {
        Ok(cli) => cli,
        Err(e) => e.format(&mut command).exit(),
    };
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(e) => {
            eprintln!(
                "pagetray: {}",
                text_with("out-cannot-start", &[("error", &e)])
            );
            return ExitCode::from(1);
        }
    };
    match runtime.block_on(run(cli)).and_then(|out| emit(&out)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => {
            eprintln!("pagetray: {}", failure.message);
            ExitCode::from(failure.code)
        }
    }
}

/// 決めた言語の help を付けた命令の木。
fn command() -> clap::Command {
    help::localize(Cli::command(), i18n::chosen())
}

/// 命令を動かし、stdout に出す字を返す。
async fn run(cli: Cli) -> Result<Vec<u8>, Failure> {
    if let Command::Completion { shell } = cli.command {
        let mut script = Vec::new();
        clap_complete::generate(shell, &mut command(), "pagetray", &mut script);
        return Ok(script);
    }
    let store = Store::new(&cli.url, i18n::chosen())?;
    match cli.command {
        Command::Status(args) => status(&store, &args).await,
        Command::Api(args) => api(&store, &args).await,
        Command::Backup(args) => backup(&store, &args).await,
        Command::Completion { .. } => unreachable!("上で返した"),
    }
}

/// stdout に書く。読む側が先に閉じた時（`| head` など）は、誤りにしない。
fn emit(out: &[u8]) -> Result<(), Failure> {
    let mut stdout = std::io::stdout().lock();
    match stdout.write_all(out).and_then(|()| stdout.flush()) {
        Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => Err(Failure::new(
            1,
            text_with("out-cannot-write-output", &[("error", &e)]),
        )),
        _ => Ok(()),
    }
}

/// `GET /healthz`（`GetHealth`）で、生きているかとサーバーの版を見る。形の版は、定義の release の tag との
/// `smithy diff` が守るので、版の突き合わせはしない（定義より古い置き場は code 4）。
async fn status(store: &Store, args: &StatusArgs) -> Result<Vec<u8>, Failure> {
    let health = store
        .api
        .get_health()
        .send()
        .await
        .map_err(|e| store.failure(&text("out-status-refused"), e))?;
    let cli = env!("CARGO_PKG_VERSION");
    let out = if args.json {
        output::pretty(&json!({
            "url": store.base,
            "server": health.version(),
            "cli": cli,
        }))
    } else {
        let state = if health.status() == "ok" {
            text("out-status-alive")
        } else {
            health.status().to_owned()
        };
        format!(
            "{}\n{}\n{}\n",
            text_with(
                "out-status-store",
                &[("url", &store.base), ("state", &state)]
            ),
            text_with(
                "out-status-server-version",
                &[("version", &health.version())]
            ),
            text_with("out-status-cli-version", &[("version", &cli)]),
        )
    };
    Ok(out.into_bytes())
}

/// DB の写し（`GET /api/backup`）を file に書く。答えは読みながら、隣の書きかけの file に書き、書き終えて SQLite の file と
/// 確かめてから名を付け替える（0.8.x までの CLI と同じ）。途中で落ちれば、書きかけの file を消す。止める合図（SIGINT・SIGTERM）で
/// 止めた時も、書きかけを消してから 130・143 で終わる（書きかけには、メッセージの記録の本文がみな入るため）。
/// 待つのは、答えの頭まで 10 秒（置き場が写しを作る間）と、本文の切れ目ごとに 10 秒（届き続ける間は、全部で何秒でもよい）。
async fn backup(store: &Store, args: &BackupArgs) -> Result<Vec<u8>, Failure> {
    let mut reply = store
        .send(Route::Own, "GET", "/api/backup", &[], None, Some(TIMEOUT))
        .await?
        .ok(&text("out-backup-refused"))
        .await?;
    let mut partial = args.output.clone().into_os_string();
    partial.push(format!(".part-{}", std::process::id()));
    let partial = PathBuf::from(partial);
    // 合図は、書きかけを作る前から受ける（作った後・消す前に止められないように）。
    let mut stop = Stop::listen()?;
    let cannot_write = |e: std::io::Error| {
        Failure::new(
            REFUSED,
            text_with(
                "out-backup-cannot-write",
                &[("file", &args.output.display()), ("error", &e)],
            ),
        )
    };
    let written = async {
        // 写しには本文がみな入るので、作る時から持ち主だけが読める 600 にする（後から chmod しない。t-9z75）。
        // 同じ名の書きかけ（落ちた前の回の残り）は消してから create_new で作る（開き直すと前の mode のまま）。
        let _ = std::fs::remove_file(&partial);
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&partial)
            .map_err(cannot_write)?;
        let mut size: u64 = 0;
        while let Some(chunk) = reply.chunk_within(TIMEOUT).await? {
            file.write_all(&chunk).map_err(cannot_write)?;
            size += chunk.len() as u64;
        }
        file.sync_all().map_err(cannot_write)?;
        // SQLite の file は、決まった 16 字で始まる。違えば、写しではない。
        let mut head = [0u8; 16];
        let sqlite = std::fs::File::open(&partial)
            .and_then(|mut f| f.read_exact(&mut head))
            .is_ok()
            && &head == b"SQLite format 3\0";
        if !sqlite {
            return Err(cannot_write(std::io::Error::other(text(
                "out-backup-not-sqlite",
            ))));
        }
        std::fs::rename(&partial, &args.output).map_err(cannot_write)?;
        Ok(size)
    };
    let written = tokio::select! {
        written = written => written,
        (name, code) = stop.received() => Err(Failure::new(
            code,
            text_with(
                "out-backup-stopped",
                &[("signal", &name), ("file", &args.output.display())],
            ),
        )),
    };
    match written {
        Ok(size) => Ok(format!(
            "{}\n",
            text_with(
                "out-backup-done",
                &[("file", &args.output.display()), ("size", &size)],
            )
        )
        .into_bytes()),
        Err(failure) => {
            let _ = std::fs::remove_file(&partial);
            Err(failure)
        }
    }
}

/// 止める合図（SIGINT・SIGTERM）の受け口。受けた合図の名と、終わりの code（128 + 合図の番号）を返す。
struct Stop {
    interrupt: tokio::signal::unix::Signal,
    terminate: tokio::signal::unix::Signal,
}

impl Stop {
    fn listen() -> Result<Self, Failure> {
        use tokio::signal::unix::{SignalKind, signal};
        let listen = |kind| {
            signal(kind).map_err(|e| {
                Failure::new(
                    REFUSED,
                    text_with("out-signal-unavailable", &[("error", &e)]),
                )
            })
        };
        Ok(Self {
            interrupt: listen(SignalKind::interrupt())?,
            terminate: listen(SignalKind::terminate())?,
        })
    }

    async fn received(&mut self) -> (&'static str, u8) {
        tokio::select! {
            _ = self.interrupt.recv() => ("SIGINT", 130),
            _ = self.terminate.recv() => ("SIGTERM", 143),
        }
    }
}

/// API を直に呼び、答えの本文をそのまま出す。2xx でなければ、本文を出した上で code 1。
async fn api(store: &Store, args: &ApiArgs) -> Result<Vec<u8>, Failure> {
    if !args.path.starts_with('/') {
        return Err(Failure::usage(text_with(
            "out-api-path",
            &[("path", &args.path)],
        )));
    }
    let body = match &args.input {
        Some(file) if file.as_os_str() == "-" => {
            let mut body = Vec::new();
            std::io::stdin()
                .read_to_end(&mut body)
                .map_err(|e| Failure::usage(text_with("out-stdin-unreadable", &[("error", &e)])))?;
            Some(body)
        }
        Some(file) => Some(std::fs::read(file).map_err(|e| {
            Failure::usage(text_with(
                "out-file-unreadable",
                &[("file", &file.display()), ("error", &e)],
            ))
        })?),
        None => None,
    };
    let method = match &args.method {
        Some(method) => method.to_ascii_uppercase(),
        None if body.is_some() => "POST".to_owned(),
        None => "GET".to_owned(),
    };
    if method == "DELETE" {
        refuse_delete()?;
    }
    let mut query = Vec::new();
    for field in &args.fields {
        let Some(pair) = field.split_once('=') else {
            return Err(Failure::usage(text_with(
                "out-api-field",
                &[("field", &field)],
            )));
        };
        query.push(pair);
    }
    let reply = store
        .send(
            Route::Typed,
            &method,
            &args.path,
            &query,
            body.map(|b| (b, args.content_type.as_str())),
            Some(TIMEOUT),
        )
        .await?;
    if reply.is_success() {
        return reply.bytes().await;
    }
    let status = reply.status;
    let kind = reply.error_type.clone().unwrap_or_else(|| "?".to_owned());
    let answer = reply.bytes().await?;
    emit(&answer)?;
    Err(Failure::new(
        REFUSED,
        text_with(
            "out-api-refused",
            &[
                ("status", &status),
                ("kind", &kind),
                ("method", &method),
                ("path", &args.path),
            ],
        ),
    ))
}

/// `PAGETRAY_NO_DELETE` が付いていれば（空と `0` のほか）、`api` の DELETE は何もせずに止まる。消してよい人を呼ぶ側が
/// 決める時に使う（roster は、担当を起こす時にこれを付ける）。3.0.0 で消す操作（2.x の page delete・file delete）は
/// 無くなったが、`api` で消す道を呼ばせない決まりとして残す。
fn refuse_delete() -> Result<(), Failure> {
    match std::env::var("PAGETRAY_NO_DELETE") {
        Ok(value) if !value.is_empty() && value != "0" => {
            Err(Failure::new(REFUSED, text("out-no-delete")))
        }
        _ => Ok(()),
    }
}
