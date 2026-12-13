cmake_minimum_required(VERSION 3.21)
project(omaspaces-panel LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_AUTOMOC ON)
set(CMAKE_AUTORCC ON)
if(NOT CMAKE_BUILD_TYPE)
  set(CMAKE_BUILD_TYPE Release)
endif()

find_package(Qt6 REQUIRED COMPONENTS Core Gui Network Qml Quick QuickControls2 DBus Test)

# Everything but main.cpp, shared by the app and the tests, so each source
# compiles once and a new file in src/ needs no line here.
file(GLOB omaspaces-panel_sources CONFIGURE_DEPENDS src/*.cpp src/*.h)
list(REMOVE_ITEM omaspaces-panel_sources ${CMAKE_SOURCE_DIR}/src/main.cpp)
add_library(omaspaces-panel_core STATIC ${omaspaces-panel_sources})
target_include_directories(omaspaces-panel_core PUBLIC src)
target_link_libraries(omaspaces-panel_core PUBLIC
  Qt6::Core Qt6::Gui Qt6::Network Qt6::Qml Qt6::Quick Qt6::QuickControls2 Qt6::DBus)
target_compile_options(omaspaces-panel_core PUBLIC -Wall -Wextra)

add_executable(omaspaces-panel src/main.cpp src/resources.qrc)
target_link_libraries(omaspaces-panel PRIVATE omaspaces-panel_core)

# The tests load the real Main.qml, so they carry the resources too.
enable_testing()
add_executable(omaspaces-panel_tests tests/omaspaces-panel_tests.cpp src/resources.qrc)
add_dependencies(omaspaces-panel_tests omaspaces-panel)
target_link_libraries(omaspaces-panel_tests PRIVATE omaspaces-panel_core Qt6::Test)
add_test(NAME omaspaces-panel_tests COMMAND omaspaces-panel_tests)
set_tests_properties(omaspaces-panel_tests PROPERTIES ENVIRONMENT QT_QPA_PLATFORM=offscreen)

# `cmake --install build --prefix ~/.local` puts the app in the launcher
# before it is packaged; a package installs the same files under /usr.
include(GNUInstallDirs)
install(TARGETS omaspaces-panel RUNTIME DESTINATION ${CMAKE_INSTALL_BINDIR})
install(FILES share/omaspaces-panel.desktop DESTINATION ${CMAKE_INSTALL_DATADIR}/applications)
install(FILES share/omaspaces-panel.svg DESTINATION ${CMAKE_INSTALL_DATADIR}/icons/hicolor/scalable/apps)
install(FILES ../LICENSE ../LICENSE.t3code DESTINATION ${CMAKE_INSTALL_DATADIR}/licenses/omaspaces)

add_executable(omaspaces-import_tests tests/import_tests.cpp src/resources.qrc)
target_link_libraries(omaspaces-import_tests PRIVATE omaspaces-panel_core Qt6::Test)
add_test(NAME omaspaces-import_tests COMMAND omaspaces-import_tests)
set_tests_properties(omaspaces-import_tests PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_QUICK_BACKEND=software")
