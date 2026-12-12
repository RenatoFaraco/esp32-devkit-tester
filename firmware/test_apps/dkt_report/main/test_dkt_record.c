/*
 * dkt_record against fixed vectors. Every expected record below was computed on the host side
 * (CRC-16/CCITT-FALSE, the same as host/src/probe/protocol.rs): the two halves meet on the bytes,
 * not on each other's code.
 */
#include <stdbool.h>
#include <stdint.h>
#include <string.h>

#include "dkt_record.h"
#include "unity.h"

/* The record as text, for the comparisons. */
static void assert_record(const dkt_rec_t *rec, const char *expected) {
    TEST_ASSERT_FALSE(rec->overflow);
    TEST_ASSERT_EQUAL_size_t(strlen(expected), rec->len);
    TEST_ASSERT_EQUAL_MEMORY(expected, rec->buf, rec->len);
}

static bool parse(const char *line, dkt_run_t *run) {
    return dkt_parse_run((const uint8_t *)line, strlen(line), run);
}

TEST_CASE("crc16 check value", "[dkt_record]") {
    TEST_ASSERT_EQUAL_HEX16(0x29B1, dkt_crc16((const uint8_t *)"123456789", 9));
    TEST_ASSERT_EQUAL_HEX16(0xFFFF, dkt_crc16(NULL, 0));
}

TEST_CASE("done record matches the host's bytes", "[dkt_record]") {
    dkt_rec_t rec;
    dkt_rec_begin(&rec, "done");
    dkt_rec_u64(&rec, "pass", 1);
    dkt_rec_u64(&rec, "fail", 0);
    dkt_rec_u64(&rec, "skip", 0);
    TEST_ASSERT_TRUE(dkt_rec_finish(&rec));
    assert_record(&rec, "@DKT1 done pass=1 fail=0 skip=0 *F97C\n");
}

TEST_CASE("list value", "[dkt_record]") {
    static const char *const tests[] = {"sram", "psram"};
    dkt_rec_t rec;
    dkt_rec_begin(&rec, "begin");
    dkt_rec_str(&rec, "suite", "mem");
    dkt_rec_list(&rec, "tests", tests, 2);
    TEST_ASSERT_TRUE(dkt_rec_finish(&rec));
    assert_record(&rec, "@DKT1 begin suite=mem tests=sram,psram *6AB0\n");
}

TEST_CASE("free text escapes percent, space and control bytes", "[dkt_record]") {
    dkt_rec_t rec;
    dkt_rec_begin(&rec, "abort");
    dkt_rec_text(&rec, "msg", "a%b c\x1b\x7f\xff");
    TEST_ASSERT_TRUE(dkt_rec_finish(&rec));
    assert_record(&rec, "@DKT1 abort msg=a%25b%20c%1B%7F%FF *D9AF\n");
}

TEST_CASE("empty values are a dash", "[dkt_record]") {
    dkt_rec_t rec;
    dkt_rec_begin(&rec, "abort");
    dkt_rec_text(&rec, "msg", "");
    dkt_rec_str(&rec, "read", "");
    TEST_ASSERT_TRUE(dkt_rec_finish(&rec));
    TEST_ASSERT_EQUAL_MEMORY("@DKT1 abort msg=- read=- *", rec.buf, 26);
}

/* The CRC at the end of a finished record is the CRC of what precedes " *". */
static void assert_crc_ok(const dkt_rec_t *rec) {
    TEST_ASSERT_TRUE(rec->len >= 7U);
    TEST_ASSERT_EQUAL_CHAR('\n', rec->buf[rec->len - 1U]);
    char hex[5];
    memcpy(hex, &rec->buf[rec->len - 5U], 4);
    hex[4] = '\0';
    char expected[5];
    static const char HEX[] = "0123456789ABCDEF";
    const uint16_t crc = dkt_crc16(rec->buf, rec->len - 7U);
    for (unsigned i = 0; i < 4U; i++) {
        expected[i] = HEX[(crc >> (12U - 4U * i)) & 0xFU];
    }
    expected[4] = '\0';
    TEST_ASSERT_EQUAL_STRING(expected, hex);
}

