;; Copyright (C) 2026 Mateus Felipe da Silveira Vieira
;; SPDX-License-Identifier: AGPL-3.0-or-later

;;;; A machine that echoes what you type. It never waits for a key: when
;;;; nothing has arrived it counts ticks instead, so the computer keeps
;;;; running while it polls the terminal.
;;;;   geheimnis machine run examples/lisp/echo.lisp --netlist
;; expect-io: hi => hi
(defmachine main ((ticks 4))
  (if in-valid
      (tick :take t :out in)
      (tick :ticks (increment ticks))))
