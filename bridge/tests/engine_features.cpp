// Checks engine behaviours that Elaris relies on: the bundled site compatibility rules load and override the user agent
// for the sites they name, a PDF opens in Ladybird's pdf.js viewer instead of downloading, and enabling content
// blocking starts a filter-list download even when background updates are disabled, and custom
// filters and imported lists reach Ladybird's content blocker.

#include <elaris_ladybird.h>

#include <AK/JsonValue.h>

#include <LibURL/Parser.h>
#include <LibWebCommon/Loader/SiteCompatibility.h>
#include <LibWebCommon/Loader/UserAgent.h>
#include <LibWebView/Application.h>
#include <LibWebView/ExtensionRegistry.h>
#include <LibWebView/Settings.h>

#include <chrono>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <string>
#include <thread>

#include "dev_options.h"

namespace {

struct Events {
    std::string title;
    bool saw_viewer_title = false;
    bool downloaded = false;
};

void on_event(void* context, ElarisLadybirdEvent const* event) {
    auto& events = *static_cast<Events*>(context);
    if (event->kind == ELARIS_LADYBIRD_DOWNLOAD)
        events.downloaded = true;
    if (event->kind != ELARIS_LADYBIRD_TITLE)
        return;
    events.title = event->text ? event->text : "";
    events.saw_viewer_title = events.saw_viewer_title || events.title == "PDF.js viewer";
}

bool check(int32_t result, char const* operation) {
    if (result == 0)
        return true;
    std::cerr << operation << " failed: " << elaris_ladybird_last_error() << '\n';
    return false;
}

// Applies the bundled rules to a page origin, the way a fetch from that page does.
bool user_agent_for(WebView::Application const& application, char const* page, String& user_agent) {
    auto url = URL::Parser::basic_parse(StringView(page, strlen(page)));
    if (!url.has_value())
        return false;
    auto data = Web::SiteCompatibilityData::from_json(application.site_compatibility_data());
    if (data.is_error())
        return false;
    auto origin = url->origin();
    user_agent = data.value().user_agent_for(origin, origin, Web::default_user_agent);
    return true;
}

bool site_compatibility_loads() {
    auto const& application = WebView::Application::the();
    String cnn_user_agent;
    String example_user_agent;
    if (!application.site_compatibility_data().is_array() ||
        application.site_compatibility_data().as_array().is_empty()) {
        std::cerr << "the bundled site compatibility data did not load\n";
        return false;
    }
    if (!user_agent_for(application, "https://cnn.com/", cnn_user_agent) ||
        !user_agent_for(application, "https://example.com/", example_user_agent)) {
        std::cerr << "could not apply the site compatibility data\n";
        return false;
    }
    if (cnn_user_agent.bytes_as_string_view().contains("Ladybird"sv)) {
        std::cerr << "cnn.com should hide Ladybird from its user agent\n";
        return false;
    }
    if (!example_user_agent.bytes_as_string_view().contains("Ladybird"sv)) {
        std::cerr << "example.com should keep Ladybird in its user agent\n";
        return false;
    }
    return true;
}

bool pdf_opens_in_viewer(ElarisLadybird* bridge, Events& events, std::string const& url) {
    ElarisLadybirdView* view = nullptr;
    if (!check(elaris_ladybird_create_view(bridge, 1, &view), "create view") ||
        !check(elaris_ladybird_resize(view, 800, 600, 1), "resize view") ||
        !check(elaris_ladybird_load(view, url.c_str()), "load PDF"))
        return false;

    auto deadline = std::chrono::steady_clock::now() + std::chrono::seconds(30);
    while (!(events.saw_viewer_title && events.title == "sample.pdf") && std::chrono::steady_clock::now() < deadline) {
        if (!check(elaris_ladybird_pump(bridge), "pump"))
            break;
        std::this_thread::sleep_for(std::chrono::milliseconds(5));
    }
    elaris_ladybird_destroy_view(view);

    if (events.downloaded) {
        std::cerr << "the PDF downloaded instead of opening in the viewer\n";
        return false;
    }
    if (!events.saw_viewer_title || events.title != "sample.pdf") {
        std::cerr << "the PDF viewer did not open the document; last title '" << events.title << "'\n";
        return false;
    }
    return true;
}

// Turns the content blocker on with two built-in lists, checks that missing lists start downloading, then turns it off
// and reads the engine's settings back each time.
bool content_blocker_settings_apply(ElarisLadybird* bridge) {
    auto& settings = WebView::Application::settings();
    auto lists_need_download =
        !WebView::Application::the().content_blocker_list_last_updated_at("easyList"sv).has_value() ||
        !WebView::Application::the().content_blocker_list_last_updated_at("easyPrivacy"sv).has_value();
    auto enabled_list = [&](StringView identifier) {
        auto list = settings.content_blocker_list(identifier);
        return list.has_value() && list.value().enabled;
    };
    if (!check(elaris_ladybird_set_content_blocking(bridge, 1, R"(["easyList","easyPrivacy"])"),
               "enable content blocking"))
        return false;
    if (!settings.content_blocker_enabled() || !enabled_list("easyList"sv) || !enabled_list("easyPrivacy"sv) ||
        enabled_list("fanboySocial"sv)) {
        std::cerr << "the engine did not apply the enabled content blocker lists\n";
        return false;
    }
    if (lists_need_download && !WebView::Application::the().content_blocker_list_update_in_progress()) {
        std::cerr << "enabling content blocking did not start downloading missing filter lists\n";
        return false;
    }
    if (elaris_ladybird_set_content_blocking(bridge, 1, "{") == 0) {
        std::cerr << "malformed content blocker lists unexpectedly succeeded\n";
        return false;
    }
    if (!check(elaris_ladybird_set_content_blocking(bridge, 0, "[]"), "disable content blocking"))
        return false;
    if (settings.content_blocker_enabled() || enabled_list("easyList"sv)) {
        std::cerr << "disabling content blocking did not reach the engine\n";
        return false;
    }
    return true;
}

bool custom_content_blocker_filters_apply(ElarisLadybird* bridge) {
    auto& settings = WebView::Application::settings();
    if (!check(elaris_ladybird_set_custom_content_blocker_filters(bridge, "||ads.example^"),
               "set custom content blocker filters"))
        return false;
    if (settings.custom_content_blocker_filters() != "||ads.example^"sv) {
        std::cerr << "the engine did not apply the custom filters\n";
        return false;
    }
    if (!check(elaris_ladybird_import_content_blocker_list(bridge, "Elaris test list", "||local-ads.example^"),
               "import local content blocker list"))
        return false;
    String imported_identifier;
    for (auto const& list : settings.content_blocker_lists())
        if (!list.built_in && list.name == "Elaris test list"sv)
            imported_identifier = list.identifier;
    if (imported_identifier.is_empty()) {
        std::cerr << "the local filter list was not added to Ladybird's settings\n";
        return false;
    }
    char* list_json = nullptr;
    if (!check(elaris_ladybird_content_blocker_lists(bridge, &list_json), "read custom content blocker lists"))
        return false;
    bool listed = list_json && std::string(list_json).find("Elaris test list") != std::string::npos;
    elaris_ladybird_free_string(list_json);
    if (!listed) {
        std::cerr << "the imported list was not visible to Elaris\n";
        return false;
    }
    if (!check(elaris_ladybird_set_content_blocking(bridge, 1, R"(["easyList","easyPrivacy"])"),
               "enable content blocking with the imported list"))
        return false;
    auto imported = settings.content_blocker_list(imported_identifier);
    if (!imported.has_value() || !imported->enabled) {
        std::cerr << "enabling built-in filters disabled the imported list\n";
        return false;
    }
    if (!check(elaris_ladybird_set_content_blocking(bridge, 0, "[]"), "disable content blocking with imported list"))
        return false;
    imported = settings.content_blocker_list(imported_identifier);
    if (!imported.has_value() || !imported->enabled) {
        std::cerr << "disabling content blocking disabled the imported list\n";
        return false;
    }
    if (!check(elaris_ladybird_remove_content_blocker_list(bridge, imported_identifier.to_byte_string().characters()),
               "remove local content blocker list"))
        return false;
    if (settings.content_blocker_list(imported_identifier).has_value()) {
        std::cerr << "the imported list remained in Ladybird settings after removal\n";
        return false;
    }
    return true;
}

} // namespace

