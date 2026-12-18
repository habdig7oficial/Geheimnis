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

;;;; Programs as Lisp forms -> Geheimnis source text.

(in-package #:geheimnis)

(defmacro program (&body forms)
  "The list of top-level FORMS, unevaluated: (program (defun main (a) (not a)))."
  `(quote ,forms))

(defun compile-error (format-control &rest args)
  (error 'geheimnis-error :message (apply #'format nil format-control args)))

(defun symbol-text (symbol)
  "The name of SYMBOL as Geheimnis reads it (lower case, no package prefix)."
  (let ((name (string-downcase (symbol-name symbol))))
    (when (or (zerop (length name))
              (notevery (lambda (c) (or (and (alphanumericp c) (< (char-code c) 128))
                                        (find c "_+-*/<>=!?%&^~$.:")))
                        name))
      (compile-error "The symbol ~S cannot be written in Geheimnis source." symbol))
    name))

(defun list-position (head)
  "Where a form headed by HEAD has a lambda or binding list, which may be ()."
  (when (symbolp head)
    (let ((name (string-downcase (symbol-name head))))
      (cond ((string= name "defun") 2)
            ((member name '("lambda" "let" "let*") :test #'string=) 1)))))

(defun write-form (x stream)
  "Write the form X as Geheimnis source on STREAM."
  (typecase x
    (null (write-string "nil" stream))
    ((eql t) (write-string "t" stream))
    (integer (format stream "~D" x))
    (string                             ; docstrings
     (write-char #\" stream)
     (loop for c across x
           do (when (find c "\"\\") (write-char #\\ stream))
              (write-char c stream))
     (write-char #\" stream))
    (keyword (compile-error "Keyword ~S: keywords are not part of the Geheimnis language." x))
    (symbol (write-string (symbol-text x) stream))
    (cons
     (if (and (eq (car x) 'quote) (consp (cdr x)) (null (cddr x)))
         (progn (write-char #\' stream) (write-form (second x) stream))
         (progn
           (write-char #\( stream)
           (loop with list-at = (list-position (car x))
                 for tail on x
                 for i from 0
                 do (if (and (eql i list-at) (null (car tail)))
                        (write-string "()" stream)
                        (write-form (car tail) stream))
                    (typecase (cdr tail)
                      (null)
                      (cons (write-char #\Space stream))
                      (t (compile-error "Dotted list ~S: only proper lists can be compiled." x))))
           (write-char #\) stream))))
    (t (compile-error "~S of type ~S cannot be compiled (use integers, symbols, lists and docstrings)."
                      x (type-of x)))))

(defun program-forms (program)
  "A single top-level form, or a list of them, as a list of forms."
  (if (and (consp program) (symbolp (car program)))
      (list program)
      program))

(defun program-source (program)
  "Geheimnis source text of PROGRAM: a list of forms (or one form), a string, or a pathname."
  (etypecase program
    (string program)
    (pathname (uiop:read-file-string program))
    (list (with-output-to-string (s)
            (dolist (form (program-forms program))
              (write-form form s)
              (terpri s))))))

(defun function-name (entry)
  (etypecase entry
    (string entry)
    (symbol (symbol-text entry))))

(defun bit-string (inputs)
  "INPUTS (a list of generalized booleans, a string of 0/1, or NIL for the default) as 0/1."
  (etypecase inputs
    (string inputs)
    (list (map 'string (lambda (b) (if b #\1 #\0)) inputs))))
