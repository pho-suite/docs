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

// Plain Right after a real text selection must not allow a following IME
// edit to replace that selection until Writer confirms the collapse. A
// callback can be delayed or stale; only a newly observed empty-selection
// event followed by the current authoritative NONE query clears the guard.
class SelectionCollapseCompletion {
  public:
    void begin() {
        const std::lock_guard<std::mutex> lock(mutex_);
        pending_ = true;
        empty_seen_ = false;
    }

    bool observe_empty() {
        const std::lock_guard<std::mutex> lock(mutex_);
        if (!pending_ || empty_seen_)
            return false;
        empty_seen_ = true;
        condition_.notify_one();
        return true;
    }

    void supersede() {
        const std::lock_guard<std::mutex> lock(mutex_);
        pending_ = false;
        empty_seen_ = false;
    }

    template <typename Query> bool confirm_for(std::chrono::milliseconds timeout, Query current_none) {
        const auto deadline = std::chrono::steady_clock::now() + timeout;
        std::unique_lock<std::mutex> lock(mutex_);
        while (pending_) {
            if (!condition_.wait_until(lock, deadline, [this] { return empty_seen_; }))
                return false;
            empty_seen_ = false;
            // LOK may synchronously invoke our callback during the state query.
            // Never hold this mutex across a LOK API call.
            lock.unlock();
            const bool confirmed = current_none();
            lock.lock();
            if (confirmed) {
                pending_ = false;
                empty_seen_ = false;
                return true;
            }
            if (std::chrono::steady_clock::now() >= deadline)
                return false;
        }
        return true;
    }

    template <typename Query, typename Post> bool forward_if_confirmed(Query current_none, Post post) {
        // The Right down already waited. A late genuine receipt can still
        // resolve this guard, but never add a second blocking wait or post a
        // text event while the user's selection collapse is unconfirmed.
        if (!confirm_for(std::chrono::milliseconds(0), current_none))
            return false;
        post();
        return true;
    }

  private:
    std::mutex mutex_;
    std::condition_variable condition_;
    bool pending_ = false;
    bool empty_seen_ = false;
};

} // namespace pho
#endif
