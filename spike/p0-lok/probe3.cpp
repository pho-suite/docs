#include <LibreOfficeKit/LibreOfficeKitInit.h>
#include <LibreOfficeKit/LibreOfficeKitEnums.h>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

static std::vector<std::string> g_log;
static void cb(int t, const char* p, void*) {
    if (g_log.size() < 80)
        g_log.push_back(std::string(lokCallbackTypeToString(t)) + " | " + (p ? std::string(p).substr(0,140) : "<null>"));
}
static std::string url(const std::string& p) { return "file://" + p; }

int main(int argc, char** argv) {
    if (argc < 4) {
        std::fprintf(stderr, "usage: %s <install_program_dir> <profile_file_url> <session_dir>\n", argv[0]);
        return 2;
    }
    const std::string install = argv[1], profile = argv[2], sess = argv[3];
    LibreOfficeKit* office = lok_init_2(install.c_str(), profile.c_str());
    if (!office) { std::fprintf(stderr, "init failed\n"); return 1; }
    LibreOfficeKitDocument* d = office->pClass->documentLoadWithOptions(office, url(sess + "/source.odt").c_str(), "");
    if (!d) { std::fprintf(stderr, "load failed\n"); return 1; }
    d->pClass->registerCallback(d, cb, nullptr);
    std::vector<unsigned char> buf(512*512*4, 0);
    d->pClass->paintTile(d, buf.data(), 512, 512, 0, 0, 512*15, 512*15);
    if (d->pClass->setAccessibilityState) {
        d->pClass->setAccessibilityState(d, 0, true);
        std::fprintf(stderr, "setAccessibilityState(0,true) called\n");
    }
    if (d->pClass->getA11yCaretPosition) std::fprintf(stderr, "a11y caret=%d\n", d->pClass->getA11yCaretPosition(d));
    if (d->pClass->getA11yFocusedParagraph) {
        char* p = d->pClass->getA11yFocusedParagraph(d);
        std::fprintf(stderr, "a11y focused paragraph=%s\n", p ? (std::string(p).substr(0,200)).c_str() : "<null>");
        if (p && office->pClass->freeError) office->pClass->freeError(p);
    }
    // After select all
    d->pClass->postUnoCommand(d, ".uno:SelectAll", nullptr, false);
    if (d->pClass->getA11yFocusedParagraph) {
        char* p = d->pClass->getA11yFocusedParagraph(d);
        std::fprintf(stderr, "a11y focused paragraph after selectall=%s\n", p ? (std::string(p).substr(0,200)).c_str() : "<null>");
        if (p && office->pClass->freeError) office->pClass->freeError(p);
    }
    char* text = nullptr; char* used = nullptr;
    int sel = d->pClass->getSelectionTypeAndText ? d->pClass->getSelectionTypeAndText(d, "text/plain;charset=utf-8", &text, &used) : -1;
    std::fprintf(stderr, "getSelectionTypeAndText=%d text=%s\n", sel, text ? (std::string(text).substr(0,160)).c_str() : "<null>");
    std::fprintf(stderr, "-- callback log --\n");
    for (auto& s : g_log) std::fprintf(stderr, "  %s\n", s.c_str());
    d->pClass->destroy(d);
    office->pClass->destroy(office);
    return 0;
}
