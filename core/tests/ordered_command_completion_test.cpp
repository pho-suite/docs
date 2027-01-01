#include "../src/ordered_command_completion.hpp"

#include <chrono>
#include <cstdlib>
#include <thread>

namespace {
void require(bool ok) {
    if (!ok)
        std::abort();
}

std::int64_t now_micros() {
    return std::chrono::duration_cast<std::chrono::microseconds>(std::chrono::steady_clock::now().time_since_epoch()).count();
}

std::string receipt(std::int64_t timestamp, std::string_view name = ".uno:ExecuteSearch") {
    return "{\"commandName\":\"" + std::string(name) + R"(","success":false,"result":{"type":"void"},"startUnixTimeMics":)" +
           std::to_string(timestamp) + "}";
}
} // namespace

int main() {
    using namespace std::chrono_literals;
    using pho::ordered_receipt;
    const auto parsed = ordered_receipt(receipt(12));
    require(parsed && parsed->stamp == 12 && parsed->command == pho::OrderedCommand::ExecuteSearch);
    const auto optional_success = ordered_receipt(R"({"commandName":".uno:ExecuteSearch","startUnixTimeMics":12})");
    require(optional_success && optional_success->stamp == 12);
    require(!ordered_receipt(R"({"commandName":".uno:DefaultBullet","startUnixTimeMics":12})"));
    require(!ordered_receipt(R"({"commandName":".uno:ExecuteSearch","commandName":".uno:ExecuteSearch","startUnixTimeMics":12})"));
    require(!ordered_receipt(R"({"commandName":".uno:ExecuteSearch","startUnixTimeMics":12,"startUnixTimeMics":13})"));
    require(!ordered_receipt(R"({"commandName":".uno:ExecuteSearch","startUnixTimeMics":12,"result":{"x":1,"x":2}})"));
    require(!ordered_receipt(R"({"commandName":".uno:ExecuteSearch","startUnixTimeMics":12,"success":"false"})"));
    require(!ordered_receipt(R"({"commandName":".uno:ExecuteSearch","startUnixTimeMics":12.4})"));
    require(!ordered_receipt(R"({"commandName":".uno:ExecuteSearch","startUnixTimeMics":12,"result":[1,]})"));
    require(!ordered_receipt(receipt(12) + " trailing"));
    require(!ordered_receipt(R"({"commandName":".uno:ExecuteSearch","startUnixTimeMics":12,"result":")" + std::string(1, static_cast<char>(0xFF)) +
                             "\"}"));
    require(!ordered_receipt(receipt(12) + std::string(4096, ' ')));
    require(!ordered_receipt(R"({"result":{"commandName":".uno:ExecuteSearch"},"startUnixTimeMics":12})"));
    const std::string nested =
        R"({"commandName":".uno:ExecuteSearch","startUnixTimeMics":12,"result":)" + std::string(20, '[') + "0" + std::string(20, ']') + "}";
    require(!ordered_receipt(nested));
    std::map<std::string, pho::JsonScalar> flat;
    require(!pho::JsonParser(R"({"command":"search","result":{"type":"void"}})").parse_flat_object(flat));

    using pho::OrderedCommand;
    const auto highlight = ordered_receipt(receipt(12, ".uno:CharBackColor"));
    require(highlight && highlight->command == OrderedCommand::CharBackColor);
    const auto size = ordered_receipt(receipt(12, ".uno:AttributePageSize"));
    require(size && size->command == OrderedCommand::AttributePageSize);
    const auto orientation = ordered_receipt(receipt(12, ".uno:Orientation"));
    require(orientation && orientation->command == OrderedCommand::Orientation);
    pho::OrderedCommandCompletion completion;
    require(!completion.observe(receipt(now_micros())));
    require(!completion.wait_for(1ms));
    const auto stale = receipt(now_micros() - 1);
    require(completion.begin(OrderedCommand::ExecuteSearch));
    require(!completion.begin(OrderedCommand::ExecuteSearch));
    require(!completion.observe(stale));
    require(!completion.observe(receipt(now_micros(), ".uno:Undo")));
    require(!completion.observe(receipt(now_micros() + 1000000)));
    const auto first = receipt(now_micros());
    require(completion.observe(first));
    require(!completion.observe(first));
    require(completion.wait_for(1ms));
    require(completion.begin(OrderedCommand::SelectAll));
    require(!completion.observe(first));
    require(!completion.observe(receipt(now_micros(), ".uno:ExecuteSearch")));
    std::thread result([&completion] { require(completion.observe(receipt(now_micros(), ".uno:SelectAll"))); });
    require(completion.wait_for(1s));
    result.join();
    require(completion.begin(OrderedCommand::Undo));
    require(!completion.observe(receipt(now_micros(), ".uno:Redo")));
    require(completion.observe(receipt(now_micros(), ".uno:Undo")));
    require(completion.wait_for(1ms));
    require(completion.begin(OrderedCommand::Redo));
    require(completion.observe(receipt(now_micros(), ".uno:Redo")));
    require(completion.wait_for(1ms));
    require(completion.begin(OrderedCommand::CharBackColor));
    require(!completion.observe(receipt(now_micros(), ".uno:AttributePageSize")));
    const auto highlight_done = receipt(now_micros(), ".uno:CharBackColor");
    require(completion.observe(highlight_done));
    require(completion.wait_for(1ms));
    require(completion.begin(OrderedCommand::AttributePageSize));
    require(!completion.observe(highlight_done));
    require(!completion.observe(receipt(now_micros(), ".uno:Orientation")));
    require(completion.observe(receipt(now_micros(), ".uno:AttributePageSize")));
    require(completion.wait_for(1ms));
    require(completion.begin(OrderedCommand::Orientation));
    require(!completion.observe(receipt(now_micros(), ".uno:CharBackColor")));
    const auto orientation_done = receipt(now_micros(), ".uno:Orientation");
    require(completion.observe(orientation_done));
    require(completion.wait_for(1ms));
    require(completion.begin(OrderedCommand::Orientation));
    require(!completion.observe(orientation_done));
    require(completion.observe(receipt(now_micros(), ".uno:Orientation")));
    require(completion.wait_for(1ms));
    require(completion.begin(OrderedCommand::ExecuteSearch));
    require(!completion.wait_for(1ms));
    require(!completion.observe(receipt(now_micros())));
    require(!completion.begin(OrderedCommand::ExecuteSearch)); // A timed-out stream cannot be reused.
    return 0;
}
