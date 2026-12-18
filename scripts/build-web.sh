#!/usr/bin/env sh
# Geheimnis: a compiler from Lisp to esoteric platforms (Rule 110, Game of Life).
# Copyright (C) 2026 Mateus Felipe da Silveira Vieira
#
# This program is free software: you can redistribute it and/or modify
# it under the terms of the GNU Affero General Public License as published by
# the Free Software Foundation, either version 3 of the License, or
# (at your option) any later version.
#
# This program is distributed in the hope that it will be useful,
# but WITHOUT ANY WARRANTY; without even the implied warranty of
# MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
# GNU Affero General Public License for more details.
#
# You should have received a copy of the GNU Affero General Public License
# along with this program.  If not, see <https://www.gnu.org/licenses/>.
#
# SPDX-License-Identifier: AGPL-3.0-or-later

# Build the WebAssembly front end into web/pkg and the browser's Common Lisp
# (ECL, via ecl/build.sh; needs Emscripten) into web/ecl, then serve web/ with
# any static server (`cargo web` does all of this and more):
#   scripts/build-web.sh && python3 -m http.server -d web 8000
set -e
cd "$(dirname "$0")/.."
wasm-pack build crates/gh-web --target web --release --out-dir ../../web/pkg
rm -f web/pkg/.gitignore web/pkg/package.json web/pkg/README.md
cp lisp/elaborate.lisp web/elaborate.lisp
[ -f web/ecl/geheimnis-ecl.wasm ] || ecl/build.sh
