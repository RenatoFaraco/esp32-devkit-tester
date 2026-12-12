/*
 * @DKT1 records, the pure part. See dkt_record.h and spec result-protocol.md §2-§5.
 */
#include "dkt_record.h"

#include <inttypes.h>
#include <stdio.h>
#include <string.h>

static const char DKT_PREFIX[] = "@DKT1 ";
#define DKT_PREFIX_LEN (sizeof(DKT_PREFIX) - 1U)
/* " *XXXX": always kept free for dkt_rec_finish(). */
#define DKT_TAIL_LEN 6U
static const char HEX_UPPER[] = "0123456789ABCDEF";

uint16_t dkt_crc16(const uint8_t *data, size_t len) {
    uint16_t crc = 0xFFFFU;
    for (size_t i = 0; i < len; i++) {
        crc ^= (uint16_t)((uint16_t)data[i] << 8);
        for (unsigned bit = 0; bit < 8U; bit++) {
            crc = (crc & 0x8000U) != 0U ? (uint16_t)((crc << 1) ^ 0x1021U) : (uint16_t)(crc << 1);
        }
    }
    return crc;
}

/* Bytes free for values: the record stops at DKT_RECORD_MAX, minus the CRC tail. */
static size_t room(const dkt_rec_t *rec) {
    const size_t limit = DKT_RECORD_MAX - DKT_TAIL_LEN;
    return rec->len < limit ? limit - rec->len : 0U;
}

static void put(dkt_rec_t *rec, const void *bytes, size_t len) {
    if (rec->overflow || len > room(rec)) {
        rec->overflow = true;
        return;
    }
    memcpy(&rec->buf[rec->len], bytes, len);
    rec->len += len;
}

/* Bytes of one character after the escape: printable ASCII but '%' as is, the rest %HH. */
static size_t escaped_len(uint8_t c) {
    return (c >= 0x21U && c <= 0x7EU && c != (uint8_t)'%') ? 1U : 3U;
}

static void put_escaped(dkt_rec_t *rec, uint8_t c) {
    if (escaped_len(c) == 1U) {
        put(rec, &c, 1U);
    } else {
        const uint8_t pct[3] = {(uint8_t)'%', (uint8_t)HEX_UPPER[c >> 4],
                                (uint8_t)HEX_UPPER[c & 0x0FU]};
        put(rec, pct, sizeof(pct));
    }
}

static void put_key(dkt_rec_t *rec, const char *key) {
    put(rec, " ", 1U);
    put(rec, key, strlen(key));
    put(rec, "=", 1U);
}

void dkt_rec_begin(dkt_rec_t *rec, const char *verb) {
    rec->len = 0;
    rec->overflow = false;
    put(rec, DKT_PREFIX, DKT_PREFIX_LEN);
    put(rec, verb, strlen(verb));
}

void dkt_rec_str(dkt_rec_t *rec, const char *key, const char *value) {
    put_key(rec, key);
    if (value[0] == '\0') {
        put(rec, "-", 1U);
        return;
    }
    for (const char *p = value; *p != '\0'; p++) {
        put_escaped(rec, (uint8_t)*p);
    }
}

void dkt_rec_u64(dkt_rec_t *rec, const char *key, uint64_t value) {
    char digits[24];
    const int n = snprintf(digits, sizeof(digits), "%" PRIu64, value);
    put_key(rec, key);
    put(rec, digits, n > 0 ? (size_t)n : 0U);
}

void dkt_rec_list(dkt_rec_t *rec, const char *key, const char *const *items, size_t count) {
    put_key(rec, key);
    if (count == 0U) {
        put(rec, "-", 1U);
        return;
    }
    for (size_t i = 0; i < count; i++) {
        if (i > 0U) {
            put(rec, ",", 1U);
        }
        put(rec, items[i], strlen(items[i]));
    }
}

void dkt_rec_text(dkt_rec_t *rec, const char *key, const char *text) {
    put_key(rec, key);
    if (rec->overflow) {
        return;
    }
    if (text[0] == '\0') {
        put(rec, "-", 1U);
        return;
    }
    /* Does the whole text fit, in characters and in bytes? */
    size_t chars = 0;
    size_t bytes = 0;
    for (const char *p = text; *p != '\0'; p++) {
        chars++;
        bytes += escaped_len((uint8_t)*p);
    }
    if (chars <= DKT_TEXT_MAX && bytes <= room(rec)) {
        for (const char *p = text; *p != '\0'; p++) {
            put_escaped(rec, (uint8_t)*p);
        }
        return;
    }
    /* Cut: keep what fits with room for "...". */
    if (room(rec) < 3U) {
        rec->overflow = true;
        return;
    }
    size_t kept_chars = 0;
    for (const char *p = text; *p != '\0'; p++) {
        const size_t need = escaped_len((uint8_t)*p);
        if (kept_chars + 1U + 3U > DKT_TEXT_MAX || need + 3U > room(rec)) {
            break;
        }
        put_escaped(rec, (uint8_t)*p);
        kept_chars++;
    }
    put(rec, "...", 3U);
}

