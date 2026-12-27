// SPDX-License-Identifier: GPL-3.0-only

static constexpr size_t network_preview_bytes = 32 * 1024;

static bool textual_content(Vector<HTTP::Header> const& headers) {
    for (auto const& header : headers) {
        if (!header.name.equals_ignoring_ascii_case("content-type"sv))
            continue;
        auto type = header.value.to_lowercase();
        return type.starts_with("text/"sv) || type.contains("json"sv) || type.contains("xml"sv) ||
               type.contains("javascript"sv) || type.contains("x-www-form-urlencoded"sv);
    }
    return false;
}

static JsonArray network_headers(Vector<HTTP::Header> const& headers) {
    JsonArray values;
    size_t remaining = network_preview_bytes;
    for (auto const& header : headers) {
        if (values.size() == 128)
            break;
        auto name = header.name.to_lowercase();
        auto sensitive = name == "authorization"sv || name == "proxy-authorization"sv || name == "cookie"sv ||
                         name == "set-cookie"sv || name == "x-api-key"sv;
        auto value = sensitive ? "[redacted]"sv : header.value.view();
        if (header.name.length() + value.length() > remaining)
            continue;
        remaining -= header.name.length() + value.length();
        JsonArray pair;
        pair.must_append(String::from_utf8_with_replacement_character(header.name));
        pair.must_append(String::from_utf8_with_replacement_character(value));
        values.must_append(AK::move(pair));
    }
    return values;
}

static JsonObject network_event(StringView phase, u64 sequence) {
    JsonObject event;
    event.set("phase"sv, phase);
    event.set("id"sv, sequence);
    return event;
}

static void attach_network(ElarisLadybirdView* handle) {
    auto& view = *handle->view;
    view.on_network_request_started = [handle](u64 id, URL::URL const& url, ByteString const& method,
                                               Vector<HTTP::Header> const& headers, ByteBuffer body,
                                               Optional<String> initiator, String, bool navigation, auto) {
        auto& inspector = *handle->inspector;
        if (!inspector.recording)
            return;
        if (inspector.requests.size() >= 512)
            inspector.requests.erase(inspector.requests.begin());
        auto& request = inspector.requests[id];
        request = {};
        request.sequence = ++inspector.sequence;
        auto event = network_event("start"sv, request.sequence);
        auto address = url.to_string();
        event.set("url"sv, String::from_utf8_with_replacement_character(address.bytes_as_string_view().substring_view(
                               0, std::min(address.bytes().size(), network_preview_bytes))));
        event.set("method"sv, method.view());
        event.set("initiator"sv, navigation              ? "document"sv
                                 : initiator.has_value() ? initiator->bytes_as_string_view()
                                                         : "other"sv);
        event.set("headers"sv, network_headers(headers));
        if (!body.is_empty() && textual_content(headers)) {
            event.set("payload"sv, String::from_utf8_with_replacement_character(
                                       StringView{body.data(), std::min(body.size(), network_preview_bytes)}));
            event.set("truncated"sv, body.size() > network_preview_bytes);
        }
        inspector_event(handle, "network"sv, AK::move(event));
    };
    view.on_network_response_headers_received = [handle](u64 id, u32 status, Optional<String> const& reason,
                                                         Vector<HTTP::Header> const& headers,
                                                         Requests::CacheState cache) {
        auto& requests = handle->inspector->requests;
        auto it = requests.find(id);
        if (it == requests.end())
            return;
        it->second.text = textual_content(headers);
        auto event = network_event("headers"sv, it->second.sequence);
        event.set("status"sv, status);
        if (reason.has_value())
            event.set("reason"sv, *reason);
        event.set("headers"sv, network_headers(headers));
        event.set("cache"sv, cache == Requests::CacheState::Local       ? "local"sv
                             : cache == Requests::CacheState::Validated ? "validated"sv
                                                                        : ""sv);
        inspector_event(handle, "network"sv, AK::move(event));
    };
    view.on_network_response_body_received = [handle](u64 id, ByteBuffer data) {
        auto& requests = handle->inspector->requests;
        auto it = requests.find(id);
        if (it == requests.end() || !it->second.text || data.is_empty())
            return;
        auto& request = it->second;
        auto count = std::min(data.size(), network_preview_bytes - request.preview.size());
        request.preview.append(reinterpret_cast<char const*>(data.data()), count);
        request.truncated |= count < data.size();
    };
    view.on_network_request_finished = [handle](u64 id, u64 size, Requests::RequestTimingInfo const& timing,
                                                Optional<Requests::NetworkError> const& error) {
        auto& requests = handle->inspector->requests;
        auto it = requests.find(id);
        if (it == requests.end())
            return;
        auto const& request = it->second;
        auto event = network_event("finish"sv, request.sequence);
        auto phase = [](i64 start, i64 end) -> i64 { return end > start ? end - start : 0; };
        event.set("size"sv, size);
        event.set("dns"sv, phase(timing.domain_lookup_start_microseconds, timing.domain_lookup_end_microseconds));
        event.set("connect"sv, phase(timing.connect_start_microseconds, timing.connect_end_microseconds));
        event.set("wait"sv, phase(timing.request_start_microseconds, timing.response_start_microseconds));
        event.set("download"sv, phase(timing.response_start_microseconds, timing.response_end_microseconds));
        event.set("elapsed"sv, timing.response_end_microseconds);
        if (error.has_value())
            event.set("error"sv, Requests::network_error_to_string(*error));
        if (request.text) {
            event.set("preview"sv, String::from_utf8_with_replacement_character(
                                       StringView{request.preview.data(), request.preview.size()}));
            event.set("truncated"sv, request.truncated);
        }
        requests.erase(it);
        inspector_event(handle, "network"sv, AK::move(event));
    };
}
