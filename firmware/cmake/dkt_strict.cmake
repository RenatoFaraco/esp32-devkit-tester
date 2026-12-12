# Strict warnings for our components (CONVENTIONS §3), without judging the IDF's own headers.
#
# Usage, right after idf_component_register() in every firmware component:
#     dkt_strict_warnings(${COMPONENT_LIB})
#
# Why two halves:
# - The IDF's global flags (applied before ours) relax the warnings for every component:
#   -Wno-unused-parameter, -Wno-sign-compare, -Wno-enum-conversion and
#   -Wno-error=unused-function/unused-variable/unused-but-set-variable/deprecated-declarations/
#   extra. A plain -Werror does NOT undo a specific -Wno-error=<x>, and CMake drops our -Wall/-Wextra
#   as duplicates. So the warnings the IDF switched off are re-enabled one by one, as errors.
#   -Wvla enforces "no VLA". IDF 5.5 already compiles C with -std=gnu17.
# - Many IDF headers (spinlock.h on single-core chips, the HAL's *_ll.h inlines pulled in by the
#   flash headers) do not pass those flags. GCC never reports warnings inside system headers, and a
#   directory given with -isystem is treated as a system directory even when it was also given
#   with -I. So every include directory of the IDF's components is added again with -isystem, for
#   our library only: the IDF builds with its own flags, our code gets the strict ones.
# Everything under firmware/ is ours: the main project, components/dkt_* and the test apps that
# pull those components in (test_apps/<name>, whose PROJECT_DIR is not firmware/).
get_filename_component(DKT_FIRMWARE_ROOT "${CMAKE_CURRENT_LIST_DIR}/.." ABSOLUTE)

function(dkt_strict_warnings lib)
    target_compile_options(${lib} PRIVATE
        -Wall -Wextra -Werror -Wvla
        -Werror=unused-parameter
        -Werror=sign-compare
        -Werror=enum-conversion
        -Werror=unused-function
        -Werror=unused-variable
        -Werror=unused-but-set-variable
        -Werror=deprecated-declarations
        -Werror=extra
    )

    idf_build_get_property(components BUILD_COMPONENTS)
    foreach(component ${components})
        idf_component_get_property(component_dir ${component} COMPONENT_DIR)
        # Our own components (firmware/main, firmware/components/dkt_*) keep the strict check.
        string(FIND "${component_dir}" "${DKT_FIRMWARE_ROOT}" ours)
        if(ours EQUAL 0)
            continue()
        endif()
        idf_component_get_property(include_dirs ${component} INCLUDE_DIRS)
        foreach(dir ${include_dirs})
            if(NOT IS_ABSOLUTE "${dir}")
                set(dir "${component_dir}/${dir}")
            endif()
            target_compile_options(${lib} PRIVATE "-isystem${dir}")
        endforeach()
    endforeach()
endfunction()
