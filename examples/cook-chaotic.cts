# Copyright (C) 2026 Mateus Felipe da Silveira Vieira
# SPDX-License-Identifier: AGPL-3.0-or-later

# Cook 2009, section 1: {YYYYYY, ∅, NNNNNN, ∅} starting from a single Y.
# Never halts, but has up to 3 consecutive idle passes: compile with --idle 3.
appendants: 111111 | - | 000000 | -
tape: 1
