/* Geheimnis: a compiler from Lisp to esoteric platforms (Rule 110, Game of Life).
 * Copyright (C) 2026 Mateus Felipe da Silveira Vieira
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU Affero General Public License as published by
 * the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU Affero General Public License for more details.
 *
 * You should have received a copy of the GNU Affero General Public License
 * along with this program.  If not, see <https://www.gnu.org/licenses/>.
 *
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

/* ECL (Embeddable Common Lisp) in the browser: the Lisp that runs Geheimnis
 * programs in the web UI. Built with Emscripten against ECL's static
 * libraries by ecl/build.sh. JavaScript calls:
 *
 *   gh_boot()           start ECL; 0 on success
 *   gh_load(source)     load Lisp source text (the elaborator, lisp/elaborate.lisp)
 *   gh_serve(request)   answer a request with geheimnis-circuit:serve
 *
 * Strings are UTF-8; gh_load and gh_serve return a string allocated with
 * malloc that the caller frees. Each answer starts with a line "ok" or
 * "error". */

#include <ecl/ecl.h>
#include <emscripten/emscripten.h>
#include <stdlib.h>
#include <string.h>

/* The wasm stack (-sSTACK_SIZE) and how much of it ECL is told it has: the
 * rest is headroom for signalling a stack overflow as a Lisp error. ECL's
 * interpreter at -O0 with pointer spilling takes ~16 KB per Lisp call. */
#ifndef GH_ECL_C_STACK
#define GH_ECL_C_STACK (48L * 1024 * 1024)
#endif


static cl_object loader = ECL_NIL; /* (lambda (text) ...) loading source text */
static cl_object server = ECL_NIL; /* (lambda (request) ...) answering a request */
static cl_object decoder = ECL_NIL; /* UTF-8 octets -> string */
static cl_object encoder = ECL_NIL; /* string -> UTF-8 octets */

/* TEXT's bytes as a Lisp (unsigned-byte 8) vector. */
static cl_object octets(const char *text) {
    size_t n = strlen(text);
    cl_object v = ecl_alloc_simple_vector((cl_index)n, ecl_aet_b8);
    memcpy(v->vector.self.b8, text, n);
    return v;
}

static char *call(cl_object f, const char *text) {
    if (f == ECL_NIL) return strdup("error\nECL is not started");
    char *out = NULL;
    ECL_CATCH_ALL_BEGIN(ecl_process_env()) {
        cl_object result = cl_funcall(2, f, cl_funcall(2, decoder, octets(text)));
        if (ecl_stringp(result)) {
            cl_object bytes = cl_funcall(2, encoder, result);
            cl_index n = bytes->vector.fillp;
            out = malloc(n + 1);
            memcpy(out, bytes->vector.self.b8, n);
            out[n] = 0;
        }
    } ECL_CATCH_ALL_IF_CAUGHT {
        return strdup("error\nthe Lisp stopped unexpectedly");
    } ECL_CATCH_ALL_END;
    return out ? out : strdup("error\nno answer");
}

static cl_object lisp(const char *text) {
    return si_safe_eval(3, ecl_read_from_cstring(text), ECL_NIL, ECL_NIL);
}

EMSCRIPTEN_KEEPALIVE int gh_boot(void) {
    static char *argv[] = {"ecl", NULL};
    /* ECL sizes its heap and stacks from getrlimit, which the browser lacks:
     * say how much it may use. */
    ecl_set_option(ECL_OPT_HEAP_SIZE, 1024L * 1024 * 1024);
    ecl_set_option(ECL_OPT_C_STACK_SIZE, (long)GH_ECL_C_STACK);
    ecl_set_option(ECL_OPT_LISP_STACK_SIZE, 4L * 1024 * 1024);
    ecl_set_option(ECL_OPT_BIND_STACK_SIZE, 1L * 1024 * 1024);
    ecl_set_option(ECL_OPT_FRAME_STACK_SIZE, 1L * 1024 * 1024);
    cl_boot(1, argv);
    /* ECL 26.5.5's octets-to-string and string-to-octets fail on long
     * inputs under Emscripten, so text crosses in pieces of at most 2 KB,
     * cut between UTF-8 characters. */
    decoder = lisp("(lambda (octets)"
                   "  (let ((n (length octets)) (start 0))"
                   "    (with-output-to-string (o)"
                   "      (loop while (< start n)"
                   "            do (let ((end (min n (+ start 2048))))"
                   "                 (loop while (and (< end n) (= (logand (aref octets end) #xC0) #x80)) do (decf end))"
                   "                 (write-string (ext:octets-to-string (subseq octets start end) :external-format :utf-8) o)"
                   "                 (setf start end))))))");
    encoder = lisp("(lambda (string)"
                   "  (let* ((parts (loop for i from 0 below (length string) by 2048"
                   "                      collect (ext:string-to-octets (subseq string i (min (length string) (+ i 2048)))"
                   "                                                    :external-format :utf-8)))"
                   "         (out (make-array (reduce #'+ parts :key #'length) :element-type '(unsigned-byte 8)))"
                   "         (at 0))"
                   "    (dolist (p parts out) (replace out p :start1 at) (incf at (length p)))))");
    loader = lisp("(lambda (text)"
                  "  (handler-case"
                  "      (with-input-from-string (s text)"
                  "        (let ((*package* (find-package \"CL-USER\")))"
                  "          (loop for form = (read s nil s) until (eq form s) do (eval form)))"
                  "        (format nil \"ok~%\"))"
                  "    (serious-condition (e) (format nil \"error~%~A\" e))))");
    server = lisp("(lambda (request)"
                  "  (let ((serve (find-symbol \"SERVE\" \"GEHEIMNIS-CIRCUIT\")))"
                  "    (if serve"
                  "        (funcall serve request)"
                  "        (format nil \"error~%the elaborator is not loaded\"))))");
    ecl_register_root(&loader);
    ecl_register_root(&server);
    ecl_register_root(&decoder);
    ecl_register_root(&encoder);
    return (loader != ECL_NIL && server != ECL_NIL && decoder != ECL_NIL && encoder != ECL_NIL) ? 0 : 1;
}

EMSCRIPTEN_KEEPALIVE char *gh_load(const char *source) { return call(loader, source); }

EMSCRIPTEN_KEEPALIVE char *gh_serve(const char *request) { return call(server, request); }
