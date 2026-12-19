;; Copyright (C) 2026 Mateus Felipe da Silveira Vieira
;; SPDX-License-Identifier: AGPL-3.0-or-later

;;;; A clock you can ask: it counts every tick, whether or not anyone is
;;;; typing, and answers each key with the count, as a hex digit. Polling in
;;;; a loop is the whole program: no tick ever waits for the terminal.
;;;;   geheimnis machine run examples/lisp/counter.lisp --netlist --trace
;; expect-io: abc => 012
(defun pick (index table)
  "The entry of TABLE (integers) at INDEX, a list of bits, least significant
first. An INDEX made of circuit wires builds a multiplexer tree."
  (if (null index)
      (bits (first table) 8)
      (if (first index)
          (pick (rest index) (loop for x in (rest table) by #'cddr collect x))
          (pick (rest index) (loop for x in table by #'cddr collect x)))))

(defun hex-digit (n)
  "The ASCII hex digit of the 4-bit number N."
  (pick n (map 'list #'char-code "0123456789abcdef")))

(defmachine main ((count 4))
  (if in-valid
      (tick :count (increment count) :take t :out (hex-digit count))
      (tick :count (increment count))))
