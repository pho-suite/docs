// PHO Docs C++ LOK bridge: stdio length-prefixed JSON requests and raw tile bytes.
// The Rust supervisor owns process creation, environment scrubbing, profile configuration and
// session directories. This binary validates argv, opens only files under --session-dir, applies
// the .uno:* allowlist/arg schema, drives LibreOfficeKit and returns bounded tile/state replies.

#include <LibreOfficeKit/LibreOfficeKit.h>
#include <LibreOfficeKit/LibreOfficeKitEnums.h>
#include <LibreOfficeKit/LibreOfficeKitInit.h>

#include <algorithm>
#include <charconv>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <map>
#include <optional>
#include <string>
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
constexpr std::size_t kMaxExtTextBytes = 4096;
constexpr std::size_t kMaxFileNameBytes = 128;
constexpr std::size_t kMaxEvents = 64;
constexpr std::size_t kMaxEventPayload = 4096;
constexpr std::size_t kMaxSelectionBytes = 4096;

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

    bool parse_flat_object(std::map<std::string, JsonScalar> &out) {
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
            if (!parse_scalar(value))
                return false;
            out[key] = std::move(value);
            skip_ws();
            if (consume('}'))
                return at_end();
            if (!consume(','))
                return false;
        }
    }

  private:
    const std::string &text_;
    std::size_t pos_ = 0;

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

struct CallbackEvent {
    std::string kind;
    std::string payload;
};

std::vector<CallbackEvent> g_events;

void bridge_callback(int type, const char *payload, void *) {
    if (g_events.size() >= kMaxEvents)
        return;
    const char *kind = lokCallbackTypeToString(type);
    std::string payload_text = payload != nullptr ? payload : "";
    if (payload_text.size() > kMaxEventPayload)
        payload_text.resize(kMaxEventPayload);
    g_events.push_back(CallbackEvent{kind != nullptr ? kind : "LOK_CALLBACK_UNKNOWN", std::move(payload_text)});
}

bool flush_events() {
    for (const auto &event : g_events) {
        const std::string state =
            "{\"type\":\"callback\",\"kind\":\"" + escape_json(event.kind) + "\",\"payload\":\"" + escape_json(event.payload) + "\"}";
        if (!write_frame(state, kKindState))
            return false;
    }
    g_events.clear();
    return true;
}

bool send_json(const std::string &payload) { return write_frame(payload, kKindJson); }

