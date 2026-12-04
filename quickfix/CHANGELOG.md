# Changelog

## 0.4.6 (KRX fork, krx/main, not published to crates.io)

### Added

- `libquickfix` pinned at the C++ fork's `krx/main` @ `db032ec7` (C++ #78, V1 phase 16; F13,
  S-5): two per-port acceptor settings. `SocketAcceptMaxConnections=N` closes a connection
  accepted while N are open on its port, logging `Connection from A refused on port P:
  SocketAcceptMaxConnections (N) reached`. `SocketAcceptLogonTimeout=S` closes a connection whose
  first message has not named a session S seconds after it was accepted, logging `No Logon from A
  on port P within SocketAcceptLogonTimeout (S s)`. Absent, nothing changes. 0, a value above
  999,999,999, or two values on one port make `start()` fail with `QuickFixError::ConfigError`;
  the SSL acceptors refuse both. The cap counts strangers and brokers alike: set it well above the
  port's session count. Typed items: `dictionary_item::SocketAcceptMaxConnections`,
  `dictionary_item::SocketAcceptLogonTimeout`.
- The threaded acceptor logs a port above 32767 as configured (it logged 50001 as -15535; F13).
- Scenarios `tests/features/acceptor_limits.feature`, run by the `acceptor_bind` binary.

## 0.4.5 (KRX fork, krx/main, not published to crates.io)

### Added

- `libquickfix` pinned at the C++ fork's `krx/allowed-remote-addresses` @ `d2d435ee` (C++ #76;
  gateway review B6 follow-up): new session setting `AllowedRemoteAddresses`, a comma-separated
  list of numeric IPv4 addresses the session may log on from. Absent, nothing changes. A
  connection from another address is dropped before the session sees its first message, and the
  session's log gets the event `Connection refused: <address> is not in AllowedRemoteAddresses`.
  An empty list, or an entry that is not a numeric IPv4 address, makes building the acceptor fail
  with `QuickFixError::ConfigError`. Typed item: `dictionary_item::AllowedRemoteAddresses`.
- Scenarios `tests/features/allowed_addresses.feature`, run by the `acceptor_bind` binary.

### Fixed

- An acceptor whose settings fail while it is built (`Acceptor::try_new` returning
  `ConfigError`) no longer leaks the C++ engine's log and the sessions already created, which
  also stayed registered under their `SessionId` (C++ #76).

## 0.4.4 (KRX fork, krx/main, not published to crates.io)

### Added

- `libquickfix` pinned at the C++ fork's `krx/socket-accept-host` @ `36f13f12` (C++ #75; gateway
  review B6): new session setting `SocketAcceptHost` binds an acceptor's listening socket to one
  numeric IPv4 address instead of every interface. Absent or empty, nothing changes. A value
  that is not a numeric IPv4 address (a host name, an IPv6 address), or two different values on
  one `SocketAcceptPort`, makes `start()` fail with `QuickFixError::ConfigError`; an address that
  is not on this host fails it with `QuickFixError::RuntimeError` ("Unable to create, bind, or
  listen to port P on HOST (…)"). Typed item: `dictionary_item::SocketAcceptHost`.
- The first cucumber-rs suite, `tests/features/acceptor_bind.feature` (`cargo test -p quickfix
  --test acceptor_bind`); `cucumber` and `futures` are dev-dependencies only.

## 0.4.3 (KRX fork, krx/main, not published to crates.io)

### Fixed

- `libquickfix` pinned at the C++ fork's `krx/main` @ `82177bd5` (R-P1-7, C++ #73; go-live
  phases 25–26): a stopped `ThreadedSocketInitiator` never keeps a connection that arrived late
  reading, so `Initiator::stop` no longer hangs. No API change, so a patch bump.

## 0.4.2 (KRX fork, krx/main, not published to crates.io)

### Changed

- Every binding call is cheaper: the error text is cleared only when an earlier call set one,
  instead of on every call, which went through the `thread_local std::string`'s TLS wrapper
  (C++17). A header `get_field` plus `set_field` takes 36.6 ns instead of 39.5 ns on Linux.
  Errors still never carry over to a later call (R-P1-2; go-live phase 22).

## 0.4.1 (KRX fork, krx/main, not published to crates.io)

### Added

- `send_batch_to_target(&[Message], &SessionId) -> Result<usize, QuickFixError>` sends a batch
  under one session lock with one store sync (`FileStoreSync=Y`), in order; it returns how many
  went out from the first, so `messages[n..]` were not sent. C: `FixSession_sendToTargetBatch`
  (go-live phase 21b).

