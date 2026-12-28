# DSH relay bridge

This DSH Host plugin accepts messages for active sessions through a local Windows named pipe. It delegates delivery to `agent.followup()` and reports the resulting session events. Model invocation and session history remain under DSH control.

## Contract

Protocol: newline-delimited JSON-RPC 2.0 on

```text
\\.\pipe\dsh-relay-<instanceId>
```

Every request must carry a top-level token:

```json
{ "jsonrpc": "2.0", "id": 1, "method": "health", "params": {}, "auth": { "token": "..." } }
```

HTTP is not enabled in this version.

## Discovery

Default directory:

```text
%USERPROFILE%\.dsh\run\dsh-relay\
```

Override with `DSH_RELAY_DISCOVERY_DIR`.  
Bridge writes `<instanceId>.json` atomically and removes it on unload.

## Token

Priority:

```text
1. DSH_RELAY_TOKEN
2. DSH_RELAY_TOKEN_FILE
3. %USERPROFILE%\.dsh\relay\token
```

If none exists, the bridge creates a 32-byte random token in file 3.  
The discovery file names the auth source; it never contains the token value.

## Logs

```text
DSH_RELAY_LOG_DIR
%USERPROFILE%\.dsh\relay\logs
```

Full request text and post-baseline session events are written per request.  
stdout is not used by the plugin.

## Environment

| Variable | Purpose |
|---|---|
| `DSH_RELAY_INSTANCE` | Stable instance id; default `desktop-<pid>` |
| `DSH_RELAY_TOKEN` | Inline token |
| `DSH_RELAY_TOKEN_FILE` | Token file path |
| `DSH_RELAY_DISCOVERY_DIR` | Discovery directory |
| `DSH_RELAY_LOG_DIR` | Log directory |
| `DSH_RELAY_HOME` | Base relay directory; default `%USERPROFILE%\.dsh\relay` |

`DSH_HOME` is honored when set; otherwise `%USERPROFILE%\.dsh` is used.

## Methods

```text
health
sessions.list
sessions.status
requests.create
requests.get
requests.abort
```

`requests.create` injects with `agent.followup()` only when the target Agent is
idle and its inbox has no pending input. While running or while the Agent inbox has pending input, `onBusy=reject`
returns `SESSION_BUSY`; `onBusy=queue` waits in a per-session FIFO until both
the Agent is idle and pending input is empty.

`requests.create.params.timeoutMs` defaults to `300000`; timeout marks the
request `timeout`, writes collected output, and does not cancel the session.

`requests.get` and `sessions.status` accept `maxSummaryChars` (default `2000`).

## Errors

All business failures are JSON-RPC errors with the stable code at
`error.data.code`:

```json
{
  "jsonrpc": "2.0",
  "id": 1,
  "error": {
    "code": -32000,
    "message": "session session-1 is running",
    "data": { "code": "SESSION_BUSY" }
  }
}
```

Codes include `UNAUTHORIZED`, `INVALID_REQUEST`, `SESSION_NOT_FOUND`,
`SESSION_BUSY`, `REQUEST_UNKNOWN`, `PAYLOAD_TOO_LARGE`, `UNSUPPORTED_PROTOCOL`.

## Self-test

List discovery files:

```powershell
Get-ChildItem "$env:USERPROFILE\.dsh\run\dsh-relay" -Filter *.json
```

The example below reads the token directly from the default file. Replace `<instance>` with the target instance identifier.

Call `health` over the pipe (Node 24, no dependencies):

```powershell
node -e "const n=require('node:net'),f=require('node:fs'),p=require('node:os');const id=JSON.parse(f.readFileSync(process.argv[1],'utf8'));const t=f.readFileSync(process.argv[2],'utf8').trim();const s=n.connect(id.endpoint,()=>{s.write(JSON.stringify({jsonrpc:'2.0',id:1,method:'health',params:{},auth:{token:t}})+'\n')});s.on('data',d=>{console.log(d.toString());s.end()})" "$env:USERPROFILE\.dsh\run\dsh-relay\<instance>.json" "$env:USERPROFILE\.dsh\relay\token"
```

The expected response contains:

```json
{"jsonrpc":"2.0","id":1,"result":{"ok":true,"protocol":1,"bridgeVersion":"1.0.2","instanceId":"..."}}
```

## Discovery file lifecycle

On startup the bridge removes stale `*.json` descriptors whose PID is no
longer alive. Each active instance has a separate descriptor.

## Scope

Live sessions only. Archived and closed sessions are not listed, and the bridge
does not resume them. It does not commit, push, retry, call an LLM, or simulate
keyboard/mouse input.
