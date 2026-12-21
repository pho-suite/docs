// Linux process sandbox for the PHO Docs LibreOfficeKit bridge (P5b).
// Applies Landlock filesystem allowlists, a seccomp network-deny filter and RLIMIT_FSIZE.
#ifndef PHO_DOCS_SANDBOX_HPP
#define PHO_DOCS_SANDBOX_HPP

#include <charconv>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <limits>
#include <string>
#include <vector>

#if defined(__linux__)
#include <errno.h>
#include <fcntl.h>
#include <linux/audit.h>
#include <linux/filter.h>
#include <linux/landlock.h>
#include <linux/seccomp.h>
#include <sys/prctl.h>
#include <sys/resource.h>
#include <sys/socket.h>
#include <sys/syscall.h>
#include <unistd.h>
#if defined(__x86_64__)
static constexpr __u32 PHO_SANDBOX_ARCH = AUDIT_ARCH_X86_64;
static constexpr __u32 PHO_SANDBOX_X32_BIT = 0x40000000U;
#elif defined(__aarch64__)
static constexpr __u32 PHO_SANDBOX_ARCH = AUDIT_ARCH_AARCH64;
static constexpr __u32 PHO_SANDBOX_X32_BIT = 0;
#else
#error "PHO Docs Linux sandbox supports x86-64 and aarch64 only"
#endif

