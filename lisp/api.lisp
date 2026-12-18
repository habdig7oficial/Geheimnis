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

;;;; The public interface.

(in-package #:geheimnis)

(defun arguments-text (args)
  (format nil "~{~A~^ ~}"
          (mapcar (lambda (a)
                    (etypecase a
                      (integer a)
                      ((eql nil) "nil")
                      ((eql t) "t")))
                  args)))

(defun compile-netlist (program &key (entry "main"))
  "Compile PROGRAM's ENTRY function (or a netlist in text form) to a gate netlist.
Returns a plist: :INPUTS and :OUTPUTS (signal names), :SIGNALS (an alist from
each signal to its gate, e.g. (:XOR \"a\" \"b\")), :FUNCTIONS (signal -> the
defun that made it) and :TEXT (the netlist as text)."
  (answer (%netlist (program-source program) (function-name entry))))

(defun compile-life (program &key (entry "main") inputs)
  "Compile PROGRAM to a Game of Life pattern with its inputs set to INPUTS
(a list of booleans or a string of 0/1; all true when NIL). Returns a plist
with :RLE (the pattern, in Golly's RLE format), :INPUTS, :INPUT-VALUES,
:OUTPUTS ((name x0 y0 x1 y1) ...: where each output is read), :SETTLE
(generations until the outputs are valid), :GADGETS and :BOUNDS."
  (answer (%life (program-source program) (function-name entry) (bit-string inputs))))

(defun write-rle (program pathname &key (entry "main") inputs (if-exists :supersede))
  "Compile PROGRAM to Game of Life and write the pattern to PATHNAME. Returns PATHNAME."
  (let ((life (compile-life program :entry entry :inputs inputs)))
    (with-open-file (s pathname :direction :output :if-exists if-exists)
      (write-string (getf life :rle) s))
    pathname))

(defun simulate (program inputs &key (entry "main"))
  "Run PROGRAM's circuit in the Game of Life with INPUTS. Returns the outputs
read from the pattern, what the netlist computes, and the generations run."
  (let ((r (answer (%simulate (program-source program) (function-name entry) (bit-string inputs)))))
    (values (getf r :outputs) (getf r :expected) (getf r :generations))))

(defun check (program &key (entry "main"))
  "Simulate PROGRAM's circuit in the Game of Life on every input (at most 12
inputs). Returns true when every row matches the netlist, and the rows:
((inputs simulated expected) ...)."
  (let ((r (answer (%check (program-source program) (function-name entry)))))
    (values (getf r :ok) (getf r :rows))))

(defun evaluate (program args &key (entry "main"))
  "Run PROGRAM's ENTRY on ARGS (integers, T, NIL) in the compiler's interpreter.
Symbols in the result are in the package GEHEIMNIS-DATA."
  (answer (%eval (program-source program) (function-name entry) (arguments-text args))))

(defun parse-tree (program)
  "The syntax tree the compiler reads from PROGRAM, as text."
  (answer (%ast (program-source program))))

(defun compile-rule110 (cts &key (idle 0) (format :text))
  "Compile a cyclic tag system (its text, or a pathname) to a Rule 110 pattern
by Cook's construction. FORMAT is :TEXT or :RLE."
  (answer (%rule110 (program-source cts) idle (string-downcase (string format)))))
