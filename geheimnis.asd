;;;; Geheimnis: a compiler from Lisp to esoteric platforms (Rule 110, Game of Life).
;;;; Copyright (C) 2026 Mateus Felipe da Silveira Vieira
;;;;
;;;; This program is free software: you can redistribute it and/or modify
;;;; it under the terms of the GNU Affero General Public License as published by
;;;; the Free Software Foundation, either version 3 of the License, or
;;;; (at your option) any later version.
;;;;
;;;; This program is distributed in the hope that it will be useful,
;;;; but WITHOUT ANY WARRANTY; without even the implied warranty of
;;;; MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
;;;; GNU Affero General Public License for more details.
;;;;
;;;; You should have received a copy of the GNU Affero General Public License
;;;; along with this program.  If not, see <https://www.gnu.org/licenses/>.
;;;;
;;;; SPDX-License-Identifier: AGPL-3.0-or-later

;;; Common Lisp interface to the Geheimnis compiler.
;;;
;;; Loading the system builds the compiler (a Rust shared library) with cargo
;;; and loads it into the Lisp image; set GEHEIMNIS_LIBRARY to use a prebuilt
;;; library instead. SBCL only for now (the bindings use SB-ALIEN).
;;;
;;;   (asdf:load-asd #p"/path/to/geheimnis-compiler/geheimnis.asd")
;;;   (asdf:load-system "geheimnis")
;;;   (asdf:test-system "geheimnis")

(defsystem "geheimnis"
  :description "Compile Common Lisp programs to Game of Life circuits and Rule 110"
  :author "Mateus Felipe da Silveira Vieira"
  :license "AGPL-3.0-or-later"
  :version "0.1.0"
  :pathname "lisp/"
  :serial t
  :components ((:file "package")
               (:file "language")
               (:file "ffi")
               (:file "source")
               (:file "api"))
  :in-order-to ((test-op (test-op "geheimnis/tests"))))

(defsystem "geheimnis/tests"
  :description "Tests for the geheimnis system"
  :license "AGPL-3.0-or-later"
  :depends-on ("geheimnis")
  :pathname "lisp/"
  :components ((:file "tests"))
  :perform (test-op (o c)
             (unless (uiop:symbol-call '#:geheimnis-tests '#:run-tests)
               (error "geheimnis tests failed"))))
