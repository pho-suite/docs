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
    return 0;
}
