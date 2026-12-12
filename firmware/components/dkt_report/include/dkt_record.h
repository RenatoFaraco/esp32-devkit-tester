/*
 * @DKT1 records, the pure part (spec docs/context/spec/result-protocol.md §2-§5): CRC-16, the
 * %HH escape, a record builder in a fixed buffer and the parser of the host's `run` line.
 *
 * No ESP-IDF here: only the C library, so the Unity test app checks it byte for byte against
 * the same vectors as the host's parser (host/src/probe/protocol.rs).
 */
#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Longest record, from the '@' to the last CRC digit (spec §2). */
#define DKT_RECORD_MAX 255U
/* Longest free text (msg, read) after decoding; longer text is cut and ends in "..." (spec §5). */
#define DKT_TEXT_MAX 128U

/* A record being built: the bytes, then " *XXXX\n" from dkt_rec_finish(). */
typedef struct {
    uint8_t buf[DKT_RECORD_MAX + 1U]; /* + the LF */
    size_t len;
    bool overflow; /* a value did not fit: dkt_rec_finish() refuses the record */
} dkt_rec_t;

/* CRC-16/CCITT-FALSE: polynomial 0x1021, initial 0xFFFF, no reflection, no final xor.
 * "123456789" -> 0x29B1. */
uint16_t dkt_crc16(const uint8_t *data, size_t len);

/* Starts a record: "@DKT1 <verb>". The verb is a constant of ours ([a-z-], at most 16). */
void dkt_rec_begin(dkt_rec_t *rec, const char *verb);

/* Adds " key=value". Structured values (names, versions): escaped like any value, never cut;
 * if it does not fit, the record overflows. An empty value is written as "-". */
void dkt_rec_str(dkt_rec_t *rec, const char *key, const char *value);

/* Adds " key=<decimal>". */
void dkt_rec_u64(dkt_rec_t *rec, const char *key, uint64_t value);

/* Adds " key=a,b,c" (the `tests` of a `begin`). Names are [a-z0-9-]. */
void dkt_rec_list(dkt_rec_t *rec, const char *key, const char *const *items, size_t count);

/* Adds free text (msg, read): escaped, cut at DKT_TEXT_MAX decoded characters or where the
 * record would pass DKT_RECORD_MAX bytes, ending in "..." when cut. */
void dkt_rec_text(dkt_rec_t *rec, const char *key, const char *text);

/* Appends " *XXXX\n". Returns false (and the record must not be sent) if a value overflowed. */
bool dkt_rec_finish(dkt_rec_t *rec);

/* What the host's `run` asked for. */
typedef struct {
    bool flash_write;      /* false for flash-sector=none */
    uint32_t flash_sector; /* aligned to 4096 when flash_write */
} dkt_run_t;

/* Parses one console line (without LF/CR): the last "@DKT1 " of the line must be a valid `run`
 * record (CRC, flash-sector = "none" or "0x" + 8 uppercase hex aligned to 4096; unknown keys are
 * ignored). Returns false for anything else. */
bool dkt_parse_run(const uint8_t *line, size_t len, dkt_run_t *run);

#ifdef __cplusplus
}
#endif
