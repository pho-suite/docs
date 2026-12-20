// P0 stripped-bundle render probe: bullets, numbering, arrows, symbols and list markers.
// Renders tile + saves ODT/PDF; glyph completeness is checked by check_glyphs.py on the PDF.
// Build: g++ -std=c++20 -DLOK_USE_UNSTABLE_API -I<cache>/lok-headers probe_glyphs.cpp -ldl -o probe_glyphs
#include <LibreOfficeKit/LibreOfficeKitInit.h>
#include <LibreOfficeKit/LibreOfficeKitEnums.h>
#include <algorithm>
#include <cstdio>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <string>
#include <vector>

namespace {
std::string fileUrl(const std::string& path) {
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
long countPainted(const std::vector<unsigned char>& buf) {
    if (buf.size() < 4) return 0;
    const unsigned char bg0 = buf[0], bg1 = buf[1], bg2 = buf[2];
    long n = 0;
    for (size_t i = 0; i + 3 < buf.size(); i += 4)
        if (buf[i] != bg0 || buf[i + 1] != bg1 || buf[i + 2] != bg2) ++n;
    return n;
}
}

int main(int argc, char** argv) {
    if (argc < 5) {
        std::fprintf(stderr, "usage: %s <install_program_dir> <profile_file_url> <glyphs.odt> <out_dir>\n", argv[0]);
        return 2;
    }
    const std::string program = argv[1], profile = argv[2];
    std::error_code ec;
    const std::string odt = std::filesystem::absolute(argv[3], ec).generic_string();
    if (ec) { std::fprintf(stderr, "bad input path: %s\n", argv[3]); return 2; }
    const std::string outDir = std::filesystem::absolute(argv[4], ec).generic_string();
    if (ec) { std::fprintf(stderr, "bad out_dir path: %s\n", argv[4]); return 2; }
    if (!std::filesystem::create_directories(outDir, ec) && ec) {
        std::fprintf(stderr, "create_directories(%s) failed: %s\n", outDir.c_str(), ec.message().c_str());
        return 2;
    }
    LibreOfficeKit* office = lok_init_2(program.c_str(), profile.c_str());
    if (!office) {
        std::fprintf(stderr, "lok_init_2 failed\n");
        return 1;
    }
    LibreOfficeKitDocument* doc = office->pClass->documentLoadWithOptions(office, fileUrl(odt).c_str(), "");
    if (!doc) {
        std::fprintf(stderr, "documentLoad failed: %s\n",
                     office->pClass->getError ? office->pClass->getError(office) : "(no error)");
        office->pClass->destroy(office);
        return 1;
    }
    if (!doc->pClass->getDocumentSize || !doc->pClass->paintTile || !doc->pClass->saveAs) {
        std::fprintf(stderr, "missing LOK API (getDocumentSize/paintTile/saveAs)\n");
        doc->pClass->destroy(doc);
        office->pClass->destroy(office);
        return 1;
    }
    long w = 0, h = 0;
    doc->pClass->getDocumentSize(doc, &w, &h);
    const int tileMode = doc->pClass->getTileMode ? doc->pClass->getTileMode(doc) : 1;
    std::fprintf(stderr, "LOAD ok size=%ldx%ld tilemode=%d\n", w, h, tileMode);

    // Page 12808x16408 twips at ~96 dpi; canvas 880x1120 px spans 13200x16800 twips (covers page).
    const int pxW = 880, pxH = 1120;
    std::vector<unsigned char> buf(static_cast<size_t>(pxW) * pxH * 4, 0);
    doc->pClass->paintTile(doc, buf.data(), pxW, pxH, 0, 0, pxW * 15, pxH * 15);
    long nonzero = countPainted(buf);
    std::string ppm = outDir + "/glyphs-tile.ppm";
    std::ofstream f(ppm, std::ios::binary);
    if (!f) {
        std::fprintf(stderr, "cannot open %s\n", ppm.c_str());
        doc->pClass->destroy(doc);
        office->pClass->destroy(office);
        return 1;
    }
    f << "P6\n" << pxW << " " << pxH << "\n255\n";
    for (size_t i = 0; i + 3 < buf.size(); i += 4) {
        const bool bgra = (tileMode == 1); // LOK_TILEMODE_BGRA
        char rgb[3] = {static_cast<char>(bgra ? buf[i + 2] : buf[i]),
                       static_cast<char>(buf[i + 1]),
                       static_cast<char>(bgra ? buf[i] : buf[i + 2])};
        f.write(rgb, 3);
    }
    f.close();
    if (!f) {
        std::fprintf(stderr, "write failed for %s\n", ppm.c_str());
        doc->pClass->destroy(doc);
        office->pClass->destroy(office);
        return 1;
    }
    std::fprintf(stderr, "PAINT nonzero_px=%ld ppm=%s\n", nonzero, ppm.c_str());

    if (doc->pClass->postUnoCommand) doc->pClass->postUnoCommand(doc, ".uno:SelectAll", nullptr, false);
    if (doc->pClass->getTextSelection) {
        char* used = nullptr;
        char* text = doc->pClass->getTextSelection(doc, "text/plain;charset=utf-8", &used);
        if (text) {
            std::string sel(text);
            std::fprintf(stderr, "SELECTION bytes=%zu\n", sel.size());
            if (office->pClass->freeError) office->pClass->freeError(text);
        }
        if (used && office->pClass->freeError) office->pClass->freeError(used);
    }

    std::string copy = outDir + "/glyphs-copy.odt";
    int odtOk = doc->pClass->saveAs(doc, fileUrl(copy).c_str(), "odt", nullptr);
    std::string pdf = outDir + "/glyphs.pdf";
    int pdfOk = doc->pClass->saveAs(doc, fileUrl(pdf).c_str(), "pdf", nullptr);
    std::fprintf(stderr, "SAVE odt=%d pdf=%d (run check_glyphs.py for glyph completeness)\n", odtOk, pdfOk);

    doc->pClass->destroy(doc);
    office->pClass->destroy(office);
    return (nonzero > 0 && odtOk && pdfOk) ? 0 : 1;
}
