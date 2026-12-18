// P0 key-mapping probe: postKeyEvent needs the Unicode codepoint in nCharCode,
// nKeyCode 0 for text, and the async event queue pumped before reading back.
// Build: g++ -std=c++20 -DLOK_USE_UNSTABLE_API -I<lok-headers> probe_keys.cpp -ldl -o probe_keys
// Usage: probe_keys <program_dir> <profile_file_url> <session_dir>
#include <LibreOfficeKit/LibreOfficeKitInit.h>
#include <LibreOfficeKit/LibreOfficeKitEnums.h>

#include <unistd.h>

#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

static std::string fileUrl(const std::string& p) { return "file://" + p; }

struct Harness {
    LibreOfficeKit* office;
    std::string sess;
    LibreOfficeKitDocument* doc = nullptr;
    std::vector<unsigned char> buf = std::vector<unsigned char>(256 * 256 * 4, 0);

    bool load() {
        doc = office->pClass->documentLoadWithOptions(
            office, fileUrl(sess + "/source.odt").c_str(), "");
        if (!doc) return false;
        pump(1);
        return true;
    }
    void pump(int n = 1) {
        for (int i = 0; i < n; ++i) {
            usleep(20000);
            doc->pClass->paintTile(doc, buf.data(), 256, 256, 0, 0, 256 * 15, 256 * 15);
        }
    }
    void key(int charCode, int keyCode) {
        doc->pClass->postKeyEvent(doc, LOK_KEYEVENT_KEYINPUT, charCode, keyCode);
        doc->pClass->postKeyEvent(doc, LOK_KEYEVENT_KEYUP, charCode, keyCode);
    }
    std::string selectAll() {
        doc->pClass->postUnoCommand(doc, ".uno:SelectAll", nullptr, false);
        usleep(50000);
        pump();
        char* used = nullptr;
        char* text = doc->pClass->getTextSelection(doc, "text/plain;charset=utf-8", &used);
        std::string out = text ? text : "";
        if (text && office->pClass->freeError) office->pClass->freeError(text);
        return out;
    }
};

static bool caseChar(const Harness& h) {
    Harness t = h;
    if (!t.load()) return false;
    for (int i = 0; i < 3; ++i) t.key('X', 0);
    t.pump();
    usleep(200000);
    t.pump();
    std::string s = t.selectAll();
    std::fprintf(stderr, "case char=X key=0: %.40s\n", s.c_str());
    return s.rfind("XXX", 0) == 0;
}

static bool caseKeyOnly(const Harness& h) {
    Harness t = h;
    if (!t.load()) return false;
    for (int i = 0; i < 3; ++i) t.key(0, 'X');
    t.pump();
    usleep(200000);
    t.pump();
    std::string s = t.selectAll();
    std::fprintf(stderr, "case char=0 key=X: %.40s\n", s.c_str());
    return s.rfind("XXX", 0) != 0 && s.rfind("PHO Docs", 0) == 0;
}

static bool caseVietnamese(const Harness& h) {
    Harness t = h;
    if (!t.load()) return false;
    const char32_t text[] = U"xin chào ";
    for (char32_t c : text) {
        if (!c) break;
        t.key((int)c, 0);
    }
    t.pump();
    usleep(200000);
    t.pump();
    std::string s = t.selectAll();
    std::fprintf(stderr, "case Vietnamese: %.40s\n", s.c_str());
    // AutoCorrect capitalizes the first character of a paragraph ("Xin chào ").
    return s.find("Xin chào ") == 0 || s.find("xin chào ") == 0;
}

int main(int argc, char** argv) {
    if (argc < 4) {
        std::fprintf(stderr, "usage: %s <program_dir> <profile_file_url> <session_dir>\n", argv[0]);
        return 2;
    }
    LibreOfficeKit* office = lok_init_2(argv[1], argv[2]);
    if (!office) { std::fprintf(stderr, "init failed\n"); return 1; }
    Harness h{office, argv[3]};
    bool ok1 = caseChar(h);
    bool ok2 = caseKeyOnly(h);
    bool ok3 = caseVietnamese(h);
    std::fprintf(stderr, "CHECKS char=%d key_only=%d vietnamese=%d\n",
                 (int)ok1, (int)ok2, (int)ok3);
    std::fflush(nullptr);
    // Non-unipoll teardown after postKeyEvent can abort in global destructors
    // (observed 0x8b on 26.8.3.1/6-package set); exit directly and revisit the
    // loop mode in the real bridge (P2).
    _exit(ok1 && ok2 && ok3 ? 0 : 1);
}