### Changed

- `libquickfix` pinned at the C++ fork's `krx/main` @ `fc866418` (go-live phase 21a). New
  session settings, read by QuickFIX itself: `FileStoreFlushInterval` (ms; with
  `FileStoreSync=N` a background thread forces the file store to disk this often; a failed flush
  fails the next stored message, which disconnects the session) and `MaxQueuedMessages` (messages
  above a sequence gap held for the resend, default 10000; past it they are dropped and the
  resend brings them back). File store writes take fewer system calls. A GapFill drops the
  queued messages it skips and logs it; nested repeating-group counts are validated
  (`RepeatingGroupCountMismatch`); validation settings apply with `UseDataDictionary=N`; a
  resend stops at a failed send and reads its range 1000 messages at a time; a connection never
  takes another port's session; a restarted acceptor forgets its old listening sockets.

## 0.4.0 (KRX fork, krx/main, not published to crates.io)

### Breaking changes

- `send_to_target` returns `Err(QuickFixError::NotSent)` when `QuickFIX` did not write the
  message now: the session is not logged on, the write failed, or `on_msg_to_app` returned
  `DoNotSend`. It used to return `Ok`, and a message stored while the session was down went out
  later as a PossDup resend (R-P0-12, go-live phase 17). A stored message can still be resent
  that way; check a resent order's age in `on_msg_to_app`. An exhaustive `match` on
  `QuickFixError` needs the new variant.

### Added

- `Message::try_from_bytes(&[u8])` and `DataDictionary::try_build_message_bytes(&[u8])` parse
  raw FIX bytes, so non-UTF-8 text (`58=caf\xE9`) and NULs in data fields (`96=a\0b`) are no
  longer refused or cut; the parsed message serializes back byte-exact. C:
  `FixMessage_fromBytes(data, len)` and `FixMessage_fromBytesAndDictionary` (go-live phase 15).
- `Message::as_message_mut()` borrows a message as the `MessageMut` that `on_msg_to_admin` and
  `on_msg_to_app` take, so those callbacks can be unit-tested with a message the test built
  (go-live phase 19).
- `SessionId` is `Send + Sync`: an app can keep a clone of the session it logged on with and send
  through it from any thread (go-live phase 20).

### Changed

- `libquickfix` pinned at the C++ fork's `krx/main` @ `11703b2a` (go-live phase 16). A data
  length that runs past the frame or is negative, in any data field, is now refused instead of
  read past the buffer (R-P0-13); `Session::send` returns `Ok(false)` when the message was stored
  but not written; QuickFIX's mutex and session flags no longer race; new session settings
  `SendTimeout` and `FileStoreSync`.
- `libquickfix` pinned at `e1b1559e` (go-live phase 19): an acceptor stopped right after it
  started joins its accept threads (no race, no thread left running); a connection that closes
  itself ends its session under the session lock; `on_logout` runs after QuickFIX releases the
  session lock, so it may call back into the session.

## 0.3.0 (KRX fork, krx/main, not published to crates.io)

### Breaking changes

- A panic in any `ApplicationCallback` or `LogCallback` method now **aborts the process**. It used
  to be reported to QuickFIX as success, which lost the inbound message (its seqnum consumed) or
  sent the outbound one. Run the application under a supervisor that restarts it; the peer
  resends what the aborted process had not handled (R-P0-1).
- A callback result code the C++ binding does not know now aborts instead of being ignored.
- `ApplicationCallback` and `LogCallback` require `Send + Sync`: QuickFIX calls them from several
  threads (R-P0-4).
- `Message::from_fix_message_t` is `unsafe`; pair it with the new `Message::into_fix_message_t`
  (R-P0-2).
- `FixSocketServerKind::default()` is `MultiThreaded`; `SingleThreaded` is deprecated: QuickFIX's
  plain socket classes crash at random in `stop()` (R-P0-8).
- Borrowed parts are views, not `&mut` owned types (R-P0-3): `on_msg_to_admin` and
  `on_msg_to_app` take `&mut MessageMut<'_>`; `with_header_mut`, `with_trailer_mut`,
  `with_group_mut` and `with_group` give `HeaderMut`, `TrailerMut` and `GroupMut`. They read
  through `Deref` and write through `FieldMap`, and cannot be swapped out (which freed the C++
  object under its owner). `GroupMut::field_id()` is the tag it was looked up by; it has no
  `delim()`.
- `IntoFixValue::into_fix_value` returns `QuickFixError` (was `NulError`); `f32`/`f64` NaN and
  infinities are rejected instead of written as `44=NaN` (R-P0-10).
