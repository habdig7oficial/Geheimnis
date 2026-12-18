;; Copyright (C) 2026 Mateus Felipe da Silveira Vieira
;; SPDX-License-Identifier: AGPL-3.0-or-later

;;;; &rest collects arguments into a list; subseq slices it.
;; expect: t t nil nil => (T T)
;; expect: t nil t t => (T NIL)
;; expect: nil nil t t => (NIL NIL)
(defun all-of (&rest bits)
  (reduce (lambda (a b) (and a b)) bits))

(defun any-of (&rest bits)
  (reduce (lambda (a b) (or a b)) bits))

(defun pairs (xs)
  "All 2-element combinations of XS."
  (if (null xs)
      nil
      (append (mapcar (lambda (y) (list (first xs) y)) (rest xs))
              (pairs (rest xs)))))

(defun majority (a b c)
  (declare (outputs m))
  (apply #'any-of (mapcar (lambda (p) (apply #'all-of p))
                          (pairs (list a b c)))))

(defun main (a b c d)
  (declare (outputs maj3 first-two))
  (let ((bits (list a b c d)))
    (list (apply #'majority (subseq bits 0 3))
          (apply #'all-of (subseq bits 0 2)))))
