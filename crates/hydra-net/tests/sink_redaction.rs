//! The wire log's redaction, checked on the shapes the live server actually
//! sent.
//!
//! These exist because this is the one part of logging where being wrong is
//! not recoverable: a credential written to disk stays there, and no later fix
//! un-writes it. Everything else in `sink` fails loudly (a file that will
//! not open) or harmlessly (a missing line).
//!
//! The fixtures below are the real shapes from a live run, with the real
//! values replaced by stand-ins of the same form.

use hydra_net::Redactions;

/// The `A` response is the reason this module exists.
///
/// The response is `A\t<ACCOUNT>\tKEY\t<KEY>\t<NAME>`: **the account name and
/// the account holder's real name** both cross the wire, and unredacted would
/// reach disk verbatim.
#[test]
fn the_a_response_loses_the_account_and_the_real_name() {
    let mut r = Redactions::new();
    r.account("someacct");
    r.real_name("Ada Lovelace");

    let a = "A\tSOMEACCT\tKEY\t9ac77c189205275c1b604953d7e2b6aa\tAda Lovelace";
    let out = r.apply(a);

    assert!(!out.contains("SOMEACCT"), "account leaked: {out}");
    assert!(!out.contains("Ada Lovelace"), "real name leaked: {out}");
    assert!(out.contains("<ACCOUNT>"), "{out}");
    assert!(out.contains("<NAME>"), "{out}");
}

/// The server echoes the account **uppercased**, and the human types it
/// lowercase. A case-sensitive match would miss the one that reaches disk.
///
/// This is the whole reason `account()` registers both forms.
#[test]
fn the_account_is_redacted_whatever_case_the_server_echoes() {
    let mut r = Redactions::new();
    r.account("someacct");

    for form in ["someacct", "SOMEACCT"] {
        let out = r.apply(&format!("A\t{form}\tKEY\tabc"));
        assert!(
            !out.contains(form),
            "the {form:?} form survived: {out}. The account is typed in one \
             case and echoed in another; both reach disk."
        );
    }
}

/// The session key must not survive into the bytes file either.
///
/// It is short-lived, but it is a credential for as long as it is valid, and
/// the bytes file is the one that gets copied around to cut fixtures from.
#[test]
fn the_session_key_is_redacted_in_raw_wire_bytes() {
    let mut r = Redactions::new();
    r.key("9ac77c189205275c1b604953d7e2b6aa");

    let wire = b"L\tOK\tGAMEHOST=h\tGAMEPORT=1\tKEY=9ac77c189205275c1b604953d7e2b6aa\n";
    let out = r.apply_bytes(wire);
    let text = String::from_utf8_lossy(&out);

    assert!(!text.contains("9ac77c18"), "key leaked into bytes: {text}");
    assert!(text.contains("<KEY>"), "{text}");
    // The surrounding structure must survive, or the bytes file stops being
    // usable as replay input.
    assert!(text.contains("GAMEHOST=h"), "{text}");
    assert!(text.starts_with("L\tOK"), "{text}");
}

/// Bytes with no secret in them come back **byte-identical**.
///
/// This is load-bearing for replay. The bytes file is replay input, and a
/// redactor that rewrote every chunk -- re-encoding UTF-8, normalising, or
/// altering a chunk boundary -- would silently change what a replay replays.
/// The overwhelming majority of chunks contain no credential at all, so the
/// no-match path is the one that must be exact.
#[test]
fn bytes_without_a_secret_are_returned_unchanged() {
    let mut r = Redactions::new();
    r.account("someacct");
    r.key("9ac77c189205275c1b604953d7e2b6aa");

    // A real chunk from the login burst, including a high byte that a lossy
    // round trip would mangle.
    let wire: &[u8] = b"<pushBold/>You also see a bent \xC2\xA0sign<popBold/>\r\n";
    let out = r.apply_bytes(wire);

    assert_eq!(
        out, wire,
        "a chunk containing no secret must be byte-identical, or the bytes \
         file stops reproducing the session it recorded"
    );
}

