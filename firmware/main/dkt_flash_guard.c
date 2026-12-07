/*
 * Flash guard: the test image never writes the flash's status register.
 *
 * Hardware first: inside the SPI flash chip, the status registers (SR1/SR2) hold non-volatile bits:
 * block protection (BP0-BP4), status-register protection (SRP) and quad enable (QE). They survive
 * power-off, like the data array. Writing them takes WREN (0x06) followed by WRSR (0x01) or WRSR2
 * (0x31) on the SPI bus.
 *
 * A RAM app has no second-stage bootloader, so the app's own startup does its work
 * (ram_app_init() in esp_system/port/cpu_start.c). That startup calls bootloader_flash_unlock(),
 * which clears every protection bit it finds. That would be a persistent change, outside anything
 * the host can restore (ADR-012, "O que o firmware de teste promete"). The IDF declares that
 * function weak (bootloader_flash.c), so this strong definition replaces it: it only reads
 * SR1/SR2 and keeps them for the report. The board leaves with the protection it came with.
 */
#include <stdint.h>

#include "sdkconfig.h"

#if !CONFIG_APP_BUILD_TYPE_PURE_RAM_APP

#include "bootloader_flash_priv.h"
#include "dkt_flash_guard.h"
#include "esp_attr.h"
#include "esp_err.h"

/* In .data, not .bss: the ROM loads .data with the image, and the startup zeroes .bss, possibly
 * after this function ran. UINT32_MAX means "never read". */
static uint32_t dkt_flash_status = UINT32_MAX;

esp_err_t IRAM_ATTR bootloader_flash_unlock(void) {
    const uint32_t sr1 = bootloader_execute_flash_command(CMD_RDSR, 0, 0, 8) & 0xFFU;
    const uint32_t sr2 = bootloader_execute_flash_command(CMD_RDSR2, 0, 0, 8) & 0xFFU;
    dkt_flash_status = (sr2 << 8) | sr1;
    return ESP_OK;
}

uint32_t dkt_flash_guard_status(void) {
    return dkt_flash_status;
}

#endif /* !CONFIG_APP_BUILD_TYPE_PURE_RAM_APP */