namespace pho::sandbox {

struct Rules {
    std::vector<std::string> writable_dirs;
    std::vector<std::string> readable_dirs;
    std::vector<std::string> readable_files;
    std::vector<std::string> readwrite_files;
};

inline constexpr uint64_t kDefaultMaxFileBytes = 1024ULL * 1024ULL * 1024ULL;

inline std::string decode_file_url(const std::string &url) {
    if (url.rfind("file://", 0) != 0)
        return {};
    const std::string encoded = url.substr(7);
    std::string out;
    for (std::size_t i = 0; i < encoded.size(); ++i) {
        if (encoded[i] == '%' && i + 2 < encoded.size()) {
            const auto hex = [](char c) -> int {
                if (c >= '0' && c <= '9')
                    return c - '0';
                if (c >= 'a' && c <= 'f')
                    return c - 'a' + 10;
                if (c >= 'A' && c <= 'F')
                    return c - 'A' + 10;
                return -1;
            };
            const int high = hex(encoded[i + 1]);
            const int low = hex(encoded[i + 2]);
            if (high < 0 || low < 0)
                return {};
            out.push_back(static_cast<char>((high << 4) | low));
            i += 2;
        } else {
            out.push_back(encoded[i]);
        }
    }
    if (out.empty() || out.front() != '/')
        return {};
    return out;
}

inline std::string install_prefix_for(const std::string &lo_program) {
    std::string path = lo_program;
    while (path.size() > 1 && path.back() == '/')
        path.pop_back();
    const auto parent = path.find_last_of('/');
    if (parent == std::string::npos)
        return {};
    std::string prefix = path.substr(0, parent);
    const std::string suffix = "/lib/libreoffice/program";
    if (path.size() > suffix.size() && path.compare(path.size() - suffix.size(), suffix.size(), suffix) == 0)
        prefix = path.substr(0, path.size() - suffix.size());
    return prefix;
}

inline uint64_t handled_rights(long abi) {
    uint64_t rights = LANDLOCK_ACCESS_FS_EXECUTE | LANDLOCK_ACCESS_FS_WRITE_FILE | LANDLOCK_ACCESS_FS_READ_FILE | LANDLOCK_ACCESS_FS_READ_DIR |
                      LANDLOCK_ACCESS_FS_REMOVE_DIR | LANDLOCK_ACCESS_FS_REMOVE_FILE | LANDLOCK_ACCESS_FS_MAKE_CHAR | LANDLOCK_ACCESS_FS_MAKE_DIR |
                      LANDLOCK_ACCESS_FS_MAKE_REG | LANDLOCK_ACCESS_FS_MAKE_SOCK | LANDLOCK_ACCESS_FS_MAKE_FIFO | LANDLOCK_ACCESS_FS_MAKE_BLOCK |
                      LANDLOCK_ACCESS_FS_MAKE_SYM;
    if (abi >= 2)
        rights |= LANDLOCK_ACCESS_FS_REFER;
    if (abi >= 3)
        rights |= LANDLOCK_ACCESS_FS_TRUNCATE;
    return rights;
}

inline uint64_t read_only_rights(uint64_t handled) {
    return handled & (LANDLOCK_ACCESS_FS_EXECUTE | LANDLOCK_ACCESS_FS_READ_FILE | LANDLOCK_ACCESS_FS_READ_DIR);
}

inline uint64_t read_write_rights(uint64_t handled) {
    return handled & ~(LANDLOCK_ACCESS_FS_EXECUTE | LANDLOCK_ACCESS_FS_MAKE_CHAR | LANDLOCK_ACCESS_FS_MAKE_BLOCK | LANDLOCK_ACCESS_FS_MAKE_SOCK |
                       LANDLOCK_ACCESS_FS_MAKE_FIFO);
}

inline uint64_t read_only_file_rights(uint64_t handled) { return handled & (LANDLOCK_ACCESS_FS_EXECUTE | LANDLOCK_ACCESS_FS_READ_FILE); }

inline uint64_t read_write_file_rights(uint64_t handled) { return handled & (LANDLOCK_ACCESS_FS_READ_FILE | LANDLOCK_ACCESS_FS_WRITE_FILE); }

inline bool add_rule(int ruleset_fd, const std::string &path, uint64_t access, bool required) {
    const int fd = open(path.c_str(), O_PATH | O_CLOEXEC);
    if (fd < 0) {
        if (!required && errno == ENOENT)
            return true;
        std::perror(("landlock open " + path).c_str());
        return false;
    }
    struct landlock_path_beneath_attr attr {};
    attr.allowed_access = access;
    attr.parent_fd = fd;
    const long result = syscall(__NR_landlock_add_rule, ruleset_fd, LANDLOCK_RULE_PATH_BENEATH, &attr, 0);
    const int saved = errno;
    close(fd);
    if (result != 0) {
        errno = saved;
        std::perror(("landlock add " + path).c_str());
        return false;
    }
    return true;
}

inline bool apply_landlock(const Rules &rules) {
    const long abi = syscall(__NR_landlock_create_ruleset, nullptr, 0, LANDLOCK_CREATE_RULESET_VERSION);
    if (abi < 1) {
        std::perror("landlock_create_ruleset(VERSION)");
        return false;
    }
    const uint64_t handled = handled_rights(abi);
    struct landlock_ruleset_attr attr {};
    attr.handled_access_fs = handled;
    const int ruleset_fd = static_cast<int>(syscall(__NR_landlock_create_ruleset, &attr, sizeof(attr), 0));
    if (ruleset_fd < 0) {
        std::perror("landlock_create_ruleset");
        return false;
    }
    bool ok = true;
    for (const auto &path : rules.writable_dirs)
        ok = ok && add_rule(ruleset_fd, path, read_write_rights(handled), true);
    for (const auto &path : rules.readable_dirs)
        ok = ok && add_rule(ruleset_fd, path, read_only_rights(handled), false);
    for (const auto &path : rules.readable_files)
        ok = ok && add_rule(ruleset_fd, path, read_only_file_rights(handled), false);
    for (const auto &path : rules.readwrite_files)
        ok = ok && add_rule(ruleset_fd, path, read_write_file_rights(handled), false);
    if (ok && prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0) {
        std::perror("PR_SET_NO_NEW_PRIVS");
        ok = false;
    }
    if (ok && syscall(__NR_landlock_restrict_self, ruleset_fd, 0) != 0) {
        std::perror("landlock_restrict_self");
        ok = false;
    }
    close(ruleset_fd);
    return ok;
}

inline bool apply_seccomp_network_filter() {
    const std::vector<int> denied = {
        __NR_socket,         __NR_socketpair,     __NR_connect,           __NR_bind,    __NR_listen,   __NR_accept,   __NR_accept4,
        __NR_sendto,         __NR_recvfrom,       __NR_sendmsg,           __NR_recvmsg, __NR_sendmmsg, __NR_recvmmsg,
#ifdef __NR_io_uring_setup
        __NR_io_uring_setup, __NR_io_uring_enter, __NR_io_uring_register,
#endif
    };
    std::vector<sock_filter> filter;
    filter.push_back(BPF_STMT(BPF_LD | BPF_W | BPF_ABS, offsetof(struct seccomp_data, arch)));
    filter.push_back(BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, PHO_SANDBOX_ARCH, 1, 0));
    filter.push_back(BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ERRNO | (EPERM & SECCOMP_RET_DATA)));
    filter.push_back(BPF_STMT(BPF_LD | BPF_W | BPF_ABS, offsetof(struct seccomp_data, nr)));
    if (PHO_SANDBOX_X32_BIT != 0) {
        filter.push_back(BPF_JUMP(BPF_JMP | BPF_JGE | BPF_K, PHO_SANDBOX_X32_BIT, 0, 1));
        filter.push_back(BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ERRNO | (EPERM & SECCOMP_RET_DATA)));
    }
    for (int nr : denied) {
        filter.push_back(BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, static_cast<__u32>(nr), 0, 1));
        filter.push_back(BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ERRNO | (EPERM & SECCOMP_RET_DATA)));
    }
    filter.push_back(BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ALLOW));
    if (prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0) {
        std::perror("PR_SET_NO_NEW_PRIVS");
        return false;
    }
    struct sock_fprog program {
        static_cast<unsigned short>(filter.size()), filter.data()
    };
    if (prctl(PR_SET_SECCOMP, SECCOMP_MODE_FILTER, &program) != 0) {
        std::perror("PR_SET_SECCOMP");
        return false;
    }
    return true;
}