bool send_error(const std::string &code, const std::string &message) {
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

bool allowed_document_name(const std::string &name) {
    const auto dot = name.rfind('.');
    if (dot == std::string::npos)
        return false;
    const std::string ext = name.substr(dot + 1);
    return ext == "odt" || ext == "docx" || ext == "rtf" || ext == "txt";
}

bool document_magic_ok(const fs::path &path, const std::string &name) {
    const auto dot = name.rfind('.');
    const std::string ext = dot == std::string::npos ? "" : name.substr(dot + 1);
    std::ifstream input(path, std::ios::binary);
    char header[5] = {};
    input.read(header, sizeof(header));
    const std::streamsize read = input.gcount();
    if (ext == "odt" || ext == "docx")
        return read >= 4 && header[0] == 'P' && header[1] == 'K' && header[2] == 3 && header[3] == 4;
    if (ext == "rtf")
        return read >= 5 && header[0] == '{' && header[1] == '\\' && header[2] == 'r' && header[3] == 't' && header[4] == 'f';
    return read >= 0;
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

struct BridgeState {
    LibreOfficeKit *office = nullptr;
    LibreOfficeKitDocument *doc = nullptr;
    fs::path session_dir;
};

bool known_command(const std::string &command) {
    return command == ".uno:SelectAll" || command == ".uno:Undo" || command == ".uno:Redo" || command == ".uno:Copy" || command == ".uno:Cut" ||
           command == ".uno:Bold" || command == ".uno:Italic" || command == ".uno:Underline";
}

bool check_command_args(const std::string &command, const std::map<std::string, JsonScalar> &request, std::string &error) {
    if (!known_command(command)) {
        error = "command is not in the .uno allowlist";
        return false;
    }
    const auto args_it = request.find("args");
    const bool has_args = args_it != request.end() && args_it->second.kind != ScalarKind::Null;
    if (command == ".uno:SelectAll" || command == ".uno:Undo" || command == ".uno:Redo" || command == ".uno:Copy" || command == ".uno:Cut") {
        if (has_args) {
            error = "arguments are not allowed for this command";
            return false;
        }
        return true;
    }
    if (command == ".uno:Bold" || command == ".uno:Italic" || command == ".uno:Underline") {
        if (!has_args || args_it->second.kind != ScalarKind::String) {
            error = "boolean command requires a JSON args string";
            return false;
        }
        const std::string &args = args_it->second.text;
        if (args.size() > kMaxArgsBytes) {
            error = "arguments exceed cap";
            return false;
        }
        const std::string prop = command.substr(5);
        const std::string true_args = "{\"" + prop + "\":{\"type\":\"boolean\",\"value\":\"true\"}}";
        const std::string false_args = "{\"" + prop + "\":{\"type\":\"boolean\",\"value\":\"false\"}}";
        if (args != true_args && args != false_args) {
            error = "arguments do not match boolean schema";
            return false;
        }
        return true;
    }
    error = "command is not in the .uno allowlist";
    return false;
}

} // namespace

int main(int argc, char **argv) {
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
            if (state.office != nullptr && state.office->pClass->destroy != nullptr) {
                state.office->pClass->destroy(state.office);
                state.office = nullptr;
            }
            if (!send_json("{\"type\":\"bye\"}"))
                exit_code = 1;
            break;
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
            if (!document_magic_ok(path, name)) {
                (void)send_error("malformed_document", "session document magic does not match its extension");
                continue;
            }
            LibreOfficeKitDocument *doc = office->pClass->documentLoadWithOptions(office, file_url(path).c_str(), "");
            if (doc == nullptr) {
                (void)send_error("load_failed", office->pClass->getError ? office->pClass->getError(office) : "documentLoad failed");
                continue;
            }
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
            if (width == 0 || height == 0 || width > kMaxTileDimension || height > kMaxTileDimension || x_twips < 0 || y_twips < 0) {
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
            if (!json_string(request, "event", event_name) || !json_u32(request, "char_code", char_code) ||
                !json_u32(request, "key_code", key_code) || char_code > 0x10FFFFu || key_code > 0xFFFFu ||
                (event_name != "key_input" && event_name != "key_up")) {
                (void)send_error("bad_key_event", "invalid key event fields");
                continue;
            }
            if (state.doc->pClass->postKeyEvent == nullptr) {
                (void)send_error("unsupported", "postKeyEvent is unavailable");
                continue;
            }
            const int event = event_name == "key_input" ? LOK_KEYEVENT_KEYINPUT : LOK_KEYEVENT_KEYUP;
            state.doc->pClass->postKeyEvent(state.doc, event, static_cast<int>(char_code), static_cast<int>(key_code));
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
            state.doc->pClass->postMouseEvent(state.doc, event, x, y, count, button, modifiers);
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
            state.doc->pClass->postWindowExtTextInputEvent(state.doc, 0, event, text.c_str());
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
            if (!check_command_args(command, request, arg_error)) {
                (void)send_error("invalid_args", arg_error);
                continue;
            }
            if (state.doc->pClass->postUnoCommand == nullptr) {
                (void)send_error("unsupported", "postUnoCommand is unavailable");
                continue;
            }
            const auto args_it = request.find("args");
            const char *args = args_it != request.end() && args_it->second.kind == ScalarKind::String ? args_it->second.text.c_str() : nullptr;
            state.doc->pClass->postUnoCommand(state.doc, command.c_str(), args, false);
            if (!flush_events() || !send_json("{\"type\":\"accepted\",\"operation\":\"" + escape_json(command) + "\"}"))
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
            if (state.doc->pClass->getTextSelection != nullptr) {
                char *used = nullptr;
                char *text = state.doc->pClass->getTextSelection(state.doc, "text/plain;charset=utf-8", &used);
                if (text != nullptr) {
                    selection.assign(text);
                    if (selection.size() > kMaxSelectionBytes)
                        selection.resize(kMaxSelectionBytes);
                    if (office->pClass->freeError != nullptr)
                        office->pClass->freeError(text);
                }
                if (used != nullptr && office->pClass->freeError != nullptr)
                    office->pClass->freeError(used);
            }
            if (!flush_events() || !send_json("{\"type\":\"state\",\"selection\":\"" + escape_json(selection) + "\"}"))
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
                (format != "odt" && format != "pdf" && format != "docx" && format != "rtf" && format != "txt")) {
                (void)send_error("bad_save_request", "invalid save name or format");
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
            const bool saved = state.doc->pClass->saveAs(state.doc, file_url(path).c_str(), format.c_str(), nullptr);
            if (!saved || !regular_file(path)) {
                (void)send_error("save_failed", "saveAs did not produce a regular session file");
                continue;
            }
            std::error_code size_error;
            const auto size = fs::file_size(path, size_error);
            if (size_error) {
                (void)send_error("save_failed", "could not stat saved file");
                continue;
            }
            const std::string reply = "{\"type\":\"saved\",\"name\":\"" + escape_json(name) + "\",\"format\":\"" + escape_json(format) +
                                      "\",\"bytes\":" + std::to_string(size) + "}";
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
    if (state.office != nullptr && state.office->pClass->destroy != nullptr)
        state.office->pClass->destroy(state.office);
    return exit_code;
}
