// P0 probe 2: selection, clipboard paste, UNO command/state, ExtTextInput/IME, lockfiles.
#include <LibreOfficeKit/LibreOfficeKitInit.h>
#include <LibreOfficeKit/LibreOfficeKitEnums.h>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <map>
#include <string>
#include <vector>

using Clock = std::chrono::steady_clock;
static long ms(Clock::time_point a, Clock::time_point b) {
    return (long)std::chrono::duration_cast<std::chrono::milliseconds>(b - a).count();
}
static std::string fileUrl(const std::string& absPath) { return "file://" + absPath; }

struct Cb {
    std::map<int,long> counts;
    std::vector<std::string> log;
};
static void cb(int t, const char* p, void* d) {
    auto* c = (Cb*)d;
    c->counts[t]++;
    if (c->log.size() < 60)
        c->log.push_back(std::string(lokCallbackTypeToString(t)) + " | " +
                         (p ? std::string(p).substr(0, 160) : "<null>"));
}
static void dumpCb(const char* tag, Cb& c) {
    std::fprintf(stderr, "-- callbacks %s --\n", tag);
    for (auto& [k, v] : c.counts) std::fprintf(stderr, "  %s=%ld\n", lokCallbackTypeToString(k), v);
    for (auto& s : c.log) std::fprintf(stderr, "  %s\n", s.c_str());
    c = Cb{};
}

static LibreOfficeKitDocument* load(LibreOfficeKit* office, const std::string& sess, const char* name) {
    std::string url = fileUrl(sess + "/" + name);
    LibreOfficeKitDocument* d = office->pClass->documentLoadWithOptions(office, url.c_str(), "");
    if (!d) std::fprintf(stderr, "load failed %s\n", url.c_str());
    return d;
}
static void paint(LibreOfficeKitDocument* d) {
    std::vector<unsigned char> buf(512*512*4, 0);
    d->pClass->paintTile(d, buf.data(), 512, 512, 0, 0, 512*15, 512*15);
}
static void printCv(LibreOfficeKit* office, LibreOfficeKitDocument* d, const char* cmd) {
    if (!d->pClass->getCommandValues) return;
    char* v = d->pClass->getCommandValues(d, cmd);
    std::fprintf(stderr, "CV %s => %s\n", cmd, v ? std::string(v).substr(0, 240).c_str() : "<null>");
    if (v && office->pClass->freeError) office->pClass->freeError(v);
}
static void printSel(LibreOfficeKit* office, LibreOfficeKitDocument* d, const char* tag) {
    char* used = nullptr;
    char* t = d->pClass->getTextSelection(d, "text/plain;charset=utf-8", &used);
    std::fprintf(stderr, "SEL %s: %s\n", tag, t ? (std::string("len=") + std::to_string(std::strlen(t)) + " [" + std::string(t).substr(0, 120) + "]").c_str() : "<null>");
    if (t && office->pClass->freeError) office->pClass->freeError(t);
    if (used && office->pClass->freeError) office->pClass->freeError(used);
}

