# eAccess login

How a GemStone IV client gets from an account and password to a live game socket. It covers
the eAccess (SGE) protocol on `eaccess.play.net:7910`, the HTTPS web-login fallback on
`www.play.net`, and the handshake on the game socket. Everything after that handshake, from
`<mode id="GAME"/>` on, is the game stream: see [wrayth-protocol.md](wrayth-protocol.md).

Hydra's implementation is in `crates/hydra-net/src/eaccess/` (the SGE exchange, the
certificate pin, the game connect) and `crates/hydra-net/src/gemstone/` (the endpoint table,
the web login, the WebSocket shim).

All credentials, keys and account names in this document are synthetic.

---

## 1. Overview

```
TCP connect eaccess.play.net:7910     (bounded connect)
TLS handshake                         (TLS 1.2, static RSA, no SNI, self-signed cert, pinned)
  -> K                                32-byte hash key
  -> A  <account> <hashed password>   authenticate
  -> M                                list of game codes
  -> F  <game code>                   entitlement
  -> G  <game code>                   select the game (response not needed)
  -> P  <game code>                   pricing (response not needed)
  -> C                                character list -> character code
  -> L  <char code> STORM             KEY=..., GAMEHOST=..., GAMEPORT=...
close the eAccess socket

TCP connect GAMEHOST:GAMEPORT         (plain TCP, not TLS)
  -> <KEY>\n
  -> /FE:WRAYTH /VERSION:saga-0.10.4 /P:SAGA /XML\n
  -> <c>\n, ~300 ms, <c>\n
game stream begins: <mode id="GAME"/>
```

Rules that hold throughout:

- The command order is strict. `G` and `P` must be sent even though nothing in their
  responses is needed.
- `F` sets the game-selection context. `G`, `P` and `C` apply to the code last given to `F`.
- The eAccess connection is single-use. It is closed after `L` (or on any failure), and a
  second game code needs a second login.
- Every response begins with the letter of the command it answers, followed by a tab. Check
  that letter before reading any field (§4.1).

---

## 2. Connection and TLS

### 2.1 Endpoint and timeouts

| Item | Value |
|---|---|
| Host | `eaccess.play.net` |
| Port | `7910`, TLS over TCP |
| Read buffer | 8192 bytes; the largest response seen is 731 bytes (`G`) |
| TCP connect bound | 5 s |
| TLS handshake bound | 10 s |
| Per-response bound | 10 s for each command's answer |

The host sits on AWS and has resolved to more than one address (for example `3.22.54.28`
and `18.118.231.211`). Do not hard-code an address.

The connect bound matters. When the login service is down, the SYN is often dropped
silently with no RST. Without a bound, the connect waits for the OS timeout (about 75 s on
Linux). Every later step also needs its own deadline: a server that accepts a command and
never answers otherwise hangs the login with no indication of where.

### 2.2 TLS parameters

Measured from packet captures of working logins:

| Property | Value |
|---|---|
| Version | TLS 1.2 (`0x0303`) |
| Cipher suite | `0x009c`, `TLS_RSA_WITH_AES_128_GCM_SHA256`: static RSA key exchange, no forward secrecy |
| SNI | none. The ClientHello extension list is `65281,11,10,35,22,23,49,13,43,45,51,27`; type 0 (`server_name`) is absent |
| Certificate | self-signed, no chain of trust |
| Hostname check | none possible, with no SNI and no chain |

Consequences for a Rust client:

- **rustls cannot be used.** It does not implement static-RSA key exchange, so it cannot
  negotiate `0x009c`, and it has no supported way to omit SNI. Hydra uses `native-tls`
  (SChannel on Windows, Security.framework on macOS, OpenSSL elsewhere; OpenSSL is vendored
  on Linux and Android).
- The connector is built with `use_sni(false)`, `danger_accept_invalid_certs(true)` and
  `danger_accept_invalid_hostnames(true)`. All three are required. Sending no SNI also
  matters because the host is behind a load balancer that could route on it; no SNI is the
  known-good path.
- Turning verification off is safe only because the certificate pin (§2.3) replaces it. The
  unpinned connect is not reachable from outside `hydra-net`.
- When checking a capture for SNI, query the ClientHello's extension type list. Testing the
  `server_name` field for emptiness gives a false "present", because the query returns an
  empty string either way.

### 2.3 The certificate pin

The server's certificate cannot be verified, so it is pinned on first use:

- The pin file is `simu.pem` in Hydra's data directory, stored as PEM (64-character base64
  lines, LF endings).
- **First use:** no pin file exists. The certificate the server presents is written there,
  and the login continues. The first connection on a machine is therefore trusted blindly,
  and the login output says so.
