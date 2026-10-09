# Capturing a session

Two kinds of capture, for two purposes:

- **The game stream**, recorded by Hydra itself: every byte the game sent and every line sent
  to it, replayable through the parser. This is what bugs are reproduced from and what test
  fixtures are cut from.
- **The login on the wire**, captured with TShark: the TLS handshake with
  `eaccess.play.net`, for checking what Hydra's login actually sends and negotiates.

---

## 1. Recording the game stream

### With `hydra login`

```powershell
hydra login <character> [--account <account>] [--game <code>]
```

Logs one character in and prints the raw stream, tags and all. Each typed line is sent as a
command. Everything, both directions, is recorded to `logs/<date>/<character>-<stamp>.bytes`,
with a small `.log` beside it holding lifecycle and errors (things that are not on the wire).
Ctrl-C sends `quit` and waits for the game to close the connection; a second Ctrl-C drops it.

### From the windows (`hydra`, `hydra gui`, `hydra serve`) or `hydra play`

Each session records its stream to the same place when **Record sessions** is on (the
*Window* page of the settings menu). It is on in a development build and off in a release
build until switched. `HYDRA_RECORD=1` or `HYDRA_RECORD=0` overrides the switch for a run from
the terminal.

### Where it goes

| Variable | Controls | Default |
|---|---|---|
| `HYDRA_LOG_DIR` | where logs are written | `./logs` |
| `HYDRA_LOG_LINES` | writes before a file rolls to the next part | 30,000 |
| `HYDRA_LOG_TIMESTAMPS` | stamp the `.bytes` file | off |

The account name and the launch key are redacted before anything is written. The file still
holds character names and private play: `/logs/` and `*.bytes` are gitignored, and a recording
is never committed whole.

### Reading it back

```powershell
hydra replay <file.bytes> [--summary | --text]
```

Runs the recording through the parser and prints one frame per line, then a summary of frame
kinds and unknown tags. `--text` prints what `hydra play` would have shown; `--summary` the
summary alone. A Lich `logxml` `.xml` file has the same framing and replays the same way.

### Turning it into a fixture

A bug seen in live play becomes a replay fixture before it is fixed ([rules.md](rules.md)).
Cut the smallest excerpt that shows it, scrub names and anything private, and put it in the
crate's `tests/fixtures`. Keep the bytes as recorded: chunk boundaries and all.

---

## 2. Capturing the login on the wire

Needs TShark (Wireshark's command line) and Npcap, with the Wireshark folder on `PATH`.

### Capture

```powershell
tshark -D                      # list interfaces; note the number for your NIC
tshark -i <N> -f "port 7910 or port 7900" -w capture\eaccess.pcapng
```

Start the capture, run `hydra login <character>`, and stop with Ctrl+C once the game
connects.

> **Filter on port, not host.** A host filter resolves the name once, at start.
> `eaccess.play.net` is a load balancer that answers on more than one address, so a
> name-based filter can miss the connection and produce an empty file. eAccess uses **:7910
> (TLS)** and **:7900 (cleartext)**; a port filter catches either, whichever address
> answers, and records nothing else.
>
> **Check the interface first.** `Find-NetRoute -RemoteIPAddress <address>` names the adapter
> the traffic will use; a VPN going up or down changes it. A capture on the wrong interface
> yields 0 packets: `tshark -r <file> | Measure-Object -Line` confirms the file is not empty
> before anything is read into a blank result.

### What the client sent: SNI

```powershell
tshark -r capture\eaccess.pcapng `
  -Y "tls.handshake.type == 1" `
  -T fields -e tls.handshake.extensions_server_name
```

Blank means no server name was sent.

### What was negotiated: TLS version and cipher

```powershell
tshark -r capture\eaccess.pcapng `
  -Y "tls.handshake.type == 2" `
  -T fields -e tls.handshake.version -e tls.handshake.ciphersuite
```

`eaccess.play.net` negotiates TLS 1.2 with a static-RSA cipher (`0x009c`,
AES128-GCM-SHA256); see [eaccess-spec.md](eaccess-spec.md). A different answer means the
server has changed.

### What the capture cannot show

The exchange after the handshake is encrypted. The commands and responses themselves
(`K`, `A`, `M`, `F`, `G`, `P`, `C`, `L`) are described in [eaccess-spec.md](eaccess-spec.md);
Hydra reports each stage of its login as it goes (`[login] ...` on the terminal).

---

## Safety

- A login capture holds a real, if encrypted, login. Treat it as sensitive, keep it out of
  the repository, and delete it once it has been read.
- Use a free-to-play test account rather than a main account where you can.
