;; Copyright (C) 2026 Mateus Felipe da Silveira Vieira
;; SPDX-License-Identifier: AGPL-3.0-or-later

;;;; Church numerals: numbers as functions.
;; expect: 3 4 => (12 81)
(defparameter zero (lambda (f) (lambda (x) x)))

(defun succ (n)
  (lambda (f) (lambda (x) (funcall f (funcall (funcall n f) x)))))

(defun mul (m n) (lambda (f) (funcall m (funcall n f))))
(defun pow (m n) (funcall n m))

(defun church (k)
  (if (zerop k) zero (succ (church (1- k)))))

(defun to-int (n)
  (funcall (funcall n #'1+) 0))

(defun main (a b)
  (list (to-int (mul (church a) (church b)))
        (to-int (pow (church a) (church b)))))
