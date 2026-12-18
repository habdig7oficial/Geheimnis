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

;;;; Tests: (asdf:test-system "geheimnis")

(defpackage #:geheimnis-tests
  (:use #:cl #:geheimnis)
  (:shadowing-import-from #:geheimnis #:xor)
  (:export #:run-tests))

(in-package #:geheimnis-tests)

(defvar *tests* '())
(defvar *failures*)

(defmacro deftest (name &body body)
  `(progn (defun ,name () ,@body)
          (pushnew ',name *tests*)
          ',name))

(defmacro is (form &optional (description (prin1-to-string form)))
  `(unless ,form
     (push ,description *failures*)
     (format t "~&  FAIL: ~A~%" ,description)))

(defun run-tests ()
  "Run every test; print a report and return true when all pass."
  (let ((failed 0))
    (dolist (test (reverse *tests*))
      (let ((*failures* '()))
        (format t "~&~(~A~)~%" test)
        (handler-case (funcall test)
          (error (e)
            (push e *failures*)
            (format t "~&  ERROR: ~A~%" e)))
        (when *failures* (incf failed))))
    (format t "~&~D test~:P, ~D failed~%" (length *tests*) failed)
    (zerop failed)))

(defparameter *full-adder*
  (program
    (defun main (a b cin)
      (declare (outputs sum cout))
      (list (xor a b cin)
            (or (and a b)
                (and cin (xor a b)))))))

(defun all-inputs (n)
  (loop for i below (expt 2 n)
        collect (loop for k from (1- n) downto 0 collect (logbitp k i))))

(deftest netlist
  (let ((n (compile-netlist *full-adder*)))
    (is (equal (getf n :inputs) '("a" "b" "cin")))
    (is (equal (getf n :outputs) '("sum" "cout")))
    (is (stringp (getf n :text)))))

(deftest life-pattern
  (let ((life (compile-life *full-adder* :inputs '(t nil t))))
    (is (search "rule = B3/S23" (getf life :rle)))
    (is (equal (getf life :input-values) '(t nil t)))
    (is (= 2 (length (getf life :outputs))))))

(deftest native-matches-life
  ;; The same forms, run by SBCL, agree with the Game of Life simulation.
  (let ((main (compile nil `(lambda ,@(cddr (first *full-adder*))))))
    (dolist (in (all-inputs 3))
      (multiple-value-bind (outputs expected) (simulate *full-adder* in)
        (is (equal outputs expected) (format nil "life = netlist on ~S" in))
        (is (equal outputs (apply main in)) (format nil "life = sbcl on ~S" in))))))

(deftest check-all-inputs
  (multiple-value-bind (ok rows) (check *full-adder*)
    (is ok)
    (is (= 8 (length rows)))))

(deftest program-sources
  (let ((file (asdf:system-relative-pathname "geheimnis" "examples/lisp/full-adder.lisp")))
    (is (equal (simulate file '(t t t)) '(t t)))
    (is (equal (simulate (uiop:read-file-string file) "110") '(nil t)))
    (is (equal (simulate (first *full-adder*) '(nil nil t)) '(t nil)) "a single form")
    (is (equal (simulate *full-adder* '(nil t nil) :entry 'main) '(t nil)) "entry as a symbol")))

(deftest evaluate-values
  (is (equal (evaluate (program (defun main (n) (if (< n 2) 1 (* n (main (- n 1))))))
                       '(10))
             3628800))
  (is (equal (evaluate (program (defun f (x) (cons x '(a 2)))
                              (defun main () (f nil)))
                     '(t) :entry 'f)
             '(t geheimnis-data::|A| 2))))

(deftest source-text
  (is (string= (program-source (program (defun main () "doc \"q\"" (let () (f '(a nil))))))
               (format nil "(defun main () \"doc \\\"q\\\"\" (let () (f '(a nil))))~%"))))

(deftest gates
  (is (eq (xor t nil t) nil))
  (is (eq (xor t nil nil) t))
  (is (eq (xnor nil nil) t))
  (is (eq (nand t t t) nil))
  (is (eq (nor nil nil) t))
  (is (eq (nor nil 1) nil)))

(deftest errors
  (flet ((fails (thunk text)
           (handler-case (progn (funcall thunk) nil)
             (geheimnis-error (e) (search text (geheimnis-error-message e))))))
    (is (fails (lambda () (compile-netlist (program (defun main (a) (frob a))))) "frob"))
    (is (fails (lambda () (simulate *full-adder* '(t))) "3 input"))
    (is (fails (lambda () (compile-netlist (program (defun main (a) :key)))) "Keyword"))
    (is (fails (lambda () (compile-netlist (program (defun main (a) #\a)))) "cannot be compiled"))))

(deftest rule110
  (let ((cts (asdf:system-relative-pathname "geheimnis" "examples/cook-chaotic.cts")))
    (is (stringp (compile-rule110 cts)))
    (is (search "x = " (compile-rule110 cts :format :rle)))))

(deftest version
  (is (stringp (library-version))))