inline bool valid_file_size_limit(uint64_t bytes) {
    if (bytes == 0)
        return false;
    if (bytes > static_cast<uint64_t>(std::numeric_limits<rlim_t>::max()))
        return false;
    const rlim_t value = static_cast<rlim_t>(bytes);
    return value != RLIM_INFINITY;
}

inline bool parse_limit_bytes(const char *text, uint64_t &out) {
    if (text == nullptr || text[0] == '\0')
        return false;
    const std::size_t length = std::strlen(text);
    if (length == 0 || length > 20)
        return false;
    for (std::size_t i = 0; i < length; ++i) {
        if (text[i] < '0' || text[i] > '9')
            return false;
    }
    uint64_t value = 0;
    const auto parsed = std::from_chars(text, text + length, value);
    if (parsed.ec != std::errc{} || parsed.ptr != text + length || !valid_file_size_limit(value))
        return false;
    out = value;
    return true;
}

inline bool set_file_size_limit(uint64_t bytes) {
    if (!valid_file_size_limit(bytes))
        return false;
    // The default SIGXFSZ action terminates the core when a write would exceed the cap; the
    // supervisor sees the exit and the UI follows the crash-recovery path (no orphan processes).
    const rlim_t limit_value = static_cast<rlim_t>(bytes);
    struct rlimit limit {
        limit_value, limit_value
    };
    if (setrlimit(RLIMIT_FSIZE, &limit) != 0) {
        std::perror("setrlimit(RLIMIT_FSIZE)");
        return false;
    }
    return true;
}

inline bool install(const Rules &rules, uint64_t max_file_bytes) {
    if (!apply_landlock(rules))
        return false;
    if (!apply_seccomp_network_filter())
        return false;
    return set_file_size_limit(max_file_bytes);
}

struct DefaultInputs {
    std::string lo_program;
    std::string session_dir;
    std::string profile_url;
    const char *fontconfig = nullptr;
    const char *max_file_bytes_env = nullptr;
};

inline bool install_default(const DefaultInputs &inputs) {
    const std::string &lo_program = inputs.lo_program;
    const std::string &session_dir = inputs.session_dir;
    const std::string &profile_url = inputs.profile_url;
    const char *fontconfig = inputs.fontconfig;
    const char *max_file_bytes_env = inputs.max_file_bytes_env;
    const std::string profile_dir = decode_file_url(profile_url);
    if (profile_dir.empty()) {
        std::fprintf(stderr, "sandbox: invalid profile URL\n");
        return false;
    }
    const std::string prefix = install_prefix_for(lo_program);
    Rules rules;
    rules.writable_dirs = {session_dir, profile_dir};
    rules.readable_dirs = {
        prefix, "/usr/lib", "/usr/lib64", "/lib", "/lib64", "/usr/share/locale", "/usr/share/zoneinfo", "/etc/fonts", "/proc", "/sys",
    };
    rules.readwrite_files = {"/dev/null"};
    if (fontconfig != nullptr && fontconfig[0] != '\0') {
        std::string conf = fontconfig;
        const auto slash = conf.find_last_of('/');
        if (slash != std::string::npos && slash > 0)
            rules.readable_dirs.push_back(conf.substr(0, slash));
        rules.readable_files.push_back(conf);
    }
    rules.readable_files.insert(rules.readable_files.end(), {"/etc/ld.so.cache", "/etc/localtime", "/etc/passwd", "/etc/nsswitch.conf",
                                                             "/etc/gnutls/config", "/dev/urandom", "/dev/random"});
    uint64_t max_file = kDefaultMaxFileBytes;
    if (max_file_bytes_env != nullptr && max_file_bytes_env[0] != '\0') {
        if (!parse_limit_bytes(max_file_bytes_env, max_file)) {
            std::fprintf(stderr, "sandbox: invalid PHO_DOCS_MAX_FILE_BYTES\n");
            return false;
        }
    }
    return install(rules, max_file);
}

} // namespace pho::sandbox
#endif // __linux__
#endif
