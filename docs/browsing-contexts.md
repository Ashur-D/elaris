# Browsing identities at d43b0f6e (2026.50.2)

## Audit and trust boundaries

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

## Host implementation and recovery

The engine thread serializes acquisition. Each Rust WebView owns a strong reference to an immutable ID, scoped to its Ladybird owner. The manager holds weak references. Popup adoption checks the owner and clones the source lease. An absent opener closes the request. The last private close triggers reset. A failed reset leaves an expired generation that must successfully reset before the next private acquisition. Native session IDs guard prepared loads and sleeping snapshots. Rust generation numbers are process-local and must never be serialized or used as native IPC credentials.

The first layout record reserves the existing platform paths, including explicit engine overrides. No extra directory tree is created. Startup publishes browsing-layout.toml with the private atomic create helper, then validates the winning bytes. There is no database move or conversion. Version 1 accepts only the canonical record. Restore the original record after corruption or use the compatible build for newer layouts. Storage failure withholds the engine and configuration paths. Both process singletons reject a second path set. This does not prevent two separate application launches from configuring the same engine override.

Remaining host work includes replacing privacy flags on queued browser commands with leases, binding all background work to generations and removing singletons before activating multiple profiles. No arbitrary persistent registration, independent deletion or overlapping private generations are exposed. The profile and container IDs currently describe the reserved layout only.

### Local measurement

A macOS optimized Rust microbenchmark ran five batches of one million iterations with black-boxed results. Median times were 0.68 ms for a boolean control, 0.70 ms for repeated regular acquisition and release with an existing lease, and 17.0 ms for private generation creation, release and retirement with a no-op reset. These small loop timings are sensitive to compiler optimization and machine load during the concurrent native build. They exclude native startup, IO and teardown. Browser-level before/after measurements remain outstanding.

### Engine validation on macOS

With matching helpers rebuilt at d43b0f6e, CTest passed elaris_ladybird_smoke (4.41 s), elaris_ladybird_download_smoke (7.05 s) and elaris_ladybird_engine_features (0.90 s). These are test durations. The sleeping-tab probe rejected a private view with the same host ID and then successfully restored the ordinary view. The loopback IndexedDB probe observed an empty private store after an ordinary write, shared the private write with another private view, read the original ordinary value and found an empty store after reset. This covers the two existing modes only. Linux validation runs in the bridge workflow.