int main(int argc, char** argv) {
    apply_dev_options_from_environment();
    if (argc != 4) {
        std::cerr << "usage: elaris_ladybird_engine_features RESOURCE_DIR PROFILE_DIR PDF_FILE\n";
        return 2;
    }

    Events events;
    ElarisLadybird* bridge = nullptr;
    auto profile_dir = std::filesystem::absolute(argv[2]).string();
    // Metadata only, with no package or code to execute. An embedded registry must not consult this profile.
    auto extension_dir = std::filesystem::path(profile_dir) / "data" / "Extensions";
    std::filesystem::create_directories(extension_dir);
    std::ofstream metadata(extension_dir / "InstalledExtensions.json");
    metadata << R"({"extensions":[{"id":"fixture@example.com","enabled":false,)"
                R"("uuid":"c4ccfc3f-bc74-45d1-94b8-37410ef506c3"}]})";
    metadata.close();
    if (!metadata)
        return 1;
    if (!check(elaris_ladybird_create(argv[1], profile_dir.c_str(), on_event, &events, &bridge), "initialize"))
        return 1;

    auto pdf_url = "file://" + std::filesystem::absolute(argv[3]).string();
    bool empty_registry = WebView::Application::extension_registry().installed().is_empty();
    if (!empty_registry)
        std::cerr << "the embedded engine read installed extension metadata\n";
    bool passed = empty_registry && site_compatibility_loads() && pdf_opens_in_viewer(bridge, events, pdf_url) &&
                  content_blocker_settings_apply(bridge) && custom_content_blocker_filters_apply(bridge);
    elaris_ladybird_destroy(bridge);
    std::filesystem::remove_all(profile_dir);
    return passed ? 0 : 1;
}
