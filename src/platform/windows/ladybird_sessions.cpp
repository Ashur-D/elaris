// SPDX-License-Identifier: GPL-3.0-only
#include "ladybird_sessions.h"

#include <random>
#include <string_view>
#include <vector>

#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>

namespace Elaris {
namespace fs = std::filesystem;

struct CloseHandleOnExit {
    void operator()(HANDLE handle) const {
        CloseHandle(handle);
    }
};
using Handle = std::unique_ptr<void, CloseHandleOnExit>;

static Handle open_entry(fs::path const& path, DWORD access, bool directory, bool* missing = nullptr) {
    // Pin the name while inspecting or removing it. Never follow a reparse point.
    Handle handle(CreateFileW(path.c_str(), access | FILE_READ_ATTRIBUTES, FILE_SHARE_READ | FILE_SHARE_WRITE, nullptr,
                              OPEN_EXISTING, FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS, nullptr));
    if (handle.get() == INVALID_HANDLE_VALUE) {
        auto error = GetLastError();
        if (missing)
            *missing = error == ERROR_FILE_NOT_FOUND || error == ERROR_PATH_NOT_FOUND;
        handle.release();
        return {};
    }
    BY_HANDLE_FILE_INFORMATION info{};
    if (!GetFileInformationByHandle(handle.get(), &info) || (info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) ||
        !!(info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) != directory || (!directory && info.nNumberOfLinks != 1))
        return {};
    return handle;
}

static bool mark_for_deletion(HANDLE entry) {
    FILE_DISPOSITION_INFO disposition{TRUE};
    return SetFileInformationByHandle(entry, FileDispositionInfo, &disposition, sizeof(disposition));
}

static bool inspect(fs::path const& root, bool clear, bool allow_directories) {
    std::error_code error;
    fs::directory_iterator it(root, error);
    for (; !error && it != fs::directory_iterator{}; it.increment(error)) {
        auto const& path = it->path();
        if (path.filename() == L".elaris-lock")
            continue;
        bool directory = it->is_directory(error);
        if (error || (directory && !allow_directories))
            return false;
        auto handle = open_entry(path, clear ? DELETE : 0, directory);
        if (!handle || (directory && !inspect(path, clear, true)) || (clear && !mark_for_deletion(handle.get())))
            return false;
    }
    return !error;
}

struct SessionDirectory::Lock {
    fs::path root;
    std::vector<Handle> ancestors;
    Handle file;
};

SessionDirectory::SessionDirectory() = default;
SessionDirectory::~SessionDirectory() = default;

static bool generation(fs::path const& path) {
    auto name = path.filename().native();
    return name.starts_with(L"Private-") && name.size() == 40 &&
           name.find_first_not_of(L"0123456789abcdef", 8) == std::wstring::npos;
}

bool SessionDirectory::acquire(fs::path const& path) {
    return path.filename().native().starts_with(L"Identity-") && lock_directory(path, true);
}

static bool pin_directory(fs::path const& path, bool create, std::vector<Handle>& ancestors, bool* missing = nullptr) {
    if (!path.is_absolute() || path.lexically_normal() != path)
        return false;
    auto current = path.root_path();
    for (auto const& component : path.relative_path()) {
        current /= component;
        if (create && (current == path || current == path.parent_path()) &&
            !CreateDirectoryW(current.c_str(), nullptr) && GetLastError() != ERROR_ALREADY_EXISTS)
            return false;
        auto handle = open_entry(current, 0, true, missing);
        if (!handle)
            return false;
        ancestors.push_back(std::move(handle));
    }
    return true;
}

bool SessionDirectory::lock_directory(fs::path const& path, bool create) {
    auto lock = std::make_unique<Lock>();
    if (m_lock || !pin_directory(path, create, lock->ancestors))
        return false;
    auto file = CreateFileW((path / L".elaris-lock").c_str(), GENERIC_READ | DELETE, 0, nullptr, OPEN_ALWAYS,
                            FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_DELETE_ON_CLOSE, nullptr);
    if (file == INVALID_HANDLE_VALUE)
        return false;
    lock->file.reset(file);
    lock->root = path;
    m_lock = std::move(lock);
    return valid();
}

bool SessionDirectory::valid() const {
    return m_lock && inspect(m_lock->root, false, !generation(m_lock->root));
}

bool SessionDirectory::clear_cache() const {
    return valid() && inspect(m_lock->root, true, !generation(m_lock->root));
}

bool SessionDirectory::create_marker(fs::path const& marker) const {
    return marker.parent_path() == path() && CreateDirectoryW(marker.c_str(), nullptr);
}

bool SessionDirectory::remove_marker(fs::path const& marker) const {
    return marker.parent_path() == path() && RemoveDirectoryW(marker.c_str());
}

fs::path const& SessionDirectory::path() const {
    return m_lock->root;
}

bool PrivateDownloads::create(fs::path const& root) {
    std::error_code error;
    fs::create_directories(root, error);
    if (error || !open_entry(root, 0, true))
        return false;
    std::random_device random;
    std::wstring name = L"Private-";
    for (int i = 0; i < 32; ++i)
        name += L"0123456789abcdef"[random() & 15];
    auto path = root / name;
    return CreateDirectoryW(path.c_str(), nullptr) && m_directory.lock_directory(path, false);
}

// move_private stages .Private-<token>.<id>.<uuid>.download next to the destination.
static bool staged_copy(std::wstring_view name, std::wstring_view prefix) {
    constexpr std::wstring_view suffix = L".download";
    if (!name.starts_with(prefix) || !name.ends_with(suffix))
        return false;
    name.remove_prefix(prefix.size());
    auto dot = name.find_first_not_of(L"0123456789");
    if (!dot || dot == name.npos || name[dot] != L'.' || name.size() != dot + 1 + 36 + suffix.size())
        return false;
    auto uuid = name.substr(dot + 1, 36);
    for (size_t i = 0; i < uuid.size(); ++i) {
        if (i == 8 || i == 13 || i == 18 || i == 23) {
            if (uuid[i] != L'-')
                return false;
        } else if (!((uuid[i] >= L'0' && uuid[i] <= L'9') || (uuid[i] >= L'a' && uuid[i] <= L'f')))
            return false;
    }
    return true;
}

static bool reclaim_staged(fs::path const& generation_path) {
    bool missing = false;
    auto journal = open_entry(generation_path / L"destinations", GENERIC_READ, false, &missing);
    if (!journal)
        return missing;
    std::string text(64 * 1024, '\0');
    DWORD size{};
    if (!ReadFile(journal.get(), text.data(), static_cast<DWORD>(text.size()), &size, nullptr) || size == text.size())
        return false;
    text.resize(size);
    auto prefix = L"." + generation_path.filename().native() + L".";
    if (text.find('\0') != text.npos)
        return false;
    for (size_t start = 0; start < text.size();) {
        auto end = text.find('\n', start);
        if (end == text.npos || end == start)
            return false;
        auto length = static_cast<int>(end - start);
        std::wstring directory(length, L'\0');
        auto count =
            MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, text.data() + start, length, directory.data(), length);
        if (!count)
            return false;
        directory.resize(count);
        start = end + 1;
        missing = false;
        std::vector<Handle> ancestors;
        if (!pin_directory(directory, false, ancestors, &missing)) {
            if (missing)
                continue;
            return false;
        }
        std::error_code error;
        fs::directory_iterator it(directory, error);
        for (; !error && it != fs::directory_iterator{}; it.increment(error)) {
            if (!staged_copy(it->path().filename().native(), prefix))
                continue;
            auto file = open_entry(it->path(), DELETE, false);
            if (!file || !mark_for_deletion(file.get()))
                return false;
        }
        if (error)
            return false;
    }
    return true;
}

bool PrivateDownloads::remove(fs::path const& root) {
    if (!m_directory.m_lock || path().parent_path() != root || !generation(path()) || !reclaim_staged(path()) ||
        !m_directory.clear_cache())
        return false;
    auto directory = path();
    m_directory.m_lock->file.reset();
    m_directory.m_lock->ancestors.pop_back();
    if (RemoveDirectoryW(directory.c_str()))
        return true;
    m_directory.m_lock.reset();
    return false;
}

bool PrivateDownloads::recover(fs::path const& root) {
    std::error_code error;
    if (!fs::exists(root, error))
        return !error;
    auto parent = open_entry(root, 0, true);
    if (!parent)
        return false;
    fs::directory_iterator it(root, error);
    for (; !error && it != fs::directory_iterator{}; it.increment(error)) {
        if (!generation(it->path()))
            continue;
        PrivateDownloads leftover;
        if (!leftover.m_directory.lock_directory(it->path(), false)) {
            if (GetLastError() == ERROR_SHARING_VIOLATION)
                continue;
            return false;
        }
        if (!leftover.remove(root))
            return false;
    }
    return !error;
}

} // namespace Elaris
