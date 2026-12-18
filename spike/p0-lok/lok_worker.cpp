// P0 supervisor spike: long-lived LOK worker process that can be killed and restarted.
// Build: g++ -std=c++20 -DLOK_USE_UNSTABLE_API -I<lok-headers> lok_worker.cpp -ldl -o lok_worker
// Usage: lok_worker <program_dir> <profile_file_url> <session_dir>
#include <LibreOfficeKit/LibreOfficeKitInit.h>
#include <LibreOfficeKit/LibreOfficeKitEnums.h>

#include <unistd.h>

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

using Clock = std::chrono::steady_clock;
static long ms(Clock::time_point a, Clock::time_point b) {
    return (long)std::chrono::duration_cast<std::chrono::milliseconds>(b - a).count();
}

static std::string fileUrl(const std::string& absPath) {
    static const char hex[] = "0123456789ABCDEF";
    std::string out = "file://";
    for (unsigned char c : absPath) {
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

static long countNonZero(const std::vector<unsigned char>& b) {
    long n = 0;
    for (size_t i = 0; i + 3 < b.size(); i += 4)
        if (b[i] || b[i + 1] || b[i + 2]) ++n;
    return n;
}

int main(int argc, char** argv) {
    if (argc < 4) {
        std::fprintf(stderr, "usage: %s <program_dir> <profile_file_url> <session_dir>\n", argv[0]);
        return 2;
    }
    const std::string program = argv[1], profileUrl = argv[2], session = argv[3];
    auto t0 = Clock::now();
    LibreOfficeKit* office = lok_init_2(program.c_str(), profileUrl.c_str());
    if (!office) { std::fprintf(stderr, "init failed\n"); return 1; }
    LibreOfficeKitDocument* doc = office->pClass->documentLoadWithOptions(
        office, fileUrl(session + "/source.odt").c_str(), "");
    if (!doc) { std::fprintf(stderr, "load failed\n"); return 1; }
    std::vector<unsigned char> buf(512 * 512 * 4, 0);
    doc->pClass->paintTile(doc, buf.data(), 512, 512, 0, 0, 512 * 15, 512 * 15);
    auto t1 = Clock::now();
    long nonzero = countNonZero(buf);
    if (nonzero == 0) {
        std::fprintf(stderr, "paint produced an empty tile\n");
        return 3;
    }
    std::printf("READY pid=%d init_ready_ms=%ld nonzero=%ld\n",
                (int)getpid(), ms(t0, t1), nonzero);
    std::fflush(stdout);

    char line[128];
    while (std::fgets(line, sizeof(line), stdin)) {
        if (std::strncmp(line, "quit", 4) == 0) {
            std::printf("BYE pid=%d\n", (int)getpid());
            std::fflush(stdout);
            doc->pClass->destroy(doc);
            office->pClass->destroy(office);
            return 0;
        }
        if (std::strncmp(line, "paint", 5) == 0) {
            std::fill(buf.begin(), buf.end(), 0);
            auto a = Clock::now();
            doc->pClass->paintTile(doc, buf.data(), 512, 512, 0, 0, 512 * 15, 512 * 15);
            auto b = Clock::now();
            std::printf("PAINTED pid=%d paint_ms=%ld nonzero=%ld\n",
                        (int)getpid(), ms(a, b), countNonZero(buf));
            std::fflush(stdout);
        }
    }
    // stdin EOF: the supervisor is gone; exit cleanly so no worker is left behind.
    doc->pClass->destroy(doc);
    office->pClass->destroy(office);
    return 0;
}
