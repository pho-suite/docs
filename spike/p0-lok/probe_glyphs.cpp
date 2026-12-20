// P0 stripped-bundle check: bullets, numbering, arrows, symbols and list markers
// must render/WYSIWYG-export with system fonts only (no OpenSymbol bundled).
// Build: g++ -std=c++20 -DLOK_USE_UNSTABLE_API -I<cache>/lok-headers probe_glyphs.cpp -ldl -o probe_glyphs
#include <LibreOfficeKit/LibreOfficeKitInit.h>
#include <LibreOfficeKit/LibreOfficeKitEnums.h>
#include <algorithm>
#include <cstdio>
#include <cstring>
#include <fstream>
#include <string>
#include <vector>

namespace {
std::string fileUrl(const std::string& absPath) {
    std::string out = "file://";
    for (unsigned char c : absPath) {
        if (c == ' ') out += "%20";
        else out += static_cast<char>(c);
    }
    return out;
}
long countPainted(const std::vector<unsigned char>& buf) {
    long n = 0;
    for (size_t i = 0; i + 3 < buf.size(); i += 4)
        if (buf[i] || buf[i + 1] || buf[i + 2]) ++n;
    return n;
}
}

int main(int argc, char** argv) {
    if (argc < 5) {
        std::fprintf(stderr, "usage: %s <install_program_dir> <profile_file_url> <glyphs.odt> <out_dir>\n", argv[0]);
        return 2;
    }
    const std::string program = argv[1], profile = argv[2], odt = argv[3], outDir = argv[4];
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
    long w = 0, h = 0;
    doc->pClass->getDocumentSize(doc, &w, &h);
    std::fprintf(stderr, "LOAD ok size=%ldx%ld tilemode=%d\n", w, h,
                 doc->pClass->getTileMode ? doc->pClass->getTileMode(doc) : -1);

    // Full first page at 15 twips/px (~96 dpi): page 12808x16408 twips -> 880x1120 px.
    const int pxW = 880, pxH = 1120;
    std::vector<unsigned char> buf(static_cast<size_t>(pxW) * pxH * 4, 0);
    doc->pClass->paintTile(doc, buf.data(), pxW, pxH, 0, 0, pxW * 15, pxH * 15);
    long nonzero = countPainted(buf);
    std::string ppm = outDir + "/glyphs-tile.ppm";
    std::ofstream f(ppm, std::ios::binary);
    f << "P6\n" << pxW << " " << pxH << "\n255\n";
    for (size_t i = 0; i + 3 < buf.size(); i += 4) {
        char rgb[3] = {static_cast<char>(buf[i + 2]), static_cast<char>(buf[i + 1]), static_cast<char>(buf[i])};
        f.write(rgb, 3);
    }
    f.close();
    std::fprintf(stderr, "PAINT nonzero_px=%ld ppm=%s\n", nonzero, ppm.c_str());

    doc->pClass->postUnoCommand(doc, ".uno:SelectAll", nullptr, false);
    if (doc->pClass->getTextSelection) {
        char* used = nullptr;
        char* text = doc->pClass->getTextSelection(doc, "text/plain;charset=utf-8", &used);
        if (text) {
            std::string sel(text);
            std::fprintf(stderr, "SELECTION bytes=%zu\n", sel.size());
            if (office->pClass->freeError) office->pClass->freeError(text);
            if (used && office->pClass->freeError) office->pClass->freeError(used);
        }
    }

    std::string copy = outDir + "/glyphs-copy.odt";
    int odtOk = doc->pClass->saveAs(doc, fileUrl(copy).c_str(), "odt", nullptr);
    std::string pdf = outDir + "/glyphs.pdf";
    int pdfOk = doc->pClass->saveAs(doc, fileUrl(pdf).c_str(), "pdf", nullptr);
    std::fprintf(stderr, "SAVE odt=%d pdf=%d\n", odtOk, pdfOk);

    doc->pClass->destroy(doc);
    office->pClass->destroy(office);
    return (nonzero > 0 && odtOk && pdfOk) ? 0 : 1;
}
