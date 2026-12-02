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
    Threads::Threads ${CMAKE_DL_LIBS})
foreach(native IN LISTS RUST_NATIVE_LIBS)
    if(native MATCHES "^/")
        target_link_options(TonwerftBass PRIVATE "${native}")
    else()
        target_link_libraries(TonwerftBass PRIVATE "${native}")
    endif()
endforeach()

get_target_property(FORGE_BUNDLE TonwerftBass SMTG_PLUGIN_PACKAGE_PATH)
get_target_property(FORGE_RESOURCES TonwerftBass SMTG_PLUGIN_PACKAGE_RESOURCES)
set(resources "${FORGE_BUNDLE}/${FORGE_RESOURCES}")
# Keep the bundle path quoted after the generator expands its configuration.
add_custom_target(TonwerftBassResources
    COMMAND ${CMAKE_COMMAND} -E make_directory "${resources}/Presets" "${resources}/Licenses"
    COMMAND ${CMAKE_COMMAND} -E copy_if_different
        "${CMAKE_CURRENT_SOURCE_DIR}/assets/Forge Bass.twi" "${resources}/Forge Bass.twi"
    COMMAND ${CMAKE_COMMAND} -E copy_if_different
        "${CMAKE_CURRENT_SOURCE_DIR}/assets/presets/Round Bass.twp"
        "${CMAKE_CURRENT_SOURCE_DIR}/assets/presets/Edge Bass.twp"
        "${resources}/Presets"
    COMMAND ${CMAKE_COMMAND} -E copy_if_different
        "${VST3_SDK}/LICENSE.txt" "${resources}/Licenses/LICENSE.txt"
    VERBATIM)
add_dependencies(TonwerftBass TonwerftBassResources)
