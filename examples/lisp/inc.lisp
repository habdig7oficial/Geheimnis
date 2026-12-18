;;;; The first end-to-end test program: increment.
;; expect: 41 => 42
(defun inc (n) (1+ n))
(defun main (n) (inc n))
