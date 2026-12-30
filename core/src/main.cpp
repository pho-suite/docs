// PHO Docs C++ LOK bridge: stdio length-prefixed JSON requests and raw tile bytes.
// The Rust supervisor owns process creation, environment scrubbing, profile configuration and
// session directories. This binary validates argv, opens only files under --session-dir, applies
// the .uno:* allowlist/arg schema, drives LibreOfficeKit and returns bounded tile/state replies.

#include <LibreOfficeKit/LibreOfficeKit.h>
#include <LibreOfficeKit/LibreOfficeKitEnums.h>
#include <LibreOfficeKit/LibreOfficeKitInit.h>

#include "command_completion.hpp"

#if defined(__linux__)
#include "sandbox.hpp"
#endif

#include <algorithm>
#include <charconv>
#include <chrono>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <fstream>
#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#else
#include <cerrno>
#include <fcntl.h>
#include <sys/stat.h>
#include <unistd.h>
#endif
#include <map>
#include <mutex>
#include <optional>
#include <string>
#include <string_view>
#include <system_error>
#include <vector>

namespace {

namespace fs = std::filesystem;

constexpr std::uint32_t kMaxFrameBytes = 16u * 1024u * 1024u;
constexpr unsigned char kKindJson = 1;
constexpr unsigned char kKindState = 2;
constexpr unsigned char kKindBytes = 3;
constexpr int kProtocolVersion = 1;
constexpr std::uint32_t kMaxTileDimension = 1024;
constexpr std::size_t kMaxTileBytes = static_cast<std::size_t>(4u) * 1024u * 1024u;
constexpr std::size_t kMaxArgsBytes = 4096;
constexpr std::uintmax_t kMaxImageBytes = std::uintmax_t{10} * 1024u * 1024u;
constexpr std::size_t kMaxExtTextBytes = 4096;
constexpr std::size_t kMaxFileNameBytes = 128;
constexpr std::size_t kMaxEvents = 64;
constexpr std::size_t kMaxEventPayload = 4096;
constexpr std::size_t kMaxSelectionBytes = std::size_t{256} * 1024;
constexpr std::size_t kMaxPages = 1024;
constexpr std::size_t kMaxPageGeometryBytes = kMaxPages * 64;
constexpr long kMaxGeometryTwips = 1000000;

// The framed protocol uses logical indices; LibreOfficeKit expects button flags
// (postMouseEvent: 1 left, 2 middle, 4 right). Never forward an index verbatim.
constexpr int lok_mouse_button(int logical_button) { return logical_button >= 0 && logical_button <= 2 ? 1 << logical_button : 0; }
static_assert(lok_mouse_button(0) == 1);
static_assert(lok_mouse_button(1) == 2);
static_assert(lok_mouse_button(2) == 4);
static_assert(lok_mouse_button(-1) == 0 && lok_mouse_button(3) == 0);

// Writer's LOK page rectangle list uses semicolon-separated x,y,w,h in
// document twips. Reject unsupported (e.g. overlapping/spread) snapshots, never
// truncate to a partial page list or forward the raw library string.
std::string page_geometry_json(LibreOfficeKit *office, LibreOfficeKitDocument *doc) {
    std::string unavailable = "{\"type\":\"page_geometry\",\"geometry\":null}";
    if (doc->pClass->getPartPageRectangles == nullptr || doc->pClass->getDocumentSize == nullptr || doc->pClass->getParts == nullptr ||
        office->pClass->freeError == nullptr)
        return unavailable;
    long width = 0;
    long height = 0;
    doc->pClass->getDocumentSize(doc, &width, &height);
    if (width <= 0 || height <= 0 || width > kMaxGeometryTwips || height > kMaxGeometryTwips)
        return unavailable;
    const int count = doc->pClass->getParts(doc);
    if (count <= 0 || static_cast<std::size_t>(count) > kMaxPages)
        return unavailable;
    char *raw = doc->pClass->getPartPageRectangles(doc);
    if (raw == nullptr)
        return unavailable;
    std::size_t length = 0;
    while (length <= kMaxPageGeometryBytes && raw[length] != '\0')
        ++length;
    const std::string owned = length <= kMaxPageGeometryBytes ? std::string(raw, length) : std::string();
    office->pClass->freeError(raw);
    long confirmed_width = 0;
    long confirmed_height = 0;
    doc->pClass->getDocumentSize(doc, &confirmed_width, &confirmed_height);
    if (width != confirmed_width || height != confirmed_height || count != doc->pClass->getParts(doc))
        return unavailable;
    std::string_view input(owned);
    const auto trim = [&input]() {
        while (!input.empty() && input.front() == ' ')
            input.remove_prefix(1);
    };
    const auto number = [&input, &trim](long &out) {
        trim();
        if (input.empty())
            return false;
        const auto parsed = std::from_chars(input.data(), input.data() + input.size(), out);
        if (parsed.ec != std::errc{} || out < 0 || out > kMaxGeometryTwips)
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
        long x = 0;
        long y = 0;
        long w = 0;
        long h = 0;
        if (!number(x) || !separator(',') || !number(y) || !separator(',') || !number(w) || !separator(',') || !number(h) || w == 0 || h == 0 ||
            y < previous_bottom || x + w > width || y + h > height)
            return unavailable;
        previous_bottom = y + h;
        if (i > 0)
            pages += ',';
        pages += "{\"x\":" + std::to_string(x) + ",\"y\":" + std::to_string(y) + ",\"width\":" + std::to_string(w) +
                 ",\"height\":" + std::to_string(h) + "}";
        if (i + 1 < count && !separator(';'))
            return unavailable;
    }
    trim();
    if (!input.empty())
        return unavailable;
    return "{\"type\":\"page_geometry\",\"geometry\":{\"width_twips\":" + std::to_string(width) + ",\"height_twips\":" + std::to_string(height) +
           ",\"pages\":[" + pages + "]}}";
}

struct IncomingFrame {
    std::string payload;
    unsigned char kind = 0;
    bool eof = false;
};

bool read_frame(IncomingFrame &frame) {
    frame.eof = false;
    unsigned char header[4];
    std::size_t got = std::fread(header, 1, sizeof(header), stdin);
    if (got == 0) {
        if (std::ferror(stdin))
            return false;
        frame.eof = true;
        return true;
    }
    while (got < sizeof(header)) {
        std::size_t n = std::fread(header + got, 1, sizeof(header) - got, stdin);
        if (n == 0)
            return false;
        got += n;
    }
    const std::uint32_t length = (static_cast<std::uint32_t>(header[0]) << 24) | (static_cast<std::uint32_t>(header[1]) << 16) |
                                 (static_cast<std::uint32_t>(header[2]) << 8) | static_cast<std::uint32_t>(header[3]);
    if (length == 0 || length > kMaxFrameBytes)
        return false;
    std::vector<unsigned char> body(length);
    got = 0;
    while (got < body.size()) {
        std::size_t n = std::fread(body.data() + got, 1, body.size() - got, stdin);
        if (n == 0)
            return false;
        got += n;
    }
    frame.kind = body[0];
    frame.payload.assign(reinterpret_cast<const char *>(body.data() + 1), body.size() - 1);
    return true;
}

bool write_frame(const std::string &payload, unsigned char kind) {
    const std::size_t total = payload.size() + 1;
    if (total > kMaxFrameBytes)
        return false;
    const std::uint32_t length = static_cast<std::uint32_t>(total);
    const unsigned char header[4] = {static_cast<unsigned char>(length >> 24), static_cast<unsigned char>(length >> 16),
                                     static_cast<unsigned char>(length >> 8), static_cast<unsigned char>(length)};
    if (std::fwrite(header, 1, sizeof(header), stdout) != sizeof(header))
        return false;
    if (std::fwrite(&kind, 1, 1, stdout) != 1)
        return false;
    if (!payload.empty() && std::fwrite(payload.data(), 1, payload.size(), stdout) != payload.size())
        return false;
    return std::fflush(stdout) == 0;
}

std::string escape_json(const std::string &value) {
    std::string out;
    out.reserve(value.size() + 8);
    for (unsigned char byte : value) {
        switch (byte) {
        case '"':
            out += "\\\"";
            break;
        case '\\':
            out += "\\\\";
            break;
        case '\n':
            out += "\\n";
            break;
        case '\r':
            out += "\\r";
            break;
        case '\t':
            out += "\\t";
            break;
        default:
            if (byte < 0x20) {
                char buffer[8];
                std::snprintf(buffer, sizeof(buffer), "\\u%04x", byte);
                out += buffer;
            } else {
                out.push_back(static_cast<char>(byte));
            }
        }
    }
    return out;
}

enum class ScalarKind : std::uint8_t { String, Number, Bool, Null };

struct JsonScalar {
    std::string text;
    ScalarKind kind = ScalarKind::Null;
};

class JsonParser {
  public:
    explicit JsonParser(const std::string &text) : text_(text) {}

