#ifndef PHO_DOCS_JSON_PARSER_HPP
#define PHO_DOCS_JSON_PARSER_HPP

#include <cstdint>
#include <map>
#include <set>
#include <string>
#include <utility>

namespace pho {

enum class ScalarKind : std::uint8_t { String, Number, Bool, Null };

struct JsonScalar {
    std::string text;
    ScalarKind kind = ScalarKind::Null;
};

class JsonParser {
  public:
    explicit JsonParser(const std::string &text) : text_(text) {}

    bool parse_flat_object(std::map<std::string, JsonScalar> &out, bool *duplicates = nullptr) {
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
            if (duplicates != nullptr && out.contains(key))
                *duplicates = true;
            out[key] = std::move(value);
            skip_ws();
            if (consume('}'))
                return at_end();
            if (!consume(','))
                return false;
        }
    }

    // Callback-only parser: nested data and duplicate detection never change
    // the externally supplied flat request schema.
    bool parse_callback_object(std::map<std::string, JsonScalar> &out) {
        skip_ws();
        return parse_callback_members(0, &out) && at_end();
    }

  private:
    bool parse_callback_members(unsigned depth, std::map<std::string, JsonScalar> *out = nullptr) {
        if (depth >= 16 || !consume('{'))
            return false;
        std::set<std::string> keys;
        skip_ws();
        if (consume('}'))
            return true;
        while (true) {
            std::string key;
            skip_ws();
            if (!parse_string(key) || !keys.insert(key).second)
                return false;
            skip_ws();
            if (!consume(':'))
                return false;
            skip_ws();
            JsonScalar value;
            if (!parse_callback_value(depth + 1, value))
                return false;
            if (out != nullptr)
                out->emplace(std::move(key), std::move(value));
            skip_ws();
            if (consume('}'))
                return true;
            if (!consume(','))
                return false;
        }
    }

    bool parse_callback_value(unsigned depth, JsonScalar &value) {
        if (depth >= 16 || pos_ >= text_.size())
            return false;
        if (text_[pos_] == '{')
            return parse_callback_members(depth);
        if (consume('[')) {
            skip_ws();
            if (consume(']'))
                return true;
            while (true) {
                JsonScalar ignored;
                skip_ws();
                if (!parse_callback_value(depth + 1, ignored))
                    return false;
                skip_ws();
                if (consume(']'))
                    return true;
                if (!consume(','))
                    return false;
            }
        }
        return parse_scalar(value);
    }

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

} // namespace pho

#endif
