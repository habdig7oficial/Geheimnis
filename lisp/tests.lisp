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
  (let ((r (evaluate (program (defun f (x) (cons x '(a 2)))
                              (defun main () (f nil)))
                     '(t) :entry 'f)))
    (is (and (eq (first r) t) (string= (symbol-name (second r)) "A") (eql (third r) 2))))
  (let ((r (evaluate (program (defun main () (list 'sym (make-list 2 :initial-element #\x)))) '())))
    (is (equal (symbol-name (first r)) "SYM"))
    (is (equal (second r) '(#\x #\x)))))

(deftest real-common-lisp
  ;; Standard CL builds circuits: make-list, loop, keywords, labels, macros.
  (let ((p (program
             (defmacro both (a b) `(and ,a ,b))
             (defun parity (bits &key (initial nil))
               (reduce #'xor bits :initial-value initial))
             (defun main (a b c d)
               (declare (outputs par all some2))
               (let ((bits (list a b c d)))
                 (labels ((count-pairs (xs)
                            (loop for (x y) on xs while y collect (both x y))))
                   (list (parity bits)
                         (every #'identity bits)
                         (some #'identity (count-pairs bits)))))))))
    (multiple-value-bind (ok rows) (check p)
      (is ok)
      (dolist (row rows)
        (destructuring-bind (in got want) row
          (declare (ignore got))
          (let ((ones (count t in)))
            (is (equal (first want) (oddp ones)) (format nil "parity ~S" in))
            (is (equal (second want) (= ones 4)) (format nil "every ~S" in))))))
    (is (equal (getf (compile-netlist (program (defun main (a) (make-list 3 :initial-element (not a)))))
                     :outputs)
               '("out0" "out1" "out2")))))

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
    (is (fails (lambda () (compile-netlist (program (defun main (a) (frob a))))) "FROB"))
    (is (fails (lambda () (simulate *full-adder* '(t))) "3 input"))
    (is (fails (lambda () (compile-netlist (program (defun main (a) (if a 1 2))))) "cannot be combined"))
    (is (fails (lambda () (compile-netlist (program (defun main (a) a)) :entry 'nope)) "no DEFUN"))
    (is (fails (lambda () (compile-netlist "(defun main (a) (car a")) "not closed"))))

(deftest rule110
  (let ((cts (asdf:system-relative-pathname "geheimnis" "examples/cook-chaotic.cts")))
    (is (stringp (compile-rule110 cts)))
    (is (search "x = " (compile-rule110 cts :format :rle)))))

(deftest version
  (is (stringp (library-version))))