- **Later logins:** the presented certificate must match the pin **before any byte of the
  conversation is sent**. The password crosses this connection at `A`.
- **Comparison is on DER bytes**, not PEM text. The file is decoded line by line with
  whitespace trimmed, so CRLF line endings or trailing spaces added by an editor do not
  break the match. A text comparison would fail forever after a line-ending change.
- **A mismatch is fatal, and the file is left as it was.** The error names the file and
  says that deleting it trusts the new certificate on the next login. Re-pinning silently
  would let anyone who intercepts one connection install a permanent pin, and would send
  that session's password through them. A fatal error also stops the retry loop and the
  web-login fallback, so the password is not resent on the strength of a failed check.
- An unreadable or malformed pin file, or a first-use pin that cannot be written, is also
  fatal. Carrying on would make every login a first use, which is no pin at all.

The PEM armour is parsed by hand because `native-tls`'s `Certificate::from_pem` is a stub
on iOS.

---

## 3. Framing and the password hash

### 3.1 Requests

Each command is one line: the command letter, tab-separated arguments, and a single `\n`.

```
K\n
A\t<ACCOUNT>\t<hashed password bytes>\n
M\n
F\tGS3\n
G\tGS3\n
P\tGS3\n
C\n
L\tW_<ACCOUNT>_000\tSTORM\n
```

- **LF only, exactly one.** Never `\r\n`, never `\n\n`. An extra newline desynchronises the
  exchange.
- **One command is one write.** Write the command and its newline in a single `write_all`,
  so it goes out as one TLS record. The server does not reassemble a command split across
  records. The symptom is a generic rejection at `A`, which points at the credentials rather
  than the framing.
- Set `TCP_NODELAY`. The protocol is many small writes, and Nagle can delay or coalesce
  them.

### 3.2 Responses

**No response carries a terminator.** Not `\n`, not `\r\n`. Each response is a bare
tab-delimited record. Observed responses from one full login:

| Cmd | Length | Shape |
|---|---:|---|
| `K` | 32 | 32 random bytes, not printable ASCII (it can include `0x7F`) |
| `A` | 83 | `A\t<ACCOUNT>\tKEY\t<32 hex digits>\t<account holder's name>` |
| `M` | 251 | `M\t<code>\t<name>` repeated, 11 games |
| `F` | 9 | `F\tPREMIUM` |
| `G` | 731 | `G\t<name>\t<tier>\t0\t\t` then tab-separated `KEY=VALUE` pairs |
| `P` | 32 | `P\tGS3\t1495\tGS3.EC\t250\tGS3.P\t2500` |
| `C` | 48 | `C\t<n>\t<n>\t<n>\t<n>\t<char code>\t<CharName>` |
| `L` | 164 | `L\tOK\tUPPORT=...\tGAME=...\tGAMEHOST=...\tGAMEPORT=...\tKEY=...` |

So framing is by read, not by delimiter. Hydra does one read per response (up to 8192
bytes) and dispatches on the leading command letter. Length is no guide: responses range
from 9 to 731 bytes depending on content. A response split across two TCP reads has not
been observed; a client that does one read per response assumes it does not happen.

Trimming whitespace from text responses (everything except `K`) is harmless and Hydra does
it. Never trim `K` (§4.2).

### 3.3 The password hash

The password is obfuscated against the `K` key, byte by byte:

```
out[i] = ((password[i] - 32) XOR key[i]) + 32
```

- **Positional.** Password byte `i` pairs with key byte `i`. The key does not repeat or
  wrap.
- **The password may not be longer than the key** (32 bytes). Refuse it before any write.
  Iterating with `zip` would stop silently at the shorter of the two and send a wrong
  password.
- **Compute in `i32`, not `u8`.** The result ranges from -224 to 287. Of the 65,536 possible
  (password byte, key byte) pairs, 14,336 fall outside `0..=255`: 7,168 above and 7,168
  below. `u8` arithmetic wraps in release builds and panics in debug.
- **Refuse out-of-range results; do not mask them.** No client is known to have sent such a
  byte, so the server's response to one has never been observed. Masking with `& 0xFF`
  would send bytes the server has never been seen to accept. Because the key is new on
  every login, a password with high bytes passes with some keys and fails with others. Hydra
  treats this case as transient (the next attempt draws a new key, and the web login takes
  the password as typed). A password longer than the key is fatal.
- **The result is raw bytes, not text.** Values above 127 are routine. Build the whole `A`
  line as `Vec<u8>`. A Rust `String` would UTF-8-encode 145 as `0xC2 0x91`, and
  `from_utf8_lossy` would turn every byte above `0x7F` into U+FFFD. Either way the login
  fails as a wrong password.
