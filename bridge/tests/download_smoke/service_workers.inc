// Run on a separate profile root from the download fixtures so worker events and HTTP state cannot affect them.
static bool service_worker_probe(ElarisLadybird* bridge, Events& events, std::string const& origin,
                                 std::string_view phase) {
    uint64_t a{}, b{};
    if (!check(elaris_ladybird_test_open_session(bridge, 1, &a), "open worker owner A") ||
        !check(elaris_ladybird_test_open_session(bridge, 2, &b), "open worker owner B") || a == b)
        return false;

    using View = std::unique_ptr<ElarisLadybirdView, decltype(&elaris_ladybird_destroy_view)>;
    auto open = [&](uint64_t session, uint64_t tab) {
        ElarisLadybirdView* view{};
        check(elaris_ladybird_session_view(bridge, session, tab, &view), "open worker view");
        return View(view, elaris_ladybird_destroy_view);
    };
    auto load = [&](View const& view, uint64_t tab, std::string_view route, std::string_view expected) {
        events.titles.erase(tab);
        auto url = origin + "/privacy/service/scope/" + std::string(route);
        if (view && check(elaris_ladybird_load(view.get(), url.c_str()), "load worker fixture") &&
            pump_until(bridge, [&] { return events.titles[tab] == expected; }, 10s))
            return true;
        std::cerr << phase << " tab " << tab << " " << route << " expected " << expected << " got "
                  << events.titles[tab] << '\n';
        return false;
    };
    auto drain = [&](uint64_t session, bool clear) {
        int32_t result{};
        // Ladybird allows an idle worker ten seconds to stop after its last client unloads.
        if (!pump_until(
                bridge,
                [&] {
                    result = clear ? elaris_ladybird_test_clear_session(bridge, session, ClearCategory::SiteData)
                                   : elaris_ladybird_close_session(bridge, session);
                    return result != 1;
                },
                20s)) {
            std::cerr << phase << " worker session " << session << " did not " << (clear ? "clear" : "retire") << '\n';
            return false;
        }
        return check(result, clear ? "clear worker site data" : "drain worker session");
    };
    constexpr std::string_view empty = "0:none:empty:network";
    constexpr std::string_view alpha = "1:alpha.js:alpha:alpha";
    constexpr std::string_view beta = "1:beta.js:beta:beta";
    auto one = open(a, 401);
    auto two = open(b, 402);
    if (phase == "service-seed") {
        // Query the same origin and scope while A has an active worker and B has not registered one.
        if (!load(one, 401, "register-alpha", "active") || !load(two, 402, "check", empty))
            return false;
        auto peer = open(a, 403);
        if (!load(peer, 403, "check", alpha) || !load(two, 402, "register-beta", "active") ||
            !load(two, 402, "check", beta) || !load(peer, 403, "check", alpha))
            return false;
    } else if (phase == "service-clear") {
        // Both must survive a fresh process, with matching script, controller, cache, and response.
        if (!load(one, 401, "check", alpha) || !load(two, 402, "check", beta))
            return false;
        if (elaris_ladybird_test_clear_session(bridge, a, ClearCategory::SiteData) != 1) {
            std::cerr << "Worker site-data clear did not wait for the active view\n";
            return false;
        }
        one.reset();
        if (!drain(a, true) || !check(elaris_ladybird_test_open_session(bridge, 1, &a), "reopen cleared worker owner"))
            return false;
        one = open(a, 401);
        if (!load(one, 401, "check", empty) || !load(two, 402, "check", beta))
            return false;
    } else if (phase != "service-verify" || !load(one, 401, "check", empty) || !load(two, 402, "check", beta)) {
        return false;
    }
    one.reset();
    two.reset();
    // A successful retirement acknowledges that the bridge no longer holds native session/worker resources.
    return drain(a, false) && drain(b, false);
}

static bool service_worker_restart_probe(char** argv, std::string origin) {
    auto profile = (std::filesystem::canonical(argv[2]) / "service-workers").string();
    std::filesystem::create_directories(profile);
    for (std::string phase : {"service-seed", "service-clear", "service-verify"}) {
        std::cerr << "Starting session phase: " << phase << '\n';
        char* args[]{argv[0], argv[1], profile.data(), origin.data(), phase.data(), nullptr};
        pid_t pid{};
        int status{};
        if (posix_spawn(&pid, argv[0], nullptr, nullptr, args, environ) || waitpid(pid, &status, 0) != pid ||
            !WIFEXITED(status) || WEXITSTATUS(status) != 0) {
            std::cerr << "Service worker isolation probe failed during " << phase << " status " << status << '\n';
            return false;
        }
    }
    return true;
}
