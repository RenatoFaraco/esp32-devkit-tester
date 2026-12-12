/*
 * dkt_report: hello / run handshake and the result records (spec result-protocol.md §5-§6).
 *
 * Reading the host's `run`, in hardware terms: the IDF console writes to UART0 (primary) and to
 * the USB-Serial/JTAG (secondary console, output only), so a `run` that arrives over the native
 * USB port never reaches stdin. Each peripheral has its own receive FIFO in hardware (UART: 128
 * bytes; USB-Serial/JTAG: the 64-byte OUT endpoint). This file polls both FIFOs through their
 * registers (the HAL low-level headers, hal/<peripheral>_ll.h), without installing a driver or an
 * interrupt: the console the IDF set up keeps working as it was. The `run` is ~45 bytes and the
 * host repeats it after every `hello`, so polling every 10 ms never lets a FIFO overflow.
 */
#include "dkt_report.h"

#include <stdio.h>
#include <string.h>

#include "esp_app_desc.h"
#include "esp_idf_version.h"
#include "esp_log.h"
#include "esp_mac.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "sdkconfig.h"
#include "soc/soc_caps.h"

#if CONFIG_ESP_CONSOLE_UART
#include "hal/uart_ll.h"
#endif
#if SOC_USB_SERIAL_JTAG_SUPPORTED
#include "hal/usb_serial_jtag_ll.h"
#endif

/* Protocol version in `hello proto=` (spec §11). */
#define DKT_PROTO 1U
/* `hello` period and how long to wait for `run` (spec §5). */
#define DKT_HELLO_PERIOD_MS 500U
#define DKT_HELLO_WINDOW_MS 10000U
/* FIFO polling period while waiting for `run`. */
#define DKT_POLL_MS 10U
/* A console line longer than this cannot be a `run` record: dropped up to its LF. */
#define DKT_LINE_MAX (DKT_RECORD_MAX + 1U)

typedef struct {
    uint32_t pass;
    uint32_t fail;
    uint32_t skip;
} dkt_counts_t;

static dkt_counts_t s_suite;
static dkt_counts_t s_total;

/* One record = one fwrite() + fflush(): newlib locks the FILE for the call, so another task's
 * printf cannot land in the middle of it. */
static void send(dkt_rec_t *rec) {
    if (!dkt_rec_finish(rec)) {
        /* Our own bug (a structured value too long): say so in a record that always fits. */
        dkt_rec_begin(rec, "abort");
        dkt_rec_text(rec, "msg", "record overflow in the firmware");
        (void)dkt_rec_finish(rec);
    }
    fwrite(rec->buf, 1, rec->len, stdout);
    fflush(stdout);
}

/* --- reading the console -------------------------------------------------------------------- */

/* A line being received from one source. */
typedef struct {
    uint8_t buf[DKT_LINE_MAX];
    size_t len;
    bool discarding; /* the line passed DKT_LINE_MAX: drop up to the next LF */
} dkt_line_t;

/* Feeds bytes; returns true when a complete line is a valid `run` (then *run is filled). */
static bool feed(dkt_line_t *line, const uint8_t *bytes, size_t n, dkt_run_t *run) {
    bool got = false;
    for (size_t i = 0; i < n; i++) {
        const uint8_t c = bytes[i];
        if (c == (uint8_t)'\n') {
            if (!line->discarding) {
                size_t len = line->len;
                if (len > 0U && line->buf[len - 1U] == (uint8_t)'\r') {
                    len--;
                }
                if (!got && dkt_parse_run(line->buf, len, run)) {
                    got = true;
                }
            }
            line->len = 0;
            line->discarding = false;
        } else if (!line->discarding) {
            if (line->len == sizeof(line->buf)) {
                line->len = 0;
                line->discarding = true;
            } else {
                line->buf[line->len++] = c;
            }
        }
    }
    return got;
}

/* Reads whatever the receive FIFOs hold; true when a `run` was completed. */
static bool poll_console(dkt_run_t *run) {
    bool got = false;
    uint8_t chunk[64];
#if CONFIG_ESP_CONSOLE_UART
    static dkt_line_t s_uart_line;
    uart_dev_t *uart = UART_LL_GET_HW(CONFIG_ESP_CONSOLE_UART_NUM);
    for (uint32_t n = uart_ll_get_rxfifo_len(uart); n > 0U; n = uart_ll_get_rxfifo_len(uart)) {
        const uint32_t take = n < sizeof(chunk) ? n : (uint32_t)sizeof(chunk);
        uart_ll_read_rxfifo(uart, chunk, take);
        got |= feed(&s_uart_line, chunk, take, run);
    }
#endif
#if SOC_USB_SERIAL_JTAG_SUPPORTED
    static dkt_line_t s_usj_line;
    while (usb_serial_jtag_ll_rxfifo_data_available() != 0) {
        const int n = (int)usb_serial_jtag_ll_read_rxfifo(chunk, sizeof(chunk));
        if (n <= 0) {
            break;
        }
        got |= feed(&s_usj_line, chunk, (size_t)n, run);
    }
#endif
    return got;
}