- Hydra hashes the UTF-8 bytes of the password. Whether the server accepts characters
  outside printable ASCII in passwords at all is unknown.

Test vector:

```
password = "P@ssw0rd!"
key      = "ABCDEFGHIJKLMNOPQRSTUVWXYZ012345"
result   = [145, 130, 48, 55, 50, 118, 53, 44, 104]
```

The error for an out-of-range byte names only its index. The key byte and the result
together recover the password byte, so neither is printed.

---

## 4. The commands

### 4.1 The echo check

Every response starts with its command's letter and a tab (`A\t`, `M\t`, `F\t`, ...).
Check it before reading any field. If the letter is wrong, the read and write streams are
out of step and nothing parsed after that point means anything. Without this check, a
positional read such as `split('\t').nth(2)` turns a refused command into a
plausible-looking field value, and the login fails several commands later with an error
that names the wrong cause.

A response that fails the echo check may be any other response, including `A`'s, which
carries the session key, the account name and the holder's name. Redact it before quoting
it in an error.

### 4.2 `K`: hash key

- **Send:** `K\n`
- **Receive:** 32 bytes of random binary. No terminator.

**Use the key whole. Never trim it.** `0x09`, `0x0A`, `0x0D` and `0x20` are ordinary key
bytes. A key that starts with one is about one login in 64. Trimming shifts every XOR index
by one, which sends a wrong password: the server answers `PASSWORD` and the account takes a
bad-password strike, with nothing else going wrong.

Read `K` as bytes, not through a UTF-8 conversion, which could alter it. Hydra refuses a
reply that is not exactly 32 bytes (`MALFORMED_K_RESPONSE`) as transient: a short read
belongs to this attempt, not the account.

### 4.3 `A`: authenticate

- **Send:** `A\t<ACCOUNT>\t<hashed password>\n`, as raw bytes (§3.3).
- **Success:** `A\t<ACCOUNT>\tKEY\t<session key>\t<account holder's name>`

The session key in the `A` response is not used. The key that opens the game comes from
`L`.

Test for success by finding a `\tKEY\t` field, or parse positionally. Do not use a pattern
that requires another field after the session key: if the server ever dropped the holder's
name, such a pattern would read a successful login as a failure. And a failure path that
reports the "last field" would then log the session key.

**Rejection.** Without `\tKEY\t`, the response is a rejection. The server's rejection tokens
are `REJECT`, `NORECORD`, `INVALID` and `PASSWORD`, matched as substrings. Match without
regard to case: the server has been seen to send mixed case (`NoRecord`). Two cases follow:

| The response | Means | Verdict |
|---|---|---|
| contains a known token | the credentials are wrong | fatal: a retry adds another strike and could lock the account |
| anything else | unknown: a garbled reply, a truncated fragment, an intercept page | transient: stopping would strand a session whose credentials are good |

Log the recognised token. Do not log the body of an unrecognised reply, only its length: it
is the case most likely to contain something unexpected, such as a WAF page.

### 4.4 `M`: game list

- **Send:** `M\n`
- **Receive:** `M\t<CODE1>\t<NAME1>\t<CODE2>\t<NAME2>...`

`M` is authoritative: it lists exactly the game codes the server accepts for this account. Use it as
a guard: **refuse a code `M` does not list, and make that refusal fatal.** The server
gives no other warning (§4.5).

### 4.5 Game codes are case-sensitive

`M` lists codes in upper case (`GS3`, `GST`, `GSF`, `DR`, ...). A lower-case code is not
recognised, **but the server does not say so where it is used.** Observed with `gs3`:

| Command | Sent | Received | What it looked like |
|---|---|---|---|
| `F` | `F\tgs3` | `F\tPREMIUM` | fine; but the answer is about the account's **default** instance, not the one asked for |
| `G` | `G\tgs3` | `X\tPROBLEM` | not a `G` response at all |
| `C` | `C` | `C\t1\t16\t1\t1\t...` | fine |
| `L` | `L\t<code>\tSTORM` | `L\tPROBLEM\t3` | a launch failure |

Only `L` fails loudly, and it names the wrong cause. The `L` request bytes are correct
throughout, so comparing them byte by byte against a working login finds nothing. The two
guards that prevent this are checking the code against `M` and the echo check on every
response (§4.1).

Normalise case where the user enters the code (config, command line), where they can be
told. Keep the protocol layer a faithful record of what was asked for.

### 4.6 `F`: entitlement

- **Send:** `F\t<code>\n`
- **Receive:** `F\t<tier>`, for example `F\tPREMIUM`.

Success is any of `NORMAL`, `PREMIUM`, `TRIAL`, `INTERNAL`, `FREE` in the response. Anything
else means no entitlement, which is account state: fatal. The fix is a subscription, not
another login.

