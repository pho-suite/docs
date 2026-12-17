// P0 spike: prove LibreOfficeKit (LOK) 26.8.3 basics from a separate process.
// Build: g++ -std=c++20 -DLOK_USE_UNSTABLE_API -I/tmp/pho-docs-p0/lok-headers lok_spike.cpp -ldl -o lok_spike
#include <LibreOfficeKit/LibreOfficeKitInit.h>
#include <LibreOfficeKit/LibreOfficeKitEnums.h>

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <map>
#include <string>
#include <vector>

namespace {
using Clock = std::chrono::steady_clock;

long long ms(Clock::time_point a, Clock::time_point b) {
    return std::chrono::duration_cast<std::chrono::milliseconds>(b - a).count();
}

std::string fileUrl(const std::string& absPath) {
    // Minimal encoder for spaces; the full client must percent-encode properly.
    std::string out = "file://";
    for (unsigned char c : absPath) {
        if (c == ' ') out += "%20";
        else out += static_cast<char>(c);
    }
    return out;
}

struct CbStats {
    std::map<int, long> counts;
    std::vector<std::string> samples;
};

void onCallback(int nType, const char* pPayload, void* pData) {
    auto* st = static_cast<CbStats*>(pData);
    st->counts[nType]++;
    if (st->samples.size() < 12) {
        st->samples.push_back(std::string(lokCallbackTypeToString(nType)) + " | " +
                              (pPayload ? std::string(pPayload).substr(0, 100) : "<null>"));
    }
}

long countNonZero(const std::vector<unsigned char>& buf) {
    long n = 0;
    for (size_t i = 0; i + 3 < buf.size(); i += 4) {
        if (buf[i] || buf[i + 1] || buf[i + 2]) ++n;
    }
    return n;
}

struct DocResult {
    bool loaded = false;
    int docType = -1;
    int tileMode = -1;
    long width = 0, height = 0;
    long paintMs = -1;
    long nonZero = 0;
    bool saveOdt = false;
    bool savePdf = false;
};

DocResult runOne(LibreOfficeKit* office, const std::string& url, const std::string& outDir,
                 const std::string& tag, const std::string& saveFmt) {
    DocResult r;
    CbStats cb;
    auto t0 = Clock::now();
    LibreOfficeKitDocument* doc = office->pClass->documentLoadWithOptions(office, url.c_str(), "");
    auto t1 = Clock::now();
    if (!doc) {
        std::fprintf(stderr, "LOAD FAILED %s: %s\n", url.c_str(),
                     office->pClass->getError ? office->pClass->getError(office) : "(no error)");
        return r;
    }
    r.loaded = true;
    doc->pClass->registerCallback(doc, onCallback, &cb);
    r.docType = doc->pClass->getDocumentType(doc);
    r.tileMode = doc->pClass->getTileMode(doc);
    doc->pClass->getDocumentSize(doc, &r.width, &r.height);
    std::fprintf(stderr, "LOAD %s: load_ms=%lld type=%d tilemode=%d size=%ldx%ld\n",
                 tag.c_str(), ms(t0, t1), r.docType, r.tileMode, r.width, r.height);

    // Paint a 512x512 pixel tile at the top-left (twips = 512 * 15).
    const int px = 512;
    const int tw = px * 15;
    std::vector<unsigned char> buf(px * px * 4, 0);
    auto p0 = Clock::now();
    if (doc->pClass->paintTile) {
        doc->pClass->paintTile(doc, buf.data(), px, px, 0, 0, tw, tw);
    }
    auto p1 = Clock::now();
    r.paintMs = ms(p0, p1);
    r.nonZero = countNonZero(buf);
    std::fprintf(stderr, "PAINT %s: paint_ms=%lld nonzero_px=%ld\n", tag.c_str(), r.paintMs, r.nonZero);

    // Select all + text selection callback + clipboard read.
    doc->pClass->postUnoCommand(doc, ".uno:SelectAll", nullptr, false);
    if (doc->pClass->getTextSelection) {
        char* used = nullptr;
        auto s0 = Clock::now();
        char* text = doc->pClass->getTextSelection(doc, "text/plain;charset=utf-8", &used);
        auto s1 = Clock::now();
        if (text) {
            std::string sel(text);
            std::fprintf(stderr, "SELECTION %s: %zu chars in %lld ms: %.80s\n", tag.c_str(),
                         sel.size(), ms(s0, s1), sel.c_str());
            if (office->pClass->freeError) office->pClass->freeError(text);
        }
        if (used && office->pClass->freeError) office->pClass->freeError(used);
    }

    // Formatting command with args.
    if (doc->pClass->postUnoCommand) {
        doc->pClass->postUnoCommand(doc, ".uno:Bold",
            "{\"Bold\":{\"type\":\"boolean\",\"value\":\"true\"}}", false);
    }

    // ExtTextInput event (Vietnamese text, Telex-style payload).
    if (doc->pClass->postWindowExtTextInputEvent) {
        doc->pClass->postWindowExtTextInputEvent(doc, 0, LOK_EXT_TEXTINPUT, "xin chào");
        doc->pClass->postWindowExtTextInputEvent(doc, 0, LOK_EXT_TEXTINPUT_END, "");
    }

    // Save as ODT copy and PDF into outDir.
    if (doc->pClass->saveAs) {
        std::string odtPath = outDir + "/" + tag + "-copy.odt";
        auto a = Clock::now();
        r.saveOdt = doc->pClass->saveAs(doc, fileUrl(odtPath).c_str(), saveFmt.c_str(), nullptr);
        auto b = Clock::now();
        std::fprintf(stderr, "SAVE %s -> %s: ok=%d ms=%lld\n", tag.c_str(), odtPath.c_str(),
                     (int)r.saveOdt, ms(a, b));
        std::string pdfPath = outDir + "/" + tag + ".pdf";
        a = Clock::now();
        r.savePdf = doc->pClass->saveAs(doc, fileUrl(pdfPath).c_str(), "pdf", nullptr);
        b = Clock::now();
        std::fprintf(stderr, "PDF %s -> %s: ok=%d ms=%lld\n", tag.c_str(), pdfPath.c_str(),
                     (int)r.savePdf, ms(a, b));
    }

    // Clipboard get/set smoke test (text/plain only).
    if (doc->pClass->setClipboard && doc->pClass->getClipboard) {
        const char* mime = "text/plain;charset=utf-8";
        const char* data = "clip-board-spike";
        size_t sz = std::strlen(data);
        int ok = doc->pClass->setClipboard(doc, 1, &mime, &sz, &data);
        const char* mimes[] = {"text/plain;charset=utf-8", nullptr};
        size_t outCount = 0;
        char** outMimes = nullptr; size_t* outSizes = nullptr; char** outStreams = nullptr;
        int got = doc->pClass->getClipboard(doc, mimes, &outCount, &outMimes, &outSizes, &outStreams);
        std::fprintf(stderr, "CLIPBOARD %s: set=%d get=%d count=%zu\n", tag.c_str(), ok, got, outCount);
        // Don't free LOK-allocated clipboard arrays via libc in this spike; process exits.
    }

    std::fprintf(stderr, "CALLBACKS %s:", tag.c_str());
    for (auto& [k, v] : cb.counts) {
        std::fprintf(stderr, " %s=%ld", lokCallbackTypeToString(k), v);
    }
    std::fprintf(stderr, "\n");
    for (auto& s : cb.samples) std::fprintf(stderr, "  cb: %s\n", s.c_str());

    doc->pClass->destroy(doc);
    return r;
}
} // namespace

