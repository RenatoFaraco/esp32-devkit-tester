#pragma once

#include <stdint.h>

/*
 * Flash status registers as read at startup by the read-only bootloader_flash_unlock()
 * (dkt_flash_guard.c): SR2 in bits 15..8, SR1 in bits 7..0. UINT32_MAX if the startup never
 * called it. Not available in the pure RAM app (no flash driver).
 */
uint32_t dkt_flash_guard_status(void);