int main(int argc, char** argv) {
    if (argc < 5) {
        std::fprintf(stderr, "usage: %s <install_program_dir> <profile_file_url> <session_dir> <out_dir>\n", argv[0]);
        return 2;
    }
    const std::string install = argv[1], profile = argv[2], sess = argv[3], out = argv[4];
    LibreOfficeKit* office = lok_init_2(install.c_str(), profile.c_str());
    if (!office) { std::fprintf(stderr, "init failed\n"); return 1; }

    // 1. Selection / text extraction
    Cb c1;
    LibreOfficeKitDocument* d = load(office, sess, "source.odt");
    if (!d) return 1;
    d->pClass->registerCallback(d, cb, &c1);
    paint(d);
    dumpCb("after load+paint", c1);
    printSel(office, d, "before-selectall");
    printCv(office, d, ".uno:WordCount");
    printCv(office, d, ".uno:StatePageNumber");
    auto a = Clock::now();
    d->pClass->postUnoCommand(d, ".uno:SelectAll", nullptr, false);
    auto b = Clock::now();
    std::fprintf(stderr, "SelectAll ms=%ld\n", ms(a,b));
    dumpCb("after SelectAll", c1);
    printSel(office, d, "after-selectall");
    printCv(office, d, ".uno:Selection");
    d->pClass->destroy(d);

    // 2. Paste text (clipboard) into fresh doc
    Cb c2;
    d = load(office, sess, "source.odt");
    if (!d) return 1;
    d->pClass->registerCallback(d, cb, &c2);
    paint(d);
    bool pasted = d->pClass->paste(d, "text/plain;charset=utf-8", "PASTED-TOKEN", std::strlen("PASTED-TOKEN"));
    std::fprintf(stderr, "paste returned %d\n", (int)pasted);
    dumpCb("after paste", c2);
    if (d->pClass->saveAs) d->pClass->saveAs(d, fileUrl(out + "/paste.odt").c_str(), "odt", nullptr);
    d->pClass->destroy(d);

    // 3. ExtTextInput (IME path) into fresh doc
    Cb c3;
    d = load(office, sess, "source.odt");
    if (!d) return 1;
    d->pClass->registerCallback(d, cb, &c3);
    paint(d);
    d->pClass->postWindowExtTextInputEvent(d, 0, LOK_EXT_TEXTINPUT, "xin chào");
    d->pClass->postWindowExtTextInputEvent(d, 0, LOK_EXT_TEXTINPUT_END, "");
    dumpCb("after ExtTextInput", c3);
    printSel(office, d, "after-exttextinput");
    if (d->pClass->saveAs) d->pClass->saveAs(d, fileUrl(out + "/ime.odt").c_str(), "odt", nullptr);
    d->pClass->destroy(d);

    // 4. postKeyEvent typing
    Cb c4;
    d = load(office, sess, "source.odt");
    if (!d) return 1;
    d->pClass->registerCallback(d, cb, &c4);
    paint(d);
    for (char ch : std::string("XYZ")) {
        d->pClass->postKeyEvent(d, LOK_KEYEVENT_KEYINPUT, 0, ch);
        d->pClass->postKeyEvent(d, LOK_KEYEVENT_KEYUP, 0, ch);
    }
    dumpCb("after postKeyEvent", c4);
    if (d->pClass->saveAs) d->pClass->saveAs(d, fileUrl(out + "/keys.odt").c_str(), "odt", nullptr);
    d->pClass->destroy(d);

    // 5. Bold toggle after SelectAll
    Cb c5;
    d = load(office, sess, "source.odt");
    if (!d) return 1;
    d->pClass->registerCallback(d, cb, &c5);
    paint(d);
    d->pClass->postUnoCommand(d, ".uno:SelectAll", nullptr, false);
    Cb ignore = c5; dumpCb("selectall-before-bold", c5);
    d->pClass->postUnoCommand(d, ".uno:Bold", "{\"Bold\":{\"type\":\"boolean\",\"value\":\"true\"}}", false);
    printCv(office, d, ".uno:StateBold");
    dumpCb("after Bold", c5);
    if (d->pClass->saveAs) d->pClass->saveAs(d, fileUrl(out + "/bold.odt").c_str(), "odt", nullptr);
    d->pClass->destroy(d);

    // 6. State command values on fresh doc
    d = load(office, sess, "source.odt");
    if (!d) return 1;
    printCv(office, d, ".uno:StateBold");
    printCv(office, d, ".uno:StateWordCount");
    printCv(office, d, ".uno:WordCount");
    printCv(office, d, ".uno:StatePageNumber");
    printCv(office, d, ".uno:CurrentPage");
    d->pClass->destroy(d);

    office->pClass->destroy(office);
    return 0;
}
