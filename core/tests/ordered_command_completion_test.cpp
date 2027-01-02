#include "../src/ordered_command_completion.hpp"
#include "../src/page_geometry.hpp"
#include "../src/selection_collapse_guard.hpp"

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
    const auto bullet = ordered_receipt(R"({"commandName":".uno:DefaultBullet","startUnixTimeMics":12})");
    require(bullet && bullet->command == pho::OrderedCommand::DefaultBullet && bullet->stamp == 12);
    require(!ordered_receipt(R"({"commandName":".uno:DefaultNumbering","startUnixTimeMics":12})"));
    require(!ordered_receipt(R"({"commandName":".uno:DefaultBullet","startUnixTimeMics":12,"success":"false"})"));
    require(!ordered_receipt(R"({"commandName":".uno:DefaultBullet","startUnixTimeMics":12,"startUnixTimeMics":13})"));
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
    const auto pagebreak = ordered_receipt(receipt(12, ".uno:InsertPagebreak"));
    require(pagebreak && pagebreak->command == pho::OrderedCommand::InsertPagebreak && pagebreak->stamp == 12);
    require(!pho::ordered_command(".uno:InsertPageBreak"));
    require(!ordered_receipt(R"({"commandName":".uno:InsertPagebreak","startUnixTimeMics":12,"success":"false"})"));
    require(!ordered_receipt(R"({"commandName":".uno:InsertPagebreak","startUnixTimeMics":12,"startUnixTimeMics":13})"));
    const auto table = ordered_receipt(receipt(12, ".uno:InsertTable"));
    require(table && table->command == pho::OrderedCommand::InsertTable && table->stamp == 12);
    require(!pho::ordered_command(".uno:InsertTABLE"));
    require(!ordered_receipt(R"({"commandName":".uno:InsertTable","startUnixTimeMics":12,"success":"false"})"));
    require(!ordered_receipt(R"({"commandName":".uno:InsertTable","startUnixTimeMics":12,"startUnixTimeMics":13})"));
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
    // DefaultBullet extends the same exact-command and fresh timestamp fence.
    pho::OrderedCommandCompletion bullet_completion;
    const auto stale_bullet = receipt(now_micros() - 1, ".uno:DefaultBullet");
    require(bullet_completion.begin(OrderedCommand::DefaultBullet));
    require(!bullet_completion.begin(OrderedCommand::DefaultBullet));
    require(!bullet_completion.observe(stale_bullet));
    require(!bullet_completion.observe(receipt(now_micros(), ".uno:Orientation")));
    require(!bullet_completion.observe(receipt(now_micros() + 1000000, ".uno:DefaultBullet")));
    const auto bullet_done = receipt(now_micros(), ".uno:DefaultBullet");
    require(bullet_completion.observe(bullet_done));
    require(!bullet_completion.observe(bullet_done));
    require(bullet_completion.wait_for(1ms));
    require(bullet_completion.begin(OrderedCommand::DefaultBullet));
    require(!bullet_completion.observe(bullet_done));
    require(!bullet_completion.wait_for(1ms));
    require(!bullet_completion.observe(receipt(now_micros(), ".uno:DefaultBullet")));
    require(!bullet_completion.begin(OrderedCommand::DefaultBullet));
    // PageBreak shares the exact-command fence, not a generic dispatch wait.
    pho::OrderedCommandCompletion pagebreak_completion;
    const auto stale_pagebreak = receipt(now_micros() - 1, ".uno:InsertPagebreak");
    require(pagebreak_completion.begin(OrderedCommand::InsertPagebreak));
    require(!pagebreak_completion.begin(OrderedCommand::InsertPagebreak));
    require(!pagebreak_completion.observe(stale_pagebreak));
    require(!pagebreak_completion.observe(receipt(now_micros(), ".uno:DefaultBullet")));
    require(!pagebreak_completion.observe(receipt(now_micros() + 1000000, ".uno:InsertPagebreak")));
    const auto pagebreak_done = receipt(now_micros(), ".uno:InsertPagebreak");
    require(pagebreak_completion.observe(pagebreak_done));
    require(!pagebreak_completion.observe(pagebreak_done));
    require(pagebreak_completion.wait_for(1ms));
    require(pagebreak_completion.begin(OrderedCommand::InsertPagebreak));
    require(!pagebreak_completion.observe(pagebreak_done));
    require(!pagebreak_completion.wait_for(1ms));
    require(!pagebreak_completion.observe(receipt(now_micros(), ".uno:InsertPagebreak")));
    require(!pagebreak_completion.begin(OrderedCommand::InsertPagebreak));
    // InsertTable shares the exact-command fence, not a generic dispatch wait.
    pho::OrderedCommandCompletion table_completion;
    const auto stale_table = receipt(now_micros() - 1, ".uno:InsertTable");
    require(table_completion.begin(OrderedCommand::InsertTable));
    require(!table_completion.begin(OrderedCommand::InsertTable));
    require(!table_completion.observe(stale_table));
    require(!table_completion.observe(receipt(now_micros(), ".uno:InsertPagebreak")));
    require(!table_completion.observe(receipt(now_micros() + 1000000, ".uno:InsertTable")));
    const auto table_done = receipt(now_micros(), ".uno:InsertTable");
    require(table_completion.observe(table_done));
    require(!table_completion.observe(table_done));
    require(table_completion.wait_for(1ms));
    require(table_completion.begin(OrderedCommand::InsertTable));
    require(!table_completion.observe(table_done));
    require(!table_completion.wait_for(1ms));
    require(!table_completion.observe(receipt(now_micros(), ".uno:InsertTable")));
    require(!table_completion.begin(OrderedCommand::InsertTable));
    // All four verified line-spacing operations share the exact-name fence.
    const std::pair<std::string_view, OrderedCommand> spacing[] = {
        {".uno:SpacePara1", OrderedCommand::SpacePara1},
        {".uno:SpacePara115", OrderedCommand::SpacePara115},
        {".uno:SpacePara15", OrderedCommand::SpacePara15},
        {".uno:SpacePara2", OrderedCommand::SpacePara2},
    };
    require(!pho::ordered_command(".uno:SpacePara"));
    require(!pho::ordered_command(".uno:SpacePara11"));
    require(!pho::ordered_command(".uno:SpacePara150"));
    for (const auto &[name, command] : spacing) {
        const auto parsed_spacing = ordered_receipt(receipt(12, name));
        require(parsed_spacing && parsed_spacing->command == command && parsed_spacing->stamp == 12);
        pho::OrderedCommandCompletion spacing_completion;
        const auto stale_spacing = receipt(now_micros() - 1, name);
        require(spacing_completion.begin(command));
        require(!spacing_completion.begin(command));
        require(!spacing_completion.observe(stale_spacing));
        for (const auto &[wrong_name, wrong_command] : spacing) {
            if (wrong_command != command)
                require(!spacing_completion.observe(receipt(now_micros(), wrong_name)));
        }
        require(!spacing_completion.observe(receipt(now_micros() + 1000000, name)));
        const auto spacing_done = receipt(now_micros(), name);
        require(spacing_completion.observe(spacing_done));
        require(!spacing_completion.observe(spacing_done));
        require(spacing_completion.wait_for(1ms));
        require(spacing_completion.begin(command));
        require(!spacing_completion.observe(spacing_done));
        require(!spacing_completion.wait_for(1ms));
        require(!spacing_completion.observe(receipt(now_micros(), name)));
        require(!spacing_completion.begin(command));
    }
    // All four verified alignment operations share the exact-name fence.
    const std::pair<std::string_view, OrderedCommand> alignment[] = {
        {".uno:LeftPara", OrderedCommand::LeftPara},
        {".uno:CenterPara", OrderedCommand::CenterPara},
        {".uno:RightPara", OrderedCommand::RightPara},
        {".uno:JustifyPara", OrderedCommand::JustifyPara},
    };
    require(!pho::ordered_command(".uno:LeftParaExtra"));
    require(!pho::ordered_command(".uno:Centerpara"));
    require(!pho::ordered_command(".uno:Justify"));
    for (const auto &[name, command] : alignment) {
        const auto parsed_alignment = ordered_receipt(receipt(12, name));
        require(parsed_alignment && parsed_alignment->command == command && parsed_alignment->stamp == 12);
        pho::OrderedCommandCompletion alignment_completion;
        const auto stale_alignment = receipt(now_micros() - 1, name);
        require(alignment_completion.begin(command));
        require(!alignment_completion.begin(command));
        require(!alignment_completion.observe(stale_alignment));
        for (const auto &[wrong_name, wrong_command] : alignment) {
            if (wrong_command != command)
                require(!alignment_completion.observe(receipt(now_micros(), wrong_name)));
        }
        require(!alignment_completion.observe(receipt(now_micros() + 1000000, name)));
        const auto alignment_done = receipt(now_micros(), name);
        require(alignment_completion.observe(alignment_done));
        require(!alignment_completion.observe(alignment_done));
        require(alignment_completion.wait_for(1ms));
        require(alignment_completion.begin(command));
        require(!alignment_completion.observe(alignment_done));
        require(!alignment_completion.wait_for(1ms));
        require(!alignment_completion.observe(receipt(now_micros(), name)));
        require(!alignment_completion.begin(command));
    }
    // All six allowlisted typed style pairs use one exact command name.
    const auto parsed_style = ordered_receipt(receipt(12, ".uno:StyleApply"));
    require(parsed_style && parsed_style->command == OrderedCommand::StyleApply && parsed_style->stamp == 12);
    require(!pho::ordered_command(".uno:StyleApplyExtra"));
    require(!pho::ordered_command(".uno:styleApply"));
    pho::OrderedCommandCompletion style_completion;
    const auto stale_style = receipt(now_micros() - 1, ".uno:StyleApply");
    require(style_completion.begin(OrderedCommand::StyleApply));
    require(!style_completion.begin(OrderedCommand::StyleApply));
    require(!style_completion.observe(stale_style));
    require(!style_completion.observe(receipt(now_micros(), ".uno:LeftPara")));
    require(!style_completion.observe(receipt(now_micros() + 1000000, ".uno:StyleApply")));
    const auto style_done = receipt(now_micros(), ".uno:StyleApply");
    require(style_completion.observe(style_done));
    require(!style_completion.observe(style_done));
    require(style_completion.wait_for(1ms));
    require(style_completion.begin(OrderedCommand::StyleApply));
    require(!style_completion.observe(style_done));
    require(!style_completion.wait_for(1ms));
    require(!style_completion.observe(receipt(now_micros(), ".uno:StyleApply")));
    require(!style_completion.begin(OrderedCommand::StyleApply));
    // Pinned Paraspace listeners report success=false even when the exact
    // saved paragraph spacing changed. The receipt is completion, not
    // semantic success (verified independently by the native save matrix).
    const std::pair<std::string_view, OrderedCommand> paraspace[] = {
        {".uno:ParaspaceIncrease", OrderedCommand::ParaspaceIncrease},
        {".uno:ParaspaceDecrease", OrderedCommand::ParaspaceDecrease},
    };
    require(!pho::ordered_command(".uno:ParaspaceIncreaseExtra"));
    require(!pho::ordered_command(".uno:paraspaceDecrease"));
    for (const auto &[name, command] : paraspace) {
        const auto parsed_paraspace = ordered_receipt(receipt(12, name));
        require(parsed_paraspace && parsed_paraspace->command == command && parsed_paraspace->stamp == 12);
        pho::OrderedCommandCompletion completion;
        const auto stale = receipt(now_micros() - 1, name);
        require(completion.begin(command));
        require(!completion.begin(command));
        require(!completion.observe(stale));
        for (const auto &[wrong_name, wrong_command] : paraspace) {
            if (wrong_command != command)
                require(!completion.observe(receipt(now_micros(), wrong_name)));
        }
        require(!completion.observe(receipt(now_micros() + 1000000, name)));
        const auto done = receipt(now_micros(), name);
        require(completion.observe(done));
        require(!completion.observe(done));
        require(completion.wait_for(1ms));
        require(completion.begin(command));
        require(!completion.observe(done));
        require(!completion.wait_for(1ms));
        require(!completion.observe(receipt(now_micros(), name)));
        require(!completion.begin(command));
    }
    using Guard = pho::SelectionCollapseGuard;
    using Text = Guard::TextEvent;
    Guard guard;
    int key_posts = 0;
    int text_posts = 0;
    bool none = false;
    bool text = true;
    const auto current_none = [&none] { return none; };
    const auto current_text = [&text] { return text; };
    const auto key_post = [&key_posts] { ++key_posts; };
    const auto text_post = [&text_posts] { ++text_posts; };
    const auto key = [&](bool down, bool right) { guard.forward_key(down, right, current_none, current_text, key_post); };
    const auto input = [&](Text event) { return guard.forward_text(event, current_none, text_post); };

    require(Guard::plain_right(0x0403, 0, 0));
    require(!Guard::plain_right(0x0403, 0, 1));
    require(!Guard::plain_right(0x0403, 0, 2));
    require(!Guard::plain_right(0x0403, 0, 4));
    require(!Guard::plain_right(0x0403, 65, 0));
    require(!Guard::plain_right(0x0402, 0, 0));
    guard.observe_empty(); // A pre-arm callback is not a receipt.
    key(true, false);      // Modified Right or another raw key is unchanged.
    key(false, false);
    require(!guard.pending() && key_posts == 2);
    key(true, true);
    key(false, true);
    require(guard.pending() && key_posts == 4); // Missing receipt must never suppress raw up.
    require(!input(Text::Input) && !input(Text::End) && text_posts == 0);
    guard.observe_empty();
    require(!input(Text::Input)); // Empty callback while authoritative TEXT is stale.
    none = true;
    text = false;
    require(!input(Text::Input)); // Old consumed receipt cannot authorize later NONE.
    guard.observe_empty();
    require(!guard.confirm([&guard] {
        guard.observe_empty(); // Synchronous callback during LOK query must not deadlock or vanish.
        return false;
    }));
    require(guard.confirm(current_none) && !guard.pending());
    require(!input(Text::End) && text_posts == 0); // Refused Input still owns no native End.
    require(input(Text::Input) && input(Text::End) && text_posts == 2);

    // A composition that really started always gets its original End; Right
    // during that composition cannot arm an unrelated refusal.
    none = false;
    text = true;
    require(input(Text::Input));
    key(true, true);
    key(false, true);
    require(!guard.pending() && input(Text::End) && text_posts == 4 && key_posts == 6);

    // Repeated Right on actual TEXT owns a fresh generation, while a repeat
    // from NONE without a receipt must not clear an unconfirmed generation.
    key(true, true);
    guard.observe_empty();
    key(true, true);
    none = true;
    text = false;
    key(true, true);
    key(false, true);
    require(guard.pending() && !input(Text::Input) && key_posts == 10);
    guard.observe_empty();
    key(false, true);
    require(!guard.pending() && key_posts == 11);
    require(!input(Text::End));
    require(input(Text::Input) && input(Text::End) && text_posts == 6);

    // Deliberate selection is not globally suppressed. Only an exact
    // completed SelectAll is permitted to supersede an unconfirmed Right.
    none = false;
    text = true;
    key(true, true);
    key(false, true);
    key(true, false); // A fresh Shift/navigation gesture alone is not completion.
    key(false, false);
    require(guard.pending() && !input(Text::Input));
    guard.select_all_completed();
    require(!guard.pending() && !input(Text::End));
    require(input(Text::Input) && input(Text::End) && text_posts == 8);

    // A fresh caret gesture cannot supersede on receipt alone or merely
    // an empty query. Once a genuine empty callback and NONE arrive, retry.
    key(true, true);
    key(false, true);
    none = true;
    text = false;
    require(guard.pending() && !input(Text::Input));
    guard.observe_empty();
    require(input(Text::Input) && input(Text::End) && text_posts == 10);

    // A new generation created while querying cannot be cleared by an older
    // receipt (the production bridge request thread is serialized).
    none = false;
    text = true;
    key(true, true);
    guard.observe_empty();
    require(!guard.confirm([&] {
        key(true, true);
        return true;
    }));
    require(guard.pending());
    none = true;
    text = false;
    require(!guard.confirm(current_none));
    guard.observe_empty();
    require(guard.confirm(current_none) && !guard.pending());
    const auto geometry = pho::parse_page_geometry("284, 284, 11906, 16838; 284, 17406, 16838, 11906; 284, 29596, 16838, 11906", 17406, 41786, 3);
    require(geometry && geometry->find(R"("page_count":3)") != std::string::npos &&
            geometry->find(R"({"x":284,"y":29596,"width":16838,"height":11906})") != std::string::npos);
    for (const auto invalid : {"", "0,0,0,1", "-1,0,1,1", "0,0,1000001,1", "0,0,1,0", "0,0,1,1;", "0,0,1,1 junk", "0,0,1,1;0,0,1,1", "0,0,100,100",
                               "0,0,1", "0,0,99999999999999999999999,1"})
        require(!pho::parse_page_geometry(invalid, 10, 10, 1));
    require(!pho::parse_page_geometry("0,0,1,1", 10, 10, 2));
    require(!pho::parse_page_geometry("0,0,1,1;0,1,1,1", 10, 10, 1));
    require(!pho::parse_page_geometry("0,0,2,2;0,1,2,2", 10, 10, 2));
    require(!pho::parse_page_geometry("0,0,1,1", 10, 10, 1025));
    require(!pho::parse_page_geometry(std::string(pho::kMaxPageGeometryBytes + 1, ' '), 10, 10, 1));
    require(!pho::parse_page_geometry("0,0,1,1", 1000001, 10, 1));
    return 0;
}
