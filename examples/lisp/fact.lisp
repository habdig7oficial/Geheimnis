;; Copyright (C) 2026 Mateus Felipe da Silveira Vieira
;; SPDX-License-Identifier: AGPL-3.0-or-later

;;;; Factorial, recursive and with an accumulator (a tail call).
;; expect: 0 => 1
;; expect: 5 => 120
;; expect: 20 => 2432902008176640000
(defun fact (n)
  "N! by plain recursion."
  (if (zerop n)
      1
      (* n (fact (1- n)))))

(defun fact-iter (n acc)
  (if (zerop n)
      acc
      (fact-iter (1- n) (* acc n))))

(defun main (n)
  (let ((a (fact n))
        (b (fact-iter n 1)))
    (if (= a b) a 'mismatch)))
