# Browsing identities at d43b0f6e (2026.50.2)

## Original audit and trust boundaries

| Owner | Findings and constraints |
| --- | --- |
| src/storage/store.rs, elaris-core/paths, elaris-session | PROCESS_STORAGE caches the first open. Config watcher, history, bookmarks including favourites, Passport, downloads and ordinary window snapshots use one path set. Session restore, pins and internal pages assume one profile. Dev/release and explicit Ladybird roots can differ. Keep OS credentials, passkeys, autofill, site settings and internal page actions bound to the originating profile before enabling another. |
| src/engine/runtime, ladybird/bridge, bridge/src/bridge.cpp | One owner thread, Application, callback queue and view map. Events, prompts, popup adoption, cache reloads and sleeping state use tab/request IDs. Prepared loads compare session IDs. Discarded state previously used only tab ID. Downloads use application observers and native IDs split by privacy. Permission writes and clearing include default-session APIs. Private decisions overlay ordinary restrictions. |
| LibWebView/Application, BrowsingSession, IndexedDBRegistry | session_for_new_view selects default or weakly cached private. Default database setup and clearing are application-specific. Private gets distinct cookie, storage, HSTS, file system and blob stores. IndexedDB backends key by session ID (older private investigation predates this). Separate store objects alone do not prove disk separation or cleanup. |
| Application::create_web_content_client, RequestServerManager | WebContent launch, permission snapshot and network bindings receive a session. RequestServer instances match session and optionally site. Elaris carries private server retirement. Audit spare processes, redirects, speculative loads, worker launches and reconnect paths before admitting additional sessions. Require distinct cache roots and pools. |
| WorkerAgentManager | Shared-worker keys include session ID. BroadcastChannel fanout checks private mode. This cannot separate two ordinary identities or overlapping private generations. |

## Admission contract and PR sequence

1. Bind sleeping history and sessionStorage to the engine session. Keep existing regular/private loopback tests and reject mismatched restores before consuming state.
2. Adopt legacy paths in place as profile 1, container 1, Space 1. Use a typed lease per live view and inherit the opener lease. A Space selects a container and owns layout only. No process per Space. Private sessions share a generation until final release. Failed reset must block reuse. Never serialize temporary identities. Keep existing private history, restore, bookmark enrichment and download filters. Explicit saves remain user files.
3. Upstream prerequisite for additional identities: inject BrowsingSession through view construction, renderer selection and recovery, replace privacy-only worker IPC routing with sender-derived session IDs, extract per-session database/cache setup and clearing, scope permission defaults and download observers. Test two ordinary sessions concurrently before exposing registration. Preserve sandbox and site isolation. Share the event loop only with validated sender ownership.
4. Profiles milestone: replace process storage with profile-owned services, inject leases into window creation, internal pages, credential prompts, async jobs and restore. Allocate immutable numeric IDs transactionally. Resolve new data under profiles/ID/containers/ID and platform cache equivalents. Reject aliases and symlink ancestors. Tombstone before deletion, drain leases and remove only owned roots. Never recursively remove legacy roots. Test interruption, concurrent opens, restart and stale callbacks before profile switching.

Application owns platform preferences. Profile sets history, downloads and security defaults. Space owns appearance and tab organisation. Container and runtime restrictions may only tighten security. Ephemeral lifetime forbids persistent metadata regardless of preferences.

## Evidence still required

The loopback download smoke covers ordinary/private cookie, local and session storage, permissions, download and reset scenarios. It cannot establish multi-profile isolation. Require positive same-context controls alongside negative cross-context probes for partitioned cookies, IndexedDB restart and clear, OPFS, Cache Storage, service and shared workers, BroadcastChannel, blob URLs and shared storage. Treat unsupported APIs as unverified. Also gate on HTTP cache/auth, DNS, proxy, TLS resumption and client certificates, background traffic, crash cleanup, private favicon and temporary file audits. No memory-only claim. Measure cold startup, idle and loaded RSS, child counts, navigation and teardown with identical builds and fixtures on both platforms.