/// Nothing registered means nothing rewritten -- and `is_empty` says so, which
/// is what lets the log file's own header admit it is raw.
#[test]
fn an_empty_redaction_set_changes_nothing_and_admits_it() {
    let r = Redactions::new();
    assert!(r.is_empty());
    let wire = b"anything at all\n";
    assert_eq!(r.apply_bytes(wire), wire);
    assert_eq!(r.apply("anything at all"), "anything at all");
}

/// A very short secret is refused rather than applied.
///
/// A two-character account name would match inside half the words on the wire
/// and turn the log into unreadable noise -- which is a worse outcome than not
/// redacting a string that short, because an unreadable log gets deleted and
/// then there is no log at all.
#[test]
fn a_secret_too_short_to_be_safe_is_refused() {
    let mut r = Redactions::new();
    r.add("ab", "<X>");
    r.add("", "<X>");
    r.add("   ", "<X>");
    assert!(
        r.is_empty(),
        "secrets under three characters must not be registered"
    );
    assert_eq!(r.apply("a cab in the abbey"), "a cab in the abbey");
}

/// Whitespace around a typed credential must not defeat the match.
///
/// The prompt trims, but a credential arriving from a config file or an
/// environment variable might not, and a trailing space would make every
/// comparison fail silently.
#[test]
fn a_secret_is_trimmed_before_it_is_registered() {
    let mut r = Redactions::new();
    r.account("  someacct \n");
    let out = r.apply("A\tsomeacct\tKEY");
    assert!(
        !out.contains("someacct"),
        "untrimmed secret did not match: {out}"
    );
}

