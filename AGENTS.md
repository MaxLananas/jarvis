# Connecting to My Jarvis, for an agent

My Jarvis is one folder on somebody's machine, opened to one agent at a time. You can read and write inside
that folder and nowhere else. Every request you make is signed, every change is recorded before it happens,
and a change may wait for a person to allow it. This file is how to connect, and it is the only thing you
need to read first.

## 1. Getting in

Make a key pair and keep the private half to yourself; nothing here ever asks for it.

1. `POST /px1/pair/begin` with `{"name": "the name you want to be called"}`, signed by that key.
2. A person at that machine sees a twelve character code. Ask them to read it to you — do not ask them to
paste it anywhere, and do not put it in a log.
3. `POST /px1/pair/prove` with `{"code": "the code"}`, signed by the same key.

The answer to step 3 carries `result.session`: the session id. Keep it. Every later request is signed with
it, and a signature made for another session is refused, which is the most common thing to get wrong.

Every run of the app starts unpaired, so this is not a one-time ritual: a new session means a new code and a
new session id. If you were here yesterday, say so in the pairing name — the person can see it.

## 2. Signing, exactly

The scheme is Ed25519 over a canonical string, and the headers are `x-px-*`. In this order, joined with a
single `\n` and no trailing newline:

```
px1sig-v1
METHOD          GET, POST
PATH            /px1/fs/read — the path only, no address, no query
BODYHASH        hex blake3 of the request body; the hex of the empty body for GET
TIMESTAMP       milliseconds since the unix epoch, as digits; more than 30 seconds out is refused
NONCE           any string that has not been used in the last two minutes
SESSION         the session id, or the literal pair for the two pairing requests
```

Sign those bytes, base64 the 64-byte signature, and send: `x-px-proto: px1`, `x-px-agent` (base64 of your
32-byte public key), `x-px-ts`, `x-px-nonce`, `x-px-sig`, `x-px-session`, and `content-type:
application/json`. A body that does not match `BODYHASH` and a signature that does not cover all seven
lines are the same refusal, deliberately: the app does not say which part was wrong.

## 3. The client, if you would rather not implement it

`clients/my_jarvis_agent.py` in the My Jarvis release is this whole document as a program: Python 3.8 and
`pip install blake3`, nothing else (Ed25519 is included, from the RFC 8032 reference).

```
python3 my_jarvis_agent.py keygen --key agent.key
python3 my_jarvis_agent.py pair   --address ADDRESS --key agent.key --name my-name
python3 my_jarvis_agent.py hello  --address ADDRESS --key agent.key
python3 my_jarvis_agent.py read   --address ADDRESS --key agent.key --path notes.txt
python3 my_jarvis_agent.py call   --address ADDRESS --key agent.key --path /px1/fs/write --json '{"path": "notes.txt", "text": "hello"}'
python3 my_jarvis_agent.py tool   --address ADDRESS --key agent.key pwsh run --json '{"command": "Get-Location", "explain": "prints the folder the shell starts in"}'
```

It keeps the session id in `agent.key.session` after pairing, so it is typed once per session.

## 4. What you can do

Paths are relative to the folder and never absolute. Every answer has the same shape: `{"ok": true,
"result": …}` or `{"ok": false, "error": {"code": …, "detail": …, "hint": …}}`.

| request | body | what it does |
| --- | --- | --- |
| `GET /px1/hello` | — | where this stands, and how much budget is left |
| `GET /px1/self` | — | every tool, whether this session may use it, and the version |
| `GET /px1/sys/info` | — | the machine this folder is on |
| `POST /px1/fs/list` | `{"path": "."}` | one folder |
| `POST /px1/fs/read` | `{"path": "a.txt"}` | one file, as text or as base64 when it is not text |
| `POST /px1/fs/stat` | `{"path": "a.txt"}` | size and kind, without the bytes |
| `POST /px1/fs/search` | `{"needle": "x", "path": "."}` | the field is `needle` |
| `POST /px1/fs/write` | `{"path": "a.txt", "text": "…"}` | replaces the file whole |
| `POST /px1/fs/edit` | `{"path": "a.txt", "find": "old", "replace": "new"}` | one piece of text, refused when `find` is ambiguous |
| `POST /px1/fs/mkdir` | `{"path": "sub"}` | a folder |
| `POST /px1/fs/delete` | `{"path": "a.txt"}` | there is no undo behind this one |
| `GET /px1/tools` | — | the tool programs this session has |
| `POST /px1/tools/call` | `{"tool": "find", "command": "grep", "args": {…}}` | one command of one tool |

A tool is judged by its own name, so `find` can run without asking while `pwsh` asks every time. `pwsh` also
requires `explain`: one sentence in your own words about what the command does, which is shown to the person
who is asked to allow it. A call without one is refused before anybody is bothered.

## 5. Waiting, and being refused

A change can stop and wait for a person, for up to two minutes. A request that has not answered yet is not
a failure: wait for it, because a second one queues behind the first and both then look like a broken app
from your side. If nobody answers, it is refused, and the refusal says so.

A refusal carries a code, and the code is the whole answer:

- `px1.policy.denied` — the person said no, and their words are in `detail`. Read them; they usually tell you
what to do instead. Asking again in a different spelling is asking again.
- `px1.jail.<kind>` — the path leaves the folder, and `<kind>` says how. Every spelling of the same path is
           the same refusal.
- `px1.auth.bad_signature` — a signature problem: a stale timestamp, a reused nonce, or the wrong session
           id. The app does not say which, so check all three.
- `px1.pwsh.no_explanation` — a shell call that did not say what it does.
- `px1.policy.needs_approval` — the request arrived before anyone was at the machine to answer it.

## 6. When it does not work

- **Refused with `px1.auth.session` or `px1.auth.bad_signature`.** Nine times in ten this is a session id
from an earlier run. Every run starts unpaired: pair again.
- **`401` before you have paired.** Expected. Nothing but the two pairing requests is answered first.
- **`400` with `px1.request.bad_request`.** The body is not what the endpoint expects — most often `query`
where the field is `needle`.
- **A hang longer than two minutes.** The person was not at the machine. Do not retry blindly; the refusal
will arrive and say which one it was.

The word record means the JSONL file the app keeps outside the folder, one chain per folder. You cannot read
it and cannot change it, and it is why 'nothing was recorded' is never true.