bool dkt_rec_finish(dkt_rec_t *rec) {
    if (rec->overflow) {
        return false;
    }
    const uint16_t crc = dkt_crc16(rec->buf, rec->len);
    const uint8_t tail[DKT_TAIL_LEN + 1U] = {
        (uint8_t)' ', (uint8_t)'*', (uint8_t)HEX_UPPER[(crc >> 12) & 0x0FU],
        (uint8_t)HEX_UPPER[(crc >> 8) & 0x0FU], (uint8_t)HEX_UPPER[(crc >> 4) & 0x0FU],
        (uint8_t)HEX_UPPER[crc & 0x0FU], (uint8_t)'\n',
    };
    /* room() kept DKT_TAIL_LEN free, and buf has one more byte for the LF. */
    memcpy(&rec->buf[rec->len], tail, sizeof(tail));
    rec->len += sizeof(tail);
    return true;
}

/* --- the host's `run` ------------------------------------------------------------------------ */

static int hex_upper_digit(uint8_t c) {
    if (c >= (uint8_t)'0' && c <= (uint8_t)'9') {
        return (int)(c - (uint8_t)'0');
    }
    if (c >= (uint8_t)'A' && c <= (uint8_t)'F') {
        return (int)(c - (uint8_t)'A') + 10;
    }
    return -1;
}

/* `n` uppercase hex digits at `p` into *out. */
static bool parse_hex(const uint8_t *p, size_t n, uint32_t *out) {
    uint32_t value = 0;
    for (size_t i = 0; i < n; i++) {
        const int digit = hex_upper_digit(p[i]);
        if (digit < 0) {
            return false;
        }
        value = (value << 4) | (uint32_t)digit;
    }
    *out = value;
    return true;
}

static bool token_is(const uint8_t *p, size_t n, const char *text) {
    return n == strlen(text) && memcmp(p, text, n) == 0;
}

bool dkt_parse_run(const uint8_t *line, size_t len, dkt_run_t *run) {
    /* The last "@DKT1 " of the line (a record may follow some log on the same line). */
    size_t at = SIZE_MAX;
    for (size_t i = 0; i + DKT_PREFIX_LEN <= len; i++) {
        if (memcmp(&line[i], DKT_PREFIX, DKT_PREFIX_LEN) == 0) {
            at = i;
        }
    }
    if (at == SIZE_MAX) {
        return false;
    }
    const uint8_t *rec = &line[at];
    const size_t rec_len = len - at;
    /* "@DKT1 run" + " *XXXX" at least; never more than a record. */
    if (rec_len > DKT_RECORD_MAX || rec_len < DKT_PREFIX_LEN + 3U + DKT_TAIL_LEN) {
        return false;
    }
    const size_t star = rec_len - DKT_TAIL_LEN;
    uint32_t crc = 0;
    if (rec[star] != (uint8_t)' ' || rec[star + 1U] != (uint8_t)'*' ||
        !parse_hex(&rec[star + 2U], 4U, &crc) || crc != dkt_crc16(rec, star)) {
        return false;
    }

    /* Tokens between the prefix and " *", one space apart. */
    bool have_sector = false;
    dkt_run_t found = {.flash_write = false, .flash_sector = 0};
    size_t pos = DKT_PREFIX_LEN;
    bool first = true;
    while (pos < star) {
        size_t end = pos;
        while (end < star && rec[end] != (uint8_t)' ') {
            end++;
        }
        const uint8_t *tok = &rec[pos];
        const size_t tok_len = end - pos;
        if (tok_len == 0U) {
            return false; /* doubled space */
        }
        if (first) {
            if (!token_is(tok, tok_len, "run")) {
                return false;
            }
            first = false;
        } else {
            static const char KEY[] = "flash-sector=";
            const size_t key_len = sizeof(KEY) - 1U;
            if (tok_len >= key_len && memcmp(tok, KEY, key_len) == 0) {
                const uint8_t *value = &tok[key_len];
                const size_t value_len = tok_len - key_len;
                if (have_sector) {
                    return false; /* repeated key */
                }
                if (token_is(value, value_len, "none")) {
                    found.flash_write = false;
                } else if (value_len == 10U && value[0] == (uint8_t)'0' &&
                           value[1] == (uint8_t)'x' &&
                           parse_hex(&value[2], 8U, &found.flash_sector) &&
                           (found.flash_sector % 4096U) == 0U) {
                    found.flash_write = true;
                } else {
                    return false;
                }
                have_sector = true;
            }
            /* Any other key: ignored (additive, spec §5). */
        }
        pos = end + 1U;
    }
    if (first || !have_sector) {
        return false;
    }
    *run = found;
    return true;
}
