// SPDX-License-Identifier: GPL-3.0-only
#pragma once

#include <algorithm>
#include <cstddef>
#include <optional>
#include <string>
#include <string_view>

inline constexpr size_t network_preview_bytes = 32 * 1024;

class NetworkPreview {
  public:
    void set_text(bool text) {
        m_text = text;
        if (!text) {
            std::string{}.swap(m_preview);
            m_truncated = false;
        }
    }

    void append(std::string_view data) {
        // Ladybird delivers the response headers and body through separate IPC and pipe events.
        // Keep a bounded prefix until the content type is known; never expose a non-text response.
        if (m_text == false || data.empty())
            return;
        auto count = std::min(data.size(), network_preview_bytes - m_preview.size());
        m_preview.append(data.data(), count);
        m_truncated |= count < data.size();
    }

    bool is_text() const {
        return m_text.value_or(false);
    }
    bool truncated() const {
        return m_truncated;
    }
    std::string const& preview() const {
        return m_preview;
    }

  private:
    std::optional<bool> m_text;
    bool m_truncated{};
    std::string m_preview;
};