/* --- records -------------------------------------------------------------------------------- */

static void send_hello(void) {
    /* The factory MAC in eFuse BLOCK1, the 6 bytes the ROM reports to the host (the session
     * compares them). Not esp_efuse_mac_get_default(): on chips with an IEEE 802.15.4 radio
     * (SOC_IEEE802154_SUPPORTED) it writes the 8-byte EUI-64, with ff:fe in the middle. The buffer
     * keeps 8 bytes anyway, so no MAC call can write past it. */
    uint8_t mac[8] = {0};
    char mac_text[18];
    (void)esp_read_mac(mac, ESP_MAC_EFUSE_FACTORY);
    snprintf(mac_text, sizeof(mac_text), "%02x:%02x:%02x:%02x:%02x:%02x", mac[0], mac[1], mac[2],
             mac[3], mac[4], mac[5]);

    dkt_rec_t rec;
    dkt_rec_begin(&rec, "hello");
    dkt_rec_u64(&rec, "proto", DKT_PROTO);
    /* PROJECT_VER is the host's version (firmware/CMakeLists.txt reads host/Cargo.toml). */
    dkt_rec_str(&rec, "fw", esp_app_get_description()->version);
    dkt_rec_str(&rec, "target", CONFIG_IDF_TARGET);
    dkt_rec_str(&rec, "mac", mac_text);
#if CONFIG_APP_BUILD_TYPE_PURE_RAM_APP
    dkt_rec_str(&rec, "image", "pure");
#else
    dkt_rec_str(&rec, "image", "full");
#endif
    dkt_rec_text(&rec, "idf", esp_get_idf_version());
    send(&rec);
}

bool dkt_report_handshake(dkt_run_t *run) {
    for (uint32_t elapsed = 0; elapsed < DKT_HELLO_WINDOW_MS; elapsed += DKT_HELLO_PERIOD_MS) {
        send_hello();
        for (uint32_t waited = 0; waited < DKT_HELLO_PERIOD_MS; waited += DKT_POLL_MS) {
            if (poll_console(run)) {
                /* Nothing else may log while the tests run (spec §13). */
                esp_log_level_set("*", ESP_LOG_WARN);
                return true;
            }
            vTaskDelay(pdMS_TO_TICKS(DKT_POLL_MS));
        }
    }
    dkt_report_abort("no run from host");
    return false;
}

void dkt_report_begin(const char *suite, const char *const *tests, size_t count) {
    memset(&s_suite, 0, sizeof(s_suite));
    dkt_rec_t rec;
    dkt_rec_begin(&rec, "begin");
    dkt_rec_str(&rec, "suite", suite);
    dkt_rec_list(&rec, "tests", tests, count);
    send(&rec);
}

void dkt_report_start(const char *suite, const char *name) {
    dkt_rec_t rec;
    dkt_rec_begin(&rec, "start");
    dkt_rec_str(&rec, "suite", suite);
    dkt_rec_str(&rec, "name", name);
    send(&rec);
}

void dkt_report_test(const char *suite, const char *name, dkt_state_t state, uint32_t ms,
                     const char *read, const char *msg) {
    static const char *const STATES[] = {"pass", "fail", "skip"};
    dkt_counts_t *const counts[] = {&s_suite, &s_total};
    for (size_t i = 0; i < 2U; i++) {
        uint32_t *slot = state == DKT_PASS ? &counts[i]->pass
                         : state == DKT_FAIL ? &counts[i]->fail
                                             : &counts[i]->skip;
        (*slot)++;
    }
    dkt_rec_t rec;
    dkt_rec_begin(&rec, "test");
    dkt_rec_str(&rec, "suite", suite);
    dkt_rec_str(&rec, "name", name);
    dkt_rec_str(&rec, "state", STATES[state]);
    dkt_rec_u64(&rec, "ms", ms);
    if (read != NULL) {
        dkt_rec_text(&rec, "read", read);
    }
    if (msg != NULL) {
        dkt_rec_text(&rec, "msg", msg);
    } else if (state != DKT_PASS) {
        dkt_rec_text(&rec, "msg", "no reason given");
    }
    send(&rec);
}

static void put_counts(dkt_rec_t *rec, const dkt_counts_t *counts) {
    dkt_rec_u64(rec, "pass", counts->pass);
    dkt_rec_u64(rec, "fail", counts->fail);
    dkt_rec_u64(rec, "skip", counts->skip);
}

void dkt_report_end(const char *suite) {
    dkt_rec_t rec;
    dkt_rec_begin(&rec, "end");
    dkt_rec_str(&rec, "suite", suite);
    put_counts(&rec, &s_suite);
    send(&rec);
}

void dkt_report_done(void) {
    dkt_rec_t rec;
    dkt_rec_begin(&rec, "done");
    put_counts(&rec, &s_total);
    send(&rec);
}

void dkt_report_abort(const char *msg) {
    dkt_rec_t rec;
    dkt_rec_begin(&rec, "abort");
    dkt_rec_text(&rec, "msg", msg);
    send(&rec);
}