TEST_CASE("text longer than 128 characters is cut with an ellipsis", "[dkt_record]") {
    char text[201];
    memset(text, 'x', 200);
    text[200] = '\0';
    dkt_rec_t rec;
    dkt_rec_begin(&rec, "abort");
    dkt_rec_text(&rec, "msg", text);
    TEST_ASSERT_TRUE(dkt_rec_finish(&rec));
    /* 125 kept + "..." = 128 characters. */
    const size_t head = strlen("@DKT1 abort msg=");
    TEST_ASSERT_EQUAL_size_t(head + 128U + 7U, rec.len);
    TEST_ASSERT_EQUAL_MEMORY("...", &rec.buf[head + 125U], 3);
    assert_crc_ok(&rec);
}

TEST_CASE("escaped text is cut at the 255-byte record limit", "[dkt_record]") {
    char text[129];
    memset(text, 0x1B, 128); /* 3 bytes each once escaped: 384 bytes */
    text[128] = '\0';
    dkt_rec_t rec;
    dkt_rec_begin(&rec, "abort");
    dkt_rec_text(&rec, "msg", text);
    TEST_ASSERT_TRUE(dkt_rec_finish(&rec));
    TEST_ASSERT_TRUE(rec.len - 1U <= DKT_RECORD_MAX); /* the LF is not part of the record */
    TEST_ASSERT_EQUAL_MEMORY("...", &rec.buf[rec.len - 10U], 3);
    /* Never half an escape before the ellipsis. */
    TEST_ASSERT_EQUAL_CHAR('B', rec.buf[rec.len - 11U]);
    assert_crc_ok(&rec);
}

TEST_CASE("a value that does not fit overflows the record", "[dkt_record]") {
    char value[300];
    memset(value, 'v', sizeof(value) - 1U);
    value[sizeof(value) - 1U] = '\0';
    dkt_rec_t rec;
    dkt_rec_begin(&rec, "test");
    dkt_rec_str(&rec, "name", value);
    TEST_ASSERT_TRUE(rec.overflow);
    TEST_ASSERT_FALSE(dkt_rec_finish(&rec));
}

TEST_CASE("run with a sector or none", "[dkt_record]") {
    dkt_run_t run = {.flash_write = false, .flash_sector = 0};
    TEST_ASSERT_TRUE(parse("@DKT1 run flash-sector=0x00FFF000 *E61D", &run));
    TEST_ASSERT_TRUE(run.flash_write);
    TEST_ASSERT_EQUAL_HEX32(0x00FFF000, run.flash_sector);

    TEST_ASSERT_TRUE(parse("@DKT1 run flash-sector=none *CF33", &run));
    TEST_ASSERT_FALSE(run.flash_write);
}

TEST_CASE("run after log on the same line, unknown keys ignored", "[dkt_record]") {
    dkt_run_t run = {.flash_write = true, .flash_sector = 0};
    TEST_ASSERT_TRUE(parse("garbage @DKT1 x @DKT1 run future=1 flash-sector=none *2014", &run));
    TEST_ASSERT_FALSE(run.flash_write);
}

TEST_CASE("run refuses bad sectors and bad CRCs", "[dkt_record]") {
    dkt_run_t run = {.flash_write = false, .flash_sector = 0};
    /* Valid CRCs, invalid values: misaligned, lowercase hex. */
    TEST_ASSERT_FALSE(parse("@DKT1 run flash-sector=0x00FFF001 *F63C", &run));
    TEST_ASSERT_FALSE(parse("@DKT1 run flash-sector=0x00fff000 *ECEF", &run));
    /* Wrong CRC, lowercase CRC, no CRC, another verb, nothing. */
    TEST_ASSERT_FALSE(parse("@DKT1 run flash-sector=none *CF34", &run));
    TEST_ASSERT_FALSE(parse("@DKT1 run flash-sector=none *cf33", &run));
    TEST_ASSERT_FALSE(parse("@DKT1 run flash-sector=none", &run));
    TEST_ASSERT_FALSE(parse("@DKT1 hello proto=1 *4F0A", &run));
    TEST_ASSERT_FALSE(parse("", &run));
    /* None of the refusals touched the output. */
    TEST_ASSERT_FALSE(run.flash_write);
}
