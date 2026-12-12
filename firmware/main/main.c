/*
 * The on-target test image (ADR-012): loaded into SRAM by the ROM, never written to the flash.
 *
 * How it gets here, in hardware terms: the ROM bootloader, in download mode, receives the image's
 * segments over the serial link (MEM_BEGIN/MEM_DATA/MEM_END), writes them into internal SRAM
 * (IRAM for code, DRAM for data) and jumps to the entry point. Nothing goes through the flash.
 * The app's startup then plays the second-stage bootloader's part (clocks, watchdogs, and, in the
 * full RAM app, the SPI flash controller and the cache/MMU for PSRAM).
 *
 * What it prints as log (tag dkt), once, before the protocol starts:
 * - target and silicon revision (eFuse WAFER_VERSION, via esp_chip_info), and the revision range
 *   this image was built for (P4 v3.x and v0.x/v1.x need different images, ADR-012);
 * - internal heap free / largest block / minimum: the SRAM left for the March C- test;
 * - PSRAM found by the startup (S3, C5, P4 builds);
 * - flash JEDEC ID and size through the app's driver, and the flash status registers read by the
 *   read-only guard (dkt_flash_guard.c);
 * then the @DKT1 handshake with the host (components/dkt_report): `hello` until `run`, the suites
 * (#84-#86; none yet) and `done`. Without a `run` from the host it sends `abort` and stops.
 */
#include <inttypes.h>
#include <stdint.h>

#include "dkt_report.h"
#include "esp_chip_info.h"
#include "esp_err.h"
#include "esp_heap_caps.h"
#include "esp_log.h"
#include "esp_timer.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "sdkconfig.h"

#if !CONFIG_APP_BUILD_TYPE_PURE_RAM_APP
#include "dkt_flash_guard.h"
#include "esp_flash.h"
#endif

#if CONFIG_SPIRAM
#include "esp_psram.h"
#endif

static const char *const DKT_TAG = "dkt";

static void dkt_print_chip(void) {
    esp_chip_info_t info;
    esp_chip_info(&info);

    /* revisions are encoded as major * 100 + minor */
    ESP_LOGI(DKT_TAG, "target %s, revision v%u.%u, cores %u", CONFIG_IDF_TARGET,
             (unsigned)(info.revision / 100U), (unsigned)(info.revision % 100U),
             (unsigned)info.cores);
    ESP_LOGI(DKT_TAG, "image for revisions v%u.%u to v%u.%u", (unsigned)(CONFIG_ESP_REV_MIN_FULL / 100),
             (unsigned)(CONFIG_ESP_REV_MIN_FULL % 100), (unsigned)(CONFIG_ESP_REV_MAX_FULL / 100),
             (unsigned)(CONFIG_ESP_REV_MAX_FULL % 100));
#if CONFIG_APP_BUILD_TYPE_PURE_RAM_APP
    ESP_LOGI(DKT_TAG, "app in RAM (pure: no flash driver, cache or PSRAM)");
#else
    ESP_LOGI(DKT_TAG, "app in RAM (full)");
#endif
    ESP_LOGI(DKT_TAG, "app_main after %" PRId64 " us", esp_timer_get_time());
}

static void dkt_print_memory(void) {
    ESP_LOGI(DKT_TAG, "internal heap: free %u, largest block %u, minimum %u bytes",
             (unsigned)heap_caps_get_free_size(MALLOC_CAP_INTERNAL),
             (unsigned)heap_caps_get_largest_free_block(MALLOC_CAP_INTERNAL),
             (unsigned)heap_caps_get_minimum_free_size(MALLOC_CAP_INTERNAL));
#if CONFIG_SPIRAM
    ESP_LOGI(DKT_TAG, "psram: %u bytes", (unsigned)esp_psram_get_size());
#else
    ESP_LOGI(DKT_TAG, "psram: not in this image");
#endif
}

static void dkt_print_flash(void) {
#if CONFIG_APP_BUILD_TYPE_PURE_RAM_APP
    ESP_LOGI(DKT_TAG, "flash: no driver in the pure RAM app");
#else
    /* Two sizes: the driver's working size comes from the image header (ESPTOOLPY_FLASHSIZE; a RAM
     * app has no bootloader to correct it), the physical one from the JEDEC capacity byte. The
     * driver refuses addresses past the first, so the flash tests must not trust it (#86, #89). */
    uint32_t id = 0;
    uint32_t size = 0;
    uint32_t physical = 0;
    const esp_err_t id_err = esp_flash_read_id(NULL, &id);
    const esp_err_t size_err = esp_flash_get_size(NULL, &size);
    const esp_err_t phys_err = esp_flash_get_physical_size(NULL, &physical);
    if (id_err != ESP_OK || size_err != ESP_OK || phys_err != ESP_OK) {
        ESP_LOGE(DKT_TAG, "flash: read id %s, get size %s, physical size %s",
                 esp_err_to_name(id_err), esp_err_to_name(size_err), esp_err_to_name(phys_err));
    } else {
        ESP_LOGI(DKT_TAG, "flash: jedec 0x%06" PRIX32 ", physical %" PRIu32 " bytes, driver %" PRIu32
                 " bytes", id, physical, size);
    }
    const uint32_t status = dkt_flash_guard_status();
    if (status == UINT32_MAX) {
        ESP_LOGW(DKT_TAG, "flash status: never read (startup did not call the guard)");
    } else {
        ESP_LOGI(DKT_TAG, "flash status: SR1 0x%02" PRIX32 " SR2 0x%02" PRIX32 " (left as found)",
                 status & 0xFFU, (status >> 8) & 0xFFU);
    }
#endif
}

void app_main(void) {
    dkt_print_chip();
    dkt_print_memory();
    dkt_print_flash();

    dkt_run_t run;
    if (dkt_report_handshake(&run)) {
        /* The suites come with #84-#86; run.flash_sector is for flash/blank-sector-write (#89). */
        dkt_report_done();
    }
    /* Nothing else to do: the host resets the board back to its application (ADR-009 §4). */
    for (;;) {
        vTaskDelay(portMAX_DELAY);
    }
}
