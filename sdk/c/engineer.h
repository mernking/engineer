/* Engineer C robot-programming SDK (header-only, C11).
 *
 * Programs run as isolated child processes. stdin/stdout carry the
 * JSON-lines protocol with the Engineer host, so print normal output
 * ONLY through engineer_log() — raw printf would corrupt the protocol
 * channel.
 *
 *   #include "engineer.h"
 *   #include <math.h>
 *   int main(void) {
 *     engineer_sim* sim = engineer_sim_new();
 *     engineer_set_joint(sim, "sample_arm", "shoulder_yaw", 0.5);
 *     engineer_set_motor_mode(sim, "sample_arm", "elbow_pitch", "velocity");
 *     engineer_set_velocity(sim, "sample_arm", "elbow_pitch", 0.25);
 *     engineer_log(sim, "moving");
 *     engineer_sim_free(sim);
 *     return 0;
 *   }
 *
 * Every movable joint is a motor (position / velocity / torque modes);
 * fixed joints report an error. All setters return false and set
 * engineer_last_error() on failure (unknown robot/joint, mode mismatch,
 * disabled motor, transport error).
 */

#ifndef ENGINEER_H
#define ENGINEER_H

#ifndef _POSIX_C_SOURCE
#define _POSIX_C_SOURCE 199309L
#endif

#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct {
    char mode[16]; /* "disabled" | "position" | "velocity" | "torque" */
    double position;
    double velocity;
    double torque;
    bool enabled;
} engineer_motor_state;

typedef struct engineer_sim {
    char last_error[256];
} engineer_sim;

/* Longest robot/joint name the list helper copies out. */
#define ENGINEER_NAME_MAX 64

engineer_sim* engineer_sim_new(void) {
    engineer_sim* sim = (engineer_sim*)calloc(1, sizeof(engineer_sim));
    return sim;
}

void engineer_sim_free(engineer_sim* sim) { free(sim); }

const char* engineer_last_error(const engineer_sim* sim) {
    return sim ? sim->last_error : "null sim";
}

static void engineer_set_error(engineer_sim* sim, const char* message) {
    if (!sim) return;
    snprintf(sim->last_error, sizeof(sim->last_error), "%s", message);
}

/* JSON-escape into dst (always NUL-terminated when cap > 0). */
static void engineer_esc(char* dst, size_t cap, const char* src) {
    size_t out = 0;
    if (cap == 0) return;
    for (const char* p = src; *p && out + 3 < cap; p++) {
        switch (*p) {
            case '"': dst[out++] = '\\'; dst[out++] = '"'; break;
            case '\\': dst[out++] = '\\'; dst[out++] = '\\'; break;
            case '\n': dst[out++] = '\\'; dst[out++] = 'n'; break;
            case '\r': dst[out++] = '\\'; dst[out++] = 'r'; break;
            case '\t': dst[out++] = '\\'; dst[out++] = 't'; break;
            default: dst[out++] = *p; break;
        }
    }
    dst[out] = '\0';
}

static bool engineer_ok(engineer_sim* sim, const char* resp) {
    if (resp && strstr(resp, "\"ok\":true")) return true;
    const char* pos = resp ? strstr(resp, "\"error\":\"") : NULL;
    if (pos) {
        pos += strlen("\"error\":\"");
        size_t i = 0;
        while (pos[i] && pos[i] != '"' && i + 1 < sizeof(sim->last_error)) {
            sim->last_error[i] = pos[i];
            i++;
        }
        sim->last_error[i] = '\0';
    } else {
        engineer_set_error(sim, "no response from Engineer host");
    }
    return false;
}

/* Send one request line, read one response line into resp (cap bytes). */
static bool engineer_send(engineer_sim* sim, const char* request, char* resp, size_t cap) {
    if (!sim || !request) return false;
    fputs(request, stdout);
    fputc('\n', stdout);
    fflush(stdout);
    if (!fgets(resp, (int)cap, stdin)) {
        engineer_set_error(sim, "transport closed");
        return false;
    }
    return engineer_ok(sim, resp);
}

static double engineer_number_after(const char* resp, const char* key) {
    const char* pos = resp ? strstr(resp, key) : NULL;
    return pos ? atof(pos + strlen(key)) : 0.0;
}

static void engineer_string_after(const char* resp, const char* key, char* dst, size_t cap) {
    dst[0] = '\0';
    const char* pos = resp ? strstr(resp, key) : NULL;
    if (!pos) return;
    pos += strlen(key);
    size_t i = 0;
    while (pos[i] && pos[i] != '"' && i + 1 < cap) {
        dst[i] = pos[i];
        i++;
    }
    dst[i] = '\0';
}

bool engineer_set_joint(engineer_sim* sim, const char* robot, const char* joint, double value) {
    char r[128], j[128], req[512], resp[1024];
    engineer_esc(r, sizeof(r), robot);
    engineer_esc(j, sizeof(j), joint);
    snprintf(req, sizeof(req),
             "{\"cmd\":\"set_joint\",\"robot\":\"%s\",\"joint\":\"%s\",\"value\":%.17g}", r, j,
             value);
    return engineer_send(sim, req, resp, sizeof(resp));
}

double engineer_get_joint(engineer_sim* sim, const char* robot, const char* joint) {
    char r[128], j[128], req[512], resp[1024];
    engineer_esc(r, sizeof(r), robot);
    engineer_esc(j, sizeof(j), joint);
    snprintf(req, sizeof(req), "{\"cmd\":\"get_joint\",\"robot\":\"%s\",\"joint\":\"%s\"}", r, j);
    if (!engineer_send(sim, req, resp, sizeof(resp))) return 0.0;
    return engineer_number_after(resp, "\"value\":");
}