`NEW_TO_GAME` means the account holds no character on that instance. It is acceptable only
when entering the character generator (§4.9). Treating it as a failure there would block
character creation on every instance the account does not already play.

`F` does not echo the game code back, only the tier.

### 4.7 `G` and `P`

- **Send:** `G\t<code>\n`, then `P\t<code>\n`.
- **Receive:** `G\t<name>\t<tier>\t0\t\t<KEY=VALUE pairs>`; `P\t<code>\t<price fields>`.

`G` selects the game. `C`, and so `L`, depend on it having succeeded. `P` returns pricing.
Neither response is needed, but both commands must be sent.

Removing `P` from the exchange has been tested: it changes nothing about which instance is
selected. One `P` response, asked about `GST`, came back under the code `GSX` with GST's
pricing. That is unexplained, and harmless since nothing reads it. Hydra logs `P`'s
response so a recurrence is visible.

`G`'s echoed fields name the game, but checking that the selected instance is the one asked
for would need a comparison of `G`'s fields with the requested code. Hydra does not make
that comparison; the echo check covers the command letter only.

### 4.8 `C`: character list

- **Send:** `C\n`
- **Receive:** `C\t<n1>\t<n2>\t<n3>\t<n4>\t<code>\t<Name>[\t<code>\t<Name>]...`

Four counts, then code/name pairs from field 5.

- An account with no characters answers `C\t0\t0\t0\t0` with no pairs. That is zero
  characters, not an error.
- Names can contain unusual characters (a name like `Foo^Bar` must resolve). Split on tabs
  only.
- Character codes have the shape `W_<ACCOUNT>_<SLOT>`, for example `W_TESTUSER_000`. A code
  contains the account name, so redact it in logs (keep `W_` and the slot). Take the slot
  from the end, since an account name can contain `_`.
- Hydra matches the name ASCII-case-insensitively. A character missing from the list is
  fatal: retrying a mistyped name every 30 seconds would send the password to the server
  indefinitely.
- A character literally named `New` must resolve to its own code. Code `0` (the character
  generator) is chosen only on explicit request.

**The `C` header is a diagnostic, not an instance identifier.** `n2` is the maximum
character slots, and it reflects the account's **entitlement**, not which instance was
selected. For example, an account with both Premium and Shattered entitlements reports 16
on a correct `GS3` login. A slot count that differs from a previous login **on the same
account and code** is a real signal that something changed. A bare count proves nothing.
Logging it on every login is still useful for that comparison.

### 4.9 `L`: launch

- **Send:** `L\t<char code>\tSTORM\n`. The literal `STORM` is always sent.
- **Success:** `L\tOK\t<KEY=VALUE>\t<KEY=VALUE>...`
- **Failure:** `L\tPROBLEM\t<n>`

Rules:

1. **The success guard is `L\tOK`, never just `L\t`.** `L\tPROBLEM\t1` also starts with
   `L\t`. A loose guard parses a refusal into a garbage launch payload.
2. **Split each field on the first `=` only** (`splitn(2, '=')`). A value containing `=`
   must survive whole: `KEY=a=b` is `key = "a=b"`.
3. Key names are upper case on the wire.
4. Trim the response before parsing. No terminator has been seen, but a trailing newline on
   `KEY` would otherwise be sent to the game server as part of the key.

**Launch fields.** `UPPORT`, `GAME`, `GAMECODE`, `FULLGAMENAME`, `GAMEFILE`, `GAMEHOST`,
`GAMEPORT`, `KEY`. A client needs only `GAMEHOST`, `GAMEPORT` and `KEY`. The others tell the
publisher's launcher which program to start. Hydra requires all three and refuses the
launch if one is missing or `GAMEPORT` is not a valid port (1 to 65535).

`GAMECODE` is the server's **family** code: a `GS3` login returns `GAMECODE=GS`, not `GS3`.
Anything comparing it with the requested code must expect the shorter form.

**`PROBLEM` sub-codes:**

| `n` | Meaning | Retry? |
|---:|---|---|
| 1 | The account's access level does not allow this instance (a lapsed or missing subscription), or the account service timed out. During character creation, a subscription or trial is required. | No. Account state. |
| 2 | The server has no STORM launch entry for this game's configuration. Server-side. | No. |
| 3 | The server has no configuration for the selected game. Server-side. | No. |
| 4 | The account service failed while assigning the character. | Yes. Transient. |

An unrecognised sub-code is treated as transient. When `L` refuses with 3, check first that
the game code was listed by `M` and that every response echoed its own command letter: a
rejected `G` leaves the session on an instance the server cannot launch, which produces
exactly this code.

