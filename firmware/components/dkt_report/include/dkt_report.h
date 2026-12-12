/*
 * dkt_report: the board's side of the @DKT1 protocol (spec docs/context/spec/result-protocol.md,
 * ADR-005). The image announces itself, waits for the host's `run`, then reports each suite.
 *
 * Every record is one fwrite() + fflush() of stdout, so a record never interleaves with another
 * line. Call from one task only (the test task): the counts are not locked.
 */
#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "dkt_record.h"

#ifdef __cplusplus
extern "C" {
#endif

/* State of a test on the board (spec §5). */
typedef enum {
    DKT_PASS,
    DKT_FAIL,
    DKT_SKIP,
} dkt_state_t;

/* Sends `hello` every 500 ms and reads the console (UART0 and, where the chip has it, the
 * USB-Serial/JTAG) until the host's `run` arrives, for at most 10 s (spec §5-§6). On `run`: fills
 * *run, lowers the log level to WARN (no other log during the tests) and returns true. Without
 * one: sends `abort msg=no run from host` and returns false. */
bool dkt_report_handshake(dkt_run_t *run);

/* `begin suite=<suite> tests=<a,b,c>`: the plan, in run order, including tests that will SKIP. */
void dkt_report_begin(const char *suite, const char *const *tests, size_t count);

/* `start`: the host arms the test's timeout. A test that is SKIP does not need it. */
void dkt_report_start(const char *suite, const char *name);

/* `test`: the result. `read` and `msg` may be NULL; `msg` is required for FAIL and SKIP (a NULL
 * msg there is sent as "no reason given"). */
void dkt_report_test(const char *suite, const char *name, dkt_state_t state, uint32_t ms,
                     const char *read, const char *msg);

/* `end` of the suite opened by the last dkt_report_begin(), with its counts. */
void dkt_report_end(const char *suite);

/* `done` with the totals of the run. */
void dkt_report_done(void);

/* `abort`: the firmware cannot go on. */
void dkt_report_abort(const char *msg);

#ifdef __cplusplus
}
#endif
