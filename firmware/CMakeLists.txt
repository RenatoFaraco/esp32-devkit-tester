# Top-level ESP-IDF project for the on-target test firmware.
# One build per chip: idf.py -B build-<target> -D SDKCONFIG=build-<target>/sdkconfig set-target <target> build
cmake_minimum_required(VERSION 3.16)

include($ENV{IDF_PATH}/tools/cmake/project.cmake)
# dkt_strict_warnings(): the warning flags every component of ours calls after registering.
include(${CMAKE_CURRENT_LIST_DIR}/cmake/dkt_strict.cmake)

# Version pin (ADR-001). The IDF itself is installed outside the repo, so this guard is how the
# project fixes the version it was validated against; CI uses the espressif/idf:v5.5.2 image.
# IDF_VERSION_MAJOR/MINOR/PATCH are defined by project.cmake above.
set(DKT_IDF_VERSION "${IDF_VERSION_MAJOR}.${IDF_VERSION_MINOR}.${IDF_VERSION_PATCH}")
if(DKT_IDF_VERSION VERSION_LESS "5.5.2")
    message(FATAL_ERROR
        "ESP-IDF ${DKT_IDF_VERSION} found, but this project requires >= 5.5.2 "
        "(ESP32-C5 needs >= 5.5.1 and ESP32-P4 rev3 needs >= 5.5.2).")
endif()
if(NOT (IDF_VERSION_MAJOR EQUAL 5 AND IDF_VERSION_MINOR EQUAL 5))
    message(WARNING
        "ESP-IDF ${DKT_IDF_VERSION} found; this project is validated on 5.5.x (pinned 5.5.2).")
endif()

# One version for the host and the firmware (spec result-protocol.md §11: `hello fw=` must be the
# host's own version). host/Cargo.toml is the source; PROJECT_VER becomes the app description's
# version, which dkt_report sends in `hello`. Editing Cargo.toml re-runs the configure step.
set(DKT_CARGO_TOML "${CMAKE_CURRENT_LIST_DIR}/../host/Cargo.toml")
file(STRINGS "${DKT_CARGO_TOML}" DKT_VERSION_LINE REGEX "^version = \"[^\"]+\"$" LIMIT_COUNT 1)
string(REGEX REPLACE "^version = \"([^\"]+)\"$" "\\1" PROJECT_VER "${DKT_VERSION_LINE}")
if(NOT PROJECT_VER MATCHES "^[0-9]+\\.[0-9]+\\.[0-9]+")
    message(FATAL_ERROR "no version found in ${DKT_CARGO_TOML}")
endif()
set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${DKT_CARGO_TOML}")

project(devkit_tester_fw)