**The character generator.** `L\t0\tSTORM` enters character creation. Its success response
can omit `GAMEHOST` and `GAMEPORT`: `L\tOK\tKEY=abc` is a valid success there. Hydra does not
use the generator and so requires both fields; a client that supports it must treat them as
optional.

The eAccess socket is closed after `L`, on success or failure.

### 4.10 Other commands

`N\t<code>\n` asks whether a game supports the Storm/Wrayth front end; the response contains
`STORM` if it does. It is used to enumerate every game and character on an account:
`M`, then for each game `N`, `F`, `G`, `P`, `C`. Hydra does not enumerate this way.

The server answers further commands that a single-character login does not need.

---

## 5. The game connection

### 5.1 Host and port spellings

The server has moved game endpoints over time, and older and newer spellings of the same
servers exist:

| Legacy | Current |
|---|---|
| `gs-plat.simutronics.net:10121` | `storm.gs4.game.play.net:10124` |
| `gs3.simutronics.net:4900` | `storm.gs4.game.play.net:10024` |
| `gs4.simutronics.net:10321` | `storm.gs4.game.play.net:10324` |
| `prime.dr.game.play.net:4901` | `dr.simutronics.net:11024` |

Hydra connects to exactly the host and port `L` names. Only if that connect fails does it
look up the other spelling and try once more. Rewriting the server's answer up front would
prefer a hard-coded table over the live service; as a fallback the table can only help, and
if the legacy names are retired it simply never fires. Whether `L` still returns legacy
names is not known, so the lookup is symmetric: each spelling maps to the other.

- Match **host and port together**, exactly. `storm.gs4.game.play.net` appears three times;
  only the port tells the servers apart. No prefix or suffix matching.
- Retry only the connect. Once bytes have been exchanged the key is spent; it is single-use,
  and sending it to a second server would waste it.
- If both fail, report the first failure. That is the host the login named.

Expect this table to need updating. It exists because endpoints change.

### 5.2 The WebSocket shim

Some networks allow only ports 80 and 443. When neither spelling connects, Hydra tries the
game stream through play.net's WebSocket-to-TCP shim, as the browser client does:

- URL: `wss://<shim host>/shim/<GAMEPORT>`, on port 443. The game port is in the path.
- Shim host, by case-insensitive substring of `GAMEHOST`, first match wins: `gs` or
  `chimera` -> `chimera.play.net`; `dr` or `hydra` -> `hydra.play.net`; otherwise
  `GAMEHOST` unchanged.
- Headers: `Sec-WebSocket-Protocol: websocket_shim-protocol`, `Origin: https://<shim host>`,
  and a browser-like `User-Agent`. The server must agree to the subprotocol.
- TLS is ordinary and fully verified, with SNI: the shim hosts share play.net's certificate.
- Once open, the bytes are the same stream: the same key, banner and `<c>` lines, each sent
  as one text message. Inbound text and binary messages are both game bytes.
- Hydra bounds the TLS handshake plus upgrade at 10 s, and the closing handshake at 2 s.

### 5.3 The handshake

The game socket is plain TCP. Send, each as one write:

```
<KEY>\n
/FE:WRAYTH /VERSION:saga-0.10.4 /P:SAGA /XML\n
<c>\n
(about 300 ms)
<c>\n
```

- **The banner selects the feed.** `/FE:WRAYTH` with a current version makes the server send
  the extended feed: `<pulse>`, `<exposeContainer>`, `<inventoryManager>`.
  `/VERSION:saga-0.10.4 /P:SAGA` names the newest client the game knows, so a feed the game
  adds for that client (`<egMerchant>`) is not withheld. The server echoes the version back as
  `<settingsInfo client='...' .../>`. There is no other negotiation. An older banner
  (`/FE:STORMFRONT /VERSION:1.0.1.26`) gets a reduced feed. With a wrong banner the server does
  not enable XML at all.
- **LF line endings work.** CRLF is also accepted.
- **Trim the key first.** Appending `\n` to a key that already ends in a newline sends two.
- **The two `<c>` lines are not needed to log in, but are needed to play.** Tested both
  ways against the live server:

  | `<c>` sent | Result |
  |---|---|
  | yes | 2,347 bytes: `<mode id="GAME"/>`, the welcome line, the room, exits, inventory, `<exposeContainer>` |
  | no | 163 bytes: `<mode id="GAME"/>`, `<playerID>`, `<settingsInfo>`, then nothing |

  Without them the session connects but never receives the room or inventory. Whether the
  300 ms gap matters, as against the two lines being present, is untested.
- Some clients send a bare empty line after the banner. Whether that matters is untested;
  Hydra does not send it and logs in.
- Do not put a buffered writer around the socket during the handshake. If the key, banner
  and `<c>` lines sit in a buffer, the login hangs.

