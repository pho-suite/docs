#ifndef PHO_DOCS_SELECTION_COLLAPSE_GUARD_HPP
#define PHO_DOCS_SELECTION_COLLAPSE_GUARD_HPP

#include <cstdint>
#include <mutex>

namespace pho {

// Native raw Right is asynchronous. An accepted key is not proof that an
// existing text selection collapsed. Arm only on authoritative TEXT, then
// require an actual new empty callback and authoritative NONE before starting
// committed text. All methods except observe_empty() run on the serialized
// bridge request thread; the callback may run on a different LOK thread.
class SelectionCollapseGuard {
  public:
    enum class TextEvent : std::uint8_t { Input, End };

    static bool plain_right(std::uint32_t key, std::uint32_t character, std::uint32_t modifiers) {
        return key == 0x0403u && character == 0 && modifiers == 0;
    }

    bool pending() {
        const std::lock_guard<std::mutex> lock(mutex_);
        return pending_;
    }

    void observe_empty() {
        const std::lock_guard<std::mutex> lock(mutex_);
        if (pending_)
            empty_seen_ = true;
    }

    // No wait, sleep or polling. A stale empty callback while current selection
    // remains TEXT consumes only that receipt. A newer callback during the
    // authoritative query stays available on the next request.
    template <typename CurrentNone> bool confirm(CurrentNone current_none) {
        std::unique_lock<std::mutex> lock(mutex_);
        if (!pending_)
            return true;
        if (!empty_seen_)
            return false;
        empty_seen_ = false;
        const auto generation = generation_;
        lock.unlock(); // LOK can synchronously invoke our callback during a query.
        const bool none = current_none();
        lock.lock();
        if (generation != generation_)
            return false;
        if (none) {
            pending_ = false;
            empty_seen_ = false;
        }
        return !pending_;
    }

    template <typename CurrentNone, typename CurrentText, typename Post>
    void forward_key(bool down, bool right, CurrentNone current_none, CurrentText current_text, Post post) {
        if (down) {
            (void)confirm(current_none);
            // Do not interrupt a previously posted composition before its End.
            if (right && !composition_open_ && current_text())
                arm();
        }
        post(); // Always preserve actual raw down/up, including unconfirmed Right.
        if (!down && right)
            (void)confirm(current_none);
    }

    // Only call after the existing exact SelectAll completion receipt. This is
    // a deliberate new selection, not an unconfirmed raw movement.
    void select_all_completed() { supersede(); }

    template <typename CurrentNone, typename Post> bool forward_text(TextEvent event, CurrentNone current_none, Post post) {
        if (event == TextEvent::End && composition_open_) {
            post(); // Always close an Input that really reached LOK.
            composition_open_ = false;
            refused_input_ = false;
            return true;
        }
        // Never turn a refused Input into an orphan native End, even if a
        // genuine collapse arrives later. A new accepted Input owns its End.
        if (event == TextEvent::End && refused_input_)
            return false;
        if (!confirm(current_none)) {
            if (event == TextEvent::Input)
                refused_input_ = true;
            return false;
        }
        post();
        if (event == TextEvent::Input) {
            composition_open_ = true;
            refused_input_ = false;
        }
        return true;
    }

  private:
    void arm() {
        const std::lock_guard<std::mutex> lock(mutex_);
        ++generation_;
        pending_ = true;
        empty_seen_ = false;
    }

    void supersede() {
        const std::lock_guard<std::mutex> lock(mutex_);
        ++generation_;
        pending_ = false;
        empty_seen_ = false;
    }

    std::mutex mutex_;
    std::uint64_t generation_ = 0;
    bool pending_ = false;
    bool empty_seen_ = false;
    bool composition_open_ = false;
    bool refused_input_ = false;
};

} // namespace pho

#endif
