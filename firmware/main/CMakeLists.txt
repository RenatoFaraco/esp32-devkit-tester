# WHOLE_ARCHIVE: dkt_flash_guard.c defines the strong bootloader_flash_unlock() and nothing calls
# into that file by name, so without it the linker could keep the IDF's weak version. CI checks the
# map file for the winner (.github/workflows/firmware.yml).
idf_component_register(SRCS "main.c" "dkt_flash_guard.c"
                       INCLUDE_DIRS "."
                       PRIV_REQUIRES dkt_report
                       WHOLE_ARCHIVE)

# -Wall -Wextra -Werror and the warnings the IDF relaxes, for our code only (firmware/cmake).
dkt_strict_warnings(${COMPONENT_LIB})
