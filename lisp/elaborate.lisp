;;;; Geheimnis: a compiler from Lisp to esoteric platforms (Rule 110, Game of Life).
;;;; Copyright (C) 2026 Mateus Felipe da Silveira Vieira
;;;;
;;;; This program is free software: you can redistribute it and/or modify
;;;; it under the terms of the GNU Affero General Public License as published by
;;;; the Free Software Foundation, either version 3 of the License, or
;;;; (at your option) any later version.
;;;;
;;;; This program is distributed in the hope that it will be useful,
;;;; but WITHOUT ANY WARRANTY; without even the implied warranty of
;;;; MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
;;;; GNU Affero General Public License for more details.
;;;;
;;;; You should have received a copy of the GNU Affero General Public License
;;;; along with this program.  If not, see <https://www.gnu.org/licenses/>.
;;;;
;;;; SPDX-License-Identifier: AGPL-3.0-or-later

;;;; Common Lisp -> circuit.
;;;;
;;;; A Geheimnis program is ordinary Common Lisp, run by a real Lisp (ECL in
;;;; the browser, ECL or SBCL natively). To turn a function into a circuit we
;;;; call it with *wires* (circuit inputs) instead of T and NIL. The language
;;;; package GEHEIMNIS-LISP is CL with a few operators replaced so that a wire
;;;; builds gates: IF and the forms made of it (WHEN UNLESS COND AND OR),
;;;; NOT/NULL, EVERY/SOME/NOTANY/NOTEVERY, and the gates XOR NAND NOR XNOR.
;;;; When an IF's test is a wire, both branches run and their results are
;;;; combined with multiplexers. On T and NIL everything is plain CL.
;;;;
;;;; Everything else is standard: MAKE-LIST, LOOP, MAPCAR, macros... Code
;;;; outside the program (CL's own functions) decides with CL:IF, to which a
;;;; wire is simply true: (remove nil wires) keeps every wire. Decide on
;;;; wires with the operators above.
;;;;
;;;; The result is a netlist in the text format of gh-netlist, with comment
;;;; lines "#@ ..." saying which defun built each gate (for the web UI).
;;;;
;;;; This file is self-contained portable CL: the command-line tool and the
;;;; browser load it as is, and the ASDF system "geheimnis" includes it.

(defpackage #:geheimnis-circuit
  (:use #:cl)
  (:documentation "Elaborating Common Lisp programs into circuits.")
  (:export #:wire #:wire-p #:circuit-error
           #:read-program #:program-functions #:elaborate #:evaluate
           #:serve #:main
           #:*max-depth* #:*rest-inputs*))

;; The language package: CL with IF, WHEN, UNLESS, COND, AND, OR, NOT, NULL,
;; EVERY, SOME, NOTANY, NOTEVERY and DEFUN replaced, plus the gates XOR,
;; NAND, NOR, XNOR and the OUTPUTS declaration. Made by hand rather than with
;; DEFPACKAGE, which would object to the CL symbols exported below when
;; this file is compiled and then loaded.
(eval-when (:compile-toplevel :load-toplevel :execute)
  (unless (find-package '#:geheimnis-lisp)
    (let ((p (make-package '#:geheimnis-lisp :use '(#:cl)))
          (own '("IF" "WHEN" "UNLESS" "COND" "AND" "OR" "NOT" "NULL"
                 "EVERY" "SOME" "NOTANY" "NOTEVERY" "DEFUN")))
      (shadow own p)
      (dolist (name (append own '("XOR" "NAND" "NOR" "XNOR" "OUTPUTS"
                                  ;; Machines: see DEFMACHINE.
                                  "DEFMACHINE" "TICK" "IN" "IN-PORT" "IN-VALID"
                                  "BITS" "INCREMENT" "BITS=")))
        (export (list (intern name p)) p))
      ;; Everything else in CL is part of the language too.
      (do-external-symbols (s '#:cl)
        (export (list (find-symbol (symbol-name s) p)) p))
      (setf (documentation p t)
            "The Geheimnis language: Common Lisp in which decisions on circuit wires
build gates."))))

(in-package #:geheimnis-circuit)

;;; ---- Wires and gates --------------------------------------------------------

(defstruct (wire (:constructor make-wire (id)) (:copier nil))
  (id 0 :type fixnum :read-only t))

(defmethod print-object ((w wire) stream)
  (format stream "#<WIRE ~D>" (wire-id w)))

(defstruct (circuit (:constructor make-circuit ()))
  ;; Per wire id: its gate, (:input i) (:not a) (:and a b) (:or a b) (:xor a b)
  ;; over wire ids; the wire object; the defun that built it; every defun
  ;; that was running then.
  (gates (make-array 64 :adjustable t :fill-pointer 0))
  (wires (make-array 64 :adjustable t :fill-pointer 0))
  (origin (make-array 64 :adjustable t :fill-pointer 0))
  (within (make-array 64 :adjustable t :fill-pointer 0))
  (index (make-hash-table :test 'equal)))

(defvar *circuit* nil "The circuit being built.")
(defvar *chain* '() "Names of the defuns running, innermost first.")
(defvar *depth* 0)
(defparameter *max-depth* 10000
  "Deepest nesting of defun calls allowed while elaborating: a recursion whose
end depends on a circuit input never ends.")
(defparameter *rest-inputs* 2 "Inputs given to an entry function's &rest list.")

(define-condition circuit-error (simple-error) ()
  (:documentation "A program that cannot become a circuit."))

(defun fail (control &rest args)
  (error 'circuit-error :format-control control :format-arguments args))

(defun gate-of (w) (aref (circuit-gates *circuit*) (wire-id w)))
(defun wire-at (id) (aref (circuit-wires *circuit*) id))

(defun node (gate)
  "The wire computing GATE, shared with an identical gate built before."
  (let ((c *circuit*)
        (gate (if (member (first gate) '(:and :or :xor))
                  (list (first gate) (min (second gate) (third gate)) (max (second gate) (third gate)))
                  gate)))
    (or (gethash gate (circuit-index c))
        (let ((w (make-wire (fill-pointer (circuit-gates c)))))
          (vector-push-extend gate (circuit-gates c))
          (vector-push-extend w (circuit-wires c))
          (vector-push-extend (first *chain*) (circuit-origin c))
          (vector-push-extend (remove-duplicates *chain* :test #'string=) (circuit-within c))
          (setf (gethash gate (circuit-index c)) w)))))

(defun bitp (v) (or (eq v t) (null v) (wire-p v)))

(defun truth (v)
  "V as a bit: a wire, or T/NIL by Lisp truth."
  (cond ((wire-p v) v) (v t) (t nil)))

(defun complementary-p (a b)
  (or (equal (gate-of a) (list :not (wire-id b)))
      (equal (gate-of b) (list :not (wire-id a)))))

(defun gate-not (a)
  (cond ((not (wire-p a)) (not a))
        ((eq (first (gate-of a)) :not) (wire-at (second (gate-of a))))
        (t (node (list :not (wire-id a))))))

(defun gate-and (a b)
  (cond ((or (null a) (null b)) nil)
        ((not (wire-p a)) b)
        ((not (wire-p b)) a)
        ((eq a b) a)
        ((complementary-p a b) nil)
        (t (node (list :and (wire-id a) (wire-id b))))))

(defun gate-or (a b)
  (cond ((or (eq a t) (eq b t)) t)
        ((null a) b)
        ((null b) a)
        ((eq a b) a)
        ((complementary-p a b) t)
        (t (node (list :or (wire-id a) (wire-id b))))))

(defun gate-xor (a b)
  (cond ((not (wire-p a)) (if a (gate-not b) b))
        ((not (wire-p b)) (if b (gate-not a) a))
        ((eq a b) nil)
        ((complementary-p a b) t)
        (t (node (list :xor (wire-id a) (wire-id b))))))

(defun gate-mux (c th el)
  "If wire C then TH else EL, all bits."
  (cond ((not (wire-p c)) (if c th el))
        ((eq th el) th)
        ((and (eq th t) (null el)) c)
        ((and (null th) (eq el t)) (gate-not c))
        ((null th) (gate-and (gate-not c) el))
        ((eq th t) (gate-or c el))
        ((null el) (gate-and c th))
        ((eq el t) (gate-or (gate-not c) th))
        ((eq th c) (gate-or c el))
        ((eq el c) (gate-and c th))
        (t (gate-or (gate-and c th) (gate-and (gate-not c) el)))))

(defun merge-values (c a b form)
  "The value of a FORM whose choice between A and B is made by wire C."
  (cond ((and (bitp a) (bitp b)) (gate-mux c a b))
        ((and (consp a) (consp b))
         (cons (merge-values c (car a) (car b) form) (merge-values c (cdr a) (cdr b) form)))
        ((eql a b) a)
        (t (fail "this ~A depends on a circuit input, but its results ~S and ~S cannot be combined: ~
                  both must be bits (T, NIL or circuit values), or lists of the same length"
                 form a b))))

;;; ---- The language -------------------------------------------------------------

(defmacro geheimnis-lisp:if (test then &optional else)
  "CL's IF; when TEST is a circuit wire, both branches run and are multiplexed."
  ;; Each branch appears once and runs inline, without a closure: deep
  ;; recursion through IF costs no extra calls (the browser's stack is short).
  (let ((c (gensym "TEST")) (w (gensym "WIRE")) (a (gensym "THEN")) (b (gensym "ELSE")))
    `(let* ((,c ,test)
            (,w (wire-p ,c))
            (,a (if (or ,w ,c) (multiple-value-list ,then) nil))
            (,b (if (or ,w (not ,c)) (multiple-value-list ,else) nil)))
       (if ,w
           (merge-values ,c (first ,a) (first ,b) "IF")
           (values-list (if ,c ,a ,b))))))

(defmacro geheimnis-lisp:when (test &body body)
  `(geheimnis-lisp:if ,test (progn ,@body) nil))

(defmacro geheimnis-lisp:unless (test &body body)
  `(geheimnis-lisp:if ,test nil (progn ,@body)))

(defmacro geheimnis-lisp:and (&rest forms)
  (cond ((null forms) t)
        ((null (rest forms)) (first forms))
        (t `(geheimnis-lisp:if ,(first forms) (geheimnis-lisp:and ,@(rest forms)) nil))))

(defmacro geheimnis-lisp:or (&rest forms)
  (cond ((null forms) nil)
        ((null (rest forms)) (first forms))
        (t (let ((x (gensym "OR")))
             `(let ((,x ,(first forms)))
                (geheimnis-lisp:if ,x ,x (geheimnis-lisp:or ,@(rest forms))))))))

(defmacro geheimnis-lisp:cond (&rest clauses)
  (if (null clauses)
      nil
      (destructuring-bind (test &rest body) (first clauses)
        (if body
            `(geheimnis-lisp:if ,test (progn ,@body) (geheimnis-lisp:cond ,@(rest clauses)))
            `(geheimnis-lisp:or ,test (geheimnis-lisp:cond ,@(rest clauses)))))))

;; AND, OR, NOT and NULL still name types: (or null integer).
(deftype geheimnis-lisp:and (&rest types) `(and ,@types))
(deftype geheimnis-lisp:or (&rest types) `(or ,@types))
(deftype geheimnis-lisp:not (type) `(not ,type))
(deftype geheimnis-lisp:null () 'null)

(defun geheimnis-lisp:not (x)
  "CL's NOT; on a circuit wire, a NOT gate."
  (if (wire-p x) (gate-not x) (not x)))

(setf (fdefinition 'geheimnis-lisp:null) #'geheimnis-lisp:not)

(defun fold-gate (name op bits)
  (when (< (length bits) 2)
    (fail "~A takes at least 2 arguments, got ~D" name (length bits)))
  (reduce op (mapcar #'truth bits)))

(defun geheimnis-lisp:xor (a b &rest more)
  "True when an odd number of the arguments are true. A gate on wires."
  (fold-gate "XOR" #'gate-xor (list* a b more)))

(defun geheimnis-lisp:xnor (a b &rest more)
  "NOT XOR. A gate on wires."
  (gate-not (fold-gate "XNOR" #'gate-xor (list* a b more))))

(defun geheimnis-lisp:nand (a b &rest more)
  "NOT AND. A gate on wires."
  (gate-not (fold-gate "NAND" #'gate-and (list* a b more))))

(defun geheimnis-lisp:nor (a b &rest more)
  "NOT OR. A gate on wires."
  (gate-not (fold-gate "NOR" #'gate-or (list* a b more))))

(defun tuples (sequences)
  "The argument lists a mapping function applies its predicate to."
  (let ((lists (mapcar (lambda (s) (coerce s 'list)) sequences)))
    (loop while (every #'consp lists)
          collect (mapcar #'car lists)
          do (setf lists (mapcar #'cdr lists)))))

(defun geheimnis-lisp:some (predicate sequence &rest more)
  "CL's SOME, where a predicate may answer with a circuit wire."
  (labels ((walk (ts)
             (if (null ts)
                 nil
                 (let ((r (apply predicate (first ts))))
                   (cond ((wire-p r) (merge-values r r (walk (rest ts)) "SOME"))
                         (r r)
                         (t (walk (rest ts))))))))
    (walk (tuples (cons sequence more)))))

(defun geheimnis-lisp:every (predicate sequence &rest more)
  "CL's EVERY, where a predicate may answer with a circuit wire."
  (labels ((walk (ts)
             (if (null ts)
                 t
                 (let ((r (apply predicate (first ts))))
                   (cond ((wire-p r) (merge-values r (walk (rest ts)) nil "EVERY"))
                         (r (walk (rest ts)))
                         (t nil))))))
    (walk (tuples (cons sequence more)))))

(defun geheimnis-lisp:notany (predicate sequence &rest more)
  (geheimnis-lisp:not (apply #'geheimnis-lisp:some predicate sequence more)))

(defun geheimnis-lisp:notevery (predicate sequence &rest more)
  (geheimnis-lisp:not (apply #'geheimnis-lisp:every predicate sequence more)))

(declaim (declaration geheimnis-lisp:outputs))

;;; ---- DEFUN: which function built which gate -------------------------------------

(defvar *defuns* nil
  "While a program loads: its DEFUNs, newest first, as (name lambda-list outputs).")

(defun function-label (name)
  (substitute #\_ #\Space (string-downcase (if (symbolp name) (symbol-name name) (princ-to-string name)))))

(defun check-depth (name)
  (when (> *depth* *max-depth*)
    (fail "calls nest more than ~D deep, in ~A: does a recursion end only on a circuit input? ~
           Circuits are finite, so recursion must end on values known while compiling"
          *max-depth* name)))

(defun split-body (body)
  "Declarations (and docstring) of a DEFUN body, the OUTPUTS names, and the forms."
  (let ((head '()) (outputs nil))
    (loop
      (cond ((and (stringp (first body)) (rest body)) (push (pop body) head))
            ((and (consp (first body)) (eq (first (first body)) 'declare))
             (let ((d (pop body)))
               (dolist (spec (rest d))
                 (when (and (consp spec) (eq (first spec) 'geheimnis-lisp:outputs))
                   (setf outputs (rest spec))))
               (push d head)))
            (t (return (values (nreverse head) outputs body)))))))

(defmacro geheimnis-lisp:defun (name lambda-list &body body)
  "CL's DEFUN; also records the function, its parameters and outputs, and
attributes the gates its calls build to it."
  (multiple-value-bind (head outputs forms) (split-body body)
    (let ((block-name (if (consp name) (second name) name)))
      `(progn
         (note-defun ',name ',lambda-list ',outputs)
         (defun ,name ,lambda-list
           ,@head
           (let ((*chain* (cons ,(function-label name) *chain*))
                 (*depth* (1+ *depth*)))
             (check-depth ,(function-label name))
             (block ,block-name ,@forms)))))))

(defun note-defun (name lambda-list outputs)
  (setf *defuns* (cons (list name lambda-list outputs)
                       (remove name *defuns* :key #'first :test #'equal))))

;;; ---- DEFMACHINE: a computer that runs tick after tick ---------------------------
;;;
;;; A machine is a step function. Each tick it sees its registers (lists of
;;; bits, least significant first) and the I/O bus, and returns, through
;;; TICK, the registers' next values and what to do on the bus:
;;;
;;;   IN        the byte at the head of the input queue (8 bits)
;;;   IN-PORT   the port it came from (4 bits; the terminal is port 0)
;;;   IN-VALID  whether there is one
;;;   (TICK :reg value ... :take bit :out byte :out-port port)
;;;             registers not given keep their values; :TAKE pops the
;;;             input queue; :OUT sends a byte (to port 0 unless :OUT-PORT)
;;;
;;; Nothing waits: a machine with no input simply runs another tick, so it
;;; polls IN-VALID and does other work meanwhile. The Life computer keeps
;;; the registers and the queues (crates/gh-fpga); the step function is an
;;; ordinary circuit, with inputs <reg>0.., in0..7, in_port0..3, in_valid
;;; and outputs next_<reg>0.., out0..7, out_port0..3, out_valid, take.

(defconstant +register-bits+ 48
  "Register bits the Life computer holds.")

(defun bit-list (value width what)
  "VALUE (a list of WIDTH bits, an integer, or one bit when WIDTH is 1) as a list of bits."
  (cond ((integerp value) (loop for i below width collect (logbitp i value)))
        ((and (= width 1) (bitp value) (not (consp value))) (list value))
        ((and (listp value) (= (length value) width) (every #'bitp value)) value)
        (t (fail "~A must be ~D bit~:P (a list, least significant first, or an integer), got ~S"
                 what width value))))

(defun machine-bits (registers take out out-p out-port)
  (unless (bitp take) (fail ":TAKE must be a bit, got ~S" take))
  (append (loop for (var value width) in registers
                append (bit-list value width (format nil "register ~(~A~)" var)))
          (bit-list (if out-p out 0) 8 ":OUT")
          (bit-list out-port 4 ":OUT-PORT")
          (list (and out-p t) take)))

(defmacro geheimnis-lisp:defmachine (name registers &body body)
  "Define the machine NAME: REGISTERS are (var bits [initial]) (or just var:
one bit, initially 0); BODY computes one tick and returns (TICK ...)."
  (let* ((regs (mapcar (lambda (r)
                         (destructuring-bind (var &optional (width 1) (initial 0)) (if (consp r) r (list r))
                           (unless (and (symbolp var) (typep width '(integer 1)) (integerp initial))
                             (fail "a register is (name bits [initial]), not ~S" r))
                           (list var width initial)))
                       registers))
         (package *package*)
         (params (loop for (var width) in regs
                       collect (loop for i below width
                                     collect (intern (format nil "~A~D" (symbol-name var) i) package))))
         (ins (loop for i below 8 collect (intern (format nil "IN~D" i) package)))
         (ports (loop for i below 4 collect (intern (format nil "IN-PORT~D" i) package)))
         (outputs (append (loop for (var width) in regs
                                append (loop for i below width collect (format nil "NEXT-~A~D" (symbol-name var) i)))
                          (loop for i below 8 collect (format nil "OUT~D" i))
                          (loop for i below 4 collect (format nil "OUT-PORT~D" i))
                          (list "OUT-VALID" "TAKE"))))
    (when (> (reduce #'+ regs :key #'second) +register-bits+)
      (fail "machine ~(~A~) has ~D register bits; the Life computer holds ~D"
            name (reduce #'+ regs :key #'second) +register-bits+))
    `(progn
       (setf (get ',name 'machine) ',regs)
       (geheimnis-lisp:defun ,name (,@(reduce #'append params) ,@ins ,@ports geheimnis-lisp:in-valid)
         (declare (geheimnis-lisp:outputs ,@outputs))
         (let (,@(loop for (var) in regs for ps in params collect `(,var (list ,@ps)))
               (geheimnis-lisp:in (list ,@ins))
               (geheimnis-lisp:in-port (list ,@ports)))
           (declare (ignorable ,@(mapcar #'first regs) geheimnis-lisp:in geheimnis-lisp:in-port))
           (flet ((geheimnis-lisp:tick (&key ,@(loop for (var) in regs collect `(,var ,var))
                                             (take nil) (out nil out-p) (out-port 0))
                    (machine-bits (list ,@(loop for (var width) in regs collect `(list ',var ,var ,width)))
                                  take out out-p out-port)))
             ,@body))))))

(defun geheimnis-lisp:bits (n width)
  "The integer N as WIDTH bits, least significant first."
  (loop for i below width collect (logbitp i n)))

(defun geheimnis-lisp:increment (bits)
  "BITS (least significant first) plus one, wrapping around."
  (let ((carry t))
    (loop for b in bits
          collect (prog1 (geheimnis-lisp:xor b carry)
                    (setf carry (geheimnis-lisp:and b carry))))))

(defun geheimnis-lisp:bits= (a b)
  "Whether the bit lists A and B are equal (B may be an integer)."
  (let ((b (if (integerp b) (geheimnis-lisp:bits b (length a)) b)))
    (geheimnis-lisp:every #'geheimnis-lisp:xnor a b)))

;;; ---- Reading a program ------------------------------------------------------------

(defstruct program package defuns)

(defun line-and-column (text position)
  (let ((line 1) (column 1))
    (loop for i below (min position (length text))
          do (if (char= (char text i) #\Newline)
                 (setf line (1+ line) column 1)
                 (incf column)))
    (values line column)))

(defun read-program (text)
  "Load the program TEXT (Common Lisp source) into a fresh package that uses
GEHEIMNIS-LISP. Returns a PROGRAM."
  (let ((old (find-package "GEHEIMNIS-PROGRAM")))
    (when old (delete-package old)))
  (let* ((package (make-package "GEHEIMNIS-PROGRAM" :use '("GEHEIMNIS-LISP")))
         (*package* package)
         (*defuns* '()))
    (with-input-from-string (s text)
      (loop
        (let* ((start (file-position s))
               (form (handler-case (read s nil s)
                       (reader-error (e)
                         (multiple-value-bind (line column) (line-and-column text (or (file-position s) start))
                           (fail "line ~D, column ~D: ~A" line column e)))
                       (end-of-file ()
                         (multiple-value-bind (line column) (line-and-column text start)
                           (fail "line ~D, column ~D: this form is not closed (a missing parenthesis?)" line column))))))
          (when (eq form s) (return))
          (handler-bind ((warning #'muffle-warning))
            (eval form)))))
    (make-program :package package :defuns (reverse *defuns*))))

(defun program-functions (program)
  "Labels of the program's DEFUNs, in source order."
  (mapcar (lambda (d) (function-label (first d))) (program-defuns program)))

(defun find-defun (program entry)
  (let ((name (if (stringp entry)
                  (find-symbol (string-upcase entry) (program-package program))
                  entry)))
    (or (find name (program-defuns program) :key #'first)
        (fail "no DEFUN named ~A in the program" (string-downcase (string entry))))))

;;; ---- Elaborating ------------------------------------------------------------------

(defvar *machine* nil
  "While elaborating a DEFMACHINE: its registers, as (var width initial).")

(defun signal-name (s)
  "A netlist signal name for S: letters, digits and _."
  (let ((out (map 'string (lambda (c) (if (and (< (char-code c) 128) (alphanumericp c)) c #\_))
                  (string-downcase (string s)))))
    (if (or (zerop (length out)) (digit-char-p (char out 0)))
        (concatenate 'string "_" out)
        out)))

(defun entry-inputs (lambda-list)
  "Input names for an entry function's parameters, and how to call it with
a list of input wires: (values names (lambda (wires) arguments))."
  (let ((names '()) (part :required) (keys '()) (positional 0) (rest nil))
    (dolist (p lambda-list)
      (case p
        ((&optional &rest &key) (setf part p))
        (&aux (setf part :aux))
        (&allow-other-keys)
        ((&body) (setf part '&rest))
        (t (let ((var (if (consp p) (first p) p)))
             (ecase part
               ((:required &optional) (push (signal-name var) names) (incf positional))
               (&rest (setf rest var)
                (dotimes (i *rest-inputs*)
                  (push (signal-name (format nil "~A~D" (symbol-name var) i)) names)))
               (&key (let* ((key (if (consp var) (first var) (intern (symbol-name var) :keyword)))
                            (var (if (consp var) (second var) var)))
                       (push (signal-name var) names)
                       (push key keys)))
               (:aux))))))
    (when (and rest keys)
      (fail "an entry function cannot take both &rest and &key parameters"))
    (setf keys (nreverse keys))
    (values (nreverse names)
            (lambda (wires)
              (append (subseq wires 0 (- (length wires) (length keys)))
                      (loop for k in keys
                            for w in (nthcdr (- (length wires) (length keys)) wires)
                            append (list k w)))))))

(defun result-bits (value entry)
  (flet ((bad () (fail "~A must return a bit or a list of bits to be a circuit, got ~S. ~
                        Bits are T, NIL or values computed from the inputs with logic"
                       entry value)))
    (cond ((bitp value) (if (consp value) (bad) (list value)))
          ((and (listp value) (null (cdr (last value))) (every #'bitp value)) value)
          (t (bad)))))

(defun elaborate (program &optional (entry "main"))
  "Compile ENTRY (a DEFUN of PROGRAM) to a netlist, as text: its parameters
are the inputs and its result the outputs."
  (destructuring-bind (name lambda-list outputs) (find-defun program entry)
    (let ((label (function-label name))
          (*circuit* (make-circuit))
          (*chain* '())
          (*depth* 0)
          (*machine* (get name 'machine)))
      (multiple-value-bind (input-names arguments) (entry-inputs lambda-list)
        (let* ((inputs (loop for i below (length input-names) collect (node (list :input i))))
               (value (apply name (funcall arguments inputs)))
               (outs (result-bits value label))
               (output-names (cond (outputs
                                    (unless (= (length outputs) (length outs))
                                      (fail "~D output name~:P declared, but ~A returns ~D bit~:P"
                                            (length outputs) label (length outs)))
                                    (mapcar #'signal-name outputs))
                                   ((= 1 (length outs)) (list "out"))
                                   (t (loop for i below (length outs) collect (format nil "out~D" i))))))
          (netlist-text program label input-names output-names outs))))))

(defun netlist-text (program entry input-names output-names outs)
  (let* ((c *circuit*)
         (gates (circuit-gates c))
         (n (length gates))
         (live (make-array n :initial-element nil))
         (names (make-array n :initial-element nil))
         (taken (make-hash-table :test 'equal))
         (output-defs '()))
    (dolist (s (append input-names output-names))
      (when (gethash s taken)
        (fail "signal name ~A is used twice (inputs and outputs need distinct names)" s))
      (setf (gethash s taken) t))
    ;; Gates reachable from the outputs.
    (let ((todo (loop for b in outs when (wire-p b) collect (wire-id b))))
      (loop while todo
            do (let ((w (pop todo)))
                 (unless (aref live w)
                   (setf (aref live w) t)
                   (dolist (a (rest (aref gates w)))
                     (unless (eq (first (aref gates w)) :input) (push a todo)))))))
    ;; Names: inputs, then an output's own gate, then n1 n2 ...
    (loop for w below n
          when (eq (first (aref gates w)) :input)
            do (setf (aref names w) (nth (second (aref gates w)) input-names)))
    (loop for name in output-names
          for b in outs
          do (if (and (wire-p b) (null (aref names (wire-id b))))
                 (setf (aref names (wire-id b)) name)
                 (push (cons name b) output-defs)))
    (let ((k 0))
      (loop for w below n
            when (and (aref live w) (null (aref names w)))
              do (setf (aref names w)
                       (loop (let ((s (format nil "n~D" (incf k))))
                               (unless (gethash s taken)
                                 (setf (gethash s taken) t)
                                 (return s)))))))
    (with-output-to-string (o)
      (format o "# netlist of ~A, elaborated by Geheimnis~%" entry)
      (format o "#@ entry ~A~%#@ functions~{ ~A~}~%" entry (program-functions program))
      (loop for (var width initial) in *machine*
            do (format o "#@ register ~A ~D ~D~%" (signal-name var) width initial))
      (format o "input~{ ~A~}~%" input-names)
      (flet ((operand (b) (cond ((wire-p b) (aref names (wire-id b))) (b "1") (t "0"))))
        (loop for w below n
              for g = (aref gates w)
              when (and (aref live w) (not (eq (first g) :input)))
                do (let ((name (aref names w)))
                     (format o "~A = ~(~A~)~{ ~A~}~%" name (first g)
                             (mapcar (lambda (id) (aref names id)) (rest g)))
                     (let ((origin (aref (circuit-origin c) w))
                           (within (aref (circuit-within c) w)))
                       (when origin (format o "#@ owner ~A ~A~%" name origin))
                       (format o "#@ within ~A~{ ~A~}~%" name
                               (if (member entry within :test #'string=) within (append within (list entry)))))))
        (dolist (d (reverse output-defs))
          (format o "~A = buf ~A~%" (car d) (operand (cdr d)))))
      (dolist (s input-names) (format o "#@ owner ~A inputs~%" s))
      (format o "output~{ ~A~}~%" output-names))))

;;; ---- Running ----------------------------------------------------------------------

(defun evaluate (program arguments &optional (entry "main"))
  "Call ENTRY with ARGUMENTS as ordinary Lisp, without building a circuit."
  (let ((*circuit* nil) (*chain* '()) (*depth* 0))
    (apply (first (find-defun program entry)) arguments)))

(defun parse-argument (word)
  (let ((w (string-downcase word)))
    (cond ((string= w "t") t)
          ((string= w "nil") nil)
          (t (handler-case (parse-integer w)
               (error () (fail "argument ~S is not an integer, t or nil" word)))))))

(defun serve (request)
  "Answer a REQUEST (a string) from the command-line tool or the browser:
  netlist <entry>\\n<program>          -> the netlist text
  run <entry> <arg>...\\n<program>     -> the value, printed
  functions\\n<program>                -> the DEFUN labels, one per line
The answer starts with a line \"ok\" or \"error\"."
  (let* ((newline (or (position #\Newline request) (length request)))
         (words (let ((out '()) (start 0) (line (subseq request 0 newline)))
                  (loop for i from 0 to (length line)
                        do (when (or (= i (length line)) (char= (char line i) #\Space))
                             (when (> i start) (push (subseq line start i) out))
                             (setf start (1+ i))))
                  (nreverse out)))
         (text (subseq request (min (length request) (1+ newline)))))
    (handler-case
        (let* ((program (read-program text))
               (command (first words))
               (entry (or (second words) "main")))
          (format nil "ok~%~A"
                  (cond ((equal command "netlist") (elaborate program entry))
                        ((equal command "run")
                         (let ((*package* (program-package program)))
                           (prin1-to-string (evaluate program (mapcar #'parse-argument (cddr words)) entry))))
                        ((equal command "functions") (format nil "~{~A~%~}" (program-functions program)))
                        (t (fail "unknown request ~S" command)))))
      (serious-condition (e)
        (format nil "error~%~A"
                (if (typep e 'storage-condition)
                    "out of memory or stack: does a recursion end only on a circuit input?"
                    (handler-case (princ-to-string e)
                      (error () (format nil "~S" (type-of e))))))))))

(defun main ()
  "Script entry point: answer the request on standard input."
  (let ((request (with-output-to-string (o)
                   (loop for line = (read-line *standard-input* nil)
                         while line do (write-line line o)))))
    (write-string (serve request))
    (finish-output)))
