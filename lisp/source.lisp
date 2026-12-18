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

;;;; Programs: forms, source text or files -> source text; and netlists.

(in-package #:geheimnis)

(defmacro program (&body forms)
  "The list of top-level FORMS, unevaluated: (program (defun main (a) (not a)))."
  `(quote ,forms))

(defun program-forms (program)
  "A single top-level form, or a list of them, as a list of forms."
  (if (and (consp program) (symbolp (car program)))
      (list program)
      program))

(defparameter *reader-symbols*
  (let ((symbols '()))
    (labels ((walk (x)
               (cond ((consp x) (walk (car x)) (walk (cdr x)))
                     ((and (symbolp x) x (not (member (symbol-name x) '("A" "B" "C") :test #'string=)))
                      (pushnew x symbols))
                     #+sbcl ((typep x 'sb-impl::comma) (walk (sb-int:comma-expr x))))))
      (walk (let ((*package* (find-package '#:geheimnis))) (read-from-string "`(a ,b ,@c)"))))
    symbols)
  "Symbols the reader puts in backquoted forms, kept as they are.")

(defun bare-symbols (form package)
  "FORM with every symbol but keywords (and the reader's own, for backquote)
replaced by one of the same name in PACKAGE (which uses nothing), so that it
prints without a package prefix."
  (cond ((consp form)
         (cons (bare-symbols (car form) package)
               (if (cdr form) (bare-symbols (cdr form) package) nil)))
        ((and (symbolp form) (not (keywordp form)) (not (member form *reader-symbols*)))
         (intern (symbol-name form) package))
        #+sbcl ((typep form 'sb-impl::comma)
                (sb-int:unquote (bare-symbols (sb-int:comma-expr form) package) (sb-int:comma-kind form)))
        (t form)))

(defun program-source (program)
  "Source text of PROGRAM: a list of forms (or one form), a string, or a
pathname. Symbols in forms are taken by name, whatever their package: they
are read back in the Geheimnis language, so IF means its IF."
  (etypecase program
    (string program)
    (pathname (uiop:read-file-string program))
    (list (let ((package (make-package (symbol-name (gensym "GEHEIMNIS-PRINT")) :use '())))
            (unwind-protect
                 (let ((*package* package) (*print-pretty* nil) (*print-readably* nil)
                       (*print-circle* t) (*print-case* :downcase) (*print-escape* t))
                   (format nil "~{~S~%~}" (bare-symbols (program-forms program) package)))
              (delete-package package))))))

(defun lisp-source-p (text)
  "Does TEXT look like Lisp (its first non-comment character is an open paren)?"
  (let ((i 0) (n (length text)))
    (loop
      (loop while (and (< i n) (member (char text i) '(#\Space #\Tab #\Newline #\Return #\Page)))
            do (incf i))
      (cond ((>= i n) (return nil))
            ((char= (char text i) #\;)
             (setf i (or (position #\Newline text :start i) n)))
            ((and (< (1+ i) n) (char= (char text i) #\#) (char= (char text (1+ i)) #\|))
             (setf i (let ((e (search "|#" text :start2 (+ i 2)))) (if e (+ e 2) n))))
            (t (return (char= (char text i) #\()))))))

(defun function-name (entry)
  (etypecase entry
    (string entry)
    (symbol (string-downcase (symbol-name entry)))))

(defmacro as-geheimnis-error (&body body)
  "Run BODY, signalling an error in the program as a GEHEIMNIS-ERROR."
  `(handler-case (progn ,@body)
     (geheimnis-error (e) (error e))
     (error (e) (error 'geheimnis-error :message (princ-to-string e)))))

(defun netlist-text (program entry)
  "PROGRAM's ENTRY elaborated into an annotated netlist, or PROGRAM itself
when it is netlist text."
  (let ((source (program-source program)))
    (if (lisp-source-p source)
        (as-geheimnis-error
          (geheimnis-circuit:elaborate (geheimnis-circuit:read-program source) (function-name entry)))
        source)))

(defun bit-string (inputs)
  "INPUTS (a list of generalized booleans, a string of 0/1, or NIL for the default) as 0/1."
  (etypecase inputs
    (string inputs)
    (list (map 'string (lambda (b) (if b #\1 #\0)) inputs))))
