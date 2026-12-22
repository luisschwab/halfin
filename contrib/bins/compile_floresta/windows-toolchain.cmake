# libbitcoinkernel-sys invokes CMake directly. Use cargo-xwin's target SDK.
include("$ENV{CMAKE_TOOLCHAIN_FILE_x86_64_pc_windows_msvc}")

# The kernel selects the static MSVC runtime from the target triplet.
set(VCPKG_TARGET_TRIPLET x64-windows-static)

foreach(lang IN ITEMS C CXX)
    # Keep each SDK include path attached to its flag when CMake deduplicates options.
    string(REPLACE "/imsvc " "/imsvc" flags "${CMAKE_${lang}_FLAGS}")
    # The kernel tests WIN32 as well as the compiler-defined _WIN32.
    set(CMAKE_${lang}_FLAGS "${flags} -DWIN32" CACHE STRING "" FORCE)
endforeach()
