# Release builds only. OBS supplies the API at load time. No OBS installation,
# compiler or network access is needed on the streamer's computer.
set(libobs_VERSION 32.0.0)
set(sdk "${CMAKE_CURRENT_BINARY_DIR}/sdk")
file(MAKE_DIRECTORY "${sdk}")
file(DOWNLOAD "https://codeload.github.com/obsproject/obs-studio/tar.gz/refs/tags/${libobs_VERSION}"
  "${sdk}/obs.tar.gz" TLS_VERIFY ON
  EXPECTED_HASH SHA256=6c73099d53aee7b57faa624431891901d9c84b2d93e284d27799fdc33868d113)
file(DOWNLOAD "https://raw.githubusercontent.com/obsproject/obs-websocket/5.7.6/lib/obs-websocket-api.h"
  "${sdk}/obs-websocket-api.h" TLS_VERIFY ON
  EXPECTED_HASH SHA256=c29e8e38ee66c36db79cae86217ab0f270aad39f97e82090809d087c281b7948)
file(ARCHIVE_EXTRACT INPUT "${sdk}/obs.tar.gz" DESTINATION "${sdk}"
  PATTERNS "obs-studio-${libobs_VERSION}/libobs/*")
set(headers "${sdk}/obs-studio-${libobs_VERSION}/libobs")
set(OBS_RELEASE_CANDIDATE 0)
set(OBS_BETA 0)
configure_file("${headers}/obsconfig.h.in" "${sdk}/obsconfig.h")
target_include_directories(streamerz-obs PRIVATE "${headers}" "${sdk}")
if(MSVC)
  # Import only the OBS functions used by the module. Never ship a copy of obs.dll.
  execute_process(COMMAND "${CMAKE_AR}" /NOLOGO /MACHINE:X64
    "/DEF:${CMAKE_CURRENT_LIST_DIR}/obs.def" "/OUT:${sdk}/obs.lib"
    COMMAND_ERROR_IS_FATAL ANY)
  target_link_libraries(streamerz-obs PRIVATE "${sdk}/obs.lib")
  target_compile_definitions(streamerz-obs PRIVATE NOMINMAX)
endif()
