// P0 key-mapping probe: nonzero Unicode codepoint in nCharCode inserts text
// (nKeyCode does not gate insertion; 0 is recommended); nCharCode=0 with a real
// VCL key code inserts nothing. postKeyEvent events are async, so the queue
// must be pumped before reading back.
// Build: g++ -std=c++20 -DLOK_USE_UNSTABLE_API -I<lok-headers> probe_keys.cpp -ldl -o probe_keys
// Usage: probe_keys <program_dir> <profile_file_url> <session_dir>
//        (<session_dir>/source.odt must be the sample hello.odt copy)
#include <LibreOfficeKit/LibreOfficeKitInit.h>
#include <LibreOfficeKit/LibreOfficeKitEnums.h>

#include <unistd.h>

#include <chrono>
#include <cstdio>
#include <cstring>
#include <filesystem>
#include <string>
#include <vector>

static const int KEY_X = 535; // com.sun.star.awt.Key.X (VCL key code)
static std::string fileUrl(const std::string& path) {
    static const char hex[] = "0123456789ABCDEF";
    std::string out = "file://";
    for (unsigned char c : path) {
        if ((c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') ||
            c == '-' || c == '_' || c == '.' || c == '~' || c == '/') {
            out += static_cast<char>(c);
        } else {
            out += '%';
            out += hex[c >> 4];
            out += hex[c & 15];
        }
    }
    return out;
}

struct Harness {
    LibreOfficeKit* office;
    std::string sess;
    std::vector<unsigned char> buf = std::vector<unsigned char>(256 * 256 * 4, 0);

    LibreOfficeKitDocument* load() {
        std::string path = sess + "/source.odt";
        std::string url = fileUrl(path);
        LibreOfficeKitDocument* doc = office->pClass->documentLoadWithOptions(
            office, url.c_str(), "");
        if (!doc) {
            const char* err = office->pClass->getError ? office->pClass->getError(office) : nullptr;
            std::fprintf(stderr, "load failed url=%s error=%s\n", url.c_str(),
                         err ? err : "<none>");
            return nullptr;
        }
        pump(doc, 1);
        return doc;
    }
    void pump(LibreOfficeKitDocument* doc, int n = 1) {
        for (int i = 0; i < n; ++i) {
            usleep(10000);
            doc->pClass->paintTile(doc, buf.data(), 256, 256, 0, 0, 256 * 15, 256 * 15);
        }
    }
    void key(LibreOfficeKitDocument* doc, int charCode, int keyCode) {
        doc->pClass->postKeyEvent(doc, LOK_KEYEVENT_KEYINPUT, charCode, keyCode);
        doc->pClass->postKeyEvent(doc, LOK_KEYEVENT_KEYUP, charCode, keyCode);
    }
    std::string selection(LibreOfficeKitDocument* doc) {
        char* used = nullptr;
        char* text = doc->pClass->getTextSelection(doc, "text/plain;charset=utf-8", &used);
        std::string out = text ? text : "";
        if (text && office->pClass->freeError) office->pClass->freeError(text);
        if (used && office->pClass->freeError) office->pClass->freeError(used);
        return out;
    }
    // Pump events and poll the selection until predicate holds or timeout (ms).
    template <typename Pred>
    std::string selectAllUntil(LibreOfficeKitDocument* doc, Pred pred, int timeoutMs = 2000) {
        pump(doc, 2);
        doc->pClass->postUnoCommand(doc, ".uno:SelectAll", nullptr, false);
        auto deadline = std::chrono::steady_clock::now() + std::chrono::milliseconds(timeoutMs);
        std::string s;
        do {
            pump(doc, 1);
            usleep(10000);
            s = selection(doc);
            if (pred(s)) break;
        } while (std::chrono::steady_clock::now() < deadline);
        return s;
    }
};

static bool caseChar(Harness& h) {
    LibreOfficeKitDocument* d = h.load();
    if (!d) return false;
    for (int i = 0; i < 3; ++i) h.key(d, 'X', 0);
    std::string s = h.selectAllUntil(d, [](const std::string& v) { return v.rfind("XXX", 0) == 0; });
    std::fprintf(stderr, "case char=X key=0: %.40s\n", s.c_str());
    bool ok = s.rfind("XXX", 0) == 0;
    d->pClass->destroy(d);
    return ok;
}

static bool caseKeyOnly(Harness& h) {
    LibreOfficeKitDocument* d = h.load();
    if (!d) return false;
    for (int i = 0; i < 3; ++i) h.key(d, 0, KEY_X);
    // Negative check: pump for a while, then require the document text is unchanged.
    for (int i = 0; i < 20; ++i) h.pump(d, 1);
    std::string s = h.selectAllUntil(d, [](const std::string& v) { return !v.empty(); });
    std::fprintf(stderr, "case char=0 key=KEY_X(%d): %.40s\n", KEY_X, s.c_str());
    bool ok = s.rfind("XXX", 0) != 0 && s.rfind("PHO Docs", 0) == 0;
    d->pClass->destroy(d);
    return ok;
}

static bool caseKeyCodeIgnored(Harness& h) {
    LibreOfficeKitDocument* d = h.load();
    if (!d) return false;
    for (int i = 0; i < 3; ++i) h.key(d, 'X', 'X');
    std::string s = h.selectAllUntil(d, [](const std::string& v) { return v.rfind("XXX", 0) == 0; });
    std::fprintf(stderr, "case char=X key=X: %.40s\n", s.c_str());
    bool ok = s.rfind("XXX", 0) == 0;
    d->pClass->destroy(d);
    return ok;
}

static bool caseVietnamese(Harness& h) {
    LibreOfficeKitDocument* d = h.load();
    if (!d) return false;
    const char32_t text[] = U"xin chào ";
    for (char32_t c : text) {
        if (!c) break;
        h.key(d, (int)c, 0);
    }
    std::string s = h.selectAllUntil(d, [](const std::string& v) {
        return v.find("Xin chào ") == 0 || v.find("xin chào ") == 0;
    });
    std::fprintf(stderr, "case Vietnamese: %.40s\n", s.c_str());
    bool ok = s.find("Xin chào ") == 0 || s.find("xin chào ") == 0;
    d->pClass->destroy(d);
    return ok;
}

static bool caseWindow(Harness& h) {
    LibreOfficeKitDocument* d = h.load();
    if (!d) return false;
    for (int i = 0; i < 3; ++i) {
        d->pClass->postWindowKeyEvent(d, 0, LOK_KEYEVENT_KEYINPUT, 'X', 0);
        d->pClass->postWindowKeyEvent(d, 0, LOK_KEYEVENT_KEYUP, 'X', 0);
    }
    for (int i = 0; i < 20; ++i) h.pump(d, 1);
    std::string s = h.selectAllUntil(d, [](const std::string& v) { return !v.empty(); });
    std::fprintf(stderr, "case postWindowKeyEvent(windowId=0): %.40s\n", s.c_str());
    bool ok = s.rfind("XXX", 0) != 0 && s.rfind("PHO Docs", 0) == 0;
    d->pClass->destroy(d);
    return ok;
}

int main(int argc, char** argv) {
    if (argc < 4) {
        std::fprintf(stderr, "usage: %s <program_dir> <profile_file_url> <session_dir>\n", argv[0]);
        return 2;
    }
    std::string sess = std::filesystem::absolute(argv[3]).string();
    LibreOfficeKit* office = lok_init_2(argv[1], argv[2]);
    if (!office) { std::fprintf(stderr, "init failed\n"); return 1; }
    Harness h{office, sess};
    bool ok1 = caseChar(h);
    bool ok2 = caseKeyOnly(h);
    bool ok3 = caseKeyCodeIgnored(h);
    bool ok4 = caseVietnamese(h);
    bool ok5 = caseWindow(h);
    std::fprintf(stderr, "CHECKS char=%d key_only=%d key_ignored=%d vietnamese=%d window=%d\n",
                 (int)ok1, (int)ok2, (int)ok3, (int)ok4, (int)ok5);
    std::fflush(nullptr);
    if (office->pClass->destroy) office->pClass->destroy(office);
    // Non-unipoll teardown after postKeyEvent aborts in LOK global destructors
    // (observed exit 139 on 26.8.3.1/6-package set after destroy); exit directly
    // and revisit the loop mode in the real bridge (P2).
    _exit(ok1 && ok2 && ok3 && ok4 && ok5 ? 0 : 1);
}
