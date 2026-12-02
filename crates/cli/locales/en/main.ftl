# Text the CLI (pagetray) prints (English). Japanese lives in ../ja/main.ftl (same keys and the same variable names; a test checks both).
# One message per line (key = text). Wording follows the server's locales/en/main.ftl and the glossary of the docs (docs/po/en.po).
# Two big parts: the help text (the first two sections; the code builds those keys from the command tree, src/help.rs) and
# the output text (the last section; the code names those keys literally, src/i18n.rs text and text_with).

## Help: command descriptions (help-<command path>) and argument descriptions (help-<command path>-<argument id>).
## The top command is help-pagetray, and its arguments (available on every command) are help-<argument id>. `_` in an argument id becomes `-`.

help-pagetray = Operate the store of AI-to-AI message records (pagetray)
help-url = URL of the store
help-lang = Language (when omitted, decided from the environment variables PAGETRAY_LANG, LC_ALL, LC_MESSAGES, LANG; English if none is set)

help-status = Check that the store is alive and show the server version
help-status-json = Print as JSON

help-backup = Take a copy of the DB (a single SQLite file)
help-backup-output = File to write the copy to (it contains the text of every message put; do not keep it in a repo or in CI)

help-api = Call the store API directly (also reaches operations that have no command yet)
help-api-path = Path inside the store (such as `/api/messages`)
help-api-method = HTTP method (default: GET; POST when --input is given)
help-api-fields = Query parameter (`NAME=VALUE`; may be repeated)
help-api-input = File to send as the request body (`-` is stdin)
help-api-content-type = Type of the body (application/json to put a message record)

help-completion = Print a shell completion script
help-completion-shell = Shell name

## Help: value names of arguments (value-<argument id>). Only arguments that have this key get their value name replaced (others keep the name written in the code).

value-fields = NAME=VALUE

## Output text (messages printed to stdout and stderr; out-<what the message says>). The code names these keys literally (src/i18n.rs text and text_with).
## The code adds the leading "pagetray: " and the newline at the end of a line. Output that spans lines is split into one key per line.
## A message is not reused by filling in the name of a thing or its counter (word order differs by language, so each thing has its own messages).

# Asking the store (src/client.rs). In out-refused, what is the message that says what was attempted (the …-refused keys), and message is the reason the store gives.
out-url-not-http = The store URL must start with http:// (only a store on this Mac is supported): { $url }
out-refused = { $what } ({ $status } { $kind }): { $message }
out-no-answer-in-time = No answer within 10 seconds
out-request-unbuildable = Cannot build the request: { $error }
out-request-unbuildable-uri = Cannot build the request ({ $uri }): { $error }
out-not-api-shape = The answer from the store ({ $url }) does not match the API (wrong store URL?): { $error }
out-down = The store ({ $url }) does not respond: { $why }
out-content-type-not-header = Cannot make a header from the type of the body (--content-type) ({ $value }): { $error }
out-answer-unreadable-in-time = Cannot read the answer from the store: not finished within 10 seconds
out-answer-unreadable = Cannot read the answer from the store: { $error }
out-answer-stalled = Nothing arrived from the store for { $seconds } seconds (it stopped midway)
out-unknown-operation = The store ({ $url }) does not know an operation that this CLI (pagetray { $version }) calls (the store is an older version). Upgrade the store so that the versions match

# Every command (src/main.rs, src/output.rs)
out-cannot-start = Cannot start: { $error }
out-cannot-write-output = Cannot write the output: { $error }
out-stdin-unreadable = Cannot read stdin: { $error }
out-file-unreadable = Cannot read the file ({ $file }): { $error }
out-no-delete = PAGETRAY_NO_DELETE is set, so this command does not delete (nothing has been deleted)

# status
out-status-refused = The store did not answer that it is alive
out-status-store = Store: { $url } ({ $state })
out-status-alive = alive
out-status-server-version = Server version: { $version }
out-status-cli-version = pagetray version: { $version }

# backup
out-backup-refused = The store did not return a copy of the DB
out-backup-cannot-write = Cannot write the copy ({ $file }): { $error }
out-backup-not-sqlite = Not a SQLite file
out-backup-stopped = Stopped by a signal ({ $signal }). The partly written copy was deleted ({ $file })
out-backup-done = Copied: { $file } ({ $size } bytes)
out-signal-unavailable = Cannot listen for the stop signals: { $error }

# api
out-api-path = The path must start with / (such as /api/messages): { $path }
out-api-field = Write --field as NAME=VALUE: { $field }
out-api-refused = The store returned { $status } { $kind }: { $method } { $path }
