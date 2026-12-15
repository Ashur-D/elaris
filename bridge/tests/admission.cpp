// Links the library as shipped, without the test-only admission switch, and checks that it opens no session beyond the
// default profile's while the default session keeps working.
#include <elaris_ladybird.h>

#include <filesystem>
#include <iostream>
#include <string_view>

#include "dev_options.h"

namespace fs = std::filesystem;

static void on_event(void*, ElarisLadybirdEvent const*) {}

static bool expect(bool condition, char const* what) {
    if (!condition)
        std::cerr << "admission: " << what << " (last error: " << elaris_ladybird_last_error() << ")\n";
    return condition;
}

int main(int argc, char** argv) {
    if (argc != 3) {
        std::cerr << "usage: elaris_ladybird_admission_smoke <resources> <profile>\n";
        return 2;
    }
    apply_dev_options_from_environment();
    ElarisLadybird* bridge{};
    if (elaris_ladybird_create(argv[1], argv[2], on_event, nullptr, &bridge) != 0) {
        std::cerr << "admission: cannot start the engine: " << elaris_ladybird_last_error() << '\n';
        return 1;
    }
    bool ok = expect(elaris_ladybird_additional_profiles_admitted() == 0, "the shipped library admits profiles");

    auto root = fs::absolute(argv[2]) / "other-profile";
    auto data = root / "data";
    auto cache = root / "cache";
    fs::create_directories(data);
    fs::create_directories(cache);
    uint64_t session = 0;
    ok &= expect(elaris_ladybird_open_session_at(bridge, data.c_str(), cache.c_str(), &session) != 0 && session == 0,
                 "a second profile's session opened");
    ok &= expect(std::string_view(elaris_ladybird_last_error()) == "this build does not admit additional profiles",
                 "the refusal named another reason");
    // Refused before touching the roots: nothing was locked, created or written in them.
    ok &= expect(fs::is_empty(data) && fs::is_empty(cache), "a refused session touched its roots");

    // With no session to act on, every session call refuses, whatever number it is given.
    ElarisLadybirdView* view{};
    ok &= expect(elaris_ladybird_session_view(bridge, 1, 900, &view) != 0 && !view, "a view opened in a session");
    ok &=
        expect(elaris_ladybird_session_start_download(bridge, 1, "http://127.0.0.1/", nullptr, nullptr, &session) != 0,
               "a transfer started in a session");
    ok &= expect(elaris_ladybird_close_session(bridge, 1) != 0, "a session closed that was never open");

    ElarisLadybirdView* plain{};
    ok &= expect(elaris_ladybird_create_view(bridge, 901, &plain) == 0 && plain, "the default session stopped working");
    if (plain)
        elaris_ladybird_destroy_view(plain);
    elaris_ladybird_destroy(bridge);
    return ok ? 0 : 1;
}