int main(int argc, char** argv) {
    if (argc < 5) {
        std::fprintf(stderr, "usage: %s <install_path> <profile_file_url> <session_dir> <out_dir>\n", argv[0]);
        return 2;
    }
    const std::string install = argv[1];
    const std::string profileUrl = argv[2];
    const std::string session = argv[3];
    const std::string outDir = argv[4];

    CbStats officeCb;
    auto t0 = Clock::now();
    LibreOfficeKit* office = lok_init_2(install.c_str(), profileUrl.c_str());
    auto t1 = Clock::now();
    if (!office) {
        std::fprintf(stderr, "lok_init_2 failed\n");
        return 1;
    }
    if (office->pClass->registerCallback) office->pClass->registerCallback(office, onCallback, &officeCb);
    if (office->pClass->getVersionInfo) {
        char* v = office->pClass->getVersionInfo(office);
        std::fprintf(stderr, "INIT ok in %lld ms version=%s\n", ms(t0, t1), v ? v : "?");
        if (v && office->pClass->freeError) office->pClass->freeError(v);
    }
    if (office->pClass->setOptionalFeatures) {
        // Ask for part id in invalidation callbacks (feature bit 2); safe optional feature.
        office->pClass->setOptionalFeatures(office, (1ULL << 2));
    }

    struct In { const char* name; const char* tag; const char* fmt; };
    In inputs[] = {
        {"source.odt", "odt", "odt"},
        {"source.docx", "docx", "docx"},
        {"source.rtf", "rtf", "odt"},
        {"source.txt", "txt", "odt"},
    };
    for (const auto& in : inputs) {
        std::string path = session + "/" + in.name;
        runOne(office, fileUrl(path), outDir, in.tag, in.fmt);
    }

    // Multi-document in one process: load two documents at once and paint both.
    LibreOfficeKitDocument* a = office->pClass->documentLoadWithOptions(office, fileUrl(session + "/source.odt").c_str(), "");
    LibreOfficeKitDocument* b = office->pClass->documentLoadWithOptions(office, fileUrl(session + "/source.docx").c_str(), "");
    std::fprintf(stderr, "MULTI: odt=%s docx=%s\n", a ? "ok" : "FAIL", b ? "ok" : "FAIL");
    if (a) {
        std::vector<unsigned char> buf(256 * 256 * 4, 0);
        a->pClass->paintTile(a, buf.data(), 256, 256, 0, 0, 256 * 15, 256 * 15);
        std::fprintf(stderr, "MULTI paint odt nonzero=%ld\n", countNonZero(buf));
    }
    if (b) {
        std::vector<unsigned char> buf(256 * 256 * 4, 0);
        b->pClass->paintTile(b, buf.data(), 256, 256, 0, 0, 256 * 15, 256 * 15);
        std::fprintf(stderr, "MULTI paint docx nonzero=%ld\n", countNonZero(buf));
    }
    if (a) a->pClass->destroy(a);
    if (b) b->pClass->destroy(b);

    if (office->pClass->destroy) office->pClass->destroy(office);
    return 0;
}
