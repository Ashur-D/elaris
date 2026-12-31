// SPDX-License-Identifier: GPL-3.0-only
#include <fstream>
#include <random>

#include "ladybird_sessions.h"

namespace fs = std::filesystem;

static bool exercise(fs::path const& root) {
    auto path = root / "Identity-one";
    Elaris::SessionDirectory first;
    Elaris::SessionDirectory second;
    if (!first.acquire(path) || second.acquire(path) || !first.valid())
        return false;
    auto marker = path / "ClearHttpCache.pending";
    if (!first.create_marker(marker) || first.create_marker(marker) || !first.remove_marker(marker))
        return false;
    auto external = root / "outside";
    if (!(std::ofstream(external) << "keep"))
        return false;
    fs::create_hard_link(external, path / "linked");
    if (first.clear_cache() || !fs::exists(external) || !fs::remove(path / "linked") || !fs::remove(external))
        return false;
    if (!(std::ofstream(path / "cache") << "cache"))
        return false;
    if (!first.clear_cache() || fs::exists(path / "cache"))
        return false;

    Elaris::PrivateDownloads generation;
    if (!generation.create(root) || !(std::ofstream(generation.path() / "part") << "partial"))
        return false;
    if (!Elaris::PrivateDownloads::recover(root) || !fs::exists(generation.path() / "part"))
        return false;
    auto downloads = root / L"Downloads-\u00e9";
    if (!fs::create_directory(downloads))
        return false;
    constexpr auto suffix = L".42.16eeedab-e9ec-4850-9b99-55ce7ba6b8f7.download";
    fs::path staged;
    fs::path similar;
    fs::path abandoned;
    {
        Elaris::PrivateDownloads old;
        if (!old.create(root))
            return false;
        abandoned = old.path();
        auto prefix = L"." + abandoned.filename().native();
        staged = downloads / (prefix + suffix);
        similar = downloads / (prefix + L".keep.download");
        auto encoded = downloads.u8string();
        std::ofstream journal(abandoned / "destinations", std::ios::binary);
        journal.write(reinterpret_cast<char const*>(encoded.data()), static_cast<std::streamsize>(encoded.size()));
        if (!(journal << '\n') || !(std::ofstream(abandoned / "part") << "partial") ||
            !(std::ofstream(similar) << "keep"))
            return false;
    }
    auto other = downloads / (L"." + generation.path().filename().native() + suffix);
    if (!(std::ofstream(other) << "live"))
        return false;
    fs::create_hard_link(other, staged);
    if (Elaris::PrivateDownloads::recover(root) || !fs::exists(abandoned / "destinations") || !fs::exists(other) ||
        !fs::remove(staged) || !(std::ofstream(staged) << "private"))
        return false;
    return Elaris::PrivateDownloads::recover(root) && !fs::exists(abandoned) && !fs::exists(staged) &&
           fs::remove(other) && fs::remove(similar) && fs::remove(downloads) &&
           fs::exists(generation.path() / "part") && generation.remove(root);
}

int main() {
    auto root = fs::temp_directory_path() / ("elaris-sessions-" + std::to_string(std::random_device{}()));
    if (!fs::create_directory(root) || !exercise(root))
        return 1;
    return fs::remove(root / "Identity-one") && fs::remove(root) ? 0 : 1;
}
