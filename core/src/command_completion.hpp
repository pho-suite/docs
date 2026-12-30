#ifndef PHO_DOCS_COMMAND_COMPLETION_HPP
#define PHO_DOCS_COMMAND_COMPLETION_HPP

#include <chrono>
#include <condition_variable>
#include <mutex>
#include <string>
#include <string_view>

namespace pho {

// The bridge processes one request at a time. A result for a different command
// or a result received without a pending dispatch must never release the fence.
class CommandCompletion {
  public:
    bool begin(std::string_view command) {
        const std::lock_guard<std::mutex> lock(mutex_);
        if (command.empty() || !pending_.empty())
            return false;
        pending_ = command;
        completed_ = false;
        return true;
    }

    bool observe(std::string_view command) {
        const std::lock_guard<std::mutex> lock(mutex_);
        if (pending_.empty() || pending_ != command || completed_)
            return false;
        completed_ = true;
        condition_.notify_one();
        return true;
    }

    bool wait_for(std::chrono::milliseconds timeout) {
        std::unique_lock<std::mutex> lock(mutex_);
        if (pending_.empty())
            return false;
        const bool completed = condition_.wait_for(lock, timeout, [this] { return completed_; });
        pending_.clear();
        completed_ = false;
        return completed;
    }

  private:
    std::mutex mutex_;
    std::condition_variable condition_;
    std::string pending_;
    bool completed_ = false;
};

} // namespace pho
#endif
