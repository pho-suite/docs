#!/bin/sh
# C++ bridge gate: CMake build with warnings-as-errors, clang-format, clang-tidy and an ASan/UBSan
# LOK smoke (handshake, open/tile/input/save/PDF + negative cases) against the pinned cache.
set -eu
cd "$(dirname "$0")/.."
root=$(pwd)
for tool in cmake clang-format clang-tidy python3; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "C++ gate requires $tool (install clang-tidy/clang-format/cmake)" >&2
    exit 1
  fi
done
headers=${PHO_DOCS_LOK_HEADERS:-}
if [ -z "$headers" ]; then
  default="$root/../.cache/pho-docs/libreoffice-26.8.3/lok-headers"
  if [ -f "$default/LibreOfficeKit/LibreOfficeKit.h" ]; then
    headers=$default
  fi
fi
if [ -z "$headers" ] || [ ! -f "$headers/LibreOfficeKit/LibreOfficeKit.h" ]; then
  echo 'LOK headers missing: set PHO_DOCS_LOK_HEADERS to the LibreOfficeKit include directory' >&2
  exit 1
fi
lo_program=${PHO_DOCS_LO_PROGRAM:-}
if [ -z "$lo_program" ]; then
  default_lo="$root/../.cache/pho-docs/libreoffice-26.8.3/minimal-root-curated/opt/libreoffice26.8/program"
  if [ -d "$default_lo" ]; then
    lo_program=$default_lo
  fi
fi
if [ -z "$lo_program" ] || [ ! -d "$lo_program" ]; then
  echo 'LO runtime missing: set PHO_DOCS_LO_PROGRAM to the cached LibreOffice program directory' >&2
  exit 1
fi
build=target/pho-docs-cpp
cmake -S core -B "$build" -DLOK_HEADERS="$headers" -DCMAKE_BUILD_TYPE=Debug -DCMAKE_EXPORT_COMPILE_COMMANDS=ON \
  -DCMAKE_CXX_FLAGS='-fsanitize=address,undefined -fno-omit-frame-pointer' \
  -DCMAKE_EXE_LINKER_FLAGS='-fsanitize=address,undefined' >/dev/null
cmake --build "$build" --parallel
clang-format --dry-run --Werror core/src/main.cpp core/src/sandbox.hpp core/src/json_parser.hpp core/src/ordered_command_completion.hpp core/src/selection_collapse_guard.hpp core/src/page_geometry.hpp core/tests/sandbox_test.cpp core/tests/ordered_command_completion_test.cpp
clang-tidy -p "$build" core/src/main.cpp core/tests/sandbox_test.cpp core/tests/ordered_command_completion_test.cpp
if [ -x "$build/pho-docs-sandbox-test" ]; then
  "$build/pho-docs-sandbox-test"
fi
"$build/pho-docs-ordered-command-completion-test"
python3 -I scripts/check-bridge-handshake.py "$build/pho-docs-core" "$lo_program"
