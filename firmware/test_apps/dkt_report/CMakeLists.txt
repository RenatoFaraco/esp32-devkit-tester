# Unity test app for components/dkt_report (the IDF's test_apps pattern).
# Build:  idf.py -C firmware/test_apps/dkt_report -B firmware/test_apps/dkt_report/build-<target>
#             -D SDKCONFIG=build-<target>/sdkconfig set-target <target> build
# Run:    it is a RAM app like the main image, loaded by the host's own ROM loader:
#             cargo run --manifest-path host/Cargo.toml --example load_ram -- <PORT> --elf <app ELF>
cmake_minimum_required(VERSION 3.16)

# The same defaults as the main image: a RAM app that halts on panic. The IDF also applies the
# sdkconfig.defaults.<target> next to it, when there is one.
set(DKT_FIRMWARE_DIR "${CMAKE_CURRENT_LIST_DIR}/../..")
set(SDKCONFIG_DEFAULTS "${DKT_FIRMWARE_DIR}/sdkconfig.defaults")

set(EXTRA_COMPONENT_DIRS "${DKT_FIRMWARE_DIR}/components")
include($ENV{IDF_PATH}/tools/cmake/project.cmake)
include(${DKT_FIRMWARE_DIR}/cmake/dkt_strict.cmake)
project(dkt_report_test)
