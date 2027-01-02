#ifndef PHO_DOCS_ORDERED_COMMAND_COMPLETION_HPP
#define PHO_DOCS_ORDERED_COMMAND_COMPLETION_HPP

#include "json_parser.hpp"

#include <charconv>
#include <chrono>
#include <condition_variable>
#include <mutex>
#include <optional>
#include <string>
#include <string_view>
#include <system_error>

namespace pho {

// The exact pinned DispatchResultListener captures steady_clock at creation
// and emits startUnixTimeMics from that captured value. It is not wall time.
// Require a start at/after this dispatch and strictly newer than the prior
// completed listener. The serialized bridge exits if a receipt is absent.
inline bool valid_callback_utf8(const std::string &payload) {
    for (std::size_t i = 0; i < payload.size();) {
        const auto first = static_cast<unsigned char>(payload[i++]);
        if (first < 0x80)
            continue;
        unsigned count = 0;
        unsigned codepoint = 0;
        unsigned minimum = 0;
        if (first >= 0xC2 && first <= 0xDF) {
            count = 1;
            codepoint = first & 0x1Fu;
            minimum = 0x80;
        } else if (first >= 0xE0 && first <= 0xEF) {
            count = 2;
            codepoint = first & 0x0Fu;
            minimum = 0x800;
        } else if (first >= 0xF0 && first <= 0xF4) {
            count = 3;
            codepoint = first & 0x07u;
            minimum = 0x10000;
        } else {
            return false;
        }
        if (payload.size() - i < count)
            return false;
        for (unsigned j = 0; j < count; ++j) {
            const auto next = static_cast<unsigned char>(payload[i++]);
            if ((next & 0xC0u) != 0x80u)
                return false;
            codepoint = (codepoint << 6) | (next & 0x3Fu);
        }
        if (codepoint < minimum || codepoint > 0x10FFFF || (codepoint >= 0xD800 && codepoint <= 0xDFFF))
            return false;
    }
    return true;
}

enum class OrderedCommand : std::uint8_t {
    ExecuteSearch,
    SelectAll,
    Undo,
    Redo,
    CharBackColor,
    AttributePageSize,
    Orientation,
    DefaultBullet,
    InsertPagebreak,
    InsertTable,
    SpacePara1,
    SpacePara115,
    SpacePara15,
    SpacePara2,
    LeftPara,
    CenterPara,
    RightPara,
    JustifyPara,
    StyleApply,
    ParaspaceIncrease,
    ParaspaceDecrease
};

inline std::optional<OrderedCommand> ordered_command(std::string_view name) {
    if (name == ".uno:ExecuteSearch")
        return OrderedCommand::ExecuteSearch;
    if (name == ".uno:SelectAll")
        return OrderedCommand::SelectAll;
    if (name == ".uno:Undo")
        return OrderedCommand::Undo;
    if (name == ".uno:Redo")
        return OrderedCommand::Redo;
    if (name == ".uno:CharBackColor")
        return OrderedCommand::CharBackColor;
    if (name == ".uno:AttributePageSize")
        return OrderedCommand::AttributePageSize;
    if (name == ".uno:Orientation")
        return OrderedCommand::Orientation;
    if (name == ".uno:DefaultBullet")
        return OrderedCommand::DefaultBullet;
    if (name == ".uno:InsertPagebreak")
        return OrderedCommand::InsertPagebreak;
    if (name == ".uno:InsertTable")
        return OrderedCommand::InsertTable;
    if (name == ".uno:SpacePara1")
        return OrderedCommand::SpacePara1;
    if (name == ".uno:SpacePara115")
        return OrderedCommand::SpacePara115;
    if (name == ".uno:SpacePara15")
        return OrderedCommand::SpacePara15;
    if (name == ".uno:SpacePara2")
        return OrderedCommand::SpacePara2;
    if (name == ".uno:LeftPara")
        return OrderedCommand::LeftPara;
    if (name == ".uno:CenterPara")
        return OrderedCommand::CenterPara;
    if (name == ".uno:RightPara")
        return OrderedCommand::RightPara;
    if (name == ".uno:JustifyPara")
        return OrderedCommand::JustifyPara;
    if (name == ".uno:StyleApply")
        return OrderedCommand::StyleApply;
    if (name == ".uno:ParaspaceIncrease")
        return OrderedCommand::ParaspaceIncrease;
    if (name == ".uno:ParaspaceDecrease")
        return OrderedCommand::ParaspaceDecrease;
    return std::nullopt;
}

struct OrderedReceipt {
    OrderedCommand command;
    std::int64_t stamp;
};

inline std::optional<OrderedReceipt> ordered_receipt(const std::string &payload) {
    if (payload.empty() || payload.size() > 4096 || !valid_callback_utf8(payload))
        return std::nullopt;
    std::map<std::string, JsonScalar> fields;
    if (!JsonParser(payload).parse_callback_object(fields))
        return std::nullopt;
    const auto command = fields.find("commandName");
    const auto start = fields.find("startUnixTimeMics");
    const auto success = fields.find("success");
    if (command == fields.end() || command->second.kind != ScalarKind::String || start == fields.end() || start->second.kind != ScalarKind::Number ||
        (success != fields.end() && success->second.kind != ScalarKind::Bool))
        return std::nullopt;
    const auto kind = ordered_command(command->second.text);
    if (!kind)
        return std::nullopt;
    const auto &text = start->second.text;
    std::int64_t stamp = 0;
    const auto result = std::from_chars(text.data(), text.data() + text.size(), stamp);
    if (result.ec != std::errc{} || result.ptr != text.data() + text.size() || stamp < 0)
        return std::nullopt;
    return OrderedReceipt{*kind, stamp};
}

class OrderedCommandCompletion {
  public:
    bool begin(OrderedCommand command) {
        const std::lock_guard<std::mutex> lock(mutex_);
        if (pending_ || poisoned_)
            return false;
        start_ = std::chrono::duration_cast<std::chrono::microseconds>(std::chrono::steady_clock::now().time_since_epoch()).count();
        pending_ = command;
        completed_ = false;
        return true;
    }

    bool observe(const std::string &payload) {
        const auto receipt = ordered_receipt(payload);
        const std::lock_guard<std::mutex> lock(mutex_);
        const auto now = std::chrono::duration_cast<std::chrono::microseconds>(std::chrono::steady_clock::now().time_since_epoch()).count();
        if (!pending_ || completed_ || !receipt || receipt->command != *pending_ || receipt->stamp < start_ || receipt->stamp > now ||
            (last_ && receipt->stamp <= last_->stamp))
            return false;
        last_ = receipt;
        completed_ = true;
        condition_.notify_one();
        return true;
    }

    bool wait_for(std::chrono::milliseconds timeout) {
        std::unique_lock<std::mutex> lock(mutex_);
        if (!pending_)
            return false;
        const bool done = condition_.wait_for(lock, timeout, [this] { return completed_; });
        pending_.reset();
        completed_ = false;
        poisoned_ = !done;
        return done;
    }

  private:
    std::mutex mutex_;
    std::condition_variable condition_;
    std::int64_t start_ = 0;
    std::optional<OrderedReceipt> last_;
    std::optional<OrderedCommand> pending_;
    bool completed_ = false;
    bool poisoned_ = false;
};

} // namespace pho

#endif
