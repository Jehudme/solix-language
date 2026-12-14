cmake_minimum_required(VERSION 3.16)
project(solix_embed VERSION 3.9.0 LANGUAGES C CXX)

option(BUILD_TESTING "Build Solix C/C++ embedding verification tests" ON)

set(SOLIX_EMBED_LIB_DIR "${CMAKE_CURRENT_SOURCE_DIR}/../../target/debug" CACHE PATH "Directory containing libsolix")

find_library(SOLIX_EMBED_LIBRARY
    NAMES solix
    PATHS "${SOLIX_EMBED_LIB_DIR}"
          "${CMAKE_CURRENT_SOURCE_DIR}/../../target/release"
          "${CMAKE_CURRENT_SOURCE_DIR}/../../target/debug"
    NO_DEFAULT_PATH
    REQUIRED
)

add_library(solix_embed INTERFACE)
add_library(solix::embed ALIAS solix_embed)
target_include_directories(solix_embed INTERFACE
    "${CMAKE_CURRENT_SOURCE_DIR}/include"
    "${CMAKE_CURRENT_SOURCE_DIR}/../../ffi/c/include"
)
target_link_libraries(solix_embed INTERFACE "${SOLIX_EMBED_LIBRARY}")

if(UNIX AND NOT APPLE)
    target_link_libraries(solix_embed INTERFACE dl pthread m)
elseif(WIN32)
    target_link_libraries(solix_embed INTERFACE ws2_32 userenv bcrypt ntdll)
endif()

if(BUILD_TESTING)
    enable_testing()

    add_executable(test_solix_embed_c tests/test_embed_c.c)
    set_target_properties(test_solix_embed_c PROPERTIES C_STANDARD 11 C_STANDARD_REQUIRED ON C_EXTENSIONS OFF)
    target_link_libraries(test_solix_embed_c PRIVATE solix::embed)
    if(MSVC)
        target_compile_options(test_solix_embed_c PRIVATE /W4 /WX)
    else()
        target_compile_options(test_solix_embed_c PRIVATE -Wall -Wextra -Werror)
    endif()
    add_test(NAME solix_embed_c11_tests COMMAND test_solix_embed_c)

    add_executable(test_solix_embed_cpp tests/test_embed_cpp.cpp)
    set_target_properties(test_solix_embed_cpp PROPERTIES CXX_STANDARD 17 CXX_STANDARD_REQUIRED ON CXX_EXTENSIONS OFF)
    target_link_libraries(test_solix_embed_cpp PRIVATE solix::embed)
    if(MSVC)
        target_compile_options(test_solix_embed_cpp PRIVATE /W4 /WX)
    else()
        target_compile_options(test_solix_embed_cpp PRIVATE -Wall -Wextra -Werror)
    endif()
    add_test(NAME solix_embed_cpp17_tests COMMAND test_solix_embed_cpp)
endif()
