# Messages the pagetray server returns to callers (English). Keys are `<where>-<what>`. Japanese lives in ../ja/main.ftl
# (same keys and the same variable names; a test checks both). Wording follows callboard's glossary (its docs/src/ui.md).

## Guard layer (src/guard.rs)

guard-host = Only Host 127.0.0.1 or localhost is accepted
guard-origin = Pages in the browser cannot write
guard-timeout-seconds = Took too long ({ $n } s). Wait a moment and send again
guard-timeout-ms = Took too long ({ $n } ms). Wait a moment and send again
guard-too-large = The body is too large (up to { $mib } MiB)
guard-unreadable-body = Cannot read the body

## Hand-written routes (src/hand.rs)

logs-missing = There is no log directory

## Errors common to every operation (src/errors.rs)

internal = pagetray failed internally (see the log)
busy = Busy. Wait a moment and send again

## Write arguments and the project, key and id of a route (src/checks.rs, messages.rs)

project-reserved = project cannot be ., .. or api
key-dots = key cannot be . or ..
id-dots = id cannot be . or ..
session-pair = Give both sessionIssuer and sessionRef (the sender), or neither (the same for the old names actorIssuer and actorRef)
session-mismatch = sessionIssuer and sessionRef differ from the old names actorIssuer and actorRef. Give only sessionIssuer and sessionRef
time-milliseconds = { $name } must not be finer than milliseconds
time-range = { $name } must be a time between year 0001 and year 9999

## Senders (src/checks.rs, castlist.rs). One message per reason castlist cannot be asked, because word order differs between languages

# roster (another repository) recognises the Japanese text of this message by its beginning (UNREGISTERED in roster's
# cli/src/commands/store.ts; roster always sends Accept-Language: ja). Do not change the Japanese text.
sender-unregistered = Sender not registered in castlist ({ $ref })
castlist-timeout = Cannot ask castlist (no answer within 1 second). Wait a moment and send again
castlist-unconnected = Cannot ask castlist (cannot connect). Wait a moment and send again
castlist-status = Cannot ask castlist (castlist returned { $status }). Wait a moment and send again
castlist-unreadable = Cannot ask castlist (cannot read the answer). Wait a moment and send again
castlist-shape = Cannot ask castlist (the answer has an unexpected shape). Wait a moment and send again
castlist-missing = Cannot ask castlist (the answer lacks the sender that was asked for). Wait a moment and send again

## Page tokens (src/token.rs)

token-broken = Cannot read nextToken (pass the nextToken from the previous answer unchanged)
token-other-messages = Cannot read nextToken (it is not a nextToken of the message search)
token-other-sort = Pass a nextToken from an answer with the same sort

## The binary (src/main.rs). There is no request, so it follows the environment (LC_ALL, then LC_MESSAGES, then LANG)

usage = Usage: pagetray-server (/pagetray-server inside the image; starts from environment variables such as PAGETRAY_DB and PAGETRAY_LISTEN; takes no arguments)
