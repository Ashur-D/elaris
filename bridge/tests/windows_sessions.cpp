// SPDX-License-Identifier: GPL-3.0-only
#include <fstream>
#include <random>

#include "ladybird_sessions.h"

namespace fs = std::filesystem;

static bool record(fs::path const& generation, fs::path const& directory) {
    auto encoded = directory.u8string();
    std::ofstream journal(generation / "destinations", std::ios::binary | std::ios::app);
    journal.write(reinterpret_cast<char const*>(encoded.data()), static_cast<std::streamsize>(encoded.size()));
    return static_cast<bool>(journal << '\n');
}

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
        if (!record(abandoned, downloads) || !(std::ofstream(abandoned / "part") << "partial") ||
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

static bool unavailable_destination(fs::path const& root) {
    // Replacing the directory with a file makes it inaccessible even when running as administrator.
    auto offline = root / "offline";
    Elaris::PrivateDownloads live;
    if (!(std::ofstream(offline) << "keep") || !live.create(root) || !record(live.path(), offline) ||
        !(std::ofstream(live.path() / "partial") << "private"))
        return false;
    auto directory = live.path();
    Elaris::PrivateDownloads next;
    return live.remove(root) && !fs::exists(directory) && next.create(root) && next.remove(root) && fs::remove(offline);
}

static bool independent_recovery(fs::path const& root) {
    auto blocked = root / "blocked";
    auto downloads = root / "Downloads";
    if (!(std::ofstream(blocked) << "keep") || !fs::create_directory(downloads))
        return false;
    for (int i = 0; i < 2; ++i) {
        Elaris::PrivateDownloads old;
        if (!old.create(root) || !(std::ofstream(old.path() / "part") << "partial"))
            return false;
    }
    fs::path first, second;
    for (auto const& entry : fs::directory_iterator(root)) {
        if (entry.path().filename().native().starts_with(L"Private-"))
            (first.empty() ? first : second) = entry.path();
    }
    auto staged = downloads / (L"." + first.filename().native() + L".42.16eeedab-e9ec-4850-9b99-55ce7ba6b8f7.download");
    if (first.empty() || second.empty() || !record(first, blocked) || !record(first, downloads) ||
        !(std::ofstream(staged) << "private"))
        return false;
    if (Elaris::PrivateDownloads::recover(root) || fs::exists(staged) || fs::exists(second) ||
        !fs::exists(first / "destinations") || !fs::remove(blocked))
        return false;
    return Elaris::PrivateDownloads::recover(root) && !fs::exists(first) && fs::remove(downloads);
}

int main() {
    auto root = fs::temp_directory_path() / ("elaris-sessions-" + std::to_string(std::random_device{}()));
    if (!fs::create_directory(root) || !exercise(root))
        return 1;
    if (!unavailable_destination(root))
        return 2;
    if (!independent_recovery(root))
        return 3;
    return fs::remove(root / "Identity-one") && fs::remove(root) ? 0 : 1;
}
