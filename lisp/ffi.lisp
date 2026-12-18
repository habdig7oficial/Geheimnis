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

;;;; Loading the compiler (a Rust shared library) and calling it.
;;;; Every foreign function returns a string holding one Lisp form:
;;;; (:ok data) or (:error "message").

(in-package #:geheimnis)

#-sbcl
(error "The geheimnis system currently supports SBCL only (its bindings use SB-ALIEN).")

(define-condition geheimnis-error (error)
  ((message :initarg :message :reader geheimnis-error-message))
  (:report (lambda (c s) (write-string (geheimnis-error-message c) s)))
  (:documentation "The compiler rejected a program; the message points into the source."))

(eval-when (:compile-toplevel :load-toplevel :execute)
  (defvar *root* (asdf:system-source-directory "geheimnis")
    "The geheimnis-compiler source tree (where Cargo.toml is).")

  (defvar *library-path* nil
    "The compiler library loaded into this image.")

  (defun library-file-name ()
    #+darwin "libgeheimnis.dylib"
    #+(and unix (not darwin)) "libgeheimnis.so"
    #+win32 "geheimnis.dll")

  (defun build-library ()
    "Build the compiler library with cargo (quick when it is up to date)."
    (multiple-value-bind (out err code)
        (uiop:run-program '("cargo" "build" "--release" "--quiet" "-p" "gh-ffi")
                          :directory *root* :output :string :error-output :string
                          :ignore-error-status t)
      (declare (ignore out))
      (unless (zerop code)
        (error "Building the Geheimnis compiler with cargo failed (is cargo on the PATH? ~
                Or set GEHEIMNIS_LIBRARY to a prebuilt library):~%~A" err))))

  (defun load-library (&key (build t))
    "Load the compiler library: $GEHEIMNIS_LIBRARY if set, otherwise the one in
target/release, built (or brought up to date) first unless BUILD is NIL."
    (let ((path (or (uiop:getenv-pathname "GEHEIMNIS_LIBRARY")
                    (progn
                      (when build (build-library))
                      (merge-pathnames (concatenate 'string "target/release/" (library-file-name))
                                       *root*)))))
      (unless (probe-file path)
        (error "The Geheimnis compiler library ~A does not exist." path))
      (sb-alien:load-shared-object path)
      (setf *library-path* path)))

  (unless *library-path*
    (load-library)))

(defmacro define-compiler-function (lisp-name c-name &rest args)
  "Bind C function C-NAME, taking ARGS (names, or (name type)), returning an owned string."
  `(sb-alien:define-alien-routine (,c-name ,lisp-name) (* char)
     ,@(loop for a in args
             collect (if (consp a) a `(,a (sb-alien:c-string :external-format :utf-8))))))

(sb-alien:define-alien-routine ("gh_free" %free) sb-alien:void (p (* char)))
(define-compiler-function %version "gh_version")
(define-compiler-function %ast "gh_ast" src)
(define-compiler-function %eval "gh_eval" src entry args)
(define-compiler-function %netlist "gh_netlist" src entry)
(define-compiler-function %life "gh_life" src entry inputs)
(define-compiler-function %simulate "gh_simulate" src entry inputs)
(define-compiler-function %check "gh_check" src entry)
(define-compiler-function %rule110 "gh_rule110" cts (idle sb-alien:unsigned-int) format)

(defun answer (pointer)
  "Read the form returned by a compiler function, free it, and return its data
or signal GEHEIMNIS-ERROR."
  (let ((text (unwind-protect (sb-alien:cast pointer (sb-alien:c-string :external-format :utf-8))
                (%free pointer))))
    (destructuring-bind (status data)
        (with-standard-io-syntax
          (let ((*read-eval* nil)
                (*package* (find-package '#:geheimnis-data)))
            (read-from-string text)))
      (ecase status
        (:ok data)
        (:error (error 'geheimnis-error :message data))))))

(defun library-version ()
  "Version of the loaded compiler library."
  (answer (%version)))