    bool parse_flat_object(std::map<std::string, JsonScalar> &out) { return parse_object(out, false); }

    bool parse_callback_object(std::map<std::string, JsonScalar> &out) { return parse_object(out, true); }

  private:
    bool parse_object(std::map<std::string, JsonScalar> &out, bool allow_nested) {
        skip_ws();
        if (!consume('{'))
            return false;
        skip_ws();
        if (consume('}'))
            return at_end();
        while (true) {
            std::string key;
            skip_ws();
            if (!parse_string(key))
                return false;
            skip_ws();
            if (!consume(':'))
                return false;
            skip_ws();
            JsonScalar value;
            if (allow_nested && pos_ < text_.size() && (text_[pos_] == '{' || text_[pos_] == '[')) {
                if (!skip_json_value(0))
                    return false;
            } else if (!parse_scalar(value)) {
                return false;
            }
            out[key] = std::move(value);
            skip_ws();
            if (consume('}'))
                return at_end();
            if (!consume(','))
                return false;
        }
    }

    const std::string &text_;
    std::size_t pos_ = 0;

    // Only trusted, size-bounded LOK callback payloads may contain nested
    // result data. The external request parser remains strictly flat.
    bool skip_json_value(unsigned depth) {
        if (depth >= 16)
            return false;
        skip_ws();
        if (consume('{')) {
            skip_ws();
            if (consume('}'))
                return true;
            while (true) {
                std::string key;
                skip_ws();
                if (!parse_string(key))
                    return false;
                skip_ws();
                if (!consume(':') || !skip_json_value(depth + 1))
                    return false;
                skip_ws();
                if (consume('}'))
                    return true;
                if (!consume(','))
                    return false;
            }
        }
        if (consume('[')) {
            skip_ws();
            if (consume(']'))
                return true;
            while (true) {
                if (!skip_json_value(depth + 1))
                    return false;
                skip_ws();
                if (consume(']'))
                    return true;
                if (!consume(','))
                    return false;
            }
        }
        JsonScalar scalar;
        return parse_scalar(scalar);
    }

