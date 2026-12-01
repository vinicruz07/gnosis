cmake_minimum_required(VERSION 3.24)
project(gnosis_ui LANGUAGES C CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

if (CMAKE_CXX_COMPILER_ID STREQUAL "GNU")
    # GCC 15/16 exige inclusao explicita de <cstdint> em headers legados como robin_hood.h do RmlUi
    add_compile_options($<$<COMPILE_LANGUAGE:CXX>:-include> $<$<COMPILE_LANGUAGE:CXX>:cstdint>)
endif()

include(FetchContent)

# 1. Corrosion: integra o workspace Safe Rust (gnosis-ffi) diretamente no CMake
FetchContent_Declare(
    Corrosion
    GIT_REPOSITORY https://github.com/corrosion-rs/corrosion.git
    GIT_TAG v0.5.1
)
FetchContent_MakeAvailable(Corrosion)

corrosion_import_crate(
    MANIFEST_PATH "${CMAKE_CURRENT_SOURCE_DIR}/../Cargo.toml"
    CRATES gnosis-ffi
)

# Localiza o header gerado pelo cxx_build::bridge em target/cxxbridge/gnosis-ffi/src/lib.rs.h
set(CXXBRIDGE_INCLUDE_DIR "${CMAKE_CURRENT_SOURCE_DIR}/../target/cxxbridge")

# 2. SDL3 (Janela, Input, Clipboard, GPU/Software Renderer - Licença zlib)
set(SDL_SHARED OFF CACHE BOOL "" FORCE)
set(SDL_STATIC ON CACHE BOOL "" FORCE)
set(SDL_TEST_LIBRARY OFF CACHE BOOL "" FORCE)
FetchContent_Declare(
    SDL3
    GIT_REPOSITORY https://github.com/libsdl-org/SDL.git
    GIT_TAG release-3.2.8
)
FetchContent_MakeAvailable(SDL3)

# 2.5 FreeType (exigido pelo RmlUi para rasterização de fontes - Licença FTL/GPLv2)
set(FT_DISABLE_ZLIB ON CACHE BOOL "" FORCE)
set(FT_DISABLE_BZIP2 ON CACHE BOOL "" FORCE)
set(FT_DISABLE_PNG ON CACHE BOOL "" FORCE)
set(FT_DISABLE_HARFBUZZ ON CACHE BOOL "" FORCE)
set(FT_DISABLE_BROTLI ON CACHE BOOL "" FORCE)
FetchContent_Declare(
    Freetype
    GIT_REPOSITORY https://gitlab.freedesktop.org/freetype/freetype.git
    GIT_TAG VER-2-13-3
)
FetchContent_MakeAvailable(Freetype)
if (TARGET freetype AND NOT TARGET Freetype::Freetype)
    add_library(Freetype::Freetype ALIAS freetype)
endif()

# 3. RmlUi (UI HTML/CSS nativa sem browser - Licença MIT)
set(BUILD_SHARED_LIBS OFF CACHE BOOL "" FORCE)
set(RMLUI_SAMPLES OFF CACHE BOOL "" FORCE)
set(RMLUI_TESTS OFF CACHE BOOL "" FORCE)
set(RMLUI_BACKEND "SDL_SDLrenderer" CACHE STRING "" FORCE)
FetchContent_Declare(
    RmlUi
    GIT_REPOSITORY https://github.com/mikke89/RmlUi.git
    GIT_TAG 6.1
)
FetchContent_MakeAvailable(RmlUi)

set(GNOSIS_UI_SOURCES
    src/main.cpp
    src/custom_viewport.cpp
    src/rml_sdl_renderer.cpp
    "${rmlui_SOURCE_DIR}/Backends/RmlUi_Platform_SDL.cpp"
)

if (ANDROID)
    add_library(gnosis_ui SHARED ${GNOSIS_UI_SOURCES})
else()
    add_executable(gnosis_ui ${GNOSIS_UI_SOURCES})
endif()

target_compile_definitions(gnosis_ui PRIVATE
    RMLUI_SDL_VERSION_MAJOR=3
    RMLUI_STATIC_LIB
)

target_include_directories(gnosis_ui PRIVATE
    "${CMAKE_CURRENT_SOURCE_DIR}/src"
    "${CXXBRIDGE_INCLUDE_DIR}"
    "${rmlui_SOURCE_DIR}/Backends"
)

target_link_libraries(gnosis_ui PRIVATE
    gnosis_ffi
    SDL3::SDL3-static
    RmlUi::RmlUi
)

if (WIN32)
    if (CMAKE_CXX_COMPILER_ID STREQUAL "GNU")
        target_link_options(gnosis_ui PRIVATE -static)
    endif()
    set_property(TARGET gnosis_ffi APPEND PROPERTY INTERFACE_LINK_LIBRARIES bcrypt)
    target_link_libraries(gnosis_ui PRIVATE ws2_32 userenv ntdll advapi32 shell32 ole32)
endif()

# Copia assets RML/RCSS para o diretorio de build
add_custom_command(TARGET gnosis_ui POST_BUILD
    COMMAND ${CMAKE_COMMAND} -E copy_directory
        "${CMAKE_CURRENT_SOURCE_DIR}/assets"
        "$<TARGET_FILE_DIR:gnosis_ui>/assets"
)
