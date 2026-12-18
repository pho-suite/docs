// P0 network-sandbox probe: install an unprivileged seccomp filter denying
// network syscalls, prove socket() fails with EPERM, then load/paint/export
// the sample ODT through LOK with the filter active.
// Build: g++ -std=c++20 -DLOK_USE_UNSTABLE_API -I<lok-headers> probe_sandbox.cpp -ldl -o probe_sandbox
// Usage: probe_sandbox <program_dir> <profile_file_url> <session_dir>
#include <LibreOfficeKit/LibreOfficeKitInit.h>
#include <LibreOfficeKit/LibreOfficeKitEnums.h>

#include <errno.h>
#include <linux/audit.h>
#include <linux/filter.h>
#include <linux/seccomp.h>
#include <stddef.h>
#include <sys/prctl.h>
#include <sys/socket.h>
#include <sys/syscall.h>
#include <unistd.h>

#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

static bool installFilter() {
    const int denied[] = {
        __NR_socket, __NR_socketpair, __NR_connect, __NR_bind, __NR_listen,
        __NR_accept, __NR_accept4, __NR_sendto, __NR_recvfrom, __NR_sendmsg, __NR_recvmsg,
    };
    std::vector<sock_filter> f;
    f.push_back(BPF_STMT(BPF_LD | BPF_W | BPF_ABS, offsetof(struct seccomp_data, nr)));
    for (int nr : denied) {
        f.push_back(BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, static_cast<__u32>(nr), 0, 1));
        f.push_back(BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ERRNO | (EPERM & SECCOMP_RET_DATA)));
    }
    f.push_back(BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ALLOW));
    sock_fprog prog = { static_cast<unsigned short>(f.size()), f.data() };
    if (prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0)) {
        std::perror("PR_SET_NO_NEW_PRIVS");
        return false;
    }
    if (prctl(PR_SET_SECCOMP, SECCOMP_MODE_FILTER, &prog)) {
        std::perror("PR_SET_SECCOMP");
        return false;
    }
    return true;
}

int main(int argc, char** argv) {
    if (argc < 4) {
        std::fprintf(stderr, "usage: %s <program_dir> <profile_file_url> <session_dir>\n", argv[0]);
        return 2;
    }
    if (!installFilter()) return 1;
    errno = 0;
    int sock = socket(AF_INET, SOCK_STREAM, 0);
    int sockErr = errno;
    std::fprintf(stderr, "seccomp=installed socket=%d errno=%d(%s)\n", sock, sockErr,
                 std::strerror(sockErr));
    bool netBlocked = sock < 0 && sockErr == EPERM;

    std::string program = argv[1], profile = argv[2], sess = argv[3];
    LibreOfficeKit* office = lok_init_2(program.c_str(), profile.c_str());
    if (!office) {
        std::fprintf(stderr, "init failed\n");
        return 1;
    }
    LibreOfficeKitDocument* doc = office->pClass->documentLoadWithOptions(
        office, ("file://" + sess + "/source.odt").c_str(), "");
    if (!doc) {
        std::fprintf(stderr, "load failed\n");
        office->pClass->destroy(office);
        return 1;
    }
    std::vector<unsigned char> buf(512 * 512 * 4, 0);
    doc->pClass->paintTile(doc, buf.data(), 512, 512, 0, 0, 512 * 15, 512 * 15);
    long nonzero = 0;
    for (size_t i = 0; i + 3 < buf.size(); i += 4)
        if (buf[i] || buf[i + 1] || buf[i + 2]) ++nonzero;
    std::string pdfPath = sess + "/sandbox-export.pdf";
    bool pdfOk = doc->pClass->saveAs(doc, ("file://" + pdfPath).c_str(), "pdf", nullptr);
    bool pdfMagic = false;
    if (std::FILE* f = std::fopen(pdfPath.c_str(), "rb")) {
        char magic[5] = {};
        pdfMagic = std::fread(magic, 1, 4, f) == 4 && std::strcmp(magic, "%PDF") == 0;
        std::fclose(f);
    }
    std::fprintf(stderr, "LOK offline: tile_nonzero=%ld pdf_ok=%d pdf_magic=%d\n",
                 nonzero, (int)pdfOk, (int)pdfMagic);
    bool ok = netBlocked && nonzero > 0 && pdfOk && pdfMagic;
    std::fprintf(stderr, "SANDBOX_PROBE=%s\n", ok ? "PASS" : "FAIL");
    doc->pClass->destroy(doc);
    office->pClass->destroy(office);
    return ok ? 0 : 1;
}
