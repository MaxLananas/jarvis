---
title: Systematic debugging — root cause, not symptoms
when: Use when any bug, test failure, or unexpected behaviour appears. No fix is proposed before the cause is understood.
tags: debugging, bugs, root-cause, failures
version: 1
uses: 0
---

<!-- Condense of the systematic-debugging discipline (obra/superpowers, MIT). -->

1. REPRODUCE. Get the failure to happen on demand, with the smallest input.
   No reproduction, no fix — you would be patching a guess.
2. READ the actual error/output fully. Read the code path it names.
3. TRACE: what changed recently here? What do other callers of this
   function expect? (grep them — the bug is often in the contract.)
4. HYPOTHESIZE one cause. Test it with the smallest probe (a test, a log
   line, a print). One variable at a time.
5. FIX at the root, in the shared place, then re-run the reproduction and
   the surrounding suite.
6. If three fixes fail, stop: the hypothesis space is wrong. Re-read step 2
   instead of trying a fourth variation of the same idea.

Guessing repeatedly is not persistence. Evidence over claims: every step
above ends with something observed, not assumed.
