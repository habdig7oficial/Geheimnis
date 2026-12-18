;; Copyright (C) 2026 Mateus Felipe da Silveira Vieira
;; SPDX-License-Identifier: AGPL-3.0-or-later

;;;; Lists and higher-order functions.
;; expect: 4 => ((1 4 9 16) 30)
;; expect: 0 => (NIL 0)
(defun range (a b)
  (if (> a b)
      nil
      (cons a (range (1+ a) b))))

(defun sum (xs)
  (if (null xs) 0 (reduce #'+ xs)))

(defun main (n)
  (let ((squares (mapcar (lambda (x) (* x x)) (range 1 n))))
    (list squares (sum squares))))
