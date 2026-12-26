cmake_minimum_required(VERSION 3.15)
project(odbc_install)

find_package(ODBC REQUIRED)

# the same version as in the driver, see scripts/driver_version.py
if(NOT "$ENV{DUCKDB_ODBC_VERSION}" MATCHES
   "^[0-9]+\\.[0-9]+\\.[0-9]+\\.[0-9]+$")
  message(
    FATAL_ERROR
      "Set the environment variable DUCKDB_ODBC_VERSION to the output of scripts/driver_version.py"
  )
endif()
set(DRIVER_VERSION "$ENV{DUCKDB_ODBC_VERSION}")
string(REPLACE "." "," DRIVER_VERSION_NUMBERS "${DRIVER_VERSION}")
configure_file(duckdb_odbc_version.h.in duckdb_odbc_version.h @ONLY)
include_directories(${CMAKE_CURRENT_BINARY_DIR})

add_executable(odbc_install install.c install.rc)
target_link_libraries(
  odbc_install
  $<$<PLATFORM_ID:Windows>:odbc32>
  $<$<PLATFORM_ID:Windows>:odbccp32>
  $<$<PLATFORM_ID:Windows>:shlwapi>
  $<$<PLATFORM_ID:Windows>:user32>
  $<$<PLATFORM_ID:Windows>:legacy_stdio_definitions>)

add_library(duckdb_odbc_setup SHARED setup.c setup.rc setup.def resource.h)

target_link_libraries(
  duckdb_odbc_setup $<$<PLATFORM_ID:Windows>:odbc32>
  $<$<PLATFORM_ID:Windows>:odbccp32>
  $<$<PLATFORM_ID:Windows>:legacy_stdio_definitions>)