After the handshake the game stream begins at `<mode id="GAME"/>`; see
[wrayth-protocol.md](wrayth-protocol.md).

### 5.4 After the handshake

- The session is usable once `<playerID>` arrives. A connection that never receives it is
  refused or stuck, not quiet; a watchdog of about 90 s distinguishes the two.
- An invalid or expired key is reported as **plain text** on the game socket (an
  invalid-login-key message, or a request to log in again through the website), not as a
  markup element. Either message before `<playerID>` means the key is dead and the socket
  should be closed.

### 5.5 Socket options

Hydra sets on the game socket: `TCP_NODELAY`; TCP keepalive at 30 s idle and 30 s between
probes (to stay ahead of load balancers and NATs that drop idle connections); and on Linux
and Android, `TCP_USER_TIMEOUT` of 120 s, so unacknowledged sends fail in two minutes rather
than after the kernel's default of about 15. The eAccess socket gets only `TCP_NODELAY`: it
lives for a few seconds and every read is already bounded.

---

## 6. Web login

When `eaccess.play.net:7910` is unreachable, the website login and the browser client
usually still work. Logging in through `https://www.play.net` produces the same thing as
`L`: a game host, a port and a one-shot key.

There is no cleartext fallback. Port 7900 is the legacy unencrypted SGE port. During a
7910 outage it accepted TCP connections but did not send a usable `K` response for
GemStone, though it did at times work for DragonRealms. A TCP accept alone proves nothing.
Any health check of an auth endpoint must check for a protocol response.

### 6.1 How it differs from eAccess

| | eAccess | Web login |
|---|---|---|
| Password | hashed against the `K` key | sent as a plain form field; security rests on TLS |
| TLS | 1.2, static RSA, self-signed, pinned | TLS 1.3, valid chain, ordinary verification |
| Character list | `C` command | scraped from HTML |
| Success signal | response fields | the **path** a redirect points at |

None of eAccess's TLS weakenings apply to `www.play.net`.

### 6.2 Instances

The web flow has its own game codes. GemStone Prime is `GS3` over eAccess but **`GS4`** on
the web; the web layer does not accept `GS3`. Each instance has its own character-list page
and a pinned launch host and port:

| eAccess code | Web code | Family | Character list | Launch host | Port |
|---|---|---|---|---|---:|
| `GS3` | `GS4` | `gs4` | `/gs4/play/home.asp` | `storm.gs4.game.play.net` | 10024 |
| `GST` | `GST` | `gs4` | `/gs4/play/play_test.asp` | `chimera.simutronics.com` | 10624 |
| `GSF` | `GSF` | `gs4` | `/gs4/play/playf.asp` | `storm.gs4.game.play.net` | 10324 |

The character-list page cannot be derived from the family: a Shattered character appears on
`playf.asp` and not at all on Prime's `home.asp`. A code with no row is refused, not passed
through.

For DragonRealms, the Test instance (`DRT`) launches on `hydra.simutronics.com:11624`. The
launch hosts for `DRX` and `DRF` are unconfirmed. GemStone Platinum (`GSX`) is retired.

### 6.3 Requirements that a browser capture hides

- **A browser-like `User-Agent` on every request**, including the first. The site's WAF
  returns a bare HTTP 500 for default client agents (`reqwest`'s, Ruby's). Hydra sends:
  ```
  Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36
  ```
- **A session cookie before the login POST.** `GET /<family>/signin_needed.asp` first.
  Posting `login.asp` without the cookie returns a bare 500. The cookie must accompany every
  later request, across `/gs4/...`, `/includes/common/login/...`,
  `/includes/common/play/...` and `/playdotnet/account/...`.
- **Redirects must not be followed automatically.** The redirect target is the signal, and
  the last one carries the launch key. A client that follows redirects fetches the final URL
  and loses the answer. With `reqwest`, use `redirect::Policy::none()`.
- The site serves gzip-compressed HTML.

Hydra bounds each connect at 5 s and each request at 15 s.

### 6.4 The sequence

1. **`GET https://www.play.net/<family>/signin_needed.asp`** to get the session cookie.

2. **`POST /includes/common/login/login.asp`** with the form:

   | Field | Value |
   |---|---|
   | `return_okay_page` | `/<family>/play/home.asp` |
   | `return_error_page` | `/<family>/login_error.asp` |
   | `remember_account` | empty |
   | `remember_password` | empty |
   | `account_name` | the account |
   | `account_password` | the password, in the clear |
   | `submit` | `Login` |

3. **Classify the redirect's `Location` path**, ignoring any query string:
   - the error page: credentials rejected (fatal). A wrong password and an unknown account
     differ only in the query string.
   - the okay page: authenticated.
   - `/playdotnet/account/security_qa.asp`: **also authenticated.** Accounts that never set
     a security question land here, already fully logged in. Treating it as a failure would
     lock out all of them.
   - anything else: unexpected (transient).