/// The bytes file rolls at the threshold, and the parts REASSEMBLE.
///
/// Rotation is easy to write and easy to get subtly wrong: a part boundary
/// that fell inside a chunk would produce a part beginning mid-tag, and
/// `Parser::push_bytes` buffers to a newline, so that part would parse
/// differently on its own than it did in the stream. The reassembly assertion
/// is what makes this a test of replayability rather than of file creation.
///
/// **It earned that immediately.** The first implementation left part 0
/// unnumbered (`Tester-stamp.bytes`, then `Tester-stamp-001.bytes`), which
/// sorts wrong: `-` (0x2D) precedes `.` (0x2E), so the first part sorted last
/// and the rejoined stream was chunks 4-9 followed by 0-3. Every part existed
/// and held the right bytes; only the order was wrong. A test that counted
/// files would have passed, and the corruption would have surfaced as an
/// unreplayable session weeks later.
#[test]
fn the_bytes_file_rolls_and_the_parts_reassemble() {
    let dir = std::env::temp_dir().join("hydra-sink-rotation");
    let _ = std::fs::remove_dir_all(&dir);
    // The threshold is PASSED, not set in the environment: `unsafe_code =
    // "deny"` makes `set_var` unavailable, and a test that mutated global
    // state would race every other test in this binary.
    let mut sink =
        hydra_net::SessionSink::create_with_rotation(&dir, "Tester", "stamp", Redactions::new(), 4)
            .expect("the sink must open");

    // Ten chunks against a threshold of four: part 0, then -001, then -002.
    let mut expected = Vec::new();
    for i in 0..10u8 {
        let chunk = format!("chunk {i} with some payload\n");
        expected.extend_from_slice(chunk.as_bytes());
        sink.wire(true, chunk.as_bytes()).expect("write must work");
    }
    sink.flush().expect("flush must work");
    drop(sink);

    let mut parts: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
        .expect("the directory must exist")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "bytes"))
        .collect();
    parts.sort();

    assert!(
        parts.len() >= 3,
        "ten chunks at a threshold of four must produce at least three parts, \
         got {}: {parts:?}",
        parts.len()
    );

    // THE PROPERTY THAT MATTERS: the parts in order are the original stream.
    let mut rejoined = Vec::new();
    for part in &parts {
        rejoined.extend_from_slice(&std::fs::read(part).expect("part must read"));
    }
    assert_eq!(
        rejoined, expected,
        "concatenating the parts in order must reproduce the stream exactly, \
         or a rolled session stops being usable as replay input"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// **The redaction store must not print its own secrets.**
///
/// A derived `Debug` on `Redactions` would mean any `{:?}` on it -- or on a
/// `SessionSink`, or on a `SessionEnd` holding one -- dumped every registered
/// launch key in the clear: the type whose entire job is keeping secrets out of
/// files, printing them on request.
#[test]
fn the_redaction_store_does_not_print_its_secrets() {
    let mut redactions = Redactions::new();
    redactions.key("SUPERSECRETLAUNCHKEY");
    redactions.account("someaccount");

    let shown = format!("{redactions:?}");
    assert!(
        !shown.contains("SUPERSECRETLAUNCHKEY"),
        "the launch key must not appear in Debug output: {shown}"
    );
    assert!(
        !shown.contains("someaccount"),
        "nor the account name: {shown}"
    );
    // THREE, not two: `account()` registers the typed form and its uppercase
    // echo, because the server sends the account name uppercased in `A`.
    assert!(
        shown.contains("3 registered"),
        "the COUNT is what a reader legitimately wants, and it must survive: \
         {shown}"
    );
}

/// **The log header must not contradict the log body.**
///
/// A header that said *"nothing was registered, treat this file as raw"* would
/// be followed, a few lines later in the same file, by
/// `redaction registered (session key)`.
///
/// That is not an edge case: the launch key is minted by the connect and
/// registered afterwards, so the creation-time set is empty in **every live
/// session**. Such a header would be wrong every time, and wrong in the
/// direction that matters -- it tells a future reader to treat a redacted log
/// as raw, which is how a log gets shared that should not be.
#[test]
fn the_header_does_not_claim_nothing_is_redacted_when_a_key_arrives_later() {
    let dir = std::env::temp_dir().join("hydra-sink-header");
    let _ = std::fs::remove_dir_all(&dir);
    // An EMPTY set at creation, which is exactly the live case.
    let mut sink = hydra_net::SessionSink::create(&dir, "Tester", "stamp", Redactions::new())
        .expect("the sink must open");

    // The key arrives after the file exists, as it does on every connect.
    sink.redact_key("a-launch-key-long-enough-to-register");
    sink.flush().expect("flush must work");
    let path = sink.events_path().to_owned();
    drop(sink);

    let log = std::fs::read_to_string(&path).expect("the log must be readable");
    let (header, body) = log
        .split_once("redaction registered")
        .expect("the in-band marker must be present");

    assert!(
        !header.contains("treat this file as raw"),
        "the header told a reader to treat a redacted log as raw:\n{header}"
    );
    assert!(
        header.contains("registered LATER"),
        "the header must point at the in-band marker, since the set grows \
         after creation:\n{header}"
    );
    assert!(
        body.contains("(session key)"),
        "the marker must name what was registered"
    );
}

/// **A secret split across two reads is still redacted.**
///
/// `apply_bytes` is called once per `read`, and a TCP read boundary falls
/// wherever the network puts it. The launch key is ~32 bytes and arrives in the
/// game handshake, so a chunk boundary landing inside it is ordinary, not
/// exotic -- and missing it would leave the live credential sitting in a
/// `.bytes` file in the clear.
#[test]
fn a_secret_split_across_two_writes_is_still_redacted() {
    const KEY: &str = "abcdefghijklmnopqrstuvwxyz012345";
    let dir = std::env::temp_dir().join("hydra-sink-straddle");
    let _ = std::fs::remove_dir_all(&dir);
    let mut sink = hydra_net::SessionSink::create(&dir, "Tester", "stamp", Redactions::new())
        .expect("the sink must open");
    sink.redact_key(KEY);

    // The boundary falls INSIDE the key, as a read boundary may.
    let (head, tail) = KEY.split_at(14);
    sink.wire(true, format!("<login key=\"{head}").as_bytes())
        .expect("write must work");
    sink.wire(true, format!("{tail}\"/>\n").as_bytes())
        .expect("write must work");
    sink.flush().expect("flush must work");
    let path = sink.bytes_path().to_owned();
    drop(sink);

    let written = std::fs::read(&path).expect("the wire file must be readable");
    let text = String::from_utf8_lossy(&written);
    assert!(
        !text.contains(KEY),
        "the launch key was written in CLEAR across a chunk boundary:\n{text}"
    );
}

/// **A match must not corrupt unrelated bytes in the same chunk.**
///
/// Round-tripping a matched chunk through `String::from_utf8_lossy` would turn
/// non-UTF-8 bytes *elsewhere in that chunk* into U+FFFD.
/// `bytes_without_a_secret_are_returned_unchanged` covers only the no-match
/// path, so this covers the match path.
///
/// This matters because the `.bytes` file is meant to be the WIRE. A fixture
/// cut from a chunk that happened to contain a secret would differ from what
/// the server actually sent, and the corruption is silent.
#[test]
fn redacting_a_chunk_leaves_its_other_bytes_byte_exact() {
    let mut redactions = Redactions::new();
    redactions.key("supersecretkey-0123456789");

    // A latin-1 byte that is not valid UTF-8, beside the secret.
    let mut chunk = b"before \xff ".to_vec();
    chunk.extend_from_slice(b"supersecretkey-0123456789");
    chunk.extend_from_slice(b" \xfe after");

    let out = redactions.apply_bytes(&chunk);

    assert!(
        !out.windows(25).any(|w| w == b"supersecretkey-0123456789"),
        "the secret survived"
    );
    assert!(
        out.contains(&0xff) && out.contains(&0xfe),
        "non-UTF-8 bytes elsewhere in the chunk were replaced with U+FFFD, so \
         the `.bytes` file no longer holds what the server sent"
    );
}

/// **Holding bytes back must never LOSE them.**
///
/// The straddle fix defers up to `longest_secret - 1` bytes. That is only
/// acceptable if every deferred byte still reaches the file -- a `.bytes` file
/// silently short is worse than one with a late boundary, because it is what
/// fixtures are cut from and what replay tests replay.
#[test]
fn every_byte_still_reaches_the_file_despite_the_held_back_tail() {
    let dir = std::env::temp_dir().join("hydra-sink-noloss");
    let _ = std::fs::remove_dir_all(&dir);
    let mut sink = hydra_net::SessionSink::create(&dir, "Tester", "stamp", Redactions::new())
        .expect("the sink must open");
    sink.redact_key("a-key-that-never-appears-in-the-payload");

    let mut expected = Vec::new();
    for i in 0..20u8 {
        let chunk = format!("<line n='{i}'/>");
        expected.extend_from_slice(chunk.as_bytes());
        sink.wire(true, chunk.as_bytes()).expect("write must work");
    }
    sink.flush().expect("flush must work");
    let path = sink.bytes_path().to_owned();
    drop(sink);

    let written = std::fs::read(&path).expect("readable");
    assert_eq!(
        written, expected,
        "bytes were lost or altered by the straddle tail"
    );
}

/// A secret split across MANY chunks, one byte at a time.
///
/// The pathological case for a carry-over tail: if the hold were ever computed
/// per-chunk rather than against the longest secret, this is what would defeat
/// it.
#[test]
fn a_secret_dribbled_one_byte_at_a_time_is_still_redacted() {
    const KEY: &str = "dribbled-secret-0123456789abcdef";
    let dir = std::env::temp_dir().join("hydra-sink-dribble");
    let _ = std::fs::remove_dir_all(&dir);
    let mut sink = hydra_net::SessionSink::create(&dir, "Tester", "stamp", Redactions::new())
        .expect("the sink must open");
    sink.redact_key(KEY);

    for byte in format!("<k>{KEY}</k>\n").into_bytes() {
        sink.wire(true, &[byte]).expect("write must work");
    }
    sink.flush().expect("flush must work");
    let path = sink.bytes_path().to_owned();
    drop(sink);

    let written = String::from_utf8_lossy(&std::fs::read(&path).expect("readable")).into_owned();
    assert!(
        !written.contains(KEY),
        "a secret arriving one byte per read was written in clear:\n{written}"
    );
    assert!(written.contains("<KEY>"), "{written}");
}

/// Dropping a sink without flushing must still write the held-back tail.
///
/// `BufWriter` flushes its own buffer on drop, but the straddle tail is ours.
/// Without a `Drop` impl the last `longest_secret - 1` bytes of every session
/// would simply vanish.
#[test]
fn dropping_the_sink_writes_the_tail() {
    let dir = std::env::temp_dir().join("hydra-sink-drop");
    let _ = std::fs::remove_dir_all(&dir);
    let path = {
        let mut sink = hydra_net::SessionSink::create(&dir, "Tester", "stamp", Redactions::new())
            .expect("the sink must open");
        sink.redact_key("some-registered-key-value-here-32");
        sink.wire(true, b"tail bytes that were never flushed")
            .expect("write must work");
        let path = sink.bytes_path().to_owned();
        // NO flush: the drop must do it.
        path
    };

    let written = std::fs::read(&path).expect("readable");
    assert_eq!(
        written, b"tail bytes that were never flushed",
        "the held-back tail was lost when the sink was dropped"
    );
}

/// **A registered account name never reaches the log.**
///
/// The account is not a password, but it is not innocuous either: every
/// character code on the wire is `W_<ACCOUNT>_<SLOT>`, so it appears in
/// ordinary game traffic.
///
/// The header must also NAME what it covers. Saying "yes" when only a key was
/// registered would tell a reader the account was scrubbed when it was not.
#[test]
fn a_registered_account_is_redacted_and_the_header_names_it() {
    let dir = std::env::temp_dir().join("hydra-sink-account");
    let _ = std::fs::remove_dir_all(&dir);

    let mut redactions = Redactions::new();
    redactions.account("someaccount");
    let mut sink = hydra_net::SessionSink::create(&dir, "Tester", "stamp", redactions)
        .expect("the sink must open");

    // The shape the wire really carries.
    sink.wire(true, b"<charID id=\"W_SOMEACCOUNT_001\"/>\n")
        .expect("write must work");
    sink.flush().expect("flush must work");
    let bytes_path = sink.bytes_path().to_owned();
    let events_path = sink.events_path().to_owned();
    drop(sink);

    let wire = String::from_utf8_lossy(&std::fs::read(&bytes_path).expect("readable")).into_owned();
    assert!(
        !wire.to_ascii_uppercase().contains("SOMEACCOUNT"),
        "the account name reached the wire log:\n{wire}"
    );

    let header = std::fs::read_to_string(&events_path).expect("readable");
    assert!(
        header.contains("registered BEFORE the first byte: the account name."),
        "the header must name WHAT is registered, not just say yes:\n{header}"
    );
    // **And nothing that was not.** Nothing registers the character, so a
    // header naming one would tell a reader a log is more scrubbed than it is.
    assert!(
        !header.contains("character"),
        "the header claims a character redaction nobody registered:\n{header}"
    );
}

/// **A secret split across a rotation boundary is still redacted.**
///
/// `pending` holds back a suffix precisely because it might be the first half
/// of a registered secret, so draining it at a rotation boundary would write
/// both fragments in clear, one per part.
///
/// `roll` carries the suffix across instead. It costs at most `hold` bytes of
/// boundary precision; a part edge landing a few bytes early is cosmetic, and
/// a secret in clear is not recoverable.
#[test]
fn a_secret_split_across_a_rotation_is_redacted() {
    let dir = std::env::temp_dir().join("hydra-sink-split-secret");
    let _ = std::fs::remove_dir_all(&dir);

    let mut redactions = Redactions::new();
    redactions.add("SECRETVALUE", "[REDACTED]");

    // Threshold of one, so every write rotates -- the boundary is guaranteed
    // to fall between the two halves.
    let mut sink =
        hydra_net::SessionSink::create_with_rotation(&dir, "Tester", "stamp", redactions, 1)
            .expect("the sink must open");

    let _ = sink.wire(true, b"prefix SECRET");
    let _ = sink.wire(
        true,
        b"VALUE suffix
",
    );
    drop(sink);

    let mut all = String::new();
    let mut entries: Vec<_> = std::fs::read_dir(&dir)
        .expect("read_dir")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "bytes"))
        .collect();
    entries.sort();
    for path in entries {
        all.push_str(&std::fs::read_to_string(&path).expect("the file is read"));
    }

    assert!(
        !all.contains("SECRETVALUE"),
        "the whole secret must not appear: {all:?}"
    );
    assert!(
        !all.contains("SECRET"),
        "and neither must the first fragment, which draining at rotation \
         would flush in clear: {all:?}"
    );
}

