---
title: Verification before completion — evidence, not claims
when: Use before declaring any task done, before committing, and before answering questions about what was built or fixed.
tags: verification, tests, completion, evidence, review
version: 1
uses: 0
---

<!-- Condense of verification-before-completion (obra/superpowers, MIT). -->

Claiming "done" is a claim about the present state of reality. Earn it in
the same message:

1. RUN the full relevant checks yourself (tests, build, lint). Paste the
   actual result lines — pass counts, not "tests pass".
2. If a check could not run (platform, missing tool), say so explicitly:
   name what is unverified and why. Silence reads as verified.
3. Re-read your own diff once, hunting for: stubbed paths, vague TODOs,
   debug leftovers, changes outside the requested scope.
4. State remaining risks in one or two lines (combine with ponytail's
   closing note). A known, named risk is acceptable; a hidden one is not.

No fresh verification evidence in the final message = no completion claim.