    bool at_end() {
        skip_ws();
        return pos_ == text_.size();
    }
    void skip_ws() {
        while (pos_ < text_.size() && (text_[pos_] == ' ' || text_[pos_] == '\n' || text_[pos_] == '\r' || text_[pos_] == '\t'))
            ++pos_;
    }
    bool consume(char expected) {
        if (pos_ < text_.size() && text_[pos_] == expected) {
            ++pos_;
            return true;
        }
        return false;
    }
    bool parse_scalar(JsonScalar &out) {
        if (pos_ >= text_.size())
            return false;
        const char c = text_[pos_];
        if (c == '"') {
            out.kind = ScalarKind::String;
            return parse_string(out.text);
        }
        if (c == 't' && text_.compare(pos_, 4, "true") == 0) {
            pos_ += 4;
            out.text = "true";
            out.kind = ScalarKind::Bool;
            return true;
        }
        if (c == 'f' && text_.compare(pos_, 5, "false") == 0) {
            pos_ += 5;
            out.text = "false";
            out.kind = ScalarKind::Bool;
            return true;
        }
        if (c == 'n' && text_.compare(pos_, 4, "null") == 0) {
            pos_ += 4;
            out.text = "null";
            out.kind = ScalarKind::Null;
            return true;
        }
        if (c == '-' || (c >= '0' && c <= '9')) {
            out.kind = ScalarKind::Number;
            return parse_number(out.text);
        }
        return false;
    }
    bool parse_string(std::string &out) {
        if (!consume('"'))
            return false;
        out.clear();
        while (pos_ < text_.size()) {
            const unsigned char c = static_cast<unsigned char>(text_[pos_++]);
            if (c == '"')
                return true;
            if (c < 0x20)
                return false;
            if (c != '\\') {
                out.push_back(static_cast<char>(c));
                continue;
            }
            if (pos_ >= text_.size())
                return false;
            const char esc = text_[pos_++];
            switch (esc) {
            case '"':
            case '\\':
            case '/':
                out.push_back(esc);
                break;
            case 'b':
                out.push_back('\b');
                break;
            case 'f':
                out.push_back('\f');
                break;
            case 'n':
                out.push_back('\n');
                break;
            case 'r':
                out.push_back('\r');
                break;
            case 't':
                out.push_back('\t');
                break;
            case 'u': {
                unsigned int codepoint = 0;
                if (!parse_hex4(codepoint))
                    return false;
                if (codepoint >= 0xD800 && codepoint <= 0xDBFF) {
                    if (!consume('\\') || !consume('u'))
                        return false;
                    unsigned int low = 0;
                    if (!parse_hex4(low) || low < 0xDC00 || low > 0xDFFF)
                        return false;
                    codepoint = 0x10000 + ((codepoint - 0xD800) << 10) + (low - 0xDC00);
                } else if (codepoint >= 0xDC00 && codepoint <= 0xDFFF) {
                    return false;
                }
                append_utf8(out, codepoint);
                break;
            }
            default:
                return false;
            }
        }
        return false;
    }
    bool parse_hex4(unsigned int &codepoint) {
        if (pos_ + 4 > text_.size())
            return false;
        codepoint = 0;
        for (int i = 0; i < 4; ++i) {
            const char hex = text_[pos_ + static_cast<std::size_t>(i)];
            unsigned int value = 0;
            if (hex >= '0' && hex <= '9')
                value = static_cast<unsigned int>(hex - '0');
            else if (hex >= 'a' && hex <= 'f')
                value = static_cast<unsigned int>(hex - 'a') + 10u;
            else if (hex >= 'A' && hex <= 'F')
                value = static_cast<unsigned int>(hex - 'A') + 10u;
            else
                return false;
            codepoint = (codepoint << 4) | value;
        }
        pos_ += 4;
        return true;
    }
    static void append_utf8(std::string &out, unsigned int codepoint) {
        if (codepoint <= 0x7F) {
            out.push_back(static_cast<char>(codepoint));
        } else if (codepoint <= 0x7FF) {
            out.push_back(static_cast<char>(0xC0u | (codepoint >> 6)));
            out.push_back(static_cast<char>(0x80u | (codepoint & 0x3Fu)));
        } else if (codepoint <= 0xFFFF) {
            out.push_back(static_cast<char>(0xE0u | (codepoint >> 12)));
            out.push_back(static_cast<char>(0x80u | ((codepoint >> 6) & 0x3Fu)));
            out.push_back(static_cast<char>(0x80u | (codepoint & 0x3Fu)));
        } else {
            out.push_back(static_cast<char>(0xF0u | (codepoint >> 18)));
            out.push_back(static_cast<char>(0x80u | ((codepoint >> 12) & 0x3Fu)));
            out.push_back(static_cast<char>(0x80u | ((codepoint >> 6) & 0x3Fu)));
            out.push_back(static_cast<char>(0x80u | (codepoint & 0x3Fu)));
        }
    }
    bool parse_number(std::string &out) {
        const std::size_t start = pos_;
        if (pos_ < text_.size() && text_[pos_] == '-')
            ++pos_;
        if (pos_ >= text_.size() || text_[pos_] < '0' || text_[pos_] > '9')
            return false;
        if (text_[pos_] == '0') {
            ++pos_;
        } else {
            while (pos_ < text_.size() && text_[pos_] >= '0' && text_[pos_] <= '9')
                ++pos_;
        }
        if (pos_ < text_.size() && text_[pos_] == '.') {
            ++pos_;
            const std::size_t frac = pos_;
            while (pos_ < text_.size() && text_[pos_] >= '0' && text_[pos_] <= '9')
                ++pos_;
            if (pos_ == frac)
                return false;
        }
        if (pos_ < text_.size() && (text_[pos_] == 'e' || text_[pos_] == 'E')) {
            ++pos_;
            if (pos_ < text_.size() && (text_[pos_] == '+' || text_[pos_] == '-'))
                ++pos_;
            const std::size_t exp = pos_;
            while (pos_ < text_.size() && text_[pos_] >= '0' && text_[pos_] <= '9')
                ++pos_;
            if (pos_ == exp)
                return false;
        }
        out = text_.substr(start, pos_ - start);
        return true;
    }
};

bool json_string(const std::map<std::string, JsonScalar> &object, const char *key, std::string &out) {
    const auto it = object.find(key);
    if (it == object.end() || it->second.kind != ScalarKind::String)
        return false;
    out = it->second.text;
    return true;
}

bool json_i64(const std::map<std::string, JsonScalar> &object, const char *key, std::int64_t &out) {
    const auto it = object.find(key);
    if (it == object.end() || it->second.kind != ScalarKind::Number)
        return false;
    std::int64_t value = 0;
    const char *begin = it->second.text.data();
    const char *end = begin + it->second.text.size();
    const auto result = std::from_chars(begin, end, value);
    if (result.ec != std::errc() || result.ptr != end)
        return false;
    out = value;
    return true;
}

bool json_i32(const std::map<std::string, JsonScalar> &object, const char *key, int &out) {
    std::int64_t value = 0;
    if (!json_i64(object, key, value) || value < -2147483647LL - 1 || value > 2147483647LL)
        return false;
    out = static_cast<int>(value);
    return true;
}

bool json_u32(const std::map<std::string, JsonScalar> &object, const char *key, std::uint32_t &out) {
    std::int64_t value = 0;
    if (!json_i64(object, key, value) || value < 0 || value > 4294967295LL)
        return false;
    out = static_cast<std::uint32_t>(value);
    return true;
}

std::string bounded_prefix(const char *text, std::size_t max_bytes);

struct CallbackEvent {
    std::string kind;
    std::string payload;
};

std::mutex g_events_mutex;
std::vector<CallbackEvent> g_events;
pho::CommandCompletion g_command_completion;
pho::SelectionCollapseCompletion g_selection_collapse;

void bridge_callback(int type, const char *payload, void *) {
    std::lock_guard<std::mutex> lock(g_events_mutex);
    const bool collapse_matched =
        type == LOK_CALLBACK_TEXT_SELECTION && payload != nullptr && payload[0] == '\0' && g_selection_collapse.observe_empty();
    if (type != LOK_CALLBACK_UNO_COMMAND_RESULT && !collapse_matched && g_events.size() >= kMaxEvents)
        return;
    std::string payload_text = bounded_prefix(payload, kMaxEventPayload);
    bool completion_matched = false;
    if (type == LOK_CALLBACK_UNO_COMMAND_RESULT) {
        std::map<std::string, JsonScalar> fields;
        std::string command;
        if (JsonParser(payload_text).parse_callback_object(fields) && json_string(fields, "commandName", command)) {
            // Record completion even if the bounded notification queue is full.
            // LOK's success flag is not an authoritative document mutation result.
            completion_matched = g_command_completion.observe(command);
        }
    }
    if (g_events.size() >= kMaxEvents) {
        if (!completion_matched && !collapse_matched)
            return;
        // Prefer the completion receipt to one excess general notification.
        // The wire cap remains exactly kMaxEvents.
        g_events.pop_back();
    }
    const char *kind = lokCallbackTypeToString(type);
    g_events.push_back(CallbackEvent{kind != nullptr ? kind : "LOK_CALLBACK_UNKNOWN", std::move(payload_text)});
}

bool flush_events() {
    std::vector<CallbackEvent> events;
    {
        std::lock_guard<std::mutex> lock(g_events_mutex);
        events.swap(g_events);
    }
    for (const auto &event : events) {
        const std::string state =
            "{\"type\":\"callback\",\"kind\":\"" + escape_json(event.kind) + "\",\"payload\":\"" + escape_json(event.payload) + "\"}";
        if (!write_frame(state, kKindState))
            return false;
    }
    return true;
}

bool send_json(const std::string &payload) { return write_frame(payload, kKindJson); }

bool send_error(const std::string &code, const std::string &message) {
    {
        std::lock_guard<std::mutex> lock(g_events_mutex);
        g_events.clear();
    }
    return send_json("{\"type\":\"error\",\"code\":\"" + escape_json(code) + "\",\"message\":\"" + escape_json(message) + "\"}");
}

bool valid_file_name(const std::string &name) {
    if (name.empty() || name.size() > kMaxFileNameBytes || name == "." || name == ".." || name.find("..") != std::string::npos || name.front() == '.')
        return false;
    return std::all_of(name.begin(), name.end(), [](unsigned char c) {
        return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9') || c == '.' || c == '-' || c == '_';
    });
}

std::string file_url(const fs::path &path) {
    static const char hex[] = "0123456789ABCDEF";
    std::string out = "file://";
    for (unsigned char c : path.string()) {
        if ((c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == '-' || c == '_' || c == '.' || c == '~' || c == '/') {
            out.push_back(static_cast<char>(c));
        } else {
            out.push_back('%');
            out.push_back(hex[c >> 4]);
            out.push_back(hex[c & 15]);
        }
    }
    return out;
}

std::string lower_extension(const std::string &name) {
    const auto dot = name.rfind('.');
    if (dot == std::string::npos)
        return "";
    std::string ext = name.substr(dot + 1);
    for (char &c : ext) {
        if (c >= 'A' && c <= 'Z')
            c = static_cast<char>(c - 'A' + 'a');
    }
    return ext;
}

bool allowed_document_name(const std::string &name) {
    const std::string ext = lower_extension(name);
    return ext == "odt" || ext == "docx" || ext == "rtf" || ext == "txt";
}

bool document_magic_ok(const fs::path &path, const std::string &name) {
    const std::string ext = lower_extension(name);
    std::ifstream input(path, std::ios::binary);
    if (!input.is_open())
        return false;
    char header[5] = {};
    input.read(header, sizeof(header));
    const std::streamsize read = input.gcount();
    if (ext == "odt" || ext == "docx")
        return read >= 4 && header[0] == 'P' && header[1] == 'K' && header[2] == 3 && header[3] == 4;
    if (ext == "rtf")
        return read >= 5 && header[0] == '{' && header[1] == '\\' && header[2] == 'r' && header[3] == 't' && header[4] == 'f';
    return true;
}

void truncate_utf8(std::string &value, std::size_t max_bytes) {
    if (value.size() <= max_bytes)
        return;
    std::size_t end = max_bytes;
    while (end > 0 && (static_cast<unsigned char>(value[end]) & 0xC0u) == 0x80u)
        --end;
    value.resize(end);
}

#ifndef _WIN32
unsigned long process_id() { return static_cast<unsigned long>(::getpid()); }
std::uint64_t next_temp_counter() {
    static std::uint64_t counter = 0;
    return ++counter;
}

struct CopyRequest {
    fs::path source;
    fs::path session_dir;
    std::string name;
};

struct CopyResult {
    fs::path path;
    std::string error_code;
    std::string error_message;
};

bool copy_validated_document(const CopyRequest &request, CopyResult &result) {
    const fs::path &source = request.source;
    const fs::path &session_dir = request.session_dir;
    const std::string &name = request.name;
    std::string &error_code = result.error_code;
    std::string &error_message = result.error_message;
    const int input = ::open(source.c_str(), O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC);
    if (input < 0) {
        error_code = "file_not_regular";
        error_message = "session file cannot be opened safely";
        return false;
    }
    struct stat status = {};
    if (::fstat(input, &status) != 0 || !S_ISREG(status.st_mode)) {
        ::close(input);
        error_code = "file_not_regular";
        error_message = "session file is not a regular file";
        return false;
    }
    constexpr std::uint64_t kMaxOpenBytes = 512ULL * 1024ULL * 1024ULL;
    if (status.st_size < 0 || static_cast<std::uint64_t>(status.st_size) > kMaxOpenBytes) {
        ::close(input);
        error_code = "file_too_large";
        error_message = "session document exceeds the size cap";
        return false;
    }
    const fs::path temp_path =
        session_dir / (".pho-docs-open-" + std::to_string(process_id()) + "-" + std::to_string(next_temp_counter()) + "." + lower_extension(name));
    const int output = ::open(temp_path.c_str(), O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC, 0600);
    if (output < 0) {
        ::close(input);
        error_code = "save_failed";
        error_message = "cannot create private load copy";
        return false;
    }
    bool ok = true;
    std::uint64_t total = 0;
    char buffer[65536];
    while (true) {
        const ssize_t n = ::read(input, buffer, sizeof(buffer));
        if (n == 0)
            break;
        if (n < 0) {
            if (errno == EINTR)
                continue;
            ok = false;
            break;
        }
        total += static_cast<std::uint64_t>(n);
        if (total > kMaxOpenBytes) {
            ok = false;
            error_code = "file_too_large";
            error_message = "session document exceeds the size cap";
            break;
        }
        ssize_t offset = 0;
        while (offset < n) {
            const ssize_t written = ::write(output, buffer + offset, static_cast<std::size_t>(n - offset));
            if (written < 0 && errno == EINTR)
                continue;
            if (written <= 0) {
                ok = false;
                break;
            }
            offset += written;
        }
        if (!ok)
            break;
    }
    if (ok && ::fsync(output) != 0)
        ok = false;
    ::close(input);
    if (::close(output) != 0)
        ok = false;
    if (!ok) {
        ::unlink(temp_path.c_str());
        if (error_code.empty()) {
            error_code = "save_failed";
            error_message = "cannot copy session document safely";
        }
        return false;
    }
    result.path = temp_path;
    return true;
}
#else
unsigned long process_id() { return 0; }
std::uint64_t next_temp_counter() {
    static std::uint64_t counter = 0;
    return ++counter;
}
bool copy_validated_document(const CopyRequest &request, CopyResult &result) {
    (void)request;
    result.error_code = "unsupported";
    result.error_message = "safe session copy is not implemented on this platform";
    return false;
}
#endif

std::string bounded_prefix(const char *text, std::size_t max_bytes) {
    if (text == nullptr)
        return "";
    const std::size_t available = strnlen(text, max_bytes + 1);
    std::string result(text, std::min(available, max_bytes));
    truncate_utf8(result, max_bytes);
    return result;
}

bool regular_file(const fs::path &path) {
    std::error_code ec;
    const auto status = fs::symlink_status(path, ec);
    return !ec && fs::is_regular_file(status);
}

bool path_exists(const fs::path &path, bool &error) {
    std::error_code ec;
    const auto status = fs::symlink_status(path, ec);
    error = ec && ec != std::errc::no_such_file_or_directory && ec != std::errc::not_a_directory;
    return !ec && fs::exists(status);
}

struct LokDetails {
    std::string product = "PHO Docs Core";
    std::string version = "0.1.0";
    std::string build_id = "unknown";
};

LokDetails lok_details(const char *raw) {
    LokDetails details;
    if (raw == nullptr)
        return details;
    std::map<std::string, JsonScalar> values;
    const std::string text(raw);
    JsonParser parser(text);
    if (!parser.parse_flat_object(values))
        return details;
    const auto value = [&](const char *key) -> std::string {
        const auto it = values.find(key);
        return it == values.end() ? std::string() : it->second.text;
    };
    if (!value("ProductName").empty())
        details.product = value("ProductName");
    if (values.contains("ProductVersion")) {
        details.version = value("ProductVersion");
        if (values.contains("ProductExtension"))
            details.version += value("ProductExtension");
    }
    if (!value("BuildId").empty())
        details.build_id = value("BuildId");
    return details;
}

bool current_selection_none(LibreOfficeKitDocument *doc) {
    return doc->pClass->getSelectionType != nullptr && doc->pClass->getSelectionType(doc) == LOK_SELTYPE_NONE;
}

struct BridgeState {
    LibreOfficeKit *office = nullptr;
    LibreOfficeKitDocument *doc = nullptr;
    fs::path session_dir;
    fs::path open_temp_path;
};

bool is_no_arg_command(const std::string &command) {
    static const char *const kNoArg[] = {
        ".uno:SelectAll",
        ".uno:Undo",
        ".uno:Redo",
        ".uno:Copy",
        ".uno:Cut",
        ".uno:LeftPara",
        ".uno:CenterPara",
        ".uno:RightPara",
        ".uno:JustifyPara",
        ".uno:DefaultBullet",
        ".uno:SpacePara1",
        ".uno:SpacePara15",
        ".uno:SpacePara115",
        ".uno:SpacePara2",
        ".uno:Grow",
        ".uno:Shrink",
        ".uno:InsertPagebreak",
        ".uno:IncrementIndent",
        ".uno:DecrementIndent",
        ".uno:HangingIndent",
        ".uno:ParaspaceIncrease",
        ".uno:ParaspaceDecrease",
        ".uno:SubScript",
        ".uno:SuperScript",
        ".uno:ResetAttributes",
        ".uno:ControlCodes",
    };
    for (const char *name : kNoArg) {
        if (command == name)
            return true;
    }
    return false;
}

bool known_command(const std::string &command) {
    if (is_no_arg_command(command))
        return true;
    return command == ".uno:Bold" || command == ".uno:Italic" || command == ".uno:Underline" || command == ".uno:Strikeout" ||
           command == ".uno:CharFontName" || command == ".uno:FontColor" || command == ".uno:CharBackColor" || command == ".uno:StyleApply" ||
           command == ".uno:ExecuteSearch" || command == ".uno:InsertTable" || command == ".uno:InsertGraphic" ||
           command == ".uno:AttributePageSize" || command == ".uno:Orientation";
}

struct ArgSchema {
    const char *property;
    const char *type;
};

bool typed_arg(const std::string &args, const ArgSchema &schema, std::string &value) {
    const std::string prefix = "{\"" + std::string(schema.property) + "\":{\"type\":\"" + schema.type + "\",\"value\":\"";
    const std::string suffix = "\"}}";
    if (args.size() < prefix.size() + suffix.size() || args.compare(0, prefix.size(), prefix) != 0 ||
        args.compare(args.size() - suffix.size(), suffix.size(), suffix) != 0)
        return false;
    value = args.substr(prefix.size(), args.size() - prefix.size() - suffix.size());
    return true;
}

bool is_allowed_style_apply(const std::string &args) {
    static const char *const kPairs[][2] = {
        {"Standard", "ParagraphStyles"},  {"Title", "ParagraphStyles"},     {"Subtitle", "ParagraphStyles"},
        {"Heading 1", "ParagraphStyles"}, {"Heading 2", "ParagraphStyles"}, {"Numbering 123", "NumberingStyles"},
    };
    for (const auto &pair : kPairs) {
        const std::string expected = "{\"Style\":{\"type\":\"string\",\"value\":\"" + std::string(pair[0]) +
                                     "\"},\"FamilyName\":{\"type\":\"string\",\"value\":\"" + pair[1] + "\"}}";
        if (args == expected)
            return true;
    }
    return false;
}

bool choose_color(const std::string &command, const std::string &value) {
    if (value.empty() || value.size() > 8)
        return false;
    if (command == ".uno:CharBackColor" && value == "-1")
        return true;
    unsigned long color = 0;
    for (char c : value) {
        if (c < '0' || c > '9')
            return false;
        color = color * 10UL + static_cast<unsigned long>(c - '0');
        if (color > 16777215UL)
            return false;
    }
    return true;
}

bool parse_execute_search_args(const std::string &args) {
    std::size_t pos = 0;
    auto expect = [&](const char *literal) {
        const std::string wanted(literal);
        if (args.compare(pos, wanted.size(), wanted) != 0)
            return false;
        pos += wanted.size();
        return true;
    };
    auto read_value = [&](std::size_t max_bytes, bool nonempty, std::string *out) {
        const std::size_t start = pos;
        while (pos < args.size() && args[pos] != '"') {
            const unsigned char c = static_cast<unsigned char>(args[pos]);
            if (c < 0x20u || c == 0x7Fu || c == '\\')
                return false;
            // Reject UTF-8 encoded C1 controls (U+0080..U+009F: C2 80..9F).
            if (c == 0xC2u && pos + 1 < args.size()) {
                const unsigned char next = static_cast<unsigned char>(args[pos + 1]);
                if (next >= 0x80u && next <= 0x9Fu)
                    return false;
            }
            ++pos;
        }
        if (pos >= args.size() || pos - start > max_bytes || (nonempty && pos == start))
            return false;
        if (out != nullptr)
            out->assign(args.substr(start, pos - start));
        ++pos;
        return true;
    };
    if (!expect("{\"SearchItem.SearchString\":{\"type\":\"string\",\"value\":\"") || !read_value(512, true, nullptr))
        return false;
    std::string backward;
    if (!expect("},\"SearchItem.Backward\":{\"type\":\"boolean\",\"value\":\"") || !read_value(5, true, &backward))
        return false;
    if (backward != "true" && backward != "false")
        return false;
    if (args.compare(pos, 2, "}}") == 0)
        return pos + 2 == args.size();
    if (!expect("},\"SearchItem.ReplaceString\":{\"type\":\"string\",\"value\":\"") || !read_value(512, false, nullptr))
        return false;
    std::string command;
    if (!expect("},\"SearchItem.Command\":{\"type\":\"long\",\"value\":\"") || !read_value(1, true, &command))
        return false;
    if (command != "2" && command != "3")
        return false;
    if (!expect("}}"))
        return false;
    return pos == args.size();
}

std::optional<int> parse_long_value(const std::string &args, std::size_t &pos) {
    const std::size_t start = pos;
    int value = 0;
    while (pos < args.size() && args[pos] >= '0' && args[pos] <= '9') {
        if (pos - start >= 2)
            return std::nullopt;
        value = value * 10 + (args[pos] - '0');
        ++pos;
    }
    if (pos == start)
        return std::nullopt;
    return value;
}

bool expect_text(const std::string &args, std::size_t &pos, const char *literal) {
    const std::string wanted(literal);
    if (args.compare(pos, wanted.size(), wanted) != 0)
        return false;
    pos += wanted.size();
    return true;
}

bool parse_insert_table_args(const std::string &args) {
    std::size_t pos = 0;
    if (!expect_text(args, pos, "{\"Columns\":{\"type\":\"long\",\"value\":\""))
        return false;
    const auto columns = parse_long_value(args, pos);
    if (!columns || !expect_text(args, pos, "\"},\"Rows\":{\"type\":\"long\",\"value\":\""))
        return false;
    const auto rows = parse_long_value(args, pos);
    if (!rows || !expect_text(args, pos, "\"}}") || pos != args.size())
        return false;
    return *columns >= 1 && *columns <= 20 && *rows >= 1 && *rows <= 20;
}

bool parse_attribute_page_size_args(const std::string &args) {
    std::size_t pos = 0;
    if (!expect_text(args, pos, "{\"PaperFormat\":{\"type\":\"long\",\"value\":\""))
        return false;
    const auto format = parse_long_value(args, pos);
    if (!format || !expect_text(args, pos, "\"}}") || pos != args.size())
        return false;
    return *format == 4 || *format == 5 || *format == 8 || *format == 9;
}

bool parse_insert_graphic_args(const std::string &args, std::string &value) {
    const std::string prefix = "{\"FileName\":{\"type\":\"string\",\"value\":\"";
    const std::string suffix = "\"}}";
    if (args.size() <= prefix.size() + suffix.size() || args.compare(0, prefix.size(), prefix) != 0 ||
        args.compare(args.size() - suffix.size(), suffix.size(), suffix) != 0)
        return false;
    value = args.substr(prefix.size(), args.size() - prefix.size() - suffix.size());
    if (value.empty() || value.size() > 4096)
        return false;
    for (std::size_t i = 0; i < value.size(); ++i) {
        const unsigned char c = static_cast<unsigned char>(value[i]);
        if (c < 0x20u || c == 0x7Fu || c == '"' || c == '\\')
            return false;
        if (c == 0xC2u && i + 1 < value.size()) {
            const unsigned char next = static_cast<unsigned char>(value[i + 1]);
            if (next >= 0x80u && next <= 0x9Fu)
                return false;
        }
    }
    return true;
}

bool valid_session_image(const std::string &raw, const fs::path &session_dir) {
    std::error_code ec;
    const fs::path path(raw);
    if (!path.is_absolute() || path.filename().empty())
        return false;
    for (const auto &component : path) {
        if (component == "." || component == "..")
            return false;
    }
    const std::string name = path.filename().string();
    const std::string prefix = "image-";
    if (name.rfind(prefix, 0) != 0)
        return false;
    const std::size_t dot = name.rfind('.');
    if (dot == std::string::npos || dot <= prefix.size())
        return false;
    for (std::size_t i = prefix.size(); i < dot; ++i) {
        if (name[i] < '0' || name[i] > '9')
            return false;
    }
    const std::string ext = name.substr(dot + 1);
    if (ext != "png" && ext != "jpg" && ext != "jpeg" && ext != "gif" && ext != "bmp")
        return false;
    const fs::path parent = fs::weakly_canonical(path.parent_path(), ec);
    if (ec)
        return false;
    const fs::path session = fs::weakly_canonical(session_dir, ec);
    if (ec || parent != session)
        return false;
    const auto status = fs::symlink_status(path, ec);
    if (ec || !fs::is_regular_file(status))
        return false;
    const std::uintmax_t size = fs::file_size(path, ec);
    return !ec && size > 0 && size <= kMaxImageBytes;
}

bool check_command_args(const std::string &command, const std::map<std::string, JsonScalar> &request, const fs::path &session_dir,
                        std::string &error) {
    if (!known_command(command)) {
        error = "command is not in the .uno allowlist";
        return false;
    }
    const auto args_it = request.find("args");
    const bool has_args = args_it != request.end() && args_it->second.kind != ScalarKind::Null;
    if (is_no_arg_command(command)) {
        if (has_args) {
            error = "arguments are not allowed for this command";
            return false;
        }
        return true;
    }
    if (!has_args || args_it->second.kind != ScalarKind::String) {
        error = "command requires a JSON args string";
        return false;
    }
    const std::string &args = args_it->second.text;
    if (args.size() > kMaxArgsBytes) {
        error = "arguments exceed cap";
        return false;
    }
    if (command == ".uno:ExecuteSearch") {
        if (!parse_execute_search_args(args)) {
            error = "search arguments do not match the allowlist schema";
            return false;
        }
        return true;
    }
    if (command == ".uno:StyleApply") {
        if (!is_allowed_style_apply(args)) {
            error = "style arguments do not match the allowlist";
            return false;
        }
        return true;
    }
    if (command == ".uno:InsertTable") {
        if (!parse_insert_table_args(args)) {
            error = "table arguments do not match the allowlist schema";
            return false;
        }
        return true;
    }
    if (command == ".uno:AttributePageSize") {
        if (!parse_attribute_page_size_args(args)) {
            error = "page size arguments do not match the allowlist schema";
            return false;
        }
        return true;
    }
    if (command == ".uno:Orientation") {
        std::string value;
        if (!typed_arg(args, ArgSchema{"isLandscape", "boolean"}, value) || (value != "true" && value != "false")) {
            error = "orientation arguments do not match the allowlist schema";
            return false;
        }
        return true;
    }
    if (command == ".uno:InsertGraphic") {
        std::string file_name;
        if (!parse_insert_graphic_args(args, file_name) || !valid_session_image(file_name, session_dir)) {
            error = "graphic arguments are not a validated session image";
            return false;
        }
        return true;
    }
    std::string value;
    if (command == ".uno:Bold" || command == ".uno:Italic" || command == ".uno:Underline" || command == ".uno:Strikeout") {
        const std::string property = command.substr(5);
        if (!typed_arg(args, ArgSchema{property.c_str(), "boolean"}, value) || (value != "true" && value != "false")) {
            error = "arguments do not match boolean schema";
            return false;
        }
        return true;
    }
    if (command == ".uno:CharFontName") {
        if (!typed_arg(args, ArgSchema{"CharFontName.FamilyName", "string"}, value) || value.empty() || value.size() > 128) {
            error = "arguments do not match font-name schema";
            return false;
        }
        for (unsigned char c : value) {
            if (!((c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9') || c == ' ' || c == '-' || c == '_' || c == '.')) {
                error = "font name contains a disallowed character";
                return false;
            }
        }
        return true;
    }
    if (command == ".uno:FontColor" || command == ".uno:CharBackColor") {
        const std::string property = command.substr(5);
        if (!typed_arg(args, ArgSchema{property.c_str(), "long"}, value) || !choose_color(command, value)) {
            error = "arguments do not match color schema";
            return false;
        }
        return true;
    }
    error = "command is not in the .uno allowlist";
    return false;
}

} // namespace

int main(int argc, char **argv) {
#ifdef _WIN32
    (void)_setmode(_fileno(stdin), _O_BINARY);
    (void)_setmode(_fileno(stdout), _O_BINARY);
#endif
    std::string lo_program;
    std::string profile_url;
    std::string session_arg;
    for (int i = 1; i < argc; ++i) {
        const std::string arg = argv[i];
        if (arg == "--lo-program" && i + 1 < argc) {
            lo_program = argv[++i];
        } else if (arg == "--session-dir" && i + 1 < argc) {
            session_arg = argv[++i];
        } else if (arg.rfind("-env:UserInstallation=", 0) == 0) {
            profile_url = arg.substr(std::strlen("-env:UserInstallation="));
        } else {
            std::fprintf(stderr, "unknown or incomplete argument: %s\n", arg.c_str());
            return 2;
        }
    }
    if (lo_program.empty() || profile_url.empty() || session_arg.empty()) {
        std::fprintf(stderr, "usage: %s --lo-program <dir> --session-dir <dir> -env:UserInstallation=<file-url>\n", argv[0]);
        return 2;
    }
    std::error_code path_error;
    const fs::path session_dir = fs::absolute(session_arg, path_error);
    if (path_error) {
        std::fprintf(stderr, "bad session dir: %s\n", session_arg.c_str());
        return 2;
    }
    const auto session_status = fs::symlink_status(session_dir, path_error);
    if (path_error || !fs::is_directory(session_status)) {
        std::fprintf(stderr, "session dir is not a directory: %s\n", session_dir.c_str());
        return 2;
    }

#if defined(__linux__)
    const char *sandbox_mode = std::getenv("PHO_DOCS_SANDBOX");
    if (sandbox_mode != nullptr && std::strcmp(sandbox_mode, "required") != 0) {
        std::fprintf(stderr, "sandbox: unsupported PHO_DOCS_SANDBOX mode\n");
        return 1;
    }
    pho::sandbox::DefaultInputs sandbox_inputs;
    sandbox_inputs.lo_program = lo_program;
    sandbox_inputs.session_dir = session_dir.string();
    sandbox_inputs.profile_url = profile_url;
    sandbox_inputs.fontconfig = std::getenv("FONTCONFIG_FILE");
    sandbox_inputs.max_file_bytes_env = std::getenv("PHO_DOCS_MAX_FILE_BYTES");
    if (!pho::sandbox::install_default(sandbox_inputs)) {
        std::fprintf(stderr, "sandbox: failed to install Linux sandbox\n");
        return 1;
    }
#else
    if (const char *sandbox_mode = std::getenv("PHO_DOCS_SANDBOX"); sandbox_mode != nullptr && sandbox_mode[0] != '\0') {
        std::fprintf(stderr, "sandbox: requested sandbox is unsupported on this platform\n");
        return 1;
    }
#endif

    LibreOfficeKit *office = lok_init_2(lo_program.c_str(), profile_url.c_str());
    if (office == nullptr) {
        (void)send_error("lok_init_failed", "lok_init_2 returned null");
        return 1;
    }
    BridgeState state;
    state.office = office;
    state.session_dir = session_dir;

    std::string raw_version;
    if (office->pClass->getVersionInfo != nullptr) {
        char *value = office->pClass->getVersionInfo(office);
        if (value != nullptr) {
            raw_version = value;
            if (office->pClass->freeError != nullptr)
                office->pClass->freeError(value);
        }
    }
    const LokDetails details = lok_details(raw_version.c_str());

    int exit_code = 0;
    while (true) {
        IncomingFrame incoming;
        if (!read_frame(incoming)) {
            (void)send_error("bad_frame", "malformed, oversized or truncated frame");
            exit_code = 1;
            break;
        }
        if (incoming.eof)
            break;
        if (incoming.kind != kKindJson) {
            (void)send_error("bad_kind", "request frame must be json");
            continue;
        }
        std::map<std::string, JsonScalar> request;
        JsonParser parser(incoming.payload);
        if (!parser.parse_flat_object(request)) {
            (void)send_error("bad_json", "request must be a flat JSON object");
            continue;
        }
        std::string type;
        if (!json_string(request, "type", type)) {
            (void)send_error("missing_type", "request type must be a string");
            continue;
        }

        if (type == "hello") {
            std::int64_t protocol = 0;
            if (!json_i64(request, "protocol", protocol) || protocol != kProtocolVersion) {
                (void)send_error("protocol_mismatch", "unsupported protocol version");
                exit_code = 1;
                break;
            }
            const std::string reply = "{\"type\":\"hello\",\"protocol\":" + std::to_string(kProtocolVersion) + ",\"product\":\"" +
                                      escape_json(details.product) + "\",\"version\":\"" + escape_json(details.version) + "\",\"build_id\":\"" +
                                      escape_json(details.build_id) + "\",\"lok_ready\":true}";
            if (!send_json(reply)) {
                exit_code = 1;
                break;
            }
            continue;
        }
        if (type == "shutdown") {
            if (state.doc != nullptr) {
                state.doc->pClass->destroy(state.doc);
                state.doc = nullptr;
            }
            if (!state.open_temp_path.empty()) {
                std::error_code remove_error;
                fs::remove(state.open_temp_path, remove_error);
                state.open_temp_path.clear();
            }
            if (state.office != nullptr && state.office->pClass->destroy != nullptr) {
                state.office->pClass->destroy(state.office);
                state.office = nullptr;
            }
            if (!send_json("{\"type\":\"bye\"}"))
                exit_code = 1;
            // Explicit document/office destroy and the flushed bye complete the protocol; skip
            // third-party atexit/static teardown that can hang under ASan after a long session.
            std::_Exit(exit_code);
        }
        if (type == "open") {
            std::string name;
            if (!json_string(request, "name", name) || !valid_file_name(name) || !allowed_document_name(name)) {
                (void)send_error("invalid_name", "file name is not a safe session document name");
                continue;
            }
            if (state.doc != nullptr) {
                (void)send_error("document_already_open", "this core process already has a document");
                continue;
            }
            const fs::path path = state.session_dir / name;
            if (!regular_file(path)) {
                (void)send_error("file_not_regular", "session file is missing, a symlink or not regular");
                continue;
            }
            CopyResult copy_result;
            if (!copy_validated_document(CopyRequest{path, state.session_dir, name}, copy_result)) {
                (void)send_error(copy_result.error_code, copy_result.error_message);
                continue;
            }
            const fs::path load_copy = copy_result.path;
            if (!document_magic_ok(load_copy, name)) {
                std::error_code remove_error;
                fs::remove(load_copy, remove_error);
                (void)send_error("malformed_document", "session document magic does not match its extension");
                continue;
            }
            LibreOfficeKitDocument *doc = office->pClass->documentLoadWithOptions(office, file_url(load_copy).c_str(), "");
            if (doc == nullptr) {
                std::error_code remove_error;
                fs::remove(load_copy, remove_error);
                (void)send_error("load_failed", office->pClass->getError ? office->pClass->getError(office) : "documentLoad failed");
                continue;
            }
            state.open_temp_path = load_copy;
            if (doc->pClass->initializeForRendering != nullptr)
                doc->pClass->initializeForRendering(doc, "{}");
            if (doc->pClass->registerCallback != nullptr)
                doc->pClass->registerCallback(doc, bridge_callback, nullptr);
            long width = 0;
            long height = 0;
            if (doc->pClass->getDocumentSize != nullptr)
                doc->pClass->getDocumentSize(doc, &width, &height);
            const int tile_mode = doc->pClass->getTileMode != nullptr ? doc->pClass->getTileMode(doc) : 0;
            state.doc = doc;
            const std::string reply = "{\"type\":\"document_opened\",\"width_twips\":" + std::to_string(width) +
                                      ",\"height_twips\":" + std::to_string(height) + ",\"tile_mode\":" + std::to_string(tile_mode) + "}";
            if (!flush_events() || !send_json(reply))
                exit_code = 1;
            if (exit_code != 0)
                break;
            continue;
        }
        if (type == "paint_tile") {
            if (state.doc == nullptr) {
                (void)send_error("no_document", "no document is open");
                continue;
            }
            std::uint32_t width = 0;
            std::uint32_t height = 0;
            int x_twips = 0;
            int y_twips = 0;
            if (!json_u32(request, "width", width) || !json_u32(request, "height", height) || !json_i32(request, "x_twips", x_twips) ||
                !json_i32(request, "y_twips", y_twips)) {
                (void)send_error("bad_tile_request", "tile fields must be numbers");
                continue;
            }
            if (x_twips < 0 || y_twips < 0 || x_twips > 10000000 || y_twips > 10000000) {
                (void)send_error("bad_tile_request", "tile coordinates are out of range");
                continue;
            }
            if (width == 0 || height == 0 || width > kMaxTileDimension || height > kMaxTileDimension) {
                (void)send_error("tile_too_large", "tile dimensions exceed the cap");
                continue;
            }
            const std::size_t bytes = static_cast<std::size_t>(width) * static_cast<std::size_t>(height) * 4u;
            if (bytes > kMaxTileBytes) {
                (void)send_error("tile_too_large", "tile byte size exceeds the cap");
                continue;
            }
            if (state.doc->pClass->paintTile == nullptr) {
                (void)send_error("unsupported", "paintTile is unavailable");
                continue;
            }
            std::vector<unsigned char> buffer(bytes, 0);
            state.doc->pClass->paintTile(state.doc, buffer.data(), static_cast<int>(width), static_cast<int>(height), x_twips, y_twips,
                                         static_cast<int>(width * 15u), static_cast<int>(height * 15u));
            const int tile_mode = state.doc->pClass->getTileMode != nullptr ? state.doc->pClass->getTileMode(state.doc) : 0;
            const std::string reply = "{\"type\":\"tile\",\"width\":" + std::to_string(width) + ",\"height\":" + std::to_string(height) +
                                      ",\"tile_mode\":" + std::to_string(tile_mode) + ",\"byte_len\":" + std::to_string(bytes) + "}";
            const std::string pixels(reinterpret_cast<const char *>(buffer.data()), buffer.size());
            if (!flush_events() || !send_json(reply) || !write_frame(pixels, kKindBytes))
                exit_code = 1;
            if (exit_code != 0)
                break;
            continue;
        }
        if (type == "key") {
            if (state.doc == nullptr) {
                (void)send_error("no_document", "no document is open");
                continue;
            }
            std::string event_name;
            std::uint32_t char_code = 0;
            std::uint32_t key_code = 0;
            std::uint32_t modifiers = 0;
            const auto modifiers_it = request.find("modifiers");
            const bool modifiers_ok = modifiers_it == request.end() || json_u32(request, "modifiers", modifiers);
            if (!json_string(request, "event", event_name) || !json_u32(request, "char_code", char_code) ||
                !json_u32(request, "key_code", key_code) || !modifiers_ok || char_code > 0x10FFFFu || key_code > 0x0FFFu || modifiers > 7u ||
                (event_name != "key_input" && event_name != "key_up")) {
                (void)send_error("bad_key_event", "invalid key event fields");
                continue;
            }
            // Map protocol modifier flags to VCL KeyCode modifier bits (SHIFT=0x1000, MOD1/Ctrl=0x2000, MOD2/Alt=0x4000).
            std::uint32_t combined_key = key_code;
            if ((modifiers & 1u) != 0u)
                combined_key |= 0x1000u;
            if ((modifiers & 2u) != 0u)
                combined_key |= 0x2000u;
            if ((modifiers & 4u) != 0u)
                combined_key |= 0x4000u;
            if (state.doc->pClass->postKeyEvent == nullptr) {
                (void)send_error("unsupported", "postKeyEvent is unavailable");
                continue;
            }
            const int event = event_name == "key_input" ? LOK_KEYEVENT_KEYINPUT : LOK_KEYEVENT_KEYUP;
            constexpr std::uint32_t kRight = 0x0403u;
            constexpr std::uint32_t kNavFirst = 0x0400u;
            constexpr std::uint32_t kNavLast = 0x0407u;
            bool collapse_expected = false;
            if (event == LOK_KEYEVENT_KEYINPUT) {
                if (key_code == kRight && char_code == 0 && modifiers == 0 && state.doc->pClass->getSelectionType != nullptr) {
                    const int before = state.doc->pClass->getSelectionType(state.doc);
                    if (before == LOK_SELTYPE_TEXT) {
                        g_selection_collapse.begin();
                        collapse_expected = true;
                    } else if (before == LOK_SELTYPE_NONE) {
                        // A fresh explicit caret navigation can retire an older
                        // guard; graphics/complex selections do not arm it.
                        g_selection_collapse.supersede();
                    }
                } else if ((modifiers & 1u) != 0u && key_code >= kNavFirst && key_code <= kNavLast) {
                    // Explicit fresh Shift navigation selects text, not a collapse.
                    g_selection_collapse.supersede();
                }
            }
            state.doc->pClass->postKeyEvent(state.doc, event, static_cast<int>(char_code), static_cast<int>(combined_key));
            if (collapse_expected) {
                // Raw keys are acknowledged as posted, not as a synthetic UNO
                // result. Even if this wait times out, the matching raw key-up
                // must still be forwarded; the pending guard blocks later IME.
                (void)g_selection_collapse.confirm_for(std::chrono::seconds(3), [&state] { return current_selection_none(state.doc); });
            }
            if (!flush_events() || !send_json("{\"type\":\"accepted\",\"operation\":\"key\"}"))
                exit_code = 1;
            if (exit_code != 0)
                break;
            continue;
        }
        if (type == "mouse") {
            if (state.doc == nullptr) {
                (void)send_error("no_document", "no document is open");
                continue;
            }
            std::string event_name;
            int x = 0;
            int y = 0;
            int count = 0;
            int button = 0;
            int modifiers = 0;
            if (!json_string(request, "event", event_name) || !json_i32(request, "x", x) || !json_i32(request, "y", y) ||
                !json_i32(request, "count", count) || !json_i32(request, "button", button) || !json_i32(request, "modifiers", modifiers) ||
                count < 1 || count > 3 || button < 0 || button > 2 || modifiers < 0 || modifiers > 0xFFFF) {
                (void)send_error("bad_mouse_event", "invalid mouse event fields");
                continue;
            }
            int event = 0;
            if (event_name == "button_down")
                event = LOK_MOUSEEVENT_MOUSEBUTTONDOWN;
            else if (event_name == "button_up")
                event = LOK_MOUSEEVENT_MOUSEBUTTONUP;
            else if (event_name == "move")
                event = LOK_MOUSEEVENT_MOUSEMOVE;
            else {
                (void)send_error("bad_mouse_event", "unknown mouse event kind");
                continue;
            }
            if (state.doc->pClass->postMouseEvent == nullptr) {
                (void)send_error("unsupported", "postMouseEvent is unavailable");
                continue;
            }
            if (event == LOK_MOUSEEVENT_MOUSEBUTTONDOWN && button == 0)
                g_selection_collapse.supersede(); // fresh explicit caret/selection gesture
            state.doc->pClass->postMouseEvent(state.doc, event, x, y, count, lok_mouse_button(button), modifiers);
            if (!flush_events() || !send_json("{\"type\":\"accepted\",\"operation\":\"mouse\"}"))
                exit_code = 1;
            if (exit_code != 0)
                break;
            continue;
        }
        if (type == "ext_text_input") {
            if (state.doc == nullptr) {
                (void)send_error("no_document", "no document is open");
                continue;
            }
            std::string event_name;
            std::string text;
            if (!json_string(request, "event", event_name) || !json_string(request, "text", text) || text.size() > kMaxExtTextBytes ||
                text.find('\0') != std::string::npos) {
                (void)send_error("bad_ext_text_input", "invalid ext text input fields");
                continue;
            }
            int event = 0;
            if (event_name == "input")
                event = LOK_EXT_TEXTINPUT;
            else if (event_name == "end")
                event = LOK_EXT_TEXTINPUT_END;
            else {
                (void)send_error("bad_ext_text_input", "unknown ext text input kind");
                continue;
            }
            if (state.doc->pClass->postWindowExtTextInputEvent == nullptr) {
                (void)send_error("unsupported", "postWindowExtTextInputEvent is unavailable");
                continue;
            }
            const bool forwarded = g_selection_collapse.forward_if_confirmed(
                [&state] { return current_selection_none(state.doc); },
                [&state, event, &text] { state.doc->pClass->postWindowExtTextInputEvent(state.doc, 0, event, text.c_str()); });
            if (!forwarded) {
                (void)send_error("selection_collapse_unconfirmed",
                                 "The cursor movement was not confirmed. No text was inserted; choose the caret or selection again.");
                continue;
            }
            if (!flush_events() || !send_json("{\"type\":\"accepted\",\"operation\":\"ext_text_input\"}"))
                exit_code = 1;
            if (exit_code != 0)
                break;
            continue;
        }
        if (type == "command") {
            if (state.doc == nullptr) {
                (void)send_error("no_document", "no document is open");
                continue;
            }
            std::string command;
            if (!json_string(request, "command", command) || command.size() > 64) {
                (void)send_error("invalid_command", "command must be a string");
                continue;
            }
            if (!known_command(command)) {
                (void)send_error("command_not_allowed", "command is not in the .uno allowlist");
                continue;
            }
            std::string arg_error;
            if (!check_command_args(command, request, state.session_dir, arg_error)) {
                (void)send_error("invalid_args", arg_error);
                continue;
            }
            if (state.doc->pClass->postUnoCommand == nullptr) {
                (void)send_error("unsupported", "postUnoCommand is unavailable");
                continue;
            }
            const auto args_it = request.find("args");
            const char *args = args_it != request.end() && args_it->second.kind == ScalarKind::String ? args_it->second.text.c_str() : nullptr;
            // These proven commands need matching completion before an
            // immediate state/save; DefaultBullet reports a result after
            // posting, and the real persisted-list gate observed a lost edit.
            const bool fence = command == ".uno:SelectAll" || command == ".uno:Undo" || command == ".uno:Redo" || command == ".uno:ExecuteSearch" ||
                               command == ".uno:DefaultBullet";
            if (fence && (state.doc->pClass->registerCallback == nullptr || !g_command_completion.begin(command))) {
                (void)send_error("command_completion_unavailable", "command completion could not be monitored");
                exit_code = 1;
                break;
            }
            if (command == ".uno:SelectAll" || command == ".uno:ExecuteSearch")
                g_selection_collapse.supersede(); // explicit new selection intent, already completion-fenced
            state.doc->pClass->postUnoCommand(state.doc, command.c_str(), args, fence);
            if (fence && !g_command_completion.wait_for(std::chrono::seconds(3))) {
                // No subsequent state or save may be presented as ordered. The
                // serialized bridge exits so a late result cannot satisfy a later request.
                (void)send_error("command_completion_timeout", "document command completion timed out; restart the core");
                exit_code = 1;
                break;
            }
            if (!flush_events() || !send_json("{\"type\":\"accepted\",\"operation\":\"" + escape_json(command) + "\"}"))
                exit_code = 1;
            if (exit_code != 0)
                break;
            continue;
        }
        if (type == "page_geometry") {
            if (state.doc == nullptr) {
                (void)send_error("no_document", "no document is open");
                continue;
            }
            if (request.size() != 1) {
                (void)send_error("bad_page_geometry_request", "page geometry accepts no arguments");
                continue;
            }
            const std::string reply = page_geometry_json(office, state.doc);
            if (!flush_events() || !send_json(reply))
                exit_code = 1;
            if (exit_code != 0)
                break;
            continue;
        }
        if (type == "state") {
            if (state.doc == nullptr) {
                (void)send_error("no_document", "no document is open");
                continue;
            }
            std::string selection;
            bool truncated = false;
            if (state.doc->pClass->getTextSelection != nullptr) {
                char *used = nullptr;
                char *text = state.doc->pClass->getTextSelection(state.doc, "text/plain;charset=utf-8", &used);
                if (text != nullptr) {
                    const std::size_t raw_len = strnlen(text, kMaxSelectionBytes + 4);
                    selection = bounded_prefix(text, kMaxSelectionBytes);
                    truncated = raw_len > kMaxSelectionBytes || selection.size() < raw_len;
                    if (office->pClass->freeError != nullptr)
                        office->pClass->freeError(text);
                }
                if (used != nullptr && office->pClass->freeError != nullptr)
                    office->pClass->freeError(used);
            }
            if (!flush_events() || !send_json("{\"type\":\"state\",\"selection\":\"" + escape_json(selection) +
                                              "\",\"truncated\":" + (truncated ? "true" : "false") + "}"))
                exit_code = 1;
            if (exit_code != 0)
                break;
            continue;
        }
        if (type == "save") {
            if (state.doc == nullptr) {
                (void)send_error("no_document", "no document is open");
                continue;
            }
            std::string name;
            std::string format;
            if (!json_string(request, "name", name) || !valid_file_name(name) || !json_string(request, "format", format) ||
                (format != "odt" && format != "pdf" && format != "docx" && format != "rtf" && format != "txt") || lower_extension(name) != format) {
                (void)send_error("bad_save_request", "invalid save name/format (extension must match)");
                continue;
            }
            const fs::path path = state.session_dir / name;
            bool exists_error = false;
            if (path_exists(path, exists_error) || exists_error) {
                (void)send_error("file_exists", "destination already exists or could not be checked");
                continue;
            }
            if (state.doc->pClass->saveAs == nullptr) {
                (void)send_error("unsupported", "saveAs is unavailable");
                continue;
            }
            const fs::path temp_path =
                state.session_dir / (".pho-docs-save-" + std::to_string(process_id()) + "-" + std::to_string(next_temp_counter()) + "." + format);
            const char *filter = format == "txt" ? "txt" : format.c_str();
            const char *filter_options = format == "txt" ? "UTF8" : nullptr;
            const bool saved = state.doc->pClass->saveAs(state.doc, file_url(temp_path).c_str(), filter, filter_options);
            if (!saved || !regular_file(temp_path)) {
                std::error_code remove_error;
                fs::remove(temp_path, remove_error);
                (void)send_error("save_failed", "saveAs did not produce a regular session file");
                continue;
            }
            std::error_code link_error;
            fs::create_hard_link(temp_path, path, link_error);
            std::error_code size_error;
            const auto size = fs::file_size(temp_path, size_error);
            const std::string reply = "{\"type\":\"saved\",\"name\":\"" + escape_json(name) + "\",\"format\":\"" + escape_json(format) +
                                      "\",\"bytes\":" + std::to_string(size_error ? 0 : size) + "}";
            {
                std::error_code remove_error;
                fs::remove(temp_path, remove_error);
            }
            if (link_error) {
                (void)send_error(link_error == std::errc::file_exists ? "file_exists" : "save_failed",
                                 "destination could not be published without overwrite");
                continue;
            }
            if (size_error) {
                (void)send_error("save_failed", "could not stat saved file");
                continue;
            }
            if (!flush_events() || !send_json(reply))
                exit_code = 1;
            if (exit_code != 0)
                break;
            continue;
        }
        (void)send_error("unknown_request", "unsupported request type");
    }
    if (state.doc != nullptr)
        state.doc->pClass->destroy(state.doc);
    if (!state.open_temp_path.empty()) {
        std::error_code remove_error;
        fs::remove(state.open_temp_path, remove_error);
    }
    if (state.office != nullptr && state.office->pClass->destroy != nullptr)
        state.office->pClass->destroy(state.office);
    return exit_code;
}