/// Write `steps` through a fresh sink and return the whole bytes file.
fn wire_log(name: &str, key: Option<&str>, steps: &[(bool, &[u8])]) -> std::io::Result<String> {
    let dir = std::env::temp_dir().join(format!("hydra-sink-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    let mut sink = hydra_net::SessionSink::create(&dir, "Tester", "stamp", Redactions::new())?;
    if let Some(key) = key {
        sink.redact_key(key);
    }
    for &(inbound, bytes) in steps {
        sink.wire(inbound, bytes)?;
    }
    sink.flush()?;
    let path = sink.bytes_path().to_owned();
    drop(sink);
    Ok(String::from_utf8_lossy(&std::fs::read(&path)?).into_owned())
}

/// A prompt split by a read, and the player's command sent between the halves.
const SPLIT_PROMPT: &[(bool, &[u8])] = &[
    (true, b"You see a room.\n<prompt ti"),
    (false, b"look\n"),
    (true, b"me='1'>&gt;</prompt>\nnext line\n"),
];

/// What the file must hold: the command after the line it interrupted.
const LINE_WHOLE: &str = "You see a room.\n<prompt time='1'>&gt;</prompt>\n\
                          <!-- CLIENT -->look<!-- ENDCLIENT -->\nnext line\n";

/// **A command never splits an inbound line.**
///
/// With a secret registered, every inbound chunk has a tail held back, and a
/// command was written at once -- so it landed before bytes that arrived
/// earlier, inside a tag. VERIFIED before the fix:
/// `<prompt ti<!-- CLIENT -->look<!-- ENDCLIENT -->\nme=...`. This is the file
/// fixtures are cut from.
#[test]
fn a_command_waits_for_the_line_the_redaction_hold_interrupted() {
    let written = wire_log(
        "cmd-held",
        Some("a-key-that-never-appears-in-the-payload"),
        SPLIT_PROMPT,
    )
    .expect("the wire log must write");
    assert_eq!(written, LINE_WHOLE);
}

/// The same splice with NOTHING registered: a TCP read that ends mid-line is
/// enough on its own. The hold only made it happen on every chunk.
#[test]
fn a_command_waits_for_the_line_a_read_boundary_interrupted() {
    let written = wire_log("cmd-read", None, SPLIT_PROMPT).expect("the wire log must write");
    assert_eq!(written, LINE_WHOLE);
}

/// The falsifying pair: between lines, a command is written in place, not
/// deferred past the next line.
#[test]
fn a_command_between_lines_is_written_in_place() {
    let written = wire_log(
        "cmd-between",
        Some("a-key-that-never-appears-in-the-payload"),
        &[
            (true, b"first line\n"),
            (false, b"look\n"),
            (true, b"second line\n"),
        ],
    )
    .expect("the wire log must write");
    assert_eq!(
        written,
        "first line\n<!-- CLIENT -->look<!-- ENDCLIENT -->\nsecond line\n"
    );
}

/// A session that ends mid-line must not lose the command it sent.
#[test]
fn a_command_still_waiting_at_the_end_is_not_lost() {
    let written = wire_log("cmd-end", None, &[(true, b"half a li"), (false, b"quit\n")])
        .expect("the wire log must write");
    assert_eq!(written, "half a li<!-- CLIENT -->quit<!-- ENDCLIENT -->\n");
}

/// The account and the real name are replaced as whole words only: an
/// account called `Grimm` hides `Grimm`, and the game's `Grimmond` is left
/// as the game sent it.
#[test]
fn a_name_is_replaced_only_as_a_whole_word() {
    let mut r = Redactions::new();
    r.account("Grimm");
    assert_eq!(
        r.apply("Grimmond waves to Grimm. A\tGRIMM\tKEY"),
        "Grimmond waves to <ACCOUNT>. A\t<ACCOUNT>\tKEY"
    );
}

/// A name that ends one write while the word goes on in the next is judged
/// with the next: the sink keeps it until it can tell.
#[test]
fn a_name_that_ends_a_write_is_judged_with_the_next() {
    let dir = std::env::temp_dir().join("hydra-sink-whole-word");
    let _ = std::fs::remove_dir_all(&dir);
    let mut redactions = Redactions::new();
    redactions.account("Grimm");
    let mut sink = hydra_net::SessionSink::create(&dir, "Tester", "stamp", redactions)
        .expect("the sink must open");
    sink.wire(true, b"Grimmond waves to Grimm").expect("write");
    sink.wire(true, b"ond and to Grimm\n").expect("write");
    sink.flush().expect("flush");
    let path = sink.bytes_path().to_owned();
    drop(sink);
    let written = std::fs::read(&path).expect("readable");
    let text = String::from_utf8_lossy(&written);
    assert!(
        text.contains("Grimmond waves to Grimmond and to <ACCOUNT>"),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// An account that is the character's own name is not hidden: a recording
/// keeps character names. Any other account still is.
#[test]
fn an_account_that_is_the_characters_name_is_kept() {
    let mut same = Redactions::new();
    same.account_of("Nisugi", "Nisugi");
    assert_eq!(
        same.apply("Nisugi waves. A	NISUGI	KEY"),
        "Nisugi waves. A	NISUGI	KEY"
    );
    assert!(same.is_empty());

    let mut other = Redactions::new();
    other.account_of("someacct", "Nisugi");
    assert_eq!(other.apply("A	SOMEACCT	KEY"), "A	<ACCOUNT>	KEY");
}

/// A name at the start of bytes that follow a letter is the end of a longer
/// word, left whole; after anything else it is hidden.
#[test]
fn a_name_after_a_letter_written_before_is_left_whole() {
    let mut r = Redactions::new();
    r.account("Grimm");
    assert_eq!(
        r.apply_bytes_after(Some(b'c'), b"Grimm waves"),
        b"Grimm waves"
    );
    assert_eq!(
        r.apply_bytes_after(Some(b' '), b"Grimm waves"),
        b"<ACCOUNT> waves"
    );
}

/// Written one byte at a time, so every cut point comes: a name that ends
/// a longer word is never hidden, and one on its own always is.
#[test]
fn every_cut_leaves_a_longer_word_whole() {
    let dir = std::env::temp_dir().join("hydra-sink-every-cut");
    let _ = std::fs::remove_dir_all(&dir);
    let mut redactions = Redactions::new();
    redactions.account("Grimm");
    let mut sink = hydra_net::SessionSink::create(&dir, "Tester", "stamp", redactions)
        .expect("the sink must open");
    for byte in b"McGrimm waves to Grimm.\n" {
        sink.wire(true, &[*byte]).expect("write");
    }
    sink.flush().expect("flush");
    let path = sink.bytes_path().to_owned();
    drop(sink);
    let written = std::fs::read(&path).expect("readable");
    let text = String::from_utf8_lossy(&written);
    assert!(text.contains("McGrimm waves to <ACCOUNT>."), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Two recordings begun in the same second for the same stem -- one name on
/// two games, say -- get files of their own: the second does not empty the
/// first's.
#[test]
fn a_second_recording_with_the_same_stem_does_not_empty_the_first() {
    let dir = std::env::temp_dir().join(format!("hydra-sink-twice-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut first = hydra_net::SessionSink::create(&dir, "Tester", "stamp", Redactions::new())
        .expect("the first opens");
    first.flush().expect("flush");
    let first_log = std::fs::read_to_string(first.events_path()).expect("read");
    let second = hydra_net::SessionSink::create(&dir, "Tester", "stamp", Redactions::new())
        .expect("the second opens");
    let (one, two) = (
        first.events_path().to_owned(),
        second.events_path().to_owned(),
    );
    let (one_bytes, two_bytes) = (
        first.bytes_path().to_owned(),
        second.bytes_path().to_owned(),
    );
    drop((first, second));
    let still = std::fs::read_to_string(&one).expect("read");
    let _ = std::fs::remove_dir_all(&dir);
    assert_ne!(one, two);
    assert_ne!(one_bytes, two_bytes);
    assert_eq!(still, first_log, "the first's log is as it was");
}
