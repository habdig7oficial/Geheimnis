;;;; A multiplexer: an `if` on a circuit input becomes gates.
;; expect: t t nil => T
;; expect: nil t nil => NIL
(defun main (sel a b)
  (declare (outputs out))
  (if sel a b))
