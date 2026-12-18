// P0 network-sandbox probe: install an unprivileged seccomp filter that checks
// the syscall architecture, denies x32 and network syscalls (including io_uring
// and sendmmsg/recvmmsg with EPERM), verify every denied syscall returns EPERM,
// then load/paint/export the sample ODT through LOK with the filter active.
// Build: g++ -std=c++20 -DLOK_USE_UNSTABLE_API -I<lok-headers> probe_sandbox.cpp -ldl -o probe_sandbox
// Usage: probe_sandbox <program_dir> <profile_file_url> <session_dir>
//        (<session_dir>/source.odt must be the sample hello.odt copy)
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

#include <chrono>
#include <cstdio>
#include <cstring>
#include <filesystem>
#include <string>
#include <vector>

#if defined(__x86_64__)
static constexpr __u32 EXPECTED_ARCH = AUDIT_ARCH_X86_64;
static constexpr __u32 X32_SYSCALL_BIT = 0x40000000U;
#elif defined(__aarch64__)
static constexpr __u32 EXPECTED_ARCH = AUDIT_ARCH_AARCH64;
static constexpr __u32 X32_SYSCALL_BIT = 0;
#else
#error "probe_sandbox supports Linux x86-64/aarch64 only"
#endif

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

static std::vector<int> deniedSyscalls() {
    std::vector<int> v = {
        __NR_socket, __NR_socketpair, __NR_connect, __NR_bind, __NR_listen,
        __NR_accept, __NR_accept4, __NR_sendto, __NR_recvfrom, __NR_sendmsg, __NR_recvmsg,
        __NR_sendmmsg, __NR_recvmmsg,
    };
#ifdef __NR_io_uring_setup
    v.push_back(__NR_io_uring_setup);
    v.push_back(__NR_io_uring_enter);
    v.push_back(__NR_io_uring_register);
#endif
    return v;
}

static bool installFilter(const std::vector<int>& denied) {
    std::vector<sock_filter> f;
    // Reject any non-native ABI (e.g. i386 int 0x80) before matching syscall numbers.
    f.push_back(BPF_STMT(BPF_LD | BPF_W | BPF_ABS, offsetof(struct seccomp_data, arch)));
    f.push_back(BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, EXPECTED_ARCH, 1, 0));
    f.push_back(BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ERRNO | (EPERM & SECCOMP_RET_DATA)));
    f.push_back(BPF_STMT(BPF_LD | BPF_W | BPF_ABS, offsetof(struct seccomp_data, nr)));
    if (X32_SYSCALL_BIT != 0) {
        f.push_back(BPF_JUMP(BPF_JMP | BPF_JGE | BPF_K, X32_SYSCALL_BIT, 0, 1));
        f.push_back(BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ERRNO | (EPERM & SECCOMP_RET_DATA)));
    }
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
    std::vector<int> denied = deniedSyscalls();
    if (!installFilter(denied)) return 1;

    int deniedPass = 0;
    for (int nr : denied) {
        errno = 0;
        long r = syscall(static_cast<long>(nr), -1, 0, 0, 0, 0, 0);
        bool pass = r == -1 && errno == EPERM;
        if (pass) ++deniedPass;
        else std::fprintf(stderr, "syscall %d unexpected: r=%ld errno=%d\n", nr, r, errno);
    }
    std::fprintf(stderr, "seccomp=installed denied_syscalls=%zu eperm=%d\n",
                 denied.size(), deniedPass);
    bool netBlocked = deniedPass == static_cast<int>(denied.size());

    std::string program = argv[1], profile = argv[2];
    std::string sess = std::filesystem::absolute(argv[3]).string();
    LibreOfficeKit* office = lok_init_2(program.c_str(), profile.c_str());
    if (!office) {
        std::fprintf(stderr, "init failed program=%s profile=%s\n", program.c_str(), profile.c_str());
        return 1;
    }
    std::string srcUrl = fileUrl(sess + "/source.odt");
    LibreOfficeKitDocument* doc = office->pClass->documentLoadWithOptions(
        office, srcUrl.c_str(), "");
    if (!doc) {
        const char* err = office->pClass->getError ? office->pClass->getError(office) : nullptr;
        std::fprintf(stderr, "load failed url=%s error=%s\n", srcUrl.c_str(),
                     err ? err : "<none>");
        office->pClass->destroy(office);
        return 1;
    }
    std::vector<unsigned char> buf(512 * 512 * 4, 0);
    doc->pClass->paintTile(doc, buf.data(), 512, 512, 0, 0, 512 * 15, 512 * 15);
    long nonzero = 0;
    for (size_t i = 0; i + 3 < buf.size(); i += 4)
        if (buf[i] || buf[i + 1] || buf[i + 2]) ++nonzero;
    std::string pdfPath = sess + "/sandbox-export.pdf";
    std::string pdfUrl = fileUrl(pdfPath);
    bool pdfOk = doc->pClass->saveAs(doc, pdfUrl.c_str(), "pdf", nullptr);
    if (!pdfOk) {
        const char* err = office->pClass->getError ? office->pClass->getError(office) : nullptr;
        std::fprintf(stderr, "pdf export failed url=%s error=%s\n", pdfUrl.c_str(),
                     err ? err : "<none>");
    }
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