- Generated message crates: `TryFrom<quickfix::Message>` (error `FieldError`) replaces the
  `From` that asserted the MsgType; every field has a `try_get_*` returning `FieldError::Missing`
  or `FieldError::Invalid` instead of panicking; FIX booleans (`Y`/`N`) now parse (R-P0-9).
- `Session::set_next_*_msg_seq_num` take `u64` and reject 0 and values above `i32::MAX`;
  `get_expected_*_num` return `Result<u64, QuickFixError>` (R-P1-1).
- The C log callbacks receive `(msg, len)`. `LogCallback` gains `on_incoming_bytes`,
  `on_outgoing_bytes` and `on_event_bytes` with exact bytes; the default forwards lossy text to
  the existing methods (R-P1-3).
- `quickfix-ffi`'s build no longer runs `git submodule update`: check the submodule out first.
  sccache/ccache are used only when `QUICKFIX_FFI_COMPILER_LAUNCHER` names one (R-P1-5).
- `MsgFromAppError` and `MsgFromAdminError` variants carry what the counterparty sees:
  `FieldNotFound { tag }`, `IncorrectDataFormat { tag }`, `IncorrectTagValue { tag }`,
  `RejectLogon { text }` (R-P2-2).
- `FfiMessageStoreFactory` is an `unsafe trait`: an implementation promises a live QuickFIX
  pointer.
- `ConnectionHandler` gains `stop_force`; `Drop` of an acceptor or initiator uses it, so it no
  longer waits up to 10 s for Logout answers. Call `stop()` first for a graceful stop.
- `Dictionary::get::<i32>` / `get::<f64>` return an error for a missing or unreadable key
  instead of `Ok(0)`. The C functions take an out-parameter.
- `SocketSendBufferSize` / `SocketReceiveBufferSize` hold a `u32` (refused above `i32::MAX`).

### Fixes

- Dropping an `Acceptor` or `Initiator` while another thread sends no longer frees the C++ session
  under that send: drop waits for in-flight sends, later sends get `SessionNotFound` (R-P0-6).
- A failed binding call never reports an earlier call's error; `Session::lookup` of an unknown
  session is `SessionNotFound` (R-P1-2).
- `to_fix_bytes` / `to_fix_raw_bytes` keep every byte after an embedded NUL; new
  `Message::get_field_bytes` reads data fields exactly (R-P1-3, R-P1-4).
- The C++ code is built with warnings shown and hardening flags (`-fstack-protector-strong`,
  frame pointers, `-D_FORTIFY_SOURCE=2` and stack-clash protection on Linux) (R-P1-5).
- Two clean builds give byte-identical static libraries (deterministic archives: `ar D` on
  Linux, `ZERO_AR_DATE` on macOS); `scripts/split-debuginfo.sh` moves a release binary's debug
  info into a `.debug` file (R-P1-5).
- Every dictionary item, `ConnectionType` and `SSLProtocol` implement `Debug`.
- `Session::reset` documents that it wipes the store; see `doc/RUNBOOK_SEQNUM.md` (R-P1-7).
- New: `Session::is_enabled`, `Session::refresh`, `Session::send_test_request`, and the
  `TimestampPrecision` dictionary item (R-P2-2).
- `FixSession_send` returns an error for a null message instead of dereferencing it.

- `MsgFromAppError::UnsupportedMessageType` now reaches the peer as a BusinessMessageReject
  (35=j, 380=3); it used to be dropped without a reply (R-P0-5).
- Asking for an SSL acceptor or initiator in a build without SSL returns an error instead of
  terminating the process; every binding call also catches non-`std::exception` throws (R-P2-1).
- The binding's last-error message no longer leaks once per thread (R-P1-2).
- `clone_group` (message, header, trailer, group) and every generated group getter no longer read
  past the heap; the copied group reports its own field id and delimiter (R-P0-7).

## v0.2.2

### Breaking changes

Add support for multi threaded socket acceptor and initiator.

To create socket acceptor and initiator you must change below code:

```diff
- let mut acceptor = SocketInitiator::try_new(&settings, &app, &store_factory, &log_factory)?;
+ let mut acceptor = Initiator::try_new(
+     &settings,
+     &app,
+     &store_factory,
+     &log_factory,
+     FixSocketServerKind::default(),
+ )?;

- let mut initiator = SocketInitiator::try_new(&settings, &app, &message_store, &logger)?;
+ let mut initiator = Initiator::try_new(
+     &settings,
+     &app,
+     &message_store,
+     &logger,
+     FixSocketServerKind::default(),
+ )?;
```