## Stage 2 host implementation and recovery

The engine thread serializes acquisition. Each Rust WebView owns a strong reference to an immutable ID, scoped to its Ladybird owner. The manager holds weak references. Popup adoption checks the owner and clones the source lease. An absent opener closes the request. The last private close triggers reset. A failed reset leaves an expired generation that must successfully reset before the next private acquisition. Native session IDs guard prepared loads and sleeping snapshots. Rust generation numbers are process-local and must never be serialized or used as native IPC credentials.

The first layout record reserves the existing platform paths, including explicit engine overrides. No extra directory tree is created. Startup publishes browsing-layout.toml with the private atomic create helper, then validates the winning bytes. There is no database move or conversion. Version 1 accepts only the canonical record. Restore the original record after corruption or use the compatible build for newer layouts. Storage failure withholds the engine and configuration paths. Both process singletons reject a second path set. This does not prevent two separate application launches from configuring the same engine override.

Remaining host work includes replacing privacy flags on queued browser commands with leases, binding all background work to generations and removing singletons before activating multiple profiles. Production does not expose arbitrary persistent registration, independent deletion or overlapping private generations. The profile and container IDs currently describe the reserved layout only.

### Local measurement

A macOS optimized Rust microbenchmark ran five batches of one million iterations with black-boxed results. Median times were 0.68 ms for a boolean control, 0.70 ms for repeated regular acquisition and release with an existing lease, and 17.0 ms for private generation creation, release and retirement with a no-op reset. These small loop timings are sensitive to compiler optimization and machine load during the concurrent native build. They exclude native startup, IO and teardown. See the native measurements below for the subsequent engine changes.

### Engine validation on macOS

With matching helpers rebuilt at d43b0f6e, CTest passed elaris_ladybird_smoke (4.41 s), elaris_ladybird_download_smoke (7.05 s) and elaris_ladybird_engine_features (0.90 s). These are test durations. The sleeping-tab probe rejected a private view with the same host ID and then successfully restored the ordinary view. The loopback IndexedDB probe observed an empty private store after an ordinary write, shared the private write with another private view, read the original ordinary value and found an empty store after reset. This covers the two existing modes only. Linux validation runs in the bridge workflow.

## Stage 3 native sessions

**Admission remains limited to controlled smoke builds.** Production still admits the original ordinary and private identities. The extra C ABI is compiled with ELARIS_BUILD_SMOKE_TESTS. The Rust probe additionally requires a test build and ELARIS_SESSION_PROBES=1. Do not enable additional identities for arbitrary browsing yet.

### Session ownership

* The bridge resolves the original two entry points to native sessions. ViewImplementation, HeadlessWebView, child frames, popups and picture-in-picture receive the session object. Only the default session may take the spare renderer. CanonicalNavigable already compares the session before process reuse. Page attachment checks exact session equality. The existing sandbox and origin checks remain in force.
* BroadcastChannel takes ownership from the sending WebContentClient or the worker's live weak session. Disconnected IPC endpoints are excluded. Native session equality is checked alongside the canonical storage key. Shared workers already include the session ID in their lookup. Worker quotas still use private mode, leaving possible resource contention.
* Session creation opens separate SQLite stores and uses Ladybird's exclusive OPFS lock. Secondary paths are derived from a numeric key below the explicit profile's data and cache roots. The default layout is unchanged. The bridge rejects duplicate active roots, symlinks, non-private root permissions, unexpected file types and hard-linked files. This assumes a trusted, private fixture tree. Path inspection does not protect against concurrent filesystem replacement or all mount aliases.
* RequestServerManager scopes connections by session and optional site. It rejects mismatched client bindings and retired sessions. Site cache directories use the existing keyed site digest under the session root. Secondary caches do not enter the default dormant cache list. Cache quota accounting and the site digest secret remain shared. Default clearing now targets only default site data, cache clients and views.
* Contexts records the stable container identity separately from the nonzero native ID. Registration follows successful creation. A WebView retains its lease through native destruction. Close refuses live views, retires network instances and pumps until the last content references drain. This matters because CookieJar and HSTSStore synchronize in their destructors. Destruction leaves the files intact. The test clear operation accepts a quiescent secondary session with no other strong owner or pending download fetch. It clears the site-data category only. The underlying void APIs cannot report all partial write failures.