4. **`GET` the instance's character-list page.** Check the status before the body:
   - A redirect to `/<family>/play/subscription_needed.asp`, or to
     `/<family>/play/subscription_to_<something>_needed.asp`, means no subscription for this
     instance. The path varies by instance, so match the shape.
   - Any other non-200 is unexpected (transient). Scraping a 503 body would find no
     character and report a missing character, which is fatal.

5. **Scrape the character code.** The markup:
   ```html
   <input type=radio name="charID" id="W_TESTUSER_000" value="W_TESTUSER_000" checked  >
   <label for="W_TESTUSER_000"><span class="normS1">Testchar</span></label><br>
   ```
   The code and the name are in two elements tied by `for`. Match the trimmed name without
   regard to case. This is the most fragile step of either login path: a markup change
   matches nothing and looks exactly like a missing character. Report which characters were
   found when the wanted one was not.

6. **`POST /includes/common/play/goplay2.asp`** with the form:

   | Field | Value |
   |---|---|
   | `charID` | the scraped code |
   | `NEWCHARSUB` | `TRUE` |
   | `managesub` | `0` |
   | `gameName` | the family (`gs4`) |
   | `instanceID` | `0` |
   | `game` | the **web** game code |
   | `frontend` | `web` |

7. **Follow the redirect chain by hand, at most 5 hops.** The observed chain is
   `goplay2.asp` -> `playing_web.asp` -> `goplay_web.asp` -> the launch URL.
   - A relative `Location` is resolved against `https://www.play.net/` and followed. Check
     the resolved URL again: `//other.example/x` is relative in form but names another host.
   - An absolute `Location` ends the chain. It must be exactly
     `https://www.play.net/play/home.asp?...`: scheme `https`, default port, no user info.
     A plain `http://` target is a downgrade and is refused, not requested.
   - **The launch URL is never fetched.** Fetching it could spend the one-time key.
   - Every hop that leaves `https://www.play.net` is refused (transient).

8. **Read the launch URL's query:** `host`, `port`, `key`.
   - A repeated `host`, `port` or `key` is refused. Otherwise a smuggled second value could
     override the real one. Read all query pairs; an API that returns the first match hides
     the duplicate.
   - A missing or blank value is refused.
   - `host` and `port` must equal the instance's pinned pair (§6.2) exactly.
   - Values are form-decoded (`+` is a space, `%XX` a byte).

The URL carries the launch key, so it is never logged.

### 6.5 When to fall back

Hydra tries eAccess first, because it is the full protocol (it lists instances and
characters directly, with no scraping). It falls back to web login only when the eAccess
failure is **transient**:

| eAccess said | Fall back? | Why |
|---|---|---|
| the credentials are wrong (fatal) | no | the website would refuse them too; a second strike, and the real error buried |
| the server could not be reached, or another transient failure | yes | this is the outage the web path exists for |

- If the fallback also fails, the **eAccess** error is reported, with the web failure added
  to its detail. Fatality stays the eAccess error's, with one exception: if the web login
  also rejected the credentials, both systems have refused them and the result is fatal.
- A web failure to find the character, a missing subscription, or a game code with no web
  route is **not** evidence against eAccess. The scrape is the fragile part, and the web
  table is narrower.
- A certificate-pin failure (§2.3) is fatal and is not followed by the fallback.
- A forced web-only mode exists so the fallback can be exercised while eAccess is healthy.
  There, a game code with no web route is fatal, since nothing else will try it.
- Web login covers one character on one instance. Enumeration and the character generator
  have no fallback.

---

## 7. Failure modes

### 7.1 Fatal and transient

Every failure is classified by the code that produced it:

- **Fatal:** a retry cannot help and may harm the account. Credentials rejected at `A` (or
  by the web login); a game code `M` does not list; no entitlement at `F`; a character not
  in `C`; `L PROBLEM` 1, 2 or 3; a password longer than the key; any certificate-pin
  failure.
- **Transient:** everything else, including connect and TLS failures, timeouts, a closed
  connection, an unrecognised `A` reply, a malformed `K`, an out-of-range hash byte and
  `L PROBLEM` 4.

The default is transient, so an unclassified failure is retried. That is safe for the
session but not free for the account: every attempt that reaches `A` sends the password.
Hydra's supervisor retries a transient connect failure no more than once per 30 s, and
every refusal that is a real verdict is marked fatal explicitly.

A stage name cannot decide this alone: the same stage can fail both ways. At `a_response`,
"rejected" is fatal while "connection closed" and "timed out" are transient.

