# The flash guard of the main image is compiled in here too: this is also a RAM app with the flash
# driver, and its startup would otherwise clear the flash's protection bits (main/dkt_flash_guard.c).
# WHOLE_ARCHIVE for the same reason as in firmware/main: nothing calls the guard by name.
idf_component_register(SRCS "test_main.c" "test_dkt_record.c" "../../../main/dkt_flash_guard.c"
                       INCLUDE_DIRS "../../../main"
                       PRIV_REQUIRES unity dkt_report bootloader_support esp_system
                       WHOLE_ARCHIVE)

dkt_strict_warnings(${COMPONENT_LIB})
