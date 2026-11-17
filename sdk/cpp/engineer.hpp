#pragma once
#include <string>
#include <vector>
#include <cstdlib>
#include <cstdio>
#include <cstring>
#include <unistd.h>
#include <sys/socket.h>
#include <netinet/in.h>
#include <arpa/inet.h>

namespace engineer {

inline int _sock = -1;

inline void connect() {
    const char* portenv = std::getenv("ENGINEER_PORT");
    int port = portenv ? std::atoi(portenv) : 0;
    if (port == 0) {
        FILE* f = std::fopen("/tmp/engineer.port", "r");
        if (f) { std::fscanf(f, "%d", &port); std::fclose(f); }
    }
    _sock = ::socket(AF_INET, SOCK_STREAM, 0);
    sockaddr_in addr{}; addr.sin_family = AF_INET; addr.sin_port = htons(port);
    inet_pton(AF_INET, "127.0.0.1", &addr.sin_addr);
    ::connect(_sock, (sockaddr*)&addr, sizeof(addr));
}

inline std::string _send(const std::string& cmd) {
    if (_sock < 0) connect();
    std::string c = cmd + "\n";
    ::send(_sock, c.c_str(), c.size(), 0);
    char buf[4096]; std::string out;
    // read one line
    char ch;
    while (true) {
        ssize_t n = ::recv(_sock, &ch, 1, 0);
        if (n <= 0) break;
        if (ch == '\n') break;
        out += ch;
    }
    return out;
}

inline int joint_count() { return std::stoi(_send("JOINTS")); }
inline double joint_pos(int i) { return std::stod(_send("GETPOS " + std::to_string(i))); }
inline void set_joint_pos(int i, double v) { _send("SETPOS " + std::to_string(i) + " " + std::to_string(v)); }
inline double sim_time() { return std::stod(_send("TIME")); }
inline void sleep_ms(int ms) { usleep(ms * 1000); }

struct Simulation {
    void run(void (*cb)(Simulation&)) {
        while (true) { cb(*this); sleep_ms(50); }
    }
};

} // namespace engineer
