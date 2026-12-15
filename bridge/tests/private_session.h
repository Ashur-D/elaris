#pragma once

#include <elaris_ladybird.h>

extern "C" int32_t elaris_ladybird_test_create_private_view(ElarisLadybird*, uint64_t, ElarisLadybirdView**);
extern "C" int32_t elaris_ladybird_test_reset_private_session(ElarisLadybird*);
extern "C" int32_t elaris_ladybird_test_start_private_download(ElarisLadybirdView*, char const* url,
                                                               char const* filename);
extern "C" uint64_t elaris_ladybird_test_private_request_servers(ElarisLadybird*);

extern "C" int32_t elaris_ladybird_test_open_session(ElarisLadybird*, uint64_t key, uint64_t* id);
extern "C" int32_t elaris_ladybird_test_open_session_at(ElarisLadybird*, char const* data, char const* cache,
                                                        uint64_t* id);
extern "C" int32_t elaris_ladybird_test_set_session_permission_defaults(ElarisLadybird*, uint64_t id, char const* json);
extern "C" int32_t elaris_ladybird_test_set_session_site_permission(ElarisLadybird*, uint64_t id, char const* site,
                                                                    char const* key, int32_t choice);
extern "C" int32_t elaris_ladybird_test_session_view(ElarisLadybird*, uint64_t id, uint64_t tab, ElarisLadybirdView**);
extern "C" int32_t elaris_ladybird_test_close_session(ElarisLadybird*, uint64_t id);
/* Negative control: removes the guard that stops network children after a root is replaced. */
extern "C" int32_t elaris_ladybird_test_drop_storage_guard(ElarisLadybird*, uint64_t id);
enum class ClearCategory { SiteData, HttpCache };
extern "C" int32_t elaris_ladybird_test_clear_session(ElarisLadybird*, uint64_t id, ClearCategory);
extern "C" int32_t elaris_ladybird_test_set_session_force_dark(ElarisLadybird*, uint64_t id, int32_t enabled,
                                                               char const* json);
extern "C" int32_t elaris_ladybird_test_set_session_autoplay(ElarisLadybird*, uint64_t id, int32_t default_policy,
                                                             char const* json);
extern "C" int32_t elaris_ladybird_test_set_session_content_blocking(ElarisLadybird*, uint64_t id, int32_t enabled,
                                                                     char const* json);
extern "C" int32_t elaris_ladybird_test_view_content_blocking(ElarisLadybirdView*, int32_t* enabled, uint64_t* sites);
extern "C" int32_t elaris_ladybird_test_clear_session_data(ElarisLadybird*, uint64_t id, int64_t since_ms,
                                                           int32_t flags, uint64_t request_id);
extern "C" int32_t elaris_ladybird_test_session_data_root(ElarisLadybird*, uint64_t id, char* out, size_t capacity);
extern "C" int32_t elaris_ladybird_test_crash_in_session_write(ElarisLadybird*, uint64_t id, int exit_code);
extern "C" int32_t elaris_ladybird_test_session_database_intact(ElarisLadybird*, uint64_t id);
extern "C" int32_t elaris_ladybird_test_view_permission(ElarisLadybirdView*, char const* site, char const* key,
                                                        int32_t* blocked, int32_t* decision);
extern "C" int32_t elaris_ladybird_test_view_force_dark(ElarisLadybirdView*, int32_t* enabled, uint64_t* overrides);
extern "C" int32_t elaris_ladybird_test_session_start_download(ElarisLadybird*, uint64_t session_id, char const* url,
                                                               char const* suggested_filename, char const* directory,
                                                               uint64_t* download_id);
extern "C" int32_t elaris_ladybird_test_session_start_download_to(ElarisLadybird*, uint64_t session_id, char const* url,
                                                                  char const* destination, uint64_t* download_id);
extern "C" int32_t elaris_ladybird_test_pause_session_download(ElarisLadybird*, uint64_t session_id,
                                                               uint64_t download_id, int32_t pause);
extern "C" int32_t elaris_ladybird_test_cancel_session_download(ElarisLadybird*, uint64_t session_id,
                                                                uint64_t download_id);
extern "C" uint64_t elaris_ladybird_test_session_child(ElarisLadybirdView*, bool network, bool terminate);

// 0 expects cleared stores, 1 and 2 identify the distinct fixture values.
extern "C" bool elaris_ladybird_test_session_stores(ElarisLadybirdView*, unsigned value, bool seed);

extern "C" int32_t elaris_ladybird_test_pause_transfer(ElarisLadybirdView* handle, bool pause, uint64_t* id);
