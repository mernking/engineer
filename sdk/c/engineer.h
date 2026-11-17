#define _DEFAULT_SOURCE
#pragma once
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <sys/socket.h>
#include <netinet/in.h>
#include <arpa/inet.h>

static int _eng_sock = -1;
static void eng_connect(void) {
    int port = 0;
    const char* pe = getenv("ENGINEER_PORT");
    if (pe) port = atoi(pe);
    if (port == 0) {
        FILE* f = fopen("/tmp/engineer.port", "r");
        if (f) { fscanf(f, "%d", &port); fclose(f); }
    }
    _eng_sock = socket(AF_INET, SOCK_STREAM, 0);
    struct sockaddr_in addr; memset(&addr, 0, sizeof(addr));
    addr.sin_family = AF_INET; addr.sin_port = htons(port);
    inet_pton(AF_INET, "127.0.0.1", &addr.sin_addr);
    connect(_eng_sock, (struct sockaddr*)&addr, sizeof(addr));
}
static char _eng_buf[4096];
static const char* _eng_send(const char* cmd) {
    if (_eng_sock < 0) eng_connect();
    char c[256]; snprintf(c, sizeof(c), "%s\n", cmd);
    send(_eng_sock, c, strlen(c), 0);
    int i = 0; char ch;
    while (1) {
        ssize_t n = recv(_eng_sock, &ch, 1, 0);
        if (n <= 0) break;
        if (ch == '\n') break;
        if (i < (int)sizeof(_eng_buf)-1) _eng_buf[i++] = ch;
    }
    _eng_buf[i] = 0;
    return _eng_buf;
}
static int eng_joint_count(void) { return atoi(_eng_send("JOINTS")); }
static double eng_joint_pos(int i) {
    char c[64]; snprintf(c, sizeof(c), "GETPOS %d", i);
    return atof(_eng_send(c));
}
static void eng_set_joint_pos(int i, double v) {
    char c[128]; snprintf(c, sizeof(c), "SETPOS %d %f", i, v);
    _eng_send(c);
}
static void eng_sleep_ms(int ms) { usleep(ms * 1000); }
