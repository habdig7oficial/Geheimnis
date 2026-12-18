;; Copyright (C) 2026 Mateus Felipe da Silveira Vieira
;; SPDX-License-Identifier: AGPL-3.0-or-later

;;;; A one-bit full adder. Inputs and outputs are bits: T or NIL.
;;;; Runs as Lisp, or compiles to a circuit:
;;;;   geheimnis build examples/lisp/full-adder.lisp --target life
;; expect: nil nil nil => (NIL NIL)
;; expect: t nil t => (NIL T)
;; expect: t t t => (T T)
(defun main (a b cin)
  (declare (outputs sum cout))
  (list (xor a b cin)
        (or (and a b)
            (and cin (xor a b)))))
