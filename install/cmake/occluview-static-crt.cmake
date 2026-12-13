# Keep CMake-built native dependencies on the same static MSVC runtime as the
# Rust installer payload. This file is loaded through CMAKE_TOOLCHAIN_FILE
# before the dependency's first project() call.
#
# When OCCLUVIEW_BASE_CMAKE_TOOLCHAIN_FILE is set to a path, include it first
# so this overlay changes only runtime linkage, not compiler discovery.
if(DEFINED ENV{OCCLUVIEW_BASE_CMAKE_TOOLCHAIN_FILE}
   AND NOT "$ENV{OCCLUVIEW_BASE_CMAKE_TOOLCHAIN_FILE}" STREQUAL "")
  include("$ENV{OCCLUVIEW_BASE_CMAKE_TOOLCHAIN_FILE}")
endif()

# A toolchain file runs before a language is enabled, so this cannot be gated
# on MSVC. CMake ignores the setting for non-MSVC targets.
set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded" CACHE STRING
    "Use the static MSVC runtime for OccluView native dependencies" FORCE)
