cmake_minimum_required(VERSION 3.25)
project(TonwerftForge VERSION 0.1.0 LANGUAGES C CXX)

if(NOT EXISTS "${VST3_SDK}/public.sdk/source/vst/vstaudioeffect.h")
    message(FATAL_ERROR "VST3_SDK must point to a recursive checkout of Steinberg's VST3 SDK")
endif()
set(RUST_BRIDGE "${RUST_TARGET}/release/${CMAKE_STATIC_LIBRARY_PREFIX}tonwerft_bass_bridge${CMAKE_STATIC_LIBRARY_SUFFIX}")
if(NOT EXISTS "${RUST_BRIDGE}")
    message(FATAL_ERROR "Build tonwerft-bass-bridge in release mode and set RUST_TARGET")
endif()

set(SMTG_ENABLE_VSTGUI_SUPPORT OFF CACHE BOOL "")
set(SMTG_ENABLE_VST3_PLUGIN_EXAMPLES OFF CACHE BOOL "")
set(SMTG_ENABLE_VST3_HOSTING_EXAMPLES OFF CACHE BOOL "")
set(SMTG_CREATE_PLUGIN_LINK OFF CACHE BOOL "")
if(WIN32)
    set(SMTG_CREATE_BUNDLE_FOR_WINDOWS ON CACHE BOOL "")
endif()
add_subdirectory("${VST3_SDK}" sdk)
set(public_sdk_SOURCE_DIR "${VST3_SDK}/public.sdk")
find_package(Threads REQUIRED)

smtg_add_vst3plugin(TonwerftBass PACKAGE_NAME "Forge Bass" SOURCES_LIST src/bass.cpp)
target_compile_features(TonwerftBass PRIVATE cxx_std_17)
target_include_directories(TonwerftBass PRIVATE "${RUST_TARGET}/cxxbridge" "${VST3_SDK}")
target_link_libraries(TonwerftBass PRIVATE sdk "${RUST_BRIDGE}"
    Threads::Threads ${CMAKE_DL_LIBS} ${RUST_NATIVE_LIBS})

smtg_target_add_plugin_resources(TonwerftBass RESOURCES "assets/Forge Bass.twi")
smtg_target_add_plugin_resources(TonwerftBass OUTPUT_SUBDIRECTORY "Presets"
    RESOURCES "assets/presets/Round Bass.twp" "assets/presets/Edge Bass.twp")
smtg_target_add_plugin_resources(TonwerftBass OUTPUT_SUBDIRECTORY "Licenses"
    RESOURCES "${VST3_SDK}/LICENSE.txt")
