// Negative and positive tests for the Linux core sandbox (Landlock + seccomp + RLIMIT_FSIZE).
#include "../src/sandbox.hpp"

#include <cerrno>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <functional>
#include <netinet/in.h>
#include <string>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>
#include <vector>

namespace {

namespace fs = std::filesystem;

using Check = std::function<int()>;

int run_child(const Check &check) {
    const pid_t pid = fork();
    if (pid < 0) {
        std::perror("fork");
        return -1;
    }
    if (pid == 0) {
        _exit(check());
    }
    int status = 0;
    if (waitpid(pid, &status, 0) != pid) {
        std::perror("waitpid");
        return -1;
    }
    return status;
}

bool child_ok(int status) { return WIFEXITED(status) && WEXITSTATUS(status) == 0; }

pho::sandbox::Rules test_rules(const fs::path &root) {
    pho::sandbox::Rules rules;
    rules.writable_dirs = {(root / "write").string()};
    rules.readable_dirs = {(root / "read").string()};
    return rules;
}

} // namespace

int main() {
    char dir_template[] = "/tmp/pho-docs-sandbox-test-XXXXXX";
    const char *created = mkdtemp(dir_template);
    if (created == nullptr) {
        std::perror("mkdtemp");
        return 1;
    }
    const fs::path root(created);
    fs::create_directories(root / "read");
    fs::create_directories(root / "write");
    fs::create_directories(root / "outside");
    std::ofstream(root / "read/allowed.txt") << "ok";
    std::ofstream(root / "outside/secret.txt") << "secret";

    bool ok = true;
    auto check = [&](const char *name, const Check &fn) {
        const int status = run_child(fn);
        if (status < 0 || !child_ok(status)) {
            std::fprintf(stderr, "FAIL %s (status=%d)\n", name, status);
            ok = false;
        } else {
            std::fprintf(stderr, "PASS %s\n", name);
        }
    };

    check("baseline-socket-allowed", [] {
        const int fd = socket(AF_INET, SOCK_STREAM, 0);
        if (fd < 0)
            return 10;
        close(fd);
        return 0;
    });

    const pho::sandbox::Rules rules = test_rules(root);
    check("sandbox-network-and-filesystem", [&] {
        if (!pho::sandbox::install(rules, 4096))
            return 20;
        errno = 0;
        if (syscall(__NR_socket, AF_INET, SOCK_STREAM, 0) != -1 || errno != EPERM)
            return 21;
        errno = 0;
        if (syscall(__NR_socket, AF_INET6, SOCK_STREAM, 0) != -1 || errno != EPERM)
            return 22;
        int pair[2] = {-1, -1};
        errno = 0;
        if (syscall(__NR_socketpair, AF_UNIX, SOCK_STREAM, 0, pair) != -1 || errno != EPERM)
            return 23;
        struct sockaddr_in addr {};
        addr.sin_family = AF_INET;
        errno = 0;
        if (connect(-1, reinterpret_cast<struct sockaddr *>(&addr), sizeof(addr)) != -1 || errno != EPERM)
            return 24;
        errno = 0;
        if (bind(-1, reinterpret_cast<struct sockaddr *>(&addr), sizeof(addr)) != -1 || errno != EPERM)
            return 25;
        errno = 0;
        const int denied = open((root / "outside/secret.txt").c_str(), O_RDONLY);
        if (denied != -1 || errno != EACCES)
            return 26;
        errno = 0;
        if (open((root / "outside/secret.txt").c_str(), O_WRONLY) != -1 || errno != EACCES)
            return 27;
        errno = 0;
        if (open((root / "outside/new.txt").c_str(), O_WRONLY | O_CREAT, 0600) != -1 || errno != EACCES)
            return 28;
        const int allowed_read = open((root / "read/allowed.txt").c_str(), O_RDONLY);
        if (allowed_read < 0)
            return 29;
        char buffer[4] = {};
        if (read(allowed_read, buffer, 2) != 2 || std::strncmp(buffer, "ok", 2) != 0)
            return 30;
        close(allowed_read);
        const int allowed_write = open((root / "write/out.txt").c_str(), O_WRONLY | O_CREAT | O_TRUNC, 0600);
        if (allowed_write < 0)
            return 31;
        if (write(allowed_write, "ok", 2) != 2)
            return 32;
        close(allowed_write);
        return 0;
    });

    check("landlock-missing-required-path-fails-closed", [&] {
        pho::sandbox::Rules missing = rules;
        missing.writable_dirs.push_back((root / "missing").string());
        return pho::sandbox::install(missing, 4096) ? 40 : 0;
    });

    const int fsize_status = run_child([&] {
        if (!pho::sandbox::install(rules, 4096))
            return 50;
        const int fd = open((root / "write/oversize.bin").c_str(), O_WRONLY | O_CREAT | O_TRUNC, 0600);
        if (fd < 0)
            return 51;
        const std::vector<char> chunk(1024, 'x');
        for (int i = 0; i < 16; ++i) {
            if (write(fd, chunk.data(), chunk.size()) != static_cast<ssize_t>(chunk.size()))
                return 52;
        }
        close(fd);
        return 53;
    });
    const bool fsize_killed = WIFSIGNALED(fsize_status) && WTERMSIG(fsize_status) == SIGXFSZ;
    std::error_code size_error;
    const auto oversize_size = fs::file_size(root / "write/oversize.bin", size_error);
    if (!fsize_killed || size_error || oversize_size > 4096) {
        std::fprintf(stderr, "FAIL rlimit-fsize-kills (status=%d size=%llu)\n", fsize_status,
                     static_cast<unsigned long long>(size_error ? 0 : oversize_size));
        ok = false;
    } else {
        std::fprintf(stderr, "PASS rlimit-fsize-kills (SIGXFSZ, size=%llu)\n", static_cast<unsigned long long>(oversize_size));
    }

    fs::remove_all(root);
    std::fprintf(stderr, "SANDBOX_TEST=%s\n", ok ? "PASS" : "FAIL");
    return ok ? 0 : 1;
}
