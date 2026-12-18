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

(defpackage #:geheimnis
  (:use #:cl)
  (:import-from #:geheimnis-lisp #:outputs #:xor #:nand #:nor #:xnor)
  (:documentation
   "Compile Common Lisp programs to logic circuits in Conway's Game of Life,
and cyclic tag systems to Rule 110.

A program is a list of top-level forms (DEFUNs and anything else), the
source text of such forms, or a pathname: real Common Lisp, read in the
language package GEHEIMNIS-LISP, where IF, AND, OR, NOT and friends build
gates when they decide on circuit wires. Its MAIN function (or the one
named by :ENTRY) is compiled: its parameters are the circuit inputs (bits:
T or NIL) and its result (a bit or a list of bits) the outputs, named with
(declare (outputs ...)). The gates XOR, NAND, NOR, XNOR and the OUTPUTS
declaration are exported here too, so programs also run natively.")
  (:export
   ;; The language, so programs also run natively
   #:outputs #:xor #:nand #:nor #:xnor
   ;; Programs
   #:program #:program-source
   ;; Compiler
   #:compile-netlist #:compile-life #:write-rle #:simulate #:check
   #:evaluate #:compile-rule110
   ;; Errors and the shared library
   #:geheimnis-error #:geheimnis-error-message
   #:load-library #:*library-path* #:library-version))

(defpackage #:geheimnis-data
  (:use)
  (:import-from #:cl #:t #:nil)
  (:documentation "Symbols in answers read from the shared library."))