bool engineer_set_motor_mode(engineer_sim* sim, const char* robot, const char* joint,
                             const char* mode) {
    char r[128], j[128], m[64], req[512], resp[1024];
    engineer_esc(r, sizeof(r), robot);
    engineer_esc(j, sizeof(j), joint);
    engineer_esc(m, sizeof(m), mode);
    snprintf(req, sizeof(req),
             "{\"cmd\":\"set_motor_mode\",\"robot\":\"%s\",\"joint\":\"%s\",\"mode\":\"%s\"}", r,
             j, m);
    return engineer_send(sim, req, resp, sizeof(resp));
}

static bool engineer_set_motor_value(engineer_sim* sim, const char* cmd, const char* robot,
                                     const char* joint, double value) {
    char r[128], j[128], req[512], resp[1024];
    engineer_esc(r, sizeof(r), robot);
    engineer_esc(j, sizeof(j), joint);
    snprintf(req, sizeof(req),
             "{\"cmd\":\"%s\",\"robot\":\"%s\",\"joint\":\"%s\",\"value\":%.17g}", cmd, r, j,
             value);
    return engineer_send(sim, req, resp, sizeof(resp));
}

bool engineer_set_velocity(engineer_sim* sim, const char* robot, const char* joint,
                           double value) {
    return engineer_set_motor_value(sim, "set_velocity", robot, joint, value);
}

bool engineer_set_torque(engineer_sim* sim, const char* robot, const char* joint, double value) {
    return engineer_set_motor_value(sim, "set_torque", robot, joint, value);
}

bool engineer_set_motor_enabled(engineer_sim* sim, const char* robot, const char* joint,
                                bool enabled) {
    char r[128], j[128], req[512], resp[1024];
    engineer_esc(r, sizeof(r), robot);
    engineer_esc(j, sizeof(j), joint);
    snprintf(req, sizeof(req),
             "{\"cmd\":\"set_motor_enabled\",\"robot\":\"%s\",\"joint\":\"%s\",\"enabled\":%s}",
             r, j, enabled ? "true" : "false");
    return engineer_send(sim, req, resp, sizeof(resp));
}

bool engineer_get_motor(engineer_sim* sim, const char* robot, const char* joint,
                        engineer_motor_state* out) {
    char r[128], j[128], req[512], resp[1024];
    engineer_esc(r, sizeof(r), robot);
    engineer_esc(j, sizeof(j), joint);
    snprintf(req, sizeof(req), "{\"cmd\":\"get_motor\",\"robot\":\"%s\",\"joint\":\"%s\"}", r, j);
    if (!engineer_send(sim, req, resp, sizeof(resp))) return false;
    memset(out, 0, sizeof(*out));
    engineer_string_after(resp, "\"mode\":\"", out->mode, sizeof(out->mode));
    out->position = engineer_number_after(resp, "\"position\":");
    out->velocity = engineer_number_after(resp, "\"velocity\":");
    out->torque = engineer_number_after(resp, "\"torque\":");
    out->enabled = strstr(resp, "\"enabled\":true") != NULL;
    return true;
}

/* Copy up to `max_names` joint names (each ENGINEER_NAME_MAX bytes) for
 * `robot`. Returns the number copied, or -1 on error. */
int engineer_list_joint_names(engineer_sim* sim, const char* robot, char names[][ENGINEER_NAME_MAX],
                              int max_names) {
    char r[128], req[512], resp[4096];
    engineer_esc(r, sizeof(r), robot);
    snprintf(req, sizeof(req), "{\"cmd\":\"list_joints\",\"robot\":\"%s\"}", r);
    if (!engineer_send(sim, req, resp, sizeof(resp))) return -1;
    int count = 0;
    const char* pos = resp;
    const char* needle = "\"name\":\"";
    while (count < max_names && (pos = strstr(pos, needle)) != NULL) {
        pos += strlen(needle);
        const char* end = strchr(pos, '"');
        if (!end) break;
        size_t len = (size_t)(end - pos);
        if (len >= ENGINEER_NAME_MAX) len = ENGINEER_NAME_MAX - 1;
        memcpy(names[count], pos, len);
        names[count][len] = '\0';
        count++;
        pos = end + 1;
    }
    return count;
}

double engineer_get_time(engineer_sim* sim) {
    char resp[512];
    if (!engineer_send(sim, "{\"cmd\":\"get_time\"}", resp, sizeof(resp))) return 0.0;
    return engineer_number_after(resp, "\"time\":");
}

void engineer_log(engineer_sim* sim, const char* message) {
    char m[1024], req[1536], resp[512];
    engineer_esc(m, sizeof(m), message);
    snprintf(req, sizeof(req), "{\"cmd\":\"log\",\"message\":\"%s\"}", m);
    (void)engineer_send(sim, req, resp, sizeof(resp));
}

/* Pause this program (animation loops: sleep between frames so the host
 * is not flooded with requests). */
void engineer_sleep_ms(int ms) {
    if (ms <= 0) return;
    struct timespec ts;
    ts.tv_sec = ms / 1000;
    ts.tv_nsec = (long)(ms % 1000) * 1000000L;
    nanosleep(&ts, NULL);
}

#ifdef __cplusplus
}
#endif

#endif /* ENGINEER_H */
