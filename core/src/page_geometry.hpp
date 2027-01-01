#ifndef PHO_DOCS_PAGE_GEOMETRY_HPP
#define PHO_DOCS_PAGE_GEOMETRY_HPP

#include <charconv>
#include <cstddef>
#include <optional>
#include <string>
#include <string_view>
#include <system_error>

namespace pho {
inline constexpr std::size_t kMaxPageGeometryPages = 1024;
inline constexpr std::size_t kMaxPageGeometryBytes = kMaxPageGeometryPages * 64;
inline constexpr long kMaxPageGeometryTwips = 1000000;

// Writer's list is x,y,w,h in document twips, semicolon separated. A
// partial, overlapping/spread, oversized or invalid list is unavailable.
inline std::optional<std::string> parse_page_geometry(std::string_view input, long width, long height, int count) {
    if (width <= 0 || height <= 0 || width > kMaxPageGeometryTwips || height > kMaxPageGeometryTwips || count <= 0 ||
        static_cast<std::size_t>(count) > kMaxPageGeometryPages || input.size() > kMaxPageGeometryBytes)
        return std::nullopt;
    const auto trim = [&input]() {
        while (!input.empty() && input.front() == ' ')
            input.remove_prefix(1);
    };
    const auto number = [&input, &trim](long &out) {
        trim();
        if (input.empty())
            return false;
        const auto parsed = std::from_chars(input.data(), input.data() + input.size(), out);
        if (parsed.ec != std::errc{} || out < 0 || out > kMaxPageGeometryTwips)
            return false;
        input.remove_prefix(static_cast<std::size_t>(parsed.ptr - input.data()));
        return true;
    };
    const auto separator = [&input, &trim](char expected) {
        trim();
        if (input.empty() || input.front() != expected)
            return false;
        input.remove_prefix(1);
        return true;
    };
    std::string pages;
    long previous_bottom = 0;
    for (int i = 0; i < count; ++i) {
        long x = 0, y = 0, w = 0, h = 0;
        if (!number(x) || !separator(',') || !number(y) || !separator(',') || !number(w) || !separator(',') || !number(h) || w == 0 || h == 0 ||
            y < previous_bottom || x + w > width || y + h > height)
            return std::nullopt;
        previous_bottom = y + h;
        if (i > 0)
            pages += ',';
        pages += "{\"x\":" + std::to_string(x) + ",\"y\":" + std::to_string(y) + ",\"width\":" + std::to_string(w) +
                 ",\"height\":" + std::to_string(h) + "}";
        if (i + 1 < count && !separator(';'))
            return std::nullopt;
    }
    trim();
    if (!input.empty())
        return std::nullopt;
    return "{\"type\":\"page_geometry\",\"geometry\":{\"width_twips\":" + std::to_string(width) + ",\"height_twips\":" + std::to_string(height) +
           ",\"page_count\":" + std::to_string(count) + ",\"pages\":[" + pages + "]}}";
}
} // namespace pho

#endif
