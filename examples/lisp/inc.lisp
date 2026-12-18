;; Copyright (C) 2026 Mateus Felipe da Silveira Vieira
;; SPDX-License-Identifier: AGPL-3.0-or-later

;;;; The first end-to-end test program: increment.
;; expect: 41 => 42
(defun inc (n) (1+ n))
(defun main (n) (inc n))