### 7.2 Stage names

Each error names the step it failed at, so a log line says where a login stopped:

```
tls_handshake  cert_pin
k_request   k_response   hash   a_request   a_response
m_request   m_response   f_request   f_response
g_request   g_response   p_request   p_response
c_request   c_response   resolve_char
l_request   l_response
game_connect   game_handshake   web_login
```

Each command has its own stage, so a `C` failure is never reported as an entitlement
failure.

### 7.3 Observed failures

- **The login port goes dark.** `eaccess.play.net:7910` drops SYNs silently (no RST) while
  the website and browser client stay up. The bounded connect and the web-login fallback
  exist for this.
- **Unexpected EOF during TLS.** `SSL_read: unexpected eof` under server load or network
  trouble. Transient; a later attempt succeeds.
- **Silent hangs.** Any unbounded connect, handshake or read turns a dead server into a
  client that sits still with no output. Every stage needs a deadline, and every failure
  needs its stage in the message.
- **A wrong password reported late or not at all.** A rejection that is retried as transient
  costs strikes against the account; one that is swallowed leaves the user waiting. Make
  rejections fatal and visible immediately.

### 7.4 Protocol stability

- **The SGE exchange itself has not changed.** No known failure has come from a change to
  `K A M F G P C L` or to the password hash.
- **Endpoints change.** The host table in §5.1 exists because game hosts and ports moved,
  and not everywhere at once. The login host now runs on AWS.
- **Game codes drift.** The live GemStone codes are `GS3` (Prime), `GSF` (Shattered) and
  `GST` (Test). `GSX` (Platinum) is retired. `GS4` is not an eAccess code; it appears in the
  game stream itself and as the web login's Prime code. Treat codes as data, and validate
  them against `M`.
- **Availability is the real risk, not correctness.** Outages have been the service being
  unreachable, not the protocol being wrong.
- **The web path scrapes HTML and will break** when the markup changes (§6.4 step 5).

---

## 8. Implementation notes

### 8.1 Bytes and text

- Read `K` as bytes and use all 32 (§4.2).
- Compute the hash in `i32` and refuse results outside `0..=255` (§3.3).
- Build the `A` line as `Vec<u8>` (§3.3).
- Parse `L` with `splitn(2, '=')` (§4.9).
- One command per `write_all` (§3.1).

### 8.2 I/O and timeouts

- Resolve and connect under one bound. `tokio::net::TcpStream::connect((host, port))` inside
  `tokio::time::timeout` covers DNS and the TCP handshake. Bound the TLS handshake
  separately.
- One read per response, under a per-stage deadline (`tokio::time::timeout`). A deadline
  that drops the future also cancels the read, so the wait stays cancellable.
- Keep timeout and error distinct. A timed-out connect and a refused connect must both
  trigger the host-spelling fallback (§5.1); collapsing `Result<Result<T, E>, Elapsed>` into
  one case loses that.
- Retry delays must be `tokio::time::sleep`. A blocking sleep stalls every session on the
  runtime.
- Close the eAccess socket on every path, success or failure.

### 8.3 What never to log

| Item | Where it appears | Handling |
|---|---|---|
| Password | `A` request; web login form | never printed; a hash error names only the byte index |
| `K` key | `K` response | length only |
| Session key | `A` response field 3 | redacted |
| Account name | `A` response field 1; character codes; credentials structs | redacted (`<ACCOUNT>`, `W_<ACCOUNT>_<SLOT>`) |
| Account holder's name | `A` response field 4 | redacted |
| Launch key | `L` `KEY=` field; web launch URL | `KEY=<REDACTED>`; the URL is never printed |
| Unrecognised `A` reply | `A` response | length only |

Redact any 32-hex-digit field and any `KEY=` field in a response before quoting it,
especially in errors about responses that were not the expected shape.

### 8.4 Testing

No test may log into the live service. The protocol logic is split so it can be tested
without one: the hash, the field parsers, the `PROBLEM` table, the rejection classifier, the
fallback decision, the pin (including against a loopback TLS server) and the web-login
scrapers are pure or run against a scripted peer. Useful cases:

- The hash vector in §3.3.
- A `K` key beginning with `0x20` is used whole: check the bytes actually written for `A`.
- A password longer than 32 bytes is refused before any write.
- `L\tPROBLEM\t1` does not parse as success.
- `L\tOK\tKEY=a=b\t...` gives `key = "a=b"`.
- `C\t0\t0\t0\t0` gives zero characters.
- A character named `Foo^Bar` resolves; a character named `New` resolves to its own code.
- A code `M` does not list is refused as fatal.
- A response with the wrong command letter is refused, and its quoted text is redacted.
- A pin file with CRLF line endings still matches.