### Test evidence

The macOS download smoke holds one loopback origin across four fresh engine processes. The seed process opens two persistent sessions and two views per identity. It checks different HTTP cookies, local storage and IndexedDB values, same-session BroadcastChannel delivery, independent SharedWorker connection counters, same-session cache hits with distinct HTTP response tokens and a blob URL readable only in the creating session. The next process checks persistence. The third clears A before opening views and verifies B. The fourth verifies both again. Tests check distinct Ladybird.db and FileSystem/Index.db files, refuse a symlink alias and reject duplicate and closed handles. The HTTP cache probe demonstrates reuse within a run. It does not establish disk persistence across restart.

The macOS Rust probe also passed with two concurrent native identities. Run it with a matching smoke build using the command below.

```sh
ELARIS_SESSION_PROBES=1 ELARIS_LADYBIRD_LIB_DIR="$PWD/build/cpp-ladybird/lib" \
  cargo test --locked --lib -p elaris --features ladybird-bridge native_session_leases
```

Rebuild all LibWebView objects when introducing a staged header. An incremental build retained an IndexedDBRegistry object compiled against the old BrowsingSession layout. The patch now appends fields to preserve existing offsets. A complete library rebuild restored the regular/private negative control. All patches apply to the unmodified pin. The session routing, construction, storage factory and retirement patches are candidates for upstreaming separately. Remove each when equivalent upstream behavior passes the same controls.

### Native performance on Apple Silicon

Three fresh-process runs with empty profiles used the same smoke bridge, a local HTTP storage fixture, 800 × 600 views and 500 ms settling time. The table shows medians of summed RSS from ps for the host and descendants. Shared pages can be counted more than once. The second session was added before closing one of the first session's views. This measures a headless native process tree, excluding Elaris UI. OS file caches were warm.

| State | Processes including host | Aggregate RSS (MiB) |
| --- | ---: | ---: |
| Idle | 4 | 100.8 |
| One tab | 7 | 236.6 |
| Two tabs in A | 7 | 238.4 |
| Two tabs in A and one in B | 10 | 355.3 |
| One tab each | 10 | 354.6 |
| Both sessions drained | 4 | 120.9 |

Median bridge initialization took 30.8 ms. Opening A took 6.5 ms and B took 6.7 ms. Navigation to the fixture title took 154 ms for A's first view, 168 ms for its second and 158 ms for B's first. Closing remaining views and draining both sessions took 13.0 ms. The second identity added three processes and about 116 MiB at equal tab count. These figures do not measure full cold desktop startup, Linux, or the change from a pre-patch browser build.

### Remaining gates before Profiles

1. FileDownloader still selects request clients by privacy mode. The download-session and save-session patches retain session ownership through delayed response and destination callbacks. They refuse retired sessions and block secondary downloads before FileDownloader can associate them with ordinary history. A loopback attachment was requested in B and produced neither a download event nor a file. This is a temporary admission restriction until upstream download routing and storage accept native sessions. Bind downloads, authentication, permissions, worker lifetimes, pending popup and navigation callbacks and queued Rust commands to leases. Exercise crash recovery, redirects and stale callbacks across ordinary identities. Never use the smoke interface for untrusted sites.
2. Coordinate live and interrupted clears, propagate store errors, verify cache deletion by category and test private and dormant clearing. Prove shutdown with active background tasks. Add policy ownership for proxy, TLS, client certificates, HTTP authentication, DNS and speculation. Verify service workers, Cache Storage, partitioned cookies, OPFS contents, HSTS, cache restart and concurrent private generations. These remain unverified.
3. Require both platform bridge jobs, real desktop benchmarks and review before advancing. Then replace process-global host storage with profile-owned services as described above. Keep UI admission disabled until all gates pass.
