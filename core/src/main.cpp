// PHO Docs C++ LOK bridge skeleton: stdio length-prefixed JSON handshake over LibreOfficeKit.
// The Rust supervisor owns process creation/environment; this binary validates argv, initialises
// LOK with the explicit profile URL, and serves the hello/shutdown handshake only in P2 slice 1.

#include <LibreOfficeKit/LibreOfficeKit.h>
#include <LibreOfficeKit/LibreOfficeKitInit.h>

#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <map>
#include <string>
#include <vector>

namespace {

constexpr std::uint32_t kMaxFrameBytes = 16u * 1024u * 1024u;
constexpr unsigned char kKindJson = 1;
constexpr int kProtocolVersion = 1;

bool read_frame(std::string &payload, bool &eof) {
    eof = false;
    unsigned char header[4];
    std::size_t got = std::fread(header, 1, sizeof(header), stdin);
    if (got == 0) {
        if (std::ferror(stdin))
            return false;
        eof = true;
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
    if (body[0] != kKindJson)
        return false;
    payload.assign(reinterpret_cast<const char *>(body.data() + 1), body.size() - 1);
    return true;
}

bool write_frame(const std::string &payload) {
    const std::size_t total = payload.size() + 1;
    if (total > kMaxFrameBytes)
        return false;
    const std::uint32_t length = static_cast<std::uint32_t>(total);
    const unsigned char header[4] = {static_cast<unsigned char>(length >> 24), static_cast<unsigned char>(length >> 16),
                                     static_cast<unsigned char>(length >> 8), static_cast<unsigned char>(length)};
    const unsigned char kind = kKindJson;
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

struct JsonScalar {
    std::string text;
    bool is_number = false;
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
            std::string value;
            bool is_number = false;
            if (!parse_scalar(value, is_number))
                return false;
            out[key] = JsonScalar{value, is_number};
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
    bool parse_scalar(std::string &out, bool &is_number) {
        is_number = false;
        if (pos_ >= text_.size())
            return false;
        const char c = text_[pos_];
        if (c == '"')
            return parse_string(out);
        if (c == 't' && text_.compare(pos_, 4, "true") == 0) {
            pos_ += 4;
            out = "true";
            return true;
        }
        if (c == 'f' && text_.compare(pos_, 5, "false") == 0) {
            pos_ += 5;
            out = "false";
            return true;
        }
        if (c == 'n' && text_.compare(pos_, 4, "null") == 0) {
            pos_ += 4;
            out = "null";
            return true;
        }
        if (c == '-' || (c >= '0' && c <= '9')) {
            is_number = true;
            return parse_number(out);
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
        if (text_[pos_] == '-')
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

bool send_error(const std::string &code, const std::string &message) {
    return write_frame("{\"type\":\"error\",\"code\":\"" + escape_json(code) + "\",\"message\":\"" + escape_json(message) + "\"}");
}

} // namespace

int main(int argc, char **argv) {
    std::string lo_program;
    std::string profile_url;
    for (int i = 1; i < argc; ++i) {
        const std::string arg = argv[i];
        if (arg == "--lo-program" && i + 1 < argc) {
            lo_program = argv[++i];
        } else if (arg.rfind("-env:UserInstallation=", 0) == 0) {
            profile_url = arg.substr(std::strlen("-env:UserInstallation="));
        } else {
            std::fprintf(stderr, "unknown or incomplete argument: %s\n", arg.c_str());
            return 2;
        }
    }
    if (lo_program.empty() || profile_url.empty()) {
        std::fprintf(stderr, "usage: %s --lo-program <dir> -env:UserInstallation=<file-url>\n", argv[0]);
        return 2;
    }

    LibreOfficeKit *office = lok_init_2(lo_program.c_str(), profile_url.c_str());
    if (office == nullptr) {
        (void)send_error("lok_init_failed", "lok_init_2 returned null");
        return 1;
    }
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
        std::string payload;
        bool eof = false;
        if (!read_frame(payload, eof)) {
            (void)send_error("bad_frame", "malformed, oversized or truncated frame");
            exit_code = 1;
            break;
        }
        if (eof)
            break;
        std::map<std::string, JsonScalar> request;
        JsonParser parser(payload);
        if (!parser.parse_flat_object(request)) {
            (void)send_error("bad_json", "request must be a flat JSON object");
            exit_code = 1;
            break;
        }
        const auto type = request.find("type");
        if (type == request.end()) {
            (void)send_error("missing_type", "request type is missing");
            exit_code = 1;
            break;
        }
        if (type->second.text == "hello") {
            const auto protocol = request.find("protocol");
            if (protocol == request.end() || !protocol->second.is_number || protocol->second.text != std::to_string(kProtocolVersion)) {
                (void)send_error("protocol_mismatch", "unsupported protocol version");
                exit_code = 1;
                break;
            }
            const std::string reply = "{\"type\":\"hello\",\"protocol\":" + std::to_string(kProtocolVersion) + ",\"product\":\"" +
                                      escape_json(details.product) + "\",\"version\":\"" + escape_json(details.version) + "\",\"build_id\":\"" +
                                      escape_json(details.build_id) + "\",\"lok_ready\":true}";
            if (!write_frame(reply)) {
                exit_code = 1;
                break;
            }
        } else if (type->second.text == "shutdown") {
            if (office->pClass->destroy != nullptr) {
                office->pClass->destroy(office);
                office = nullptr;
            }
            if (!write_frame("{\"type\":\"bye\"}"))
                exit_code = 1;
            break;
        } else {
            (void)send_error("unknown_request", "unsupported request type");
            exit_code = 1;
            break;
        }
    }
    if (office != nullptr && office->pClass->destroy != nullptr)
        office->pClass->destroy(office);
    return exit_code;
}
