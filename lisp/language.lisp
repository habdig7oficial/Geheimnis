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

;;;; The parts of the Geheimnis language that are not standard Common Lisp,
;;;; so that programs written for the compiler also run in SBCL as they are.

(in-package #:geheimnis)

(declaim (declaration outputs))
(setf (documentation 'outputs 'declaration)
      "(declare (outputs name ...)) in a function names its circuit outputs.")

(defun xor (a b &rest more)
  "True when an odd number of the arguments are true. A gate when compiled."
  (let ((r (not (eq (not a) (not b)))))
    (if more (apply #'xor r more) r)))

(defun xnor (a b &rest more)
  "NOT XOR. A gate when compiled."
  (not (apply #'xor a b more)))

(defun nand (a b &rest more)
  "NOT AND. A gate when compiled."
  (not (and a b (every #'identity more))))

(defun nor (a b &rest more)
  "NOT OR. A gate when compiled."
  (not (or a b (some #'identity more))))
