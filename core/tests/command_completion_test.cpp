#include "../src/command_completion.hpp"

#include <chrono>
#include <cstdlib>
#include <thread>

namespace {

void require(bool condition) {
    if (!condition)
        std::abort();
}

} // namespace

int main() {
    using namespace std::chrono_literals;
    pho::CommandCompletion completion;
    require(!completion.observe(".uno:Undo"));
    require(!completion.wait_for(1ms));
    require(completion.begin(".uno:Undo"));
    require(!completion.begin(".uno:Redo"));
    require(!completion.observe(".uno:Redo"));
    require(completion.observe(".uno:Undo"));
    require(!completion.observe(".uno:Undo"));
    require(completion.wait_for(1ms));
    require(!completion.observe(".uno:Undo"));
    require(completion.begin(".uno:Redo"));
    std::thread result([&completion] { require(completion.observe(".uno:Redo")); });
    require(completion.wait_for(1s));
    result.join();
    require(completion.begin(".uno:DefaultBullet"));
    require(!completion.observe(".uno:StyleApply"));
    require(completion.observe(".uno:DefaultBullet"));
    require(completion.wait_for(1ms));
    require(!completion.observe(".uno:DefaultBullet"));
    require(completion.begin(".uno:SelectAll"));
    require(!completion.wait_for(1ms));
    require(!completion.observe(".uno:SelectAll"));
    pho::SelectionCollapseCompletion collapse;
    int posted = 0;
    const auto not_none = [] { return false; };
    const auto is_none = [] { return true; };
    const auto post = [&posted] { ++posted; };
    require(!collapse.observe_empty());
    require(collapse.forward_if_confirmed(not_none, post)); // ordinary intentional replacement
    require(posted == 1);
    collapse.begin();
    require(!collapse.confirm_for(1ms, is_none)); // no actual empty receipt means no completion
    require(!collapse.forward_if_confirmed(is_none, post));
    require(posted == 1); // exact timeout cannot post either IME event
    require(collapse.observe_empty());
    require(!collapse.observe_empty());
    require(!collapse.confirm_for(1ms, not_none)); // stale empty receipt cannot open guard
    require(!collapse.forward_if_confirmed(is_none, post));
    require(posted == 1);
    require(collapse.observe_empty()); // a genuine new late receipt
    require(collapse.forward_if_confirmed(is_none, post));
    require(posted == 2);
    require(collapse.forward_if_confirmed(not_none, post));
    require(posted == 3);
    collapse.begin();
    std::thread empty_receipt([&collapse] { require(collapse.observe_empty()); });
    require(collapse.confirm_for(1s, is_none));
    empty_receipt.join();
    collapse.begin();
    require(!collapse.confirm_for(1ms, not_none));
    collapse.supersede(); // explicit fresh selection/caret recovery
    require(!collapse.observe_empty());
    require(collapse.forward_if_confirmed(not_none, post));
    require(posted == 4);
    return 0;
}
