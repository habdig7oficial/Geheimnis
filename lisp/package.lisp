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
  (:documentation
   "Compile Common Lisp programs to logic circuits in Conway's Game of Life,
and cyclic tag systems to Rule 110.

A program is a list of top-level forms (DEFUN, DEFPARAMETER, DEFVAR), the
source text of such forms, or a pathname. Its MAIN function is the entry
point: MAIN's parameters are the circuit inputs (bits: T or NIL) and its
result (a bit or a list of bits) the outputs, named with
(declare (outputs ...)). The same programs also run natively: this package
exports the gates XOR, NAND, NOR and XNOR and the OUTPUTS declaration.")
  (:export
   ;; The language, so programs also run natively
   #:outputs #:xor #:nand #:nor #:xnor
   ;; Programs
   #:program #:program-source
   ;; Compiler
   #:compile-netlist #:compile-life #:write-rle #:simulate #:check
   #:evaluate #:parse-tree #:compile-rule110
   ;; Errors and the shared library
   #:geheimnis-error #:geheimnis-error-message
   #:load-library #:*library-path* #:library-version))

(defpackage #:geheimnis-data
  (:use)
  (:import-from #:cl #:t #:nil)
  (:documentation "Symbols in values returned by GEHEIMNIS:EVALUATE."))
