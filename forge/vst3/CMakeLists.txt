cmake_minimum_required(VERSION 3.25)
project(MadSynthForge VERSION 0.1.0 LANGUAGES C CXX)

if(NOT EXISTS "${VST3_SDK}/public.sdk/source/vst/vstaudioeffect.h")
    message(FATAL_ERROR "VST3_SDK must point to a recursive checkout of Steinberg's VST3 SDK")
endif()
if(NOT EXISTS "${RUST_TARGET}/release/libmadsynth_bass_bridge.a")
    message(FATAL_ERROR "Build madsynth-bass-bridge in release mode and set RUST_TARGET")
endif()

set(SMTG_ENABLE_VSTGUI_SUPPORT OFF CACHE BOOL "")
set(SMTG_ENABLE_VST3_PLUGIN_EXAMPLES OFF CACHE BOOL "")
set(SMTG_ENABLE_VST3_HOSTING_EXAMPLES OFF CACHE BOOL "")
set(SMTG_CREATE_PLUGIN_LINK OFF CACHE BOOL "")
add_subdirectory("${VST3_SDK}" sdk)
set(public_sdk_SOURCE_DIR "${VST3_SDK}/public.sdk")
find_package(Threads REQUIRED)

smtg_add_vst3plugin(MadSynthBass PACKAGE_NAME "Forge Bass" SOURCES_LIST src/bass.cpp)
target_compile_features(MadSynthBass PRIVATE cxx_std_17)
target_include_directories(MadSynthBass PRIVATE "${RUST_TARGET}/cxxbridge" "${VST3_SDK}")
target_link_libraries(MadSynthBass PRIVATE sdk "${RUST_TARGET}/release/libmadsynth_bass_bridge.a"
    Threads::Threads ${CMAKE_DL_LIBS})

smtg_target_add_plugin_resources(MadSynthBass RESOURCES "assets/Forge Bass.madinstrument")
smtg_target_add_plugin_resources(MadSynthBass OUTPUT_SUBDIRECTORY "Presets"
    RESOURCES "assets/presets/Round Bass.madpatch" "assets/presets/Edge Bass.madpatch")
smtg_target_add_plugin_resources(MadSynthBass OUTPUT_SUBDIRECTORY "Licenses"
    RESOURCES "${VST3_SDK}/LICENSE.txt")
