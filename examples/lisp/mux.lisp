;; Copyright (C) 2026 Mateus Felipe da Silveira Vieira
;; SPDX-License-Identifier: AGPL-3.0-or-later

;;;; A multiplexer: an `if` on a circuit input becomes gates.
;; expect: t t nil => T
;; expect: nil t nil => NIL
(defun main (sel a b)
  (declare (outputs out))
  (if sel a b))
